//! Multistream : jusqu'à 4 lives en même temps, chacun avec son lecteur (libmpv) et son Streamlink.
//! Un seul live a le son à la fois (sauf réglage « Cumuler le son ») ; les autres sont muets.
use crate::app::*;

/// Nombre maximal de lives affichés ensemble.
pub(in crate::app) const MULTI_MAX: usize = 4;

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
    pub(in crate::app) player: Option<Player>,
    /// `Drop` arrête Streamlink.
    pub(in crate::app) stream: Option<Stream>,
    /// Volume propre à ce live (0 à `volume_max`), au départ celui des Réglages.
    pub(in crate::app) volume: u8,
    /// Format de l'image (largeur / hauteur) et heure de sa dernière lecture dans mpv.
    pub(in crate::app) ratio: f32,
    pub(in crate::app) ratio_at: Option<Instant>,
    /// Flux confié à mpv, première image pas encore prête : état d'avant (son écran d'attente reste affiché) et heure.
    pub(in crate::app) image_attendue: Option<(SlotState, Instant)>,
    /// Numéro du lancement de Streamlink en cours (0 : aucun encore) : les événements d'un lancement remplacé (qualité
    /// changée) sont ignorés.
    pub(in crate::app) launch: u64,
    /// Retour au direct après un blocage, comme pour le lecteur principal.
    pub(in crate::app) suivi: super::lecteur::SuiviDirect,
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

/// Options des lecteurs du multistream : celles du lecteur principal, sans l'attente de l'heure d'affichage. Par défaut,
/// chaque rendu de libmpv attend jusqu'à `video-timing-offset` (50 ms) l'heure de son image ; les 4 lecteurs étant
/// rendus l'un après l'autre sur le fil d'interface, une image pouvait prendre 200 ms : vidéo au ralenti, son décalé.
pub(in crate::app) fn multi_options() -> Vec<(String, String)> {
    let mut o = crate::mpv::default_options();
    o.push(("video-timing-offset".into(), "0".into()));
    // Lives seulement : petit cache (`CACHE_LIVE`).
    o.push(("demuxer-max-bytes".into(), crate::mpv::CACHE_LIVE.0.into()));
    o.push((
        "demuxer-max-back-bytes".into(),
        crate::mpv::CACHE_LIVE.1.into(),
    ));
    o
}

/// Délai entre l'arrêt d'un lecteur retiré et sa destruction. Mesuré le 02/12/2026 (4 lives, Source) : détruit tout
/// de suite, le contexte de rendu de libmpv attend que mpv ait fini de couper la vidéo, soit 226 ms d'interface figée ;
/// une seconde après l'arrêt, 25 à 29 ms (une image).
pub(in crate::app) const DELAI_DESTRUCTION: Duration = Duration::from_secs(1);

/// Rang du premier lecteur arrêté depuis au moins `DELAI_DESTRUCTION` (heures d'arrêt dans l'ordre de la liste).
pub(in crate::app) fn pret_a_detruire(
    mut arrets: impl Iterator<Item = Instant>,
    now: Instant,
) -> Option<usize> {
    arrets.position(|at| now.saturating_duration_since(at) >= DELAI_DESTRUCTION)
}

impl VelkaApp {
    /// Libère des vignettes sans figer l'interface : chaque lecteur est coupé tout de suite (son et image), l'arrêt des
    /// Streamlink (qui attend la fin de chaque processus) se fait dans un fil à part, et les lecteurs sont détruits un
    /// par image après `DELAI_DESTRUCTION` (`multi_free_one`), la fin de leur destruction se faisant elle aussi dans un
    /// fil à part.
    pub(in crate::app) fn multi_release(&mut self, slots: Vec<Slot>) {
        let mut streams: Vec<Stream> = Vec::new();
        for mut s in slots {
            if let Some(st) = s.stream.take() {
                streams.push(st);
            }
            if let Some(mut p) = s.player.take() {
                let _ = p.set_property("mute", "yes");
                p.stop();
                p.destroy_in_background();
                self.multi_dying.push((p, Instant::now()));
            }
        }
        if !streams.is_empty() {
            std::thread::spawn(move || drop(streams));
        }
    }

