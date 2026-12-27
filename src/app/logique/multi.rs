//! Multistream : jusqu'à 4 lives en même temps, chacun avec son lecteur (libmpv) et son Streamlink.
//! Un seul live a le son à la fois (sauf réglage « Cumuler le son ») ; les autres sont muets.
use crate::app::*;

/// Nombre maximal de lives affichés ensemble.
pub(in crate::app) const MULTI_MAX: usize = crate::config::MULTI_MAX;

/// Message quand il n'y a plus de place (traduit à l'affichage).
pub(in crate::app) const COMPLET: &str = "4 lives au maximum.";

/// État d'une vignette.
#[derive(PartialEq, Clone)]
pub(in crate::app) enum SlotState {
    /// Statut de la chaîne demandé à Twitch.
    Checking,
    /// Streamlink lancé, flux pas encore prêt.
    Starting,
    /// Flux relancé après un changement de qualité.
    Switching,
    Playing,
    Error(String),
}

/// Un live du multistream.
pub(in crate::app) struct Slot {
    /// Numéro unique, jamais réutilisé : les messages d'un live déjà retiré sont ignorés.
    pub(in crate::app) id: u64,
    pub(in crate::app) login: String,
    pub(in crate::app) state: SlotState,
    /// Nouvel essai automatique après une coupure : l'erreur reste affichée tant que le flux n'est pas là.
    pub(in crate::app) essai: Option<String>,
    pub(in crate::app) player: Option<Player>,
    /// `Drop` arrête Streamlink.
    pub(in crate::app) stream: Option<Stream>,
    /// Volume propre à ce live, en % du volume général (0 à 100), retenu par chaîne (`settings.multi_volumes`).
    pub(in crate::app) volume: u8,
    /// Format de l'image (largeur / hauteur) et heure de sa dernière lecture dans mpv.
    pub(in crate::app) ratio: f32,
    pub(in crate::app) ratio_at: Option<Instant>,
    /// Flux confié à mpv, première image pas encore prête : état d'avant (son écran d'attente reste affiché) et heure.
    pub(in crate::app) image_attendue: Option<(SlotState, Instant)>,
    /// Numéro du lancement de Streamlink en cours (0 : aucun encore) : les événements d'un lancement remplacé (qualité
    /// changée) sont ignorés.
    pub(in crate::app) launch: u64,
    /// Le flux s'est arrêté : on demande à Twitch si le live est vraiment fini.
    pub(in crate::app) fin_a_verifier: bool,
    /// Dernière relance après un tel arrêt.
    pub(in crate::app) relance_at: Option<Instant>,
    /// Retour au direct après un blocage, comme pour le lecteur principal.
    pub(in crate::app) suivi: super::suivi::SuiviDirect,
}

/// Ce qu'on entend d'un live : sa part `propre` (%) du volume général.
fn volume_entendu(general: u8, propre: u8) -> u8 {
    (f32::from(general) * f32::from(propre) / 100.0).round() as u8
}

impl Slot {
    /// Ce qui l'a arrêté, tant que rien ne le remplace à l'écran.
    pub(in crate::app) fn erreur(&self) -> Option<&str> {
        match &self.state {
            SlotState::Error(m) => Some(m),
            SlotState::Checking | SlotState::Starting => self.essai.as_deref(),
            _ => None,
        }
    }
}

/// Vignette concernée par un événement de Streamlink. Événement d'un lancement remplacé depuis (qualité changée) : il
/// ne concerne plus le live affiché, aucune vignette.
fn slot_of_launch(slots: &mut [Slot], id: u64, launch: u64) -> Option<&mut Slot> {
    slots.iter_mut().find(|s| s.id == id && s.launch == launch)
}

/// Vignette dont le live peut passer tel quel au lecteur principal : lecture en cours, première image affichée.
fn reprenable(s: &Slot) -> bool {
    s.state == SlotState::Playing
        && s.image_attendue.is_none()
        && s.player.is_some()
        && s.stream.is_some()
}

/// Chaîne du chat du multistream : celle choisie si elle est encore affichée, sinon le dernier live qui a reçu le son,
/// sinon le premier live qui joue (un live en erreur aurait un chat vide), sinon le premier ; `None` sans live.
fn chaine_du_chat<'a>(slots: &'a [Slot], audio: &[u64], choisie: Option<&str>) -> Option<&'a str> {
    let par_id = |id: &u64| slots.iter().find(|s| s.id == *id);
    choisie
        .and_then(|l| slots.iter().find(|s| s.login == l))
        .or_else(|| audio.last().and_then(par_id))
        .or_else(|| slots.iter().find(|s| s.state == SlotState::Playing))
        .or(slots.first())
        .map(|s| s.login.as_str())
}

/// Chat du multistream à cette image.
#[derive(Debug, PartialEq)]
enum ChatMulti<'a> {
    Fermer,
    /// Reprise des lives mis de côté en cours : rien ne change avant que le son soit rendu.
    Attendre,
    Ouvrir(&'a str),
}

/// Lives mis de côté : ceux qui jouent, puis ceux qui attendaient encore d'être relancés, sans doublon.
fn a_relancer(jouent: impl Iterator<Item = String>, attendaient: Vec<String>) -> Vec<String> {
    let mut v: Vec<String> = jouent.collect();
    for l in attendaient {
        if !v.contains(&l) && v.len() < MULTI_MAX {
            v.push(l);
        }
    }
    v
}

/// Décision pure (voir `tick_multi_chat`). `visible` : page Multistream affichée (Réglages par-dessus compris) ; `son_nouveau` : live qui vient de recevoir le son, avec « Suivre le son ».
fn chat_multi_voulu<'a>(
    visible: bool,
    reglage: bool,
    reprise: bool,
    slots: &'a [Slot],
    audio: &[u64],
    choisie: Option<&str>,
    son_nouveau: Option<u64>,
) -> ChatMulti<'a> {
    if !visible || !reglage || slots.is_empty() {
        return ChatMulti::Fermer;
    }
    if reprise {
        return ChatMulti::Attendre;
    }
    let suivi = son_nouveau
        .and_then(|id| slots.iter().find(|s| s.id == id))
        .map(|s| s.login.as_str());
    chaine_du_chat(slots, audio, suivi.or(choisie)).map_or(ChatMulti::Fermer, ChatMulti::Ouvrir)
}

/// Live suivi : le dernier qui a reçu le son, sinon celui du chat ; sa position dans `slots`.
fn live_suivi(slots: &[Slot], audio: &[u64], chat: Option<&str>) -> Option<usize> {
    audio
        .last()
        .and_then(|id| slots.iter().position(|s| s.id == *id))
        .or_else(|| chat.and_then(|l| slots.iter().position(|s| s.login == l)))
}

/// Lives qui ont le son après un clic sur `id` : `id` seul, ou ajouté à ceux qui l'ont déjà (réglage « Cumuler le son
/// des lives en Multistream », jusqu'à tous les lives affichés).
pub(in crate::app) fn sounds_after_listen(current: &[u64], id: u64, mix: bool) -> Vec<u64> {
    if !mix {
        return vec![id];
    }
    let mut v: Vec<u64> = current.iter().copied().filter(|x| *x != id).collect();
    v.push(id);
    v
}

/// Nouveau son quand tous ceux qui l'ont sont en erreur : le premier live qui ne l'est pas. `None` : rien à changer.
fn son_apres_erreur(slots: &[Slot], audio: &[u64]) -> Option<Vec<u64>> {
    let ok = |s: &&Slot| !matches!(s.state, SlotState::Error(_));
    if audio.is_empty() || slots.iter().filter(ok).any(|s| audio.contains(&s.id)) {
        return None;
    }
    slots.iter().find(ok).map(|s| vec![s.id])
}

/// Lives qu'on écoutait quand une erreur les a arrêtés, et ceux qui ont reçu leur son.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::app) struct SonPerdu {
    voulu: Vec<u64>,
    donne: Vec<u64>,
}