    /// Fermeture de l'application : arrête tout de suite les Streamlink des vignettes (sans toucher aux lecteurs).
    pub(in crate::app) fn multi_kill_streams(&mut self) {
        for s in &mut self.multi {
            s.stream = None;
        }
    }

    /// Détruit un lecteur libéré depuis `DELAI_DESTRUCTION` (au plus un par image, contexte OpenGL courant : début de
    /// `ui`).
    pub(in crate::app) fn multi_free_one(&mut self, ctx: &egui::Context) {
        let arrets = self.multi_dying.iter().map(|(_, at)| *at);
        if let Some(i) = pret_a_detruire(arrets, Instant::now()) {
            self.multi_dying.remove(i);
        }
        if !self.multi_dying.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// Ajoute une chaîne au multistream (au plus `MULTI_MAX`). Un live du lecteur principal ou du mini-lecteur est
    /// arrêté d'abord : sinon deux sons joueraient ensemble.
    pub(in crate::app) fn multi_add(&mut self, ctx: &egui::Context, login: String) {
        if self.multi.iter().any(|s| s.login == login) {
            self.multi_msg = Some((Instant::now(), "Cette chaîne est déjà affichée."));
            return;
        }
        if self.multi.len() >= MULTI_MAX {
            self.multi_msg = Some((Instant::now(), "4 lives au maximum."));
            return;
        }
        if self.watch.is_some() {
            self.stop_watch(ctx);
        }
        self.multi_msg = None;
        self.multi_next += 1;
        let id = self.multi_next;
        let mut slot = Slot {
            id,
            login: login.clone(),
            state: SlotState::Checking,
            player: None,
            stream: None,
            volume: self.settings.volume.min(self.settings.volume_max),
            ratio: 16.0 / 9.0,
            ratio_at: None,
            image_attendue: None,
            launch: 0,
            suivi: Default::default(),
        };
        match self.multi_player(ctx) {
            Ok(p) => {
                slot.player = Some(p);
                let (tx, ctx) = (self.tx.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let st = twitch::fetch_status(std::slice::from_ref(&login))
                        .remove(&login)
                        .unwrap_or(LiveStatus::Unknown);
                    if st == LiveStatus::Unknown && !crate::net::internet_up() {
                        let _ = tx.send(Msg::MultiStream(
                            id,
                            0, // avant tout lancement
                            StreamEvent::Failed(StreamError::NoInternet),
                        ));
                    } else {
                        let _ = tx.send(Msg::MultiStatus(id, st));
                    }
                    ctx.request_repaint();
                });
            }
            Err(e) => slot.state = SlotState::Error(e),
        }
        crate::logging::log(&format!("Multistream : {} ajoutée", slot.login));
        // Le premier live a le son ; les suivants arrivent muets.
        if self.multi.is_empty() {
            self.multi_audio = vec![id];
        }
        self.multi.push(slot);
    }