/// Une erreur a fait passer le son de `audio` à `nouveau`. Plusieurs de suite : le premier choix compte.
fn retenir_le_son(perdu: Option<SonPerdu>, audio: &[u64], nouveau: &[u64]) -> SonPerdu {
    let voulu = match perdu {
        Some(p) if p.donne == audio => p.voulu,
        _ => audio.to_vec(),
    };
    SonPerdu {
        voulu,
        donne: nouveau.to_vec(),
    }
}

/// Un live repart : le son à remettre, et ce qui reste à rendre. `None` : rien ne change.
fn son_a_rendre(
    slots: &[Slot],
    audio: &[u64],
    perdu: &SonPerdu,
) -> Option<(Vec<u64>, Option<SonPerdu>)> {
    let etat = |id: &u64| slots.iter().find(|s| s.id == *id).map(|s| &s.state);
    let mut rendu = perdu.voulu.clone();
    rendu.retain(|id| etat(id) == Some(&SlotState::Playing));
    if perdu.donne != audio || rendu.is_empty() {
        return None;
    }
    let reste = perdu
        .voulu
        .iter()
        .any(|id| etat(id).is_some() && !rendu.contains(id));
    let reste = reste.then(|| SonPerdu {
        voulu: perdu.voulu.clone(),
        donne: rendu.clone(),
    });
    Some((rendu, reste))
}

/// Options des lecteurs du multistream : celles du lecteur principal, sans l'attente de l'heure d'affichage. Chaque rendu
/// de libmpv attend jusqu'à `video-timing-offset` (50 ms par défaut) l'heure de son image ; les 4 lecteurs étant
/// rendus l'un après l'autre sur le fil d'interface, une image pouvait prendre 200 ms : vidéo au ralenti, son décalé.
pub(in crate::app) fn multi_options() -> Vec<(String, String)> {
    let mut o = crate::mpv::default_options();
    o.extend(REGLAGES_DU_MULTI.map(|(k, v)| (k.to_owned(), v.to_owned())));
    o
}

/// Ce qui change par rapport au lecteur principal. Lives seulement : petit cache (`CACHE_LIVE`).
const REGLAGES_DU_MULTI: [(&str, &str); 3] = [
    ("video-timing-offset", "0"),
    ("demuxer-max-bytes", crate::mpv::CACHE_LIVE.0),
    ("demuxer-max-back-bytes", crate::mpv::CACHE_LIVE.1),
];

/// Délai entre l'arrêt d'un lecteur retiré et sa destruction. Mesuré le 02/12/2026 (4 lives, Source) : détruit tout
/// de suite, le contexte de rendu de libmpv attend que mpv ait fini de couper la vidéo, soit 226 ms d'interface figée ;
/// une seconde après l'arrêt, 25 à 29 ms (une image).
pub(in crate::app) const DELAI_DESTRUCTION: Duration = Duration::from_secs(1);

/// Un lecteur de vignette arrêté est gardé ce temps : en créer un fige l'image environ 45 ms, le détruire 35 ms, et on rajoute souvent un
/// live juste après en avoir retiré un, ou on revient au multistream.
const GARDER_LECTEUR: Duration = Duration::from_secs(60);

/// Sans moment calme, il est détruit quand même après ce temps.
const DESTRUCTION_AU_PLUS_TARD: Duration = Duration::from_secs(30);

/// Lecteur arrêté, détruit à l'heure `fin` s'il n'a pas resservi.
pub(in crate::app) struct Arrete {
    pub(in crate::app) player: Player,
    pub(in crate::app) fin: Instant,
    /// Lecteur d'une vignette (`multi_options`) : il peut resservir à une autre.
    pub(in crate::app) vignette: bool,
}

/// Rang du premier lecteur à détruire (heures prévues, dans l'ordre de la liste).
pub(in crate::app) fn pret_a_detruire(
    mut fins: impl Iterator<Item = Instant>,
    now: Instant,
) -> Option<usize> {
    fins.position(|fin| now >= fin)
}

impl VelkaApp {
    /// Libère des vignettes sans figer l'interface : chaque lecteur est coupé tout de suite (son et image), l'arrêt des
    /// Streamlink se fait dans un fil à part, et les lecteurs qui n'ont pas resservi sont détruits un
    /// par image après `GARDER_LECTEUR` (`multi_free_one`), la fin de leur destruction se faisant elle aussi dans un
    /// fil à part.
    pub(in crate::app) fn multi_release(&mut self, slots: Vec<Slot>) {
        let mut streams: Vec<Stream> = Vec::new();
        for mut s in slots {
            if let Some(st) = s.stream.take() {
                streams.push(st);
            }
            if let Some(mut p) = s.player.take() {
                let _ = p.set_property("mute", "yes");
                p.suivre_couleurs(false); // il peut resservir à un live qui n'est pas mis en avant
                p.stop();
                p.destroy_in_background();
                self.multi_dying.push(Arrete {
                    player: p,
                    fin: Instant::now() + GARDER_LECTEUR,
                    vignette: true,
                });
            }
        }
        if !streams.is_empty() {
            crate::fils::lancer(move || drop(streams));
        }
    }

    /// Fermeture de l'application : arrête tout de suite les Streamlink des vignettes (sans toucher aux lecteurs).
    pub(in crate::app) fn multi_kill_streams(&mut self) {
        for s in &mut self.multi {
            s.stream = None;
        }
    }

    /// Détruit un lecteur arrêté dont l'heure est venue (au plus un par image, contexte OpenGL courant : début de
    /// `ui`).
    pub(in crate::app) fn multi_free_one(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let fins = self.multi_dying.iter().map(|a| a.fin);
        if let Some(i) = pret_a_detruire(fins, now) {
            // Le détruire arrête le dessin environ 35 ms : au calme, sinon un peu plus tard.
            if self.au_calme(ctx) || now >= self.multi_dying[i].fin + DESTRUCTION_AU_PLUS_TARD {
                self.multi_dying.remove(i);
            }
        }
        if let Some(fin) = self.multi_dying.iter().map(|a| a.fin).min() {
            let reste = fin.saturating_duration_since(now);
            ctx.request_repaint_after(reste.max(Duration::from_millis(100)));
        }
    }

    /// Ajoute une chaîne au multistream (au plus `MULTI_MAX`). Un live du lecteur principal ou du mini-lecteur est
    /// arrêté d'abord : sinon deux sons joueraient ensemble. Il y entre en premier, si le multistream est vide.
    pub(in crate::app) fn multi_add(&mut self, ctx: &egui::Context, login: String) {
        if self.multi.iter().any(|s| s.login == login) {
            self.dire(crate::i18n::tr("Cette chaîne est déjà affichée."));
            return;
        }
        if self.multi.len() >= MULTI_MAX {
            self.dire(crate::i18n::tr(COMPLET));
            return;
        }
        if let Some(w) = &self.watch {
            if !self.multi_saved.is_empty() {
                self.ranger_le_live_en_cours(ctx, Some(&login));
                return self.multi_add(ctx, login);
            }
            let en_cours = (self.multi.is_empty()
                && w.vod.is_none()
                && w.login != login
                && !matches!(w.state, WatchState::Error(_)))
            .then(|| w.login.clone());
            self.stop_watch(ctx);
            if let Some(l) = en_cours {
                self.multi_add(ctx, l);
            }
        }
        self.multi_next += 1;
        let id = self.multi_next;
        let mut slot = Slot {
            id,
            login: login.clone(),
            state: SlotState::Checking,
            essai: None,
            player: None,
            stream: None,
            volume: self.settings.multi_volumes.get(&login).map_or(100, |v| *v),
            ratio: 16.0 / 9.0,
            ratio_at: None,
            image_attendue: None,
            launch: 0,
            fin_a_verifier: false,
            relance_at: None,
            suivi: Default::default(),
        };
        match self.multi_player(ctx) {
            Ok(p) => {
                slot.player = Some(p);
                self.multi_demander_statut(ctx, id, 0, login);
            }
            Err(e) => slot.state = SlotState::Error(e),
        }
        crate::logging::log(&format!("Multistream : {} ajoutée", slot.login));
        // Le premier live a le son ; les suivants arrivent muets. Son coupé dans le lecteur : il le reste.
        if self.multi.is_empty() {
            if self.muted {
                self.multi_muted = vec![id];
            } else {
                self.multi_audio = vec![id];
            }
        }
        self.multi.push(slot);
        self.multi_choix = false;
    }