    /// Lecteur d'une vignette (contexte OpenGL courant : appelé pendant `ui`). Pas de journal `mpv.log` ici.
    pub(in crate::app) fn multi_player(&self, ctx: &egui::Context) -> Result<Player, String> {
        let dll = tools::detect(Tool::Libmpv, &self.settings.libmpv_path).ok_or(
            crate::i18n::tr("libmpv est introuvable. Réinstallez les outils depuis les réglages."),
        )?;
        let get_proc = self
            .get_proc
            .clone()
            .ok_or(crate::i18n::tr("Le rendu OpenGL n'est pas disponible."))?;
        let player = Player::new(get_proc, ctx, &dll, None, &multi_options())?;
        player.set_background(egui::Color32::BLACK);
        Ok(player)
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
        if let Some(m) = error {
            if let Some(s) = self.multi.iter_mut().find(|s| s.id == id) {
                s.state = SlotState::Error(m.to_string());
            }
            return;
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
            Stream::start(&exe, &args, move |ev| {
                let _ = tx.send(Msg::MultiStream(id, launch, ev));
                ctx.request_repaint();
            })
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
                    std::thread::spawn(move || drop(old));
                }
                if let Some(p) = &s.player {
                    p.stop();
                }
            }
            self.multi_begin_stream(ctx, id, SlotState::Switching);
        }
    }

    /// Événement du Streamlink d'une vignette : flux prêt (lecture), pub (ignorée ici), fin du live (vignette fermée),
    /// arrêt (message).
    pub(in crate::app) fn on_multi_stream(&mut self, id: u64, launch: u64, ev: StreamEvent) {
        let audible = self.multi_audio.contains(&id);
        let (low_latency, hw) = (self.settings.low_latency, self.settings.hw_decode.min(2));
        let Some(s) = slot_of_launch(&mut self.multi, id, launch) else {
            return;
        };
        match ev {
            StreamEvent::Ready(port) => {
                let Some(p) = &s.player else {
                    return;
                };
                p.set_volume(s.volume);
                let _ = p.set_property("mute", if audible { "no" } else { "yes" });
                let _ = p.set_property(
                    "profile",
                    if low_latency {
                        "low-latency"
                    } else {
                        "default"
                    },
                );
                // Décodage matériel : « Automatique » garde la valeur de `mpv::MPV_OPTIONS` (comme le lecteur principal).
                match hw {
                    1 => {
                        let _ = p.set_property("hwdec", "auto");
                    }
                    2 => {
                        let _ = p.set_property("hwdec", "no");
                    }
                    _ => {}
                }
                s.state = match p.load(&format!("http://127.0.0.1:{port}/")) {
                    Ok(()) => {
                        s.image_attendue = Some((s.state.clone(), Instant::now()));
                        SlotState::Playing
                    }
                    Err(e) => SlotState::Error(e),
                };
            }
            StreamEvent::Break(_) => {}
            StreamEvent::Failed(e) => {
                let was_playing = s.state == SlotState::Playing;
                // Le streamer a arrêté son live (ou l'a coupé pendant un changement de qualité) : la vignette se ferme.
                if e == StreamError::Offline
                    && matches!(s.state, SlotState::Playing | SlotState::Switching)
                {
                    crate::logging::log(&format!(
                        "Multistream : live de {} terminé, vignette fermée",
                        s.login
                    ));
                    self.multi_remove(id);
                    return;
                }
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
        // Plus aucun son : il passe au premier live restant.
        if had_sound && self.multi_audio.is_empty() {
            if let Some(n) = self.multi.first().map(|s| s.id) {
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
        self.multi_saved = self.multi.iter().map(|s| s.login.clone()).collect();
        self.multi_saved_audio = self
            .multi
            .iter()
            .filter(|s| self.multi_audio.contains(&s.id))
            .map(|s| s.login.clone())
            .collect();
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
            self.multi_apply_sounds();
        } else {
            ctx.request_repaint();
        }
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
        self.multi_apply_sounds();
    }

    /// Bouton du haut de la page : coupe le son de tous les lives (en retenant lesquels l'avaient), ou le rétablit sur
    /// ces mêmes lives (le premier live si aucun n'est retenu).
    pub(in crate::app) fn multi_toggle_all_sound(&mut self) {
        if self.multi_audio.is_empty() {
            let mut back: Vec<u64> = std::mem::take(&mut self.multi_muted)
                .into_iter()
                .filter(|id| self.multi.iter().any(|s| s.id == *id))
                .collect();
            if back.is_empty() {
                back.extend(self.multi.first().map(|s| s.id));
            }
            self.multi_audio = back;
        } else {
            self.multi_muted = std::mem::take(&mut self.multi_audio);
        }
        self.multi_apply_sounds();
    }

    /// Coupe le son d'une vignette.
    pub(in crate::app) fn multi_mute(&mut self, id: u64) {
        self.multi_audio.retain(|x| *x != id);
        self.multi_apply_sounds();
    }

    /// Volume d'un live. Le régler lui donne aussi le son (un live muet n'aurait rien à régler).
    pub(in crate::app) fn multi_set_volume(&mut self, id: u64, volume: u8) {
        let volume = volume.min(self.settings.volume_max);
        if let Some(s) = self.multi.iter_mut().find(|s| s.id == id) {
            s.volume = volume;
            if let Some(p) = &s.player {
                p.set_volume(volume);
            }
        }
        if !self.multi_audio.contains(&id) {
            self.multi_listen(id);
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
            s.ratio_at = Some(Instant::now());
            let Some(p) = &s.player else {
                continue;
            };
            let num = |name: &str| {
                p.get_property(name)
                    .and_then(|v| v.parse::<f32>().ok())
                    .filter(|v| *v > 0.0)
            };
            if let (Some(w), Some(h)) = (num("dwidth"), num("dheight")) {
                s.ratio = w / h;
            }
        }
    }

    /// En fin d'image : les lecteurs non dessinés (autre page affichée) continuent d'avancer, pour rester au direct.
    /// Première image de chaque vignette (comme `attendre_image` pour le lecteur) : sortie vidéo de mpv prête, audio
    /// seul, ou 10 s écoulées. Jusque-là, la vignette garde son écran d'attente. Vidéo rétablie après une coupure : même
    /// attente, jusqu'à sa première image (4 s au plus).
    pub(in crate::app) fn multi_attendre_images(&mut self, ctx: &egui::Context) {
        let audio_seul = self.settings.multi_quality == 3;
        for s in &mut self.multi {
            let reprise = s.player.as_ref().is_some_and(|p| p.en_reprise());
            if s.image_attendue.is_none() && reprise && s.state == SlotState::Playing {
                s.image_attendue = Some((SlotState::Starting, Instant::now()));
            }
            let Some((_, depuis)) = &s.image_attendue else {
                continue;
            };
            let prete = s.player.as_ref().is_some_and(|p| p.image_complete());
            let delai = Duration::from_secs(if reprise { 4 } else { 10 });
            if audio_seul || prete || depuis.elapsed() > delai {
                s.image_attendue = None;
                if let Some(p) = &s.player {
                    p.fin_reprise();
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(30));
            }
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

    #[test]
    fn evenement_d_un_lancement_remplace_ignore() {
        let slot = |id, launch| Slot {
            id,
            login: "x".into(),
            state: SlotState::Switching,
            player: None,
            stream: None,
            volume: 30,
            ratio: 16.0 / 9.0,
            ratio_at: None,
            image_attendue: None,
            launch,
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
            player: None,
            stream: None,
            volume: 30,
            ratio: 16.0 / 9.0,
            ratio_at: None,
            image_attendue: None,
            launch: 1,
            suivi: Default::default(),
        };
        assert!(!reprenable(&s), "pas de lecteur");
        s.image_attendue = Some((SlotState::Starting, Instant::now()));
        assert!(!reprenable(&s));
        assert!(multi_options()
            .iter()
            .any(|(k, v)| k == "video-timing-offset" && v == "0"));
    }

    /// Lecteur retiré : pas détruit avant une seconde (sinon l'interface se fige), puis le premier prêt l'est.
    #[test]
    fn destruction_differee() {
        let t0 = Instant::now();
        let s = Duration::from_millis;
        assert_eq!(pret_a_detruire([t0].into_iter(), t0 + s(500)), None);
        assert_eq!(pret_a_detruire([t0].into_iter(), t0 + s(1000)), Some(0));
        // Le premier prêt, même s'il n'est pas en tête de liste.
        assert_eq!(
            pret_a_detruire([t0 + s(800), t0].into_iter(), t0 + s(1200)),
            Some(1)
        );
        assert_eq!(pret_a_detruire(std::iter::empty(), t0), None);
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