    /// Statut de la chaîne, demandé dans un fil : `on_multi_status` lance (ou relance) le flux. `launch` : lancement en cours.
    fn multi_demander_statut(&self, ctx: &egui::Context, id: u64, launch: u64, login: String) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || {
            let st = twitch::fetch_status(std::slice::from_ref(&login))
                .remove(&login)
                .unwrap_or(LiveStatus::Unknown);
            if st == LiveStatus::Unknown && !crate::net::internet_up() {
                let _ = tx.send(Msg::MultiStream(
                    id,
                    launch,
                    StreamEvent::Failed(StreamError::NoInternet),
                ));
            } else {
                let _ = tx.send(Msg::MultiStatus(id, st));
            }
            ctx.request_repaint();
        });
    }

    /// « Réessayer » sur un live en erreur : il reste à sa place.
    pub(in crate::app) fn multi_reessayer(&mut self, ctx: &egui::Context, id: u64) {
        let Some(i) = self.multi.iter().position(|s| s.id == id) else {
            return;
        };
        if self.multi[i].player.is_none() {
            match self.multi_player(ctx) {
                Ok(p) => self.multi[i].player = Some(p),
                Err(e) => {
                    self.multi[i].state = SlotState::Error(e);
                    return;
                }
            }
        }
        let s = &mut self.multi[i];
        s.state = SlotState::Checking;
        s.essai = None;
        let (launch, login) = (s.launch, s.login.clone());
        self.multi_demander_statut(ctx, id, launch, login);
    }

    /// Nouvel essai sans rien changer à l'écran avant le flux.
    pub(in crate::app) fn multi_reessayer_seul(&mut self, ctx: &egui::Context, id: u64) {
        let slot = |app: &Self| app.multi.iter().position(|s| s.id == id);
        let raison = slot(self).and_then(|i| self.multi[i].erreur().map(str::to_owned));
        self.multi_reessayer(ctx, id);
        if let Some(i) = slot(self) {
            self.multi[i].essai = raison;
        }
    }

    /// Lives arrêtés par une coupure de réseau.
    pub(in crate::app) fn multi_coupes(&self) -> Vec<u64> {
        let coupe = |s: &&Slot| matches!(&s.state, SlotState::Error(m) if erreur_de_connexion(m));
        self.multi.iter().filter(coupe).map(|s| s.id).collect()
    }

    /// Comme pour un live seul (`tick_connection`) : ils repartent quand Twitch répond de nouveau.
    pub(in crate::app) fn tick_multi_reseau(&mut self, ctx: &egui::Context) {
        const PAS: Duration = Duration::from_secs(10);
        if self.multi_sonde.1 || self.multi_coupes().is_empty() {
            return;
        }
        let ecoule = self.multi_sonde.0.map_or(PAS, |t| t.elapsed());
        if ecoule < PAS {
            ctx.request_repaint_after(PAS - ecoule);
            return;
        }
        self.multi_sonde = (Some(Instant::now()), true);
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || {
            let _ = tx.send(Msg::MultiReseau(crate::net::internet_up()));
            ctx.request_repaint();
        });
    }

    /// Un live en erreur ne garde pas le son si un autre peut l'avoir.
    fn multi_rendre_le_son(&mut self) {
        if let Some(audio) = son_apres_erreur(&self.multi, &self.multi_audio) {
            let perdu = self.multi_son_perdu.take();
            self.multi_son_perdu = Some(retenir_le_son(perdu, &self.multi_audio, &audio));
            self.multi_audio = audio;
            self.multi_apply_sounds();
        }
    }

    /// Le live qu'on écoutait avant une erreur repart : il reprend le son, sauf si on en a choisi un autre depuis.
    fn multi_reprendre_le_son(&mut self) {
        let Some(perdu) = &self.multi_son_perdu else {
            return;
        };
        if perdu.donne != self.multi_audio {
            self.multi_son_perdu = None;
        } else if let Some((audio, reste)) = son_a_rendre(&self.multi, &self.multi_audio, perdu) {
            self.multi_son_perdu = reste;
            self.multi_audio = audio;
            self.multi_apply_sounds();
        }
    }

    /// Sortie audio choisie dans les Réglages.
    pub(in crate::app) fn multi_appliquer_sortie(&self) {
        for p in self.multi.iter().filter_map(|s| s.player.as_ref()) {
            let _ = p.set_property("audio-device", self.sortie_audio());
        }
    }

    pub(in crate::app) fn sortie_audio(&self) -> &str {
        match self.settings.audio_device.as_str() {
            "" => "auto",
            nom => nom,
        }
    }

    /// libmpv est chargée : Windows ne permet pas de la remplacer.
    pub(in crate::app) fn libmpv_utilisee(&self) -> bool {
        self.player.is_some()
            || !self.multi_dying.is_empty()
            || self.multi.iter().any(|s| s.player.is_some())
    }

    /// Ajoute ces chaînes à celles qui jouent, une par image : créer un lecteur fige l'image un instant.
    pub(in crate::app) fn multi_ajouter_tous(&mut self, logins: Vec<String>) {
        let ecoutes = if self.multi_audio.is_empty() {
            &self.multi_muted
        } else {
            &self.multi_audio
        };
        let ecoutes = self.multi.iter().filter(|s| ecoutes.contains(&s.id));
        self.multi_saved_audio = ecoutes.map(|s| s.login.clone()).collect();
        if self.multi_saved_audio.is_empty() {
            self.multi_saved_audio.extend(logins.first().cloned());
        }
        self.multi_saved = logins;
        self.multi_choix = false;
    }

    /// Lecteur d'une vignette (contexte OpenGL courant : appelé pendant `ui`). Pas de journal `mpv.log` ici.
    pub(in crate::app) fn multi_player(&mut self, ctx: &egui::Context) -> Result<Player, String> {
        if let Some(i) = self.multi_dying.iter().position(|a| a.vignette) {
            return Ok(self.multi_dying.remove(i).player);
        }
        if let Some(p) = self.reserve.pop() {
            for (nom, valeur) in REGLAGES_DU_MULTI {
                let _ = p.set_property(nom, valeur);
            }
            return Ok(p);
        }
        self.nouveau_lecteur(ctx, None, &multi_options())
    }

    /// Statut reçu : hors ligne ou inexistante = message dans la vignette ; sinon Streamlink est lancé.
    pub(in crate::app) fn on_multi_status(&mut self, ctx: &egui::Context, id: u64, st: LiveStatus) {
        let error = match st {
            LiveStatus::Offline => Some(crate::i18n::tr("La chaîne est hors ligne.")),
            LiveStatus::Missing => Some(crate::i18n::tr("Cette chaîne n'existe pas.")),
            _ => None,
        };
        // Comme un live ouvert seul : une chaîne qui existe entre dans les récents (recherche, « Récent en direct »).
        if st != LiveStatus::Missing {
            if let Some(login) = self
                .multi
                .iter()
                .find(|s| s.id == id)
                .map(|s| s.login.clone())
            {
                self.remember_channel(&login);
                // Spectateurs affichés sur la vignette tout de suite, puis renouvelés avec les récents.
                self.set_status(login, st.clone());
            }
        }
        let Some(s) = self.multi.iter_mut().find(|s| s.id == id) else {
            return;
        };
        let fini = std::mem::take(&mut s.fin_a_verifier);
        if let Some(m) = error {
            // Le streamer a arrêté son live : la vignette se ferme.
            if fini {
                crate::logging::log(&format!(
                    "Multistream : live de {} terminé, vignette fermée",
                    s.login
                ));
                self.multi_remove(id);
                return;
            }
            s.state = SlotState::Error(m.to_string());
            self.multi_rendre_le_son();
            return;
        }
        if fini {
            if !crate::stream::relancer(s.relance_at, Instant::now()) {
                let arret = crate::i18n::tr("arrêt inattendu").to_string();
                s.state = SlotState::Error(StreamError::Other(arret).message());
                self.multi_rendre_le_son();
                return;
            }
            s.relance_at = Some(Instant::now());
            crate::logging::log(&format!("Multistream : flux de {} coupé, relancé", s.login));
        }
        self.multi_begin_stream(ctx, id, SlotState::Starting);
    }

    /// Lance le Streamlink d'une vignette (mêmes arguments que le lecteur principal, qualité choisie sur la page).
    /// `shown` : état affiché pendant le démarrage (connexion ou changement de qualité).
    pub(in crate::app) fn multi_begin_stream(
        &mut self,
        ctx: &egui::Context,
        id: u64,
        shown: SlotState,
    ) {
        let Some((login, launch)) = self.multi.iter_mut().find(|s| s.id == id).map(|s| {
            s.launch += 1;
            (s.login.clone(), s.launch)
        }) else {
            return;
        };
        let result: Result<Stream, String> = (|| {
            let exe = tools::detect(Tool::Streamlink, &self.settings.streamlink_path).ok_or(
                crate::i18n::tr(
                    "Streamlink est introuvable. Réinstallez les outils depuis les réglages.",
                ),
            )?;
            let s = &self.settings;
            // Pas de codecs avancés en multistream : quatre flux en H.265 ou AV1 chargeraient trop le décodeur.
            let args = stream::build_args(&login, s.multi_quality, s.low_latency, false);
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            let flux = self.ouvrir_flux_multi(&exe, &args);
            flux.brancher(move |ev| {
                let _ = tx.send(Msg::MultiStream(id, launch, ev));
                ctx.request_repaint();
            });
            Ok(flux)
        })();
        if let Some(s) = self.multi.iter_mut().find(|s| s.id == id) {
            // Relance : l'écran d'attente montré est celui de la relance, pas celui d'une attente précédente.
            s.image_attendue = None;
            s.suivi = Default::default();
            match result {
                Ok(st) => {
                    s.stream = Some(st);
                    s.state = shown;
                }
                Err(e) => s.state = SlotState::Error(e),
            }
        }
    }

    /// Qualité changée sur la page : les lives en cours (ou en démarrage) sont relancés dans la nouvelle qualité. Ceux
    /// dont le statut est encore attendu la prendront à leur démarrage ; une chaîne hors ligne reste telle quelle.
    pub(in crate::app) fn multi_restart_streams(&mut self, ctx: &egui::Context) {
        let ids: Vec<u64> = self
            .multi
            .iter()
            .filter(|s| {
                matches!(
                    s.state,
                    SlotState::Starting | SlotState::Switching | SlotState::Playing
                )
            })
            .map(|s| s.id)
            .collect();
        for id in ids {
            if let Some(s) = self.multi.iter_mut().find(|s| s.id == id) {
                if let Some(old) = s.stream.take() {
                    crate::fils::lancer(move || drop(old));
                }
                if let Some(p) = &s.player {
                    p.stop();
                }
            }
            self.multi_begin_stream(ctx, id, SlotState::Switching);
        }
    }

    /// Événement du Streamlink d'une vignette : flux prêt (lecture), pub (ignorée ici), fin du flux (vérifiée auprès de Twitch :
    /// vignette fermée ou flux relancé), arrêt (message).
    pub(in crate::app) fn on_multi_stream(
        &mut self,
        ctx: &egui::Context,
        id: u64,
        launch: u64,
        ev: StreamEvent,
    ) {
        let audible = self.multi_audio.contains(&id);
        let general = self.settings.volume;
        let (low_latency, hw) = (self.settings.low_latency, self.settings.hw_decode.min(2));
        let sortie = self.sortie_audio().to_owned();
        let filtre = audio_filter(self.settings.normalize_audio);
        if let StreamEvent::Failed(e) = &ev {
            if let Some(login) =
                slot_of_launch(&mut self.multi, id, launch).map(|s| s.login.clone())
            {
                self.comparer_streamlink(ctx, &login, self.settings.multi_quality, e);
            }
        }
        let Some(s) = slot_of_launch(&mut self.multi, id, launch) else {
            return;
        };
        match ev {
            StreamEvent::Ready(port) => {
                let Some(p) = &s.player else {
                    return;
                };
                p.set_volume(volume_entendu(general, s.volume));
                let _ = p.set_property("mute", if audible { "no" } else { "yes" });
                p.faible_latence(low_latency);
                let _ = p.set_property("hwdec", crate::mpv::decodage(hw));
                let _ = p.set_property("audio-device", &sortie);
                let _ = p.set_property("af", filtre);
                s.state = match p.load(&format!("http://127.0.0.1:{port}/")) {
                    Ok(()) => {
                        s.image_attendue = Some((s.state.clone(), Instant::now()));
                        SlotState::Playing
                    }
                    Err(e) => SlotState::Error(e),
                };
                self.multi_reprendre_le_son();
            }
            StreamEvent::Break(_) => {}
            StreamEvent::Failed(e) => {
                let was_playing = s.state == SlotState::Playing;
                // Fin annoncée par Streamlink : le live, ou seulement son flux (vu en vrai sur une chaîne toujours en direct).
                if e == StreamError::Offline
                    && matches!(s.state, SlotState::Playing | SlotState::Switching)
                {
                    if let Some(old) = s.stream.take() {
                        crate::fils::lancer(move || drop(old));
                    }
                    if let Some(p) = &s.player {
                        p.stop();
                    }
                    s.image_attendue = None;
                    s.fin_a_verifier = true;
                    s.state = SlotState::Checking;
                    s.essai = None;
                    let login = s.login.clone();
                    self.multi_demander_statut(ctx, id, launch, login);
                    return;
                }
                s.fin_a_verifier = false;
                s.stream = None;
                s.image_attendue = None;
                if let Some(p) = &s.player {
                    p.stop();
                }
                s.state = SlotState::Error(if e == StreamError::NoInternet && was_playing {
                    crate::i18n::tr("La connexion Internet s'est coupée.").to_string()
                } else {
                    e.message()
                });
                self.multi_rendre_le_son();
            }
        }
    }

    /// Retire une vignette (Streamlink arrêté, lecteur libéré). Si elle avait le son, il passe à la première restante.
    pub(in crate::app) fn multi_remove(&mut self, id: u64) {
        let (gone, kept) = std::mem::take(&mut self.multi)
            .into_iter()
            .partition(|s| s.id == id);
        self.multi = kept;
        self.multi_release(gone);
        let had_sound = self.multi_audio.contains(&id);
        self.multi_audio.retain(|x| *x != id);
        // Plus aucun son : il passe au premier live restant qui n'est pas en erreur.
        if had_sound && self.multi_audio.is_empty() {
            let mut restants = self.multi.iter();
            let joue = restants.find(|s| !matches!(s.state, SlotState::Error(_)));
            if let Some(n) = joue.or(self.multi.first()).map(|s| s.id) {
                self.multi_audio = vec![n];
                self.multi_apply_sounds();
            }
        }
    }

    /// Arrête tous les lives du multistream et oublie ceux mis de côté (« Tout arrêter », redémarrage, désinstallation).
    pub(in crate::app) fn multi_stop_all(&mut self) {
        if !self.multi.is_empty() {
            crate::logging::log("Multistream : tous les lives arrêtés");
        }
        let all = std::mem::take(&mut self.multi);
        self.multi_release(all);
        self.multi_audio.clear();
        self.multi_saved.clear();
        self.multi_saved_audio.clear();
    }

    /// Arrête les lives du multistream en les mettant de côté (live ouvert seul, fenêtre cachée) : ils sont relancés
    /// tous ensemble au retour sur la page « Multistream », le son sur le même live.
    pub(in crate::app) fn multi_suspend(&mut self) {
        let _ = self.multi_suspend_sauf(None);
    }

    /// Comme `multi_suspend`, mais le live `garder` (s'il joue) n'est pas arrêté : sa vignette est rendue, pour passer
    /// son lecteur et son Streamlink au lecteur principal sans reconnexion. Il reste dans les lives mis de côté.
    pub(in crate::app) fn multi_suspend_sauf(&mut self, garder: Option<&str>) -> Option<Slot> {
        if self.multi.is_empty() {
            return None;
        }
        crate::logging::log("Multistream mis de côté : relancé au retour sur la page");
        // Reprise pas finie (un live par image) : ceux qui attendaient encore reviendront aussi, avec le son qu'on voulait leur rendre.
        let attendaient = std::mem::take(&mut self.multi_saved);
        if attendaient.is_empty() {
            self.multi_saved_audio = self
                .multi
                .iter()
                .filter(|s| self.multi_audio.contains(&s.id))
                .map(|s| s.login.clone())
                .collect();
        }
        let jouent = self.multi.iter().map(|s| s.login.clone());
        self.multi_saved = a_relancer(jouent, attendaient);
        let mut all = std::mem::take(&mut self.multi);
        // Reprise seulement si le flux de la vignette est celui que le lecteur principal aurait lancé (même qualité,
        // sans codecs avancés) : sinon le live repart normalement dans la qualité principale.
        let meme_flux =
            self.settings.multi_quality == self.settings.quality && !self.settings.codecs_avances;
        let gardee = garder
            .filter(|_| meme_flux)
            .and_then(|l| all.iter().position(|s| s.login == l && reprenable(s)))
            .map(|i| all.remove(i));
        self.multi_release(all);
        self.multi_audio.clear();
        gardee
    }

    /// Relance les lives mis de côté (page « Multistream » rouverte), un par image pour ne pas figer l'interface ; une
    /// fois le dernier relancé, le son revient sur les mêmes lives qu'avant.
    pub(in crate::app) fn multi_resume_step(&mut self, ctx: &egui::Context) {
        if self.multi_saved.is_empty() {
            return;
        }
        self.ranger_le_live_en_cours(ctx, None);
        let login = self.multi_saved.remove(0);
        self.multi_add(ctx, login);
        if self.multi_saved.is_empty() {
            let audio = std::mem::take(&mut self.multi_saved_audio);
            self.multi_audio = self
                .multi
                .iter()
                .filter(|s| audio.contains(&s.login))
                .map(|s| s.id)
                .collect();
            if self.muted {
                self.multi_muted = std::mem::take(&mut self.multi_audio);
            }
            self.multi_apply_sounds();
        } else {
            ctx.request_repaint();
        }
    }

    /// Le multistream va reprendre, et `nouveau` s'y ajouter : le live du lecteur le rejoint, avec le son, s'il reste une place ;
    /// sinon il s'arrête, et on le dit.
    fn ranger_le_live_en_cours(&mut self, ctx: &egui::Context, nouveau: Option<&str>) {
        let Some(w) = &self.watch else {
            return;
        };
        let login = w.login.clone();
        let direct = w.vod.is_none();
        let erreur = matches!(w.state, WatchState::Error(_));
        self.stop_watch(ctx);
        if erreur || nouveau == Some(login.as_str()) {
            return;
        }
        let deja = self.multi_saved.contains(&login);
        let prises = self.multi_saved.len() + usize::from(nouveau.is_some());
        if direct && (deja || prises < MULTI_MAX) {
            self.multi_saved_audio = vec![login.clone()];
            if !deja {
                self.multi_saved.push(login);
            }
        } else {
            self.dire_arrete(&login);
        }
    }

    pub(in crate::app) fn dire_arrete(&mut self, login: &str) {
        self.dire(&crate::i18n::tr("{nom} arrêté").replace("{nom}", login));
    }

    /// Page Multistream, à chaque image (contexte OpenGL courant) : relance des lives mis de côté, un seul son sans
    /// « Cumuler le son », format des images ; plein écran quitté s'il n'a plus d'objet.
    pub(in crate::app) fn tick_multi_page(&mut self, ctx: &egui::Context) {
        if self.lives_du_multi_affiches() {
            self.multi_resume_step(ctx);
            if !self.settings.multi_mix_sounds && self.multi_audio.len() > 1 {
                self.multi_audio = self.multi_audio.split_off(self.multi_audio.len() - 1);
                self.multi_apply_sounds();
            }
            self.multi_read_ratios();
        }
        let solo_retire = self
            .multi_solo
            .is_some_and(|id| !self.multi.iter().any(|s| s.id == id));
        if self.fullscreen
            && self.view != View::Watch
            && (self.view != View::Multi
                || self.multi_choix
                || self.multi.is_empty()
                || solo_retire)
        {
            self.set_fullscreen(ctx, false);
        }
    }

    /// Chaînes en direct pas encore affichées (favoris et récents, puis chaînes suivies), au plus `max` : ajout en un clic.
    pub(in crate::app) fn multi_suggestions(&self, max: usize) -> Vec<String> {
        let live = |l: &&String| {
            matches!(
                self.status_cache.get(*l).map(|(_, s)| s),
                Some(LiveStatus::Live { .. })
            )
        };
        let mut v: Vec<String> = Vec::new();
        for l in self
            .settings
            .favorites
            .iter()
            .chain(self.history.items.iter())
            .filter(live)
            .cloned()
            .chain(self.live_followed_with(max, true))
        {
            if !v.contains(&l) && !self.multi.iter().any(|s| s.login == l) {
                v.push(l);
            }
        }
        v.truncate(max);
        v
    }

    /// Clic sur un live : il reçoit le son et, en disposition « Focus », prend la grande place.
    pub(in crate::app) fn multi_choisir(&mut self, id: u64) {
        let en_erreur = |s: &Slot| s.id == id && matches!(s.state, SlotState::Error(_));
        if !self.multi_audio.contains(&id) && !self.multi.iter().any(en_erreur) {
            self.multi_listen(id);
        }
        if self.settings.multi_focus {
            if let Some(i) = self.multi.iter().position(|s| s.id == id) {
                self.multi.swap(0, i);
            }
        }
    }

    /// Glisser-déposer : échange les places de deux lives.
    pub(in crate::app) fn multi_echanger(&mut self, a: u64, b: u64) {
        let rang = |id: u64| self.multi.iter().position(|s| s.id == id);
        if let (Some(a), Some(b)) = (rang(a), rang(b)) {
            self.multi.swap(a, b);
        }
    }

    /// Disposition « Focus » (un live en grand) ou grille.
    pub(in crate::app) fn multi_disposition(&mut self, focus: bool) {
        self.settings.multi_focus = focus;
        if focus {
            self.multi_focus_sur_le_live_suivi();
        }
    }

    /// Plein écran d'un seul live (`Some`) ou de toute la grille (`None`) ; déjà en plein écran : en sort.
    pub(in crate::app) fn multi_plein_ecran(&mut self, ctx: &egui::Context, seul: Option<u64>) {
        let on = !self.fullscreen;
        self.multi_solo = seul.filter(|_| on);
        self.set_fullscreen(ctx, on);
    }

    /// Chat d'un autre live du multistream. « Suivre le son » marche dans les deux sens : ce live reçoit aussi le son.
    pub(in crate::app) fn multi_chat_choisir(&mut self, ctx: &egui::Context, login: String) {
        if self.settings.multi_chat_son {
            if let Some(id) = self.multi.iter().find(|s| s.login == login).map(|s| s.id) {
                self.multi_listen(id);
            }
        }
        self.multi_chat_ouvrir(ctx, login);
    }

    /// Coupe ou rétablit le son de chaque lecteur selon `multi_audio`.
    pub(in crate::app) fn multi_apply_sounds(&self) {
        for s in &self.multi {
            if let Some(p) = &s.player {
                let _ = p.set_property(
                    "mute",
                    if self.multi_audio.contains(&s.id) {
                        "no"
                    } else {
                        "yes"
                    },
                );
            }
        }
    }

    /// Donne le son à une vignette : elle seule, ou en plus des autres avec « Cumuler le son des lives en Multistream ».
    /// Le contour d'accent s'affiche quelques secondes.
    pub(in crate::app) fn multi_listen(&mut self, id: u64) {
        self.multi_audio =
            sounds_after_listen(&self.multi_audio, id, self.settings.multi_mix_sounds);
        self.multi_audio_at = Some(Instant::now());
        self.muted = false;
        self.multi_apply_sounds();
    }

    /// Chat de la page Multistream, à chaque image : un seul chat connecté (`multi_chat`), seulement quand son panneau
    /// est affiché (page Multistream) avec au moins un live. Fermé, le
    /// choix est gardé (`multi_saved_chat`) pour le retour. « Suivre le son » : le chat passe au live qui reçoit le son,
    /// quelle qu'en soit la façon (clic, volume, réactivation, retrait d'un live). Le lecteur principal garde son chat.
    pub(in crate::app) fn tick_multi_chat(&mut self, ctx: &egui::Context) {
        if self.watch.is_some() {
            if let Some(l) = self.multi_chat.take() {
                self.multi_saved_chat = Some(l);
            }
            return;
        }
        let visible = self.lives_du_multi_affiches();
        let reprise = !self.multi_saved.is_empty();
        let suivre = self.settings.multi_chat_son;
        let son = self.multi_audio.last().copied();
        let son_nouveau = (suivre && (son != self.multi_son_vu || !self.multi_suivre_vu))
            .then_some(son)
            .flatten();
        let choisie = self
            .multi_chat
            .clone()
            .or_else(|| self.multi_saved_chat.clone());
        let decision = chat_multi_voulu(
            visible,
            self.settings.multi_chat,
            reprise,
            &self.multi,
            &self.multi_audio,
            choisie.as_deref(),
            son_nouveau,
        );
        match decision {
            ChatMulti::Fermer => {
                if let Some(l) = self.multi_chat.take() {
                    self.multi_saved_chat = Some(l);
                    self.chat_epoch += 1;
                    self.chat_client = None;
                }
            }
            ChatMulti::Attendre => return,
            ChatMulti::Ouvrir(l) => {
                if self.multi_chat.as_deref() != Some(l) || self.chat_client.is_none() {
                    let l = l.to_owned();
                    self.multi_saved_chat = None;
                    self.multi_chat_ouvrir(ctx, l);
                }
            }
        }
        // Chat fermé : le son qui change n'est pas « vu ». À l'ouverture, le chat est celui du live qu'on entend.
        self.multi_son_vu = son.filter(|_| self.settings.multi_chat);
        self.multi_suivre_vu = suivre;
    }

    /// Passage en disposition « Focus » : le live suivi (son, sinon chat) prend la grande place, à la place du premier.
    /// Retour en « Grille » : rien ne bouge, le son et le chat restent sur le même live.
    pub(in crate::app) fn multi_focus_sur_le_live_suivi(&mut self) {
        if let Some(i) = live_suivi(&self.multi, &self.multi_audio, self.multi_chat.as_deref()) {
            self.multi.swap(0, i);
        }
    }

    /// Ouvre le chat de `login` sur la page Multistream (rien si c'est déjà le chat ouvert).
    pub(in crate::app) fn multi_chat_ouvrir(&mut self, ctx: &egui::Context, login: String) {
        if self.multi_chat.as_ref() == Some(&login) && self.chat_client.is_some() {
            return;
        }
        self.open_chat(ctx, &login);
        self.multi_chat = Some(login);
    }

    /// Bouton du haut de la page : coupe le son de tous les lives (en retenant lesquels l'avaient), ou le rétablit sur
    /// ces mêmes lives (le premier live si aucun n'est retenu).
    pub(in crate::app) fn multi_toggle_all_sound(&mut self) {
        if self.multi_son_coupe() {
            self.multi_remettre_le_son();
            self.rendre_le_general();
        } else {
            self.multi_muted = std::mem::take(&mut self.multi_audio);
            self.muted = true;
            self.multi_apply_sounds();
        }
    }

    /// Tous les sons sont coupés, ou le volume général est à zéro.
    pub(in crate::app) fn multi_son_coupe(&self) -> bool {
        self.multi_audio.is_empty() || self.settings.volume == 0
    }

    /// On entend ce live : il a le son, et ni son volume ni le général ne sont à zéro.
    pub(in crate::app) fn multi_entendu(&self, id: u64) -> bool {
        self.settings.volume > 0
            && self.multi_audio.contains(&id)
            && self.multi.iter().any(|s| s.id == id && s.volume > 0)
    }

    /// Bouton du son d'un live qu'on n'entend pas : il reçoit le son, et un volume à zéro (le sien, le général) est rendu.
    pub(in crate::app) fn multi_ecouter(&mut self, id: u64) {
        let a_zero = self.multi.iter().find(|s| s.id == id && s.volume == 0);
        if let Some(login) = a_zero.map(|s| s.login.clone()) {
            let avant = self.multi_volumes_avant.get(&login).copied();
            self.multi_set_volume(id, avant.unwrap_or_default().rendre(100, 100));
        }
        if !self.multi_audio.contains(&id) {
            self.multi_listen(id);
        }
        self.rendre_le_general();
    }

    /// Rend le son aux lives qui l'avaient, s'il est coupé partout.
    fn multi_remettre_le_son(&mut self) {
        if self.multi_audio.is_empty() {
            let mut back: Vec<u64> = std::mem::take(&mut self.multi_muted)
                .into_iter()
                .filter(|id| self.multi.iter().any(|s| s.id == *id))
                .collect();
            if back.is_empty() {
                back.extend(self.multi.first().map(|s| s.id));
            }
            self.multi_audio = back;
            self.muted = false;
            self.multi_apply_sounds();
        }
    }

    /// Coupe le son d'une vignette.
    pub(in crate::app) fn multi_mute(&mut self, id: u64) {
        self.multi_audio.retain(|x| *x != id);
        self.muted = self.multi_audio.is_empty();
        self.multi_apply_sounds();
    }

    /// Flèches du clavier : le volume général. Le monter remet le son.
    pub(in crate::app) fn multi_changer_le_volume(&mut self, de: i16) {
        let v = i16::from(self.settings.volume) + de;
        let v = v.clamp(0, i16::from(self.settings.volume_max)) as u8;
        if de > 0 {
            self.multi_remettre_le_son();
        }
        self.changer_general(v);
        self.dire(&format!("{} {v} %", crate::i18n::tr("Volume général")));
    }

    /// Volume général choisi au curseur : le son revient s'il était coupé partout.
    pub(in crate::app) fn multi_regler_general(&mut self, v: u8) {
        self.multi_remettre_le_son();
        self.changer_general(v);
    }

    pub(in crate::app) fn multi_appliquer_volumes(&self) {
        for s in &self.multi {
            if let Some(p) = &s.player {
                p.set_volume(volume_entendu(self.settings.volume, s.volume));
            }
        }
    }

    /// Live mis en avant, dont la lueur prend les couleurs : en Focus, le grand ; en Grille, le dernier qu'on a choisi d'écouter, sinon
    /// celui du chat, sinon celui d'avant, sinon le premier.
    pub(in crate::app) fn multi_en_avant(&mut self) -> Option<u64> {
        let la = |id: &u64| self.multi.iter().any(|s| s.id == *id);
        let id = if self.settings.multi_focus {
            self.multi.first().map(|s| s.id)
        } else {
            let du_chat = || {
                let l = self.multi_chat.as_ref()?;
                self.multi.iter().find(|s| s.login == *l).map(|s| s.id)
            };
            let ecoute = self.multi_audio.last().copied().filter(la);
            let coupe = || self.multi_muted.last().copied().filter(la);
            ecoute
                .or_else(du_chat)
                .or(self.multi_lueur.filter(la))
                .or_else(coupe)
                .or(self.multi.first().map(|s| s.id))
        };
        self.multi_lueur = id;
        id
    }

    /// Une seule vidéo est analysée à la fois, celle de `id` : lire l'image coûte.
    pub(in crate::app) fn multi_suivre_couleurs(&mut self, id: Option<u64>) {
        if self.multi_analyse != id {
            let ancien = std::mem::replace(&mut self.multi_analyse, id);
            for s in self.multi.iter().filter(|s| Some(s.id) == ancien) {
                if let Some(p) = &s.player {
                    p.suivre_couleurs(false);
                }
            }
        }
        // À chaque image : le lecteur de ce live a pu être recréé.
        let slot = self.multi.iter().find(|s| Some(s.id) == id);
        if let Some(p) = slot.and_then(|s| s.player.as_ref()) {
            p.suivre_couleurs(slot.is_some_and(|s| s.state == SlotState::Playing));
        }
    }

    /// Des lives du multistream jouent, ou attendent d'être relancés.
    pub(in crate::app) fn multi_en_cours(&self) -> bool {
        !self.multi.is_empty() || !self.multi_saved.is_empty()
    }

    /// Volume d'un live, en % du volume général, retenu pour sa chaîne. Le régler lui donne aussi le son (un live muet n'aurait rien à
    /// régler).
    pub(in crate::app) fn multi_set_volume(&mut self, id: u64, volume: u8) {
        let volume = volume.min(100);
        if let Some(s) = self.multi.iter_mut().find(|s| s.id == id) {
            if volume != s.volume {
                let avant = self.multi_volumes_avant.entry(s.login.clone());
                avant.or_default().noter(s.volume, Instant::now());
            }
            s.volume = volume;
            let retenus = &mut self.settings.multi_volumes;
            if volume < 100 {
                retenus.insert(s.login.clone(), volume);
            } else {
                retenus.remove(&s.login);
            }
            if let Some(p) = &s.player {
                p.set_volume(volume_entendu(self.settings.volume, volume));
            }
        }
        if !self.multi_audio.contains(&id) {
            self.multi_listen(id);
        }
        // Général à zéro : on n'entendrait rien.
        if volume > 0 {
            self.rendre_le_general();
        }
    }

    /// Format de l'image de chaque live, relu dans mpv au plus deux fois par seconde (contour et image ajustés).
    pub(in crate::app) fn multi_read_ratios(&mut self) {
        for s in &mut self.multi {
            if s.state != SlotState::Playing
                || s.ratio_at
                    .is_some_and(|t| t.elapsed() < Duration::from_millis(500))
            {
                continue;
            }
            let Some(p) = &s.player else {
                continue;
            };
            let num = |name: &str| {
                p.get_property(name)
                    .and_then(|v| v.parse::<f32>().ok())
                    .filter(|v| *v > 0.0)
            };
            if let (Some(w), Some(h)) = (num("dwidth"), num("dheight")) {
                s.ratio_at = Some(Instant::now());
                s.ratio = w / h;
            }
        }
    }

    /// Première image de chaque vignette (comme `attendre_image` pour le lecteur) : sortie vidéo de mpv prête, audio
    /// seul, ou 10 s écoulées. Jusque-là, la vignette garde son écran d'attente. Vidéo rétablie après une coupure : même
    /// attente, jusqu'à sa première image (4 s au plus).
    pub(in crate::app) fn multi_attendre_images(&mut self, ctx: &egui::Context) {
        let audio_seul = self.settings.multi_quality == 3;
        let mut image = false;
        for s in &mut self.multi {
            if s.state == SlotState::Playing && s.player.as_ref().is_some_and(|p| p.bloque()) {
                crate::logging::log(&format!(
                    "Multistream : le lecteur de {} ne répond plus",
                    s.login
                ));
                s.image_attendue = None;
                s.stream = None;
                if let Some(p) = &s.player {
                    p.stop();
                }
                let m = crate::i18n::tr(crate::app::logique::lecteur::LECTEUR_BLOQUE);
                s.state = SlotState::Error(m.into());
                continue;
            }
            let reprise = s.player.as_ref().is_some_and(|p| p.en_reprise());
            if s.image_attendue.is_none() && reprise && s.state == SlotState::Playing {
                s.image_attendue = Some((SlotState::Starting, Instant::now()));
            }
            let Some((_, depuis)) = &s.image_attendue else {
                continue;
            };
            let prete = s.player.as_ref().is_some_and(|p| p.image_complete());
            let delai = Duration::from_secs(if reprise { 4 } else { 10 });
            image |= prete;
            if audio_seul || prete || depuis.elapsed() > delai {
                s.image_attendue = None;
                if let Some(p) = &s.player {
                    p.fin_reprise();
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(30));
            }
        }
        if image {
            self.confirmer_streamlink();
        }
    }

    /// Retour au direct de chaque live après un blocage (`SuiviDirect`). Le multistream n'a pas de pause.
    pub(in crate::app) fn multi_suivre_direct(&mut self) {
        for s in &mut self.multi {
            if let (SlotState::Playing, Some(p)) = (&s.state, &s.player) {
                s.suivi.releve(p, false, true);
            }
        }
    }

    /// En fin d'image : les lecteurs non dessinés (autre page affichée) continuent d'avancer, pour rester au direct.
    pub(in crate::app) fn multi_keep_live(&self, ctx: &egui::Context) {
        for s in &self.multi {
            if let Some(p) = &s.player {
                p.keep_live(ctx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le premier live est hors ligne : le son va au premier qui peut jouer, jamais à une vignette en erreur ; coupé exprès, il le reste.
    #[test]
    fn volume_general_et_propre() {
        assert_eq!(volume_entendu(30, 100), 30);
        assert_eq!(volume_entendu(130, 50), 65);
        assert_eq!((volume_entendu(0, 80), volume_entendu(80, 0)), (0, 0));
    }

    #[test]
    fn son_jamais_sur_une_erreur() {
        let slot = |id, state| Slot {
            id,
            login: "x".into(),
            state,
            essai: None,
            player: None,
            stream: None,
            volume: 30,
            ratio: 16.0 / 9.0,
            ratio_at: None,
            image_attendue: None,
            launch: 0,
            fin_a_verifier: false,
            relance_at: None,
            suivi: Default::default(),
        };
        let err = || SlotState::Error("x".into());
        let v = [slot(1, err()), slot(2, err()), slot(3, SlotState::Starting)];
        assert_eq!(son_apres_erreur(&v, &[1]), Some(vec![3]));
        assert_eq!(son_apres_erreur(&v, &[1, 3]), None, "un autre l'a déjà");
        assert_eq!(son_apres_erreur(&v, &[]), None, "coupé exprès");
        assert_eq!(son_apres_erreur(&v[..2], &[1]), None, "aucun ne joue");

        // Coupure : le son passe de 1 à 2, puis à 3. Il revient à 1 dès qu'il repart, pas avant.
        let perdu = retenir_le_son(None, &[1], &[2]);
        let perdu = retenir_le_son(Some(perdu), &[2], &[3]);
        let joue = SlotState::Playing;
        let v = [slot(1, err()), slot(2, joue.clone()), slot(3, joue.clone())];
        assert_eq!(son_a_rendre(&v, &[3], &perdu), None);
        let v = [slot(1, joue.clone()), slot(2, joue.clone()), slot(3, err())];
        assert_eq!(son_a_rendre(&v, &[3], &perdu), Some((vec![1], None)));
        assert_eq!(son_a_rendre(&v, &[2], &perdu), None, "autre choix depuis");
        // Un choix fait entre deux erreurs remplace le premier.
        assert_eq!(retenir_le_son(Some(perdu), &[2], &[3]).voulu, [2]);
        // Deux lives écoutés ensemble reviennent l'un après l'autre.
        let perdu = retenir_le_son(None, &[1, 2], &[3]);
        let v = [slot(1, joue.clone()), slot(2, err()), slot(3, joue)];
        let (audio, reste) = son_a_rendre(&v, &[3], &perdu).unwrap();
        assert_eq!((audio, reste.unwrap().voulu), (vec![1], vec![1, 2]));
    }

    #[test]
    fn evenement_d_un_lancement_remplace_ignore() {
        let slot = |id, launch| Slot {
            id,
            login: "x".into(),
            state: SlotState::Switching,
            essai: None,
            player: None,
            stream: None,
            volume: 30,
            ratio: 16.0 / 9.0,
            ratio_at: None,
            image_attendue: None,
            launch,
            fin_a_verifier: false,
            relance_at: None,
            suivi: Default::default(),
        };
        // Vignette 1 relancée (qualité changée) : lancement 2 en cours.
        let mut v = vec![slot(1, 2), slot(2, 0)];
        assert!(
            slot_of_launch(&mut v, 1, 1).is_none(),
            "ancien Streamlink ignoré"
        );
        assert_eq!(slot_of_launch(&mut v, 1, 2).map(|s| s.id), Some(1));
        // Pas encore lancée : l'événement « pas d'Internet » du statut (lancement 0) la concerne.
        assert_eq!(slot_of_launch(&mut v, 2, 0).map(|s| s.id), Some(2));
        assert!(slot_of_launch(&mut v, 3, 0).is_none(), "vignette retirée");
    }

    /// Sans lecteur ni flux, ou avant la première image, un live n'est pas repris : il se relancera normalement.
    #[test]
    fn live_reprenable_et_options() {
        let mut s = Slot {
            id: 1,
            login: "x".into(),
            state: SlotState::Playing,
            essai: None,
            player: None,
            stream: None,
            volume: 30,
            ratio: 16.0 / 9.0,
            ratio_at: None,
            image_attendue: None,
            launch: 1,
            fin_a_verifier: false,
            relance_at: None,
            suivi: Default::default(),
        };
        assert!(!reprenable(&s), "pas de lecteur");
        s.image_attendue = Some((SlotState::Starting, Instant::now()));
        assert!(!reprenable(&s));
        assert!(multi_options()
            .iter()
            .any(|(k, v)| k == "video-timing-offset" && v == "0"));
    }

    /// Lecteur retiré : pas détruit avant son heure (sinon l'interface se fige), puis le premier prêt l'est.
    #[test]
    fn destruction_differee() {
        let t0 = Instant::now();
        let fin = t0 + DELAI_DESTRUCTION;
        assert_eq!(pret_a_detruire([fin].into_iter(), t0), None);
        assert_eq!(pret_a_detruire([fin].into_iter(), fin), Some(0));
        // Le premier prêt, même s'il n'est pas en tête de liste.
        assert_eq!(
            pret_a_detruire([fin + GARDER_LECTEUR, fin].into_iter(), fin),
            Some(1)
        );
        assert_eq!(pret_a_detruire(std::iter::empty(), t0), None);
    }

    #[test]
    fn chaine_du_chat_du_multistream() {
        let slot = |id, login: &str| Slot {
            id,
            login: login.into(),
            state: SlotState::Playing,
            essai: None,
            player: None,
            stream: None,
            volume: 30,
            ratio: 16.0 / 9.0,
            ratio_at: None,
            image_attendue: None,
            launch: 1,
            fin_a_verifier: false,
            relance_at: None,
            suivi: Default::default(),
        };
        let mut v = vec![slot(1, "a"), slot(2, "b"), slot(3, "c")];
        assert_eq!(chaine_du_chat(&v, &[3], Some("b")), Some("b"));
        // Chaîne choisie retirée : live qui a reçu le son en dernier, sinon le premier.
        assert_eq!(chaine_du_chat(&v, &[2, 3], Some("z")), Some("c"));
        assert_eq!(chaine_du_chat(&v, &[], None), Some("a"));
        assert_eq!(chaine_du_chat(&[], &[1], Some("a")), None);
        // Par défaut, pas un live en erreur (son chat resterait vide).
        v[0].state = SlotState::Error("hors ligne".into());
        assert_eq!(chaine_du_chat(&v, &[], None), Some("b"));
        v[0].state = SlotState::Playing;
        // Décision complète : panneau invisible (autre page, plein écran, « Remplir ») ou réglage coupé : fermé.
        assert_eq!(
            chat_multi_voulu(false, true, false, &v, &[], Some("b"), None),
            ChatMulti::Fermer
        );
        assert_eq!(
            chat_multi_voulu(true, false, false, &v, &[], Some("b"), None),
            ChatMulti::Fermer
        );
        assert_eq!(
            chat_multi_voulu(true, true, false, &[], &[], None, None),
            ChatMulti::Fermer
        );
        // Reprise en cours : on attend le son d'origine.
        assert_eq!(
            chat_multi_voulu(true, true, true, &v, &[1], Some("b"), Some(1)),
            ChatMulti::Attendre
        );
        // Choix gardé tant que le son ne change pas ; « Suivre le son » : le live qui vient de recevoir le son.
        assert_eq!(
            chat_multi_voulu(true, true, false, &v, &[1], Some("b"), None),
            ChatMulti::Ouvrir("b")
        );
        assert_eq!(
            chat_multi_voulu(true, true, false, &v, &[3], Some("b"), Some(3)),
            ChatMulti::Ouvrir("c")
        );
        // Son donné à un live retiré depuis : le choix reste.
        assert_eq!(
            chat_multi_voulu(true, true, false, &v, &[9], Some("b"), Some(9)),
            ChatMulti::Ouvrir("b")
        );
        // Live suivi en Focus : le son d'abord, sinon le chat.
        assert_eq!(live_suivi(&v, &[1, 3], Some("b")), Some(2));
        assert_eq!(live_suivi(&v, &[], Some("b")), Some(1));
        assert_eq!(live_suivi(&v, &[9], None), None);
    }

    #[test]
    fn reprise_interrompue_sans_perte() {
        let v = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let va = |a: &[&str], b: &[&str]| a_relancer(v(a).into_iter(), v(b));
        assert_eq!(va(&["a"], &["b", "c"]), ["a", "b", "c"]);
        assert_eq!(va(&["a", "b"], &[]), ["a", "b"]);
        assert_eq!(va(&["a", "b"], &["b", "c", "d", "e"]), ["a", "b", "c", "d"]);
    }

    #[test]
    fn son_d_un_ou_de_plusieurs_lives() {
        // Réglage coupé : le live cliqué a seul le son.
        assert_eq!(sounds_after_listen(&[1], 2, false), [2]);
        assert_eq!(sounds_after_listen(&[1, 2], 3, false), [3]);
        // Réglage activé : le son s'ajoute, jusqu'aux quatre lives.
        assert_eq!(sounds_after_listen(&[1], 2, true), [1, 2]);
        assert_eq!(sounds_after_listen(&[1, 2], 3, true), [1, 2, 3]);
        assert_eq!(sounds_after_listen(&[1, 2, 3], 4, true), [1, 2, 3, 4]);
        assert_eq!(sounds_after_listen(&[], 4, true), [4]);
        // Un live qui a déjà le son passe en dernier (le plus récent), sans doublon.
        assert_eq!(sounds_after_listen(&[1, 2], 1, true), [2, 1]);
    }
}
