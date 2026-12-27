//! Lecteur : démarrage et arrêt du flux, son, plein écran et picture-in-picture.
use crate::app::*;
use egui::emath::GuiRounding;

/// Garde le chat quitté (au plus `max` : le plus ancien part) et rend celui de `voulu` s'il a été gardé, sinon `neuf()`.
fn reprendre<T>(
    gardes: &mut Vec<(String, T)>,
    quitte: Option<(String, T)>,
    voulu: &str,
    max: usize,
    neuf: impl FnOnce() -> T,
) -> T {
    if let Some((l, t)) = quitte {
        gardes.retain(|(x, _)| *x != l);
        gardes.push((l, t));
        if gardes.len() > max {
            gardes.remove(0);
        }
    }
    match gardes.iter().position(|(l, _)| l == voulu) {
        Some(i) => gardes.remove(i).1,
        None => neuf(),
    }
}

/// Vitesses de lecture proposées pour les VOD et les clips.
pub(in crate::app) const VITESSES_VOD: [f64; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

/// Libellé d'une vitesse : « 0,5× » (virgule selon la langue), « 1× ».
pub(in crate::app) fn libelle_vitesse(v: f64) -> String {
    let n = if v.fract() == 0.0 {
        0
    } else if (v * 10.0).fract() == 0.0 {
        1
    } else {
        2
    };
    format!("{}×", crate::i18n::decimal(v, n))
}

/// Première image d'un live préparé avant le clic : 0,2 s d'habitude.
const PREPARE_MUET: Duration = Duration::from_secs(4);

/// Le lecteur ne répond plus, et aucune image n'est arrivée.
pub(in crate::app) const LECTEUR_BLOQUE: &str = "Le lecteur ne répond pas. Le son de l'ordinateur est peut-être bloqué : redémarrez l'ordinateur, puis réessayez.";

impl VelkaApp {
    /// Crée le lecteur au premier besoin (le contexte OpenGL est courant pendant `ui`).
    pub(in crate::app) fn ensure_player(&mut self, ctx: &egui::Context) -> Result<(), String> {
        if self.player.is_some() {
            return Ok(());
        }
        self.player = self.reserve.pop();
        if self.player.is_some() {
            return Ok(());
        }
        // Journal du lecteur seulement avec `--diag` ; sinon celui d'une session précédente est supprimé.
        let log = crate::logging::mpv_log(crate::cli::current().diag);
        let options = crate::mpv::default_options();
        self.player = Some(self.nouveau_lecteur(ctx, log.as_deref(), &options)?);
        Ok(())
    }

    /// Un lecteur neuf, sur fond noir (contexte OpenGL courant : appelé pendant `ui`).
    pub(in crate::app) fn nouveau_lecteur(
        &self,
        ctx: &egui::Context,
        log: Option<&std::path::Path>,
        options: &[(String, String)],
    ) -> Result<Player, String> {
        let dll = tools::detect(Tool::Libmpv, &self.settings.libmpv_path).ok_or(
            crate::i18n::tr("libmpv est introuvable. Réinstallez les outils depuis les réglages."),
        )?;
        let get_proc = self
            .get_proc
            .clone()
            .ok_or(crate::i18n::tr("Le rendu OpenGL n'est pas disponible."))?;
        let player = Player::new(get_proc, ctx, &dll, log, options)?;
        player.set_background(egui::Color32::BLACK);
        Ok(player)
    }

    pub(in crate::app) fn start_watch(&mut self, ctx: &egui::Context, login: String) {
        // Un live ouvert dans le lecteur principal met le multistream de côté : un seul ensemble de lives joue à la fois,
        // et les lives du multistream sont relancés au retour sur sa page. Un live qui jouait dans le multistream passe
        // tel quel au lecteur principal, sans reconnexion.
        let gardee = self.multi_suspend_sauf(Some(&login));
        self.chat_ferme_pour = None;
        self.start_token_refresh(ctx);
        // Chaîne déjà connue pour ne pas exister (faute de frappe) : un live en cours (page ou mini-lecteur)
        // continue, seul un message est affiché. Sans live en cours, la page du lecteur affichera l'erreur.
        if self.watch.is_some()
            && matches!(
                self.status_cache.get(&login),
                Some((_, LiveStatus::Missing))
            )
        {
            self.dire(crate::i18n::tr("Cette chaîne n'existe pas."));
            self.multi_release(gardee.into_iter().collect());
            return;
        }
        // La recherche a servi : le champ ne garde pas le nom saisi quand on revient du lecteur.
        self.input.clear();
        // Même live déjà ouvert (mini-lecteur) : on le rouvre simplement en grand. Une VOD de cette chaîne n'est pas son live.
        if let Some(w) = &self.watch {
            if w.login == login && w.vod.is_none() && !matches!(w.state, WatchState::Error(_)) {
                if self.view != View::Watch {
                    self.restore_watch(ctx);
                }
                self.multi_release(gardee.into_iter().collect());
                return;
            }
        }
        self.stop_stream();
        // Recommandations déjà chargées pour cette chaîne (« Réessayer ») : on les garde, sans nouvelle attente.
        if self.recs.as_ref().is_some_and(|r| r.login != login) {
            self.recs = None;
        }
        self.generation += 1;
        let gen = self.generation;
        self.paused = false;
        self.controls_seen = Instant::now();
        // L'historique (« Récents ») n'est complété qu'une fois le statut de la chaîne connu (`remember_channel`).
        self.open_chat(ctx, &login);
        let mut watch = Watch {
            login: login.clone(),
            state: WatchState::Checking,
            status: None,
            on_break: false,
            image_attendue: None,
            vod: None,
            reprise: None,
            essai: None,
        };
        let lancer = gardee.is_none();
        if let Some(slot) = gardee {
            self.reprendre_vignette(&mut watch, slot);
        }
        self.watch = Some(watch);
        self.view = View::Watch;
        if !lancer {
            return;
        }
        // Streamlink part d'abord, sans attendre le statut : il met environ 1,8 s à être prêt, la réponse de Twitch
        // 0,3 s et la création du lecteur 0,1 s (sur ce fil), dont on n'a besoin qu'à l'arrivée du flux. Mesuré le
        // 18/12/2026 : voir le commit. Une chaîne hors ligne ou introuvable l'arrête dès la réponse (`Msg::Status`).
        self.begin_stream(ctx);
        if self.stream.is_none() {
            return; // Streamlink introuvable : message déjà affiché
        }
        if let Err(e) = self.ensure_player(ctx) {
            self.stop_stream();
            self.set_state(WatchState::Error(e));
            return;
        }
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || {
            let st = twitch::fetch_status(std::slice::from_ref(&login))
                .remove(&login)
                .unwrap_or(LiveStatus::Unknown);
            // Statut introuvable et Internet injoignable : message de connexion (Streamlink est arrêté).
            if st == LiveStatus::Unknown && !crate::net::internet_up() {
                let _ = tx.send(Msg::Stream(
                    gen,
                    StreamEvent::Failed(StreamError::NoInternet),
                ));
            } else {
                let _ = tx.send(Msg::Status(gen, st));
            }
            ctx.request_repaint();
        });
    }

    /// Chat quitté : gardé (messages, brouillon). Celui de `login` reprend les siens s'il a été vu récemment ; `None` : celui d'une VOD,
    /// neuf et jamais gardé.
    fn changer_de_chat(&mut self, login: Option<&str>) {
        let quitte = self.chat_ouvert.take().map(|l| {
            let etat = std::mem::replace(&mut self.chat, ChatState::new());
            (l, (etat, std::mem::take(&mut self.chat_input)))
        });
        // Aucune chaîne ne porte un nom vide.
        let voulu = login.unwrap_or_default();
        (self.chat, self.chat_input) =
            reprendre(&mut self.chats_gardes, quitte, voulu, CHATS_GARDES, || {
                (ChatState::new(), String::new())
            });
        self.chat_ouvert = login.map(str::to_owned);
        self.chat_reply = None;
        self.chat_extras = None;
    }

    /// Ouvre le chat de `login` (l'ancien se ferme) : ses messages arrivent en `Msg::Chat` avec le nouveau `chat_epoch`.
    pub(in crate::app) fn open_chat(&mut self, ctx: &egui::Context, login: &str) {
        self.chat_epoch += 1;
        let epoch = self.chat_epoch;
        self.changer_de_chat(Some(login));
        // Essai des événements du chat (version de développement) : `VELKA_ESSAI_CHAT=1`.
        #[cfg(debug_assertions)]
        if std::env::var_os("VELKA_ESSAI_CHAT").is_some() {
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            crate::chat::client::essai_evenements(login, move |ev| {
                let _ = tx.send(Msg::Chat(epoch, ev));
                ctx.request_repaint();
            });
        }
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        self.chat_client = Some(ChatClient::start(login, self.chat_token(), move |ev| {
            let _ = tx.send(Msg::Chat(epoch, ev));
            // Rafraîchissement limité : le chat ne doit jamais ralentir la vidéo.
            ctx.request_repaint_after(Duration::from_millis(50));
        }));
    }

    /// Chaîne du chat ouvert : live du lecteur principal (pas une VOD), sinon chat de la page Multistream.
    pub(in crate::app) fn chat_login(&self) -> Option<&str> {
        match &self.watch {
            Some(w) if w.vod.is_none() => Some(&w.login),
            Some(_) => None,
            None => self.multi_chat.as_deref(),
        }
    }

    /// Ouvre une VOD (ancien live) dans le lecteur : même lecteur que le direct, sans chat ni requête de statut.
    pub(in crate::app) fn start_vod(
        &mut self,
        ctx: &egui::Context,
        login: String,
        vod: twitch::Vod,
    ) {
        self.multi_suspend();
        if let Some(w) = &self.watch {
            if self.vod_ouverte() == Some(vod.id.as_str())
                && !matches!(w.state, WatchState::Error(_))
            {
                if self.view != View::Watch {
                    self.restore_watch(ctx);
                }
                return;
            }
        }
        self.stop_stream();
        self.recs = None;
        self.rejeu = None;
        self.generation += 1;
        self.chat_epoch += 1;
        self.paused = false;
        self.controls_seen = Instant::now();
        self.changer_de_chat(None);
        self.chat_client = None;
        let mut watch = Watch {
            login,
            state: WatchState::Starting,
            status: None,
            on_break: false,
            image_attendue: None,
            // Reprise là où on s'était arrêté (`reprises.json`), sauf pour un clip.
            essai: None,
            reprise: (!vod.clip)
                .then(|| self.reprises.position(&vod.id))
                .flatten()
                .map(|p| p as f64),
            vod: Some(vod),
        };
        if let Err(e) = self.ensure_player(ctx) {
            watch.state = WatchState::Error(e);
            self.watch = Some(watch);
        } else {
            self.watch = Some(watch);
            self.begin_stream(ctx);
        }
        self.view = View::Watch;
    }

    /// Ajoute la chaîne aux récents une fois son statut confirmé (jamais pour une chaîne inexistante).
    pub(in crate::app) fn remember_channel(&mut self, login: &str) {
        self.history.push(login);
        self.history.enregistrer();
    }

    /// Relance uniquement le flux (changement de qualité), le chat et le volume restent.
    pub(in crate::app) fn restart_stream(&mut self, ctx: &egui::Context) {
        self.relaunch_stream(ctx, WatchState::Switching);
    }

    /// Actualisation demandée depuis la barre du haut : mêmes réglages, nouvelle connexion au flux.
    pub(in crate::app) fn refresh_stream(&mut self, ctx: &egui::Context) {
        self.relaunch_stream(ctx, WatchState::Refreshing);
    }

    /// VOD : retient la position courante dans `reprise` (relance au même instant). Sans position lisible, l'ancienne
    /// reprise est gardée.
    pub(in crate::app) fn save_vod_position(&mut self) {
        let duree = self.temps_vod().map(|(_, duree)| duree);
        let pos = self.player.as_ref().and_then(Player::position);
        let pos = pos.map(|p| avant_la_fin(p, duree));
        if let Some(w) = self.watch.as_mut().filter(|w| w.vod.is_some()) {
            w.reprise = pos.or(w.reprise);
        }
    }

    pub(in crate::app) fn relaunch_stream(&mut self, ctx: &egui::Context, shown: WatchState) {
        // VOD : la relance repart de la position courante, pas du début.
        self.save_vod_position();
        self.stop_stream();
        self.generation += 1;
        self.paused = false;
        if let Some(r) = &mut self.rejeu {
            r.oublier_la_demande();
        }
        if let Some(w) = &mut self.watch {
            w.on_break = false;
        }
        self.begin_stream(ctx);
        if self.stream.is_some() {
            self.set_state(shown);
        }
    }

    pub(in crate::app) fn begin_stream(&mut self, ctx: &egui::Context) {
        let Some(login) = self.watch.as_ref().map(|w| w.login.clone()) else {
            return;
        };
        if let Some(target) = self
            .watch
            .as_ref()
            .and_then(|w| w.vod.as_ref().map(twitch::Vod::target))
        {
            return self.begin_vod(ctx, target);
        }
        let result: Result<Stream, String> = (|| {
            let exe = tools::detect(Tool::Streamlink, &self.settings.streamlink_path).ok_or(
                crate::i18n::tr(
                    "Streamlink est introuvable. Réinstallez les outils depuis les réglages.",
                ),
            )?;
            let s = &self.settings;
            let args = stream::build_args(&login, s.quality, s.low_latency, s.codecs_avances);
            let (tx, ctx, gen) = (self.tx.clone(), ctx.clone(), self.generation);
            let (flux, prepare) = self.ouvrir_flux(&exe, &args);
            self.flux_prepare = prepare;
            flux.brancher(move |ev| {
                let _ = tx.send(Msg::Stream(gen, ev));
                ctx.request_repaint();
            });
            Ok(flux)
        })();
        match result {
            Ok(st) => {
                self.stream = Some(st);
                self.set_state(WatchState::Starting);
            }
            Err(e) => self.set_state(WatchState::Error(e)),
        }
    }

    /// VOD ou clip : Streamlink donne l'adresse en arrière-plan, mpv la lit ensuite directement (`Msg::VodUrl`).
    fn begin_vod(&mut self, ctx: &egui::Context, target: String) {
        let Some(exe) = tools::detect(Tool::Streamlink, &self.settings.streamlink_path) else {
            let e = crate::i18n::tr(
                "Streamlink est introuvable. Réinstallez les outils depuis les réglages.",
            );
            return self.set_state(WatchState::Error(e.into()));
        };
        let args = stream::build_vod_args(&target, self.settings.quality);
        let (tx, ctx, gen) = (self.tx.clone(), ctx.clone(), self.generation);
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.vod_resolve_stop = Some(stop.clone());
        crate::fils::lancer(move || {
            let abandonnee = || stop.load(std::sync::atomic::Ordering::Relaxed);
            let r = stream::resolve_vod(&exe, &args, &stop).map_err(|e| {
                let video = target.strip_prefix("twitch.tv/videos/");
                let existe = || !abandonnee() && video.is_some_and(twitch::video_existe);
                stream::vod_ou_coupure(e, || abandonnee() || crate::net::internet_up(), existe)
            });
            // Recherche abandonnée (autre VOD, arrêt) : aucun message.
            if !abandonnee() {
                let _ = tx.send(Msg::VodUrl(gen, r));
                ctx.request_repaint();
            }
        });
        self.set_state(WatchState::Starting);
    }

    pub(in crate::app) fn set_state(&mut self, state: WatchState) {
        if let Some(w) = &mut self.watch {
            // Passage en lecture : l'écran d'attente reste jusqu'à la première image (`attendre_image`).
            w.image_attendue = (state == WatchState::Playing && w.state != WatchState::Playing)
                .then(|| (w.state.clone(), Instant::now()));
            if matches!(state, WatchState::Playing | WatchState::Error(_)) {
                w.essai = None;
            }
            if state == WatchState::Playing {
                self.chat_ferme_pour = None;
            }
            w.state = state;
        }
    }

    /// Première image du flux : mpv a configuré sa sortie vidéo (ou 10 s écoulées, ou audio seul). Jusque-là, la vue
    /// garde l'écran d'attente de l'état précédent au lieu d'une zone vide. Vidéo rétablie après une coupure (fenêtre
    /// réduite, page quittée) : même écran d'attente jusqu'à sa première image (`Player::image_complete`, 4 s au plus).
    /// mpv bloqué avant d'avoir joué : une erreur, plutôt qu'une zone vide ou une image figée.
    pub(in crate::app) fn attendre_image(&mut self, ctx: &egui::Context) {
        let audio_seul = self.settings.quality == 3;
        let (Some(w), Some(p)) = (&mut self.watch, &self.player) else {
            return;
        };
        if w.state == WatchState::Playing && p.bloque() {
            crate::logging::log("Le lecteur ne répond plus");
            self.stop_stream();
            self.set_state(WatchState::Error(crate::i18n::tr(LECTEUR_BLOQUE).into()));
            return;
        }
        if w.image_attendue.is_none() && p.en_reprise() && w.state == WatchState::Playing {
            w.image_attendue = Some((WatchState::Starting, Instant::now()));
        }
        let Some((_, depuis)) = &w.image_attendue else {
            return;
        };
        // Préparé avant le clic, mais rien n'arrive (connexion perdue depuis) : le live s'ouvre comme sans préparation.
        let muet = self.flux_prepare && !w.on_break && depuis.elapsed() > PREPARE_MUET;
        if muet && self.stream.is_some() && !p.image_complete() {
            self.flux_prepare = false;
            crate::logging::log("Live préparé : aucune image, ouverture habituelle");
            self.relaunch_stream(ctx, WatchState::Starting);
            return;
        }
        let delai = Duration::from_secs(if p.en_reprise() { 4 } else { 10 });
        let image = p.image_complete();
        if audio_seul || depuis.elapsed() > delai || image {
            w.image_attendue = None;
            self.flux_prepare = false;
            p.fin_reprise();
            if image && w.vod.is_none() {
                self.confirmer_streamlink();
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    /// Live repris du multistream : son lecteur remplace le lecteur principal (l'ancien est détruit comme un lecteur de
    /// vignette retiré) et son Streamlink devient le flux du lecteur, déjà en lecture. Ses événements arrivent encore
    /// sous le numéro de la vignette (`multi_adopte`) et sont traités comme ceux du lecteur.
    pub(in crate::app) fn reprendre_vignette(&mut self, watch: &mut Watch, slot: multi::Slot) {
        let (Some(player), Some(stream)) = (slot.player, slot.stream) else {
            return;
        };
        if let Some(mut old) = self.player.take() {
            let _ = old.set_property("mute", "yes");
            old.stop();
            old.destroy_in_background();
            self.multi_dying.push(multi::Arrete {
                player: old,
                fin: Instant::now() + multi::DELAI_DESTRUCTION,
                vignette: false,
            });
        }
        player.set_background(egui::Color32::BLACK);
        // Seul lecteur rendu : l'attente de l'heure d'affichage (coupée en multistream) revient.
        let _ = player.set_property("video-timing-offset", crate::mpv::ATTENTE_IMAGE);
        self.player = Some(player);
        self.stream = Some(stream);
        self.multi_adopte = Some((slot.id, slot.launch));
        // Il arrive avec la sortie audio choisie.
        self.audio_dev_set = !self.settings.audio_device.is_empty();
        self.apply_video_options();
        self.apply_hwdec();
        self.apply_audio_device();
        if let Some(p) = &self.player {
            p.set_volume(self.settings.volume);
            let _ = p.set_property("mute", if self.muted { "yes" } else { "no" });
            let _ = p.set_property("af", audio_filter(self.settings.normalize_audio));
        }
        watch.status = self.status_cache.get(&watch.login).map(|(_, s)| s.clone());
        watch.state = WatchState::Playing;
        crate::logging::log(&format!(
            "Multistream : {} repris dans le lecteur sans reconnexion",
            watch.login
        ));
    }

    /// VOD en cours (pas un clip) : sa position est retenue pour la reprendre plus tard, même après un redémarrage.
    pub(in crate::app) fn noter_position_vod(&mut self) {
        let Some(v) = self
            .watch
            .as_ref()
            .and_then(|w| w.vod.as_ref())
            .filter(|v| !v.clip)
        else {
            return;
        };
        let Some(pos) = self
            .player
            .as_ref()
            .and_then(Player::position)
            .filter(|p| p.is_finite() && *p >= 0.0)
        else {
            return;
        };
        let (id, duree) = (v.id.clone(), v.length_secs);
        if self
            .reprises
            .noter(&id, pos as u64, duree, crate::auth::now_secs())
        {
            self.reprises.enregistrer();
        }
    }

    pub(in crate::app) fn stop_stream(&mut self) {
        self.noter_position_vod();
        self.multi_adopte = None;
        self.suivi_direct = Default::default();
        self.stream = None; // `Drop` tue Streamlink
        if let Some(stop) = self.vod_resolve_stop.take() {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(p) = &self.player {
            p.stop();
        }
    }

    /// Emotes 7TV/BTTV/FFZ et badges : chargés une fois par live (et de nouveau si l'option change).
    pub(in crate::app) fn tick_chat_extras(&mut self, ctx: &egui::Context) {
        let (emotes, badges) = (self.settings.chat_third_party, self.settings.chat_badges);
        if !(emotes || badges) {
            return;
        }
        // Chaîne du chat affiché : live, multistream, ou VOD (chat rejoué, `logique::rejeu`) ; rien pour un clip.
        let vod = self
            .watch
            .as_ref()
            .filter(|w| w.vod.as_ref().is_some_and(|v| !v.clip))
            .map(|w| w.login.clone());
        let Some(login) = self.chat_login().map(str::to_string).or(vod) else {
            return;
        };
        let req = (self.chat_epoch, emotes, badges);
        if self.extras_req == Some(req) {
            let Some(a) = self.extras_reprise else {
                return;
            };
            let reste = a.saturating_duration_since(Instant::now());
            if !reste.is_zero() {
                ctx.request_repaint_after(reste);
                return;
            }
        }
        self.extras_reprise = None;
        self.extras_req = Some(req);
        let cle = (login.clone(), emotes, badges);
        self.extras_cache
            .retain(|(_, quand, _)| quand.elapsed() < EXTRAS_DUREE);
        if let Some((_, _, x)) = self.extras_cache.iter().find(|(c, _, _)| *c == cle) {
            self.chat_extras = Some(x.clone());
            return;
        }
        self.extras_cle = Some(cle);
        let (tx, ctx, epoch) = (self.tx.clone(), ctx.clone(), self.chat_epoch);
        crate::fils::lancer(move || {
            let (extras, complet) = crate::chat::extra::fetch(&login, emotes, badges);
            crate::logging::log(&format!(
                "Chat : {} emotes externes, {} badges",
                extras.emotes.len(),
                extras.badges.len()
            ));
            let _ = tx.send(Msg::ChatExtras(epoch, extras, complet));
            ctx.request_repaint();
        });
    }

    /// Pendant un live : sonde la connexion Internet toutes les 3 s. Après 3 échecs de suite (environ 10 s), le flux
    /// est arrêté et le message de coupure s'affiche au milieu de l'écran ; la sonde continue et le live est relancé
    /// tout seul dès que la connexion revient (comme « Réessayer »).
    pub(in crate::app) fn tick_connection(&mut self, ctx: &egui::Context) {
        // Toutes les 3 s si le live attend des données ou s'est arrêté faute d'Internet ; toutes les 30 s tant qu'il
        // joue sans attendre (une coupure fait vite attendre mpv, dont le cache est petit) : 1 200 connexions par heure
        // de live avant, 120 désormais.
        const VITE: Duration = Duration::from_secs(3);
        const LENT: Duration = Duration::from_secs(30);
        // Internet marche, Twitch non : relancer un flux toutes les 3 s ne servirait à rien.
        const TWITCH: Duration = Duration::from_secs(15);
        // Live en cours (surveillance) ou live arrêté faute d'Internet (attente du retour de la connexion).
        if !self
            .watch
            .as_ref()
            .is_some_and(|w| w.state == WatchState::Playing || w.net_lost())
        {
            self.net_probe_fails = 0;
            return;
        }
        let playing = self
            .watch
            .as_ref()
            .is_some_and(|w| w.state == WatchState::Playing);
        let direct = self.watch.as_ref().is_some_and(|w| w.vod.is_none());
        let fige = match &self.player {
            Some(p) if playing => self.suivi_direct.releve(p, self.paused, direct),
            _ => false,
        };
        if self.net_probe_busy {
            return;
        }
        let ecoule = self.net_probe_at.map_or(Duration::MAX, |t| t.elapsed());
        let pas = if self.watch.as_ref().is_some_and(Watch::twitch_perdu) {
            TWITCH
        } else {
            VITE
        };
        if ecoule < pas {
            ctx.request_repaint_after(pas - ecoule);
            return;
        }
        // En attente de données : « paused-for-cache », ou image arrêtée hors pause (profil basse latence de mpv,
        // réglage par défaut : `cache-pause=no`, mpv ne passe jamais en « paused-for-cache » et une coupure n'était
        // vue qu'en 90 s, par la sonde lente). Pas pendant une coupure publicitaire : Streamlink saute les pubs et
        // l'image reste arrêtée exprès (jusqu'à quelques minutes), sans raison de sonder toutes les 3 s.
        let pub_sautee = self.watch.as_ref().is_some_and(|w| w.on_break);
        let fluide = playing
            && !(fige && !pub_sautee)
            && self
                .player
                .as_ref()
                .and_then(|p| p.get_property("paused-for-cache"))
                .as_deref()
                != Some("yes");
        if fluide && ecoule < LENT {
            ctx.request_repaint_after(VITE);
            return;
        }
        self.net_probe_at = Some(Instant::now());
        self.net_probe_busy = true;
        let (tx, ctx, gen) = (self.tx.clone(), ctx.clone(), self.generation);
        crate::fils::lancer(move || {
            let _ = tx.send(Msg::NetProbe(gen, crate::net::internet_up()));
            ctx.request_repaint();
        });
    }

    /// Le décompte du minuteur de veille repart de zéro pour le live en cours (changement de durée, depuis les Réglages
    /// ou le menu du lecteur : même fonction, même réglage `sleep_timer`).
    pub(in crate::app) fn reset_sleep_timer(&mut self) {
        self.sleep_deadline = self
            .settings
            .sleep_after()
            .filter(|_| self.watch.is_some() || self.multi_en_cours())
            .map(|d| Instant::now() + d);
    }

    /// Minuteur de veille : arrête tout une fois le délai écoulé.
    pub(in crate::app) fn tick_sleep(&mut self, ctx: &egui::Context) {
        let Some(deadline) = self.sleep_deadline else {
            // Choisi dans les Réglages alors que rien ne jouait : il part avec le premier live.
            if self.settings.sleep_timer != 0 {
                self.reset_sleep_timer();
            }
            return;
        };
        // Il continue d'un live à l'autre, multistream compris ; quand plus rien ne joue, il s'arrête.
        if self.watch.is_none() && !self.multi_en_cours() {
            self.sleep_deadline = None;
            self.settings.sleep_timer = 0;
            return;
        }
        let now = Instant::now();
        if now >= deadline {
            crate::logging::log("Minuteur de veille : lecture arrêtée");
            self.sleep_deadline = None;
            self.settings.sleep_timer = 0;
            self.multi_stop_all();
            if self.watch.is_some() {
                self.stop_watch(ctx);
            }
        } else {
            ctx.request_repaint_after(deadline - now);
        }
    }

    /// Valeurs du panneau d'infos techniques (libellé, valeur), relues au plus deux fois par seconde.
    pub(in crate::app) fn tech_values(&mut self) -> Vec<(&'static str, String)> {
        if let Some((t0, v)) = &self.tech_cache {
            // Première lecture : les valeurs arrivent juste après.
            let vide = v.first().is_none_or(|(_, v)| v == "-");
            if t0.elapsed() < Duration::from_millis(if vide { 60 } else { 500 }) {
                return v.clone();
            }
        }
        let Some(p) = &self.player else {
            return Vec::new();
        };
        let num = |name: &str| p.get_property(name).and_then(|v| v.parse::<f64>().ok());
        let dec = crate::i18n::decimal;
        let dash = || "-".to_string();
        let mut out = Vec::new();
        let res = match (num("video-params/w"), num("video-params/h")) {
            (Some(w), Some(h)) => format!("{w} x {h}"),
            _ => dash(),
        };
        out.push(("Résolution", res));
        let fps = num("estimated-vf-fps").or_else(|| num("container-fps"));
        if let Some(f) = fps {
            out.push(("Images par seconde", dec(f, 1)));
        }
        out.push((
            "Débit vidéo",
            num("video-bitrate").map_or_else(dash, |b| format!("{} Mb/s", dec(b / 1_000_000.0, 2))),
        ));
        out.push((
            "Débit audio",
            num("audio-bitrate").map_or_else(dash, |b| format!("{} kb/s", dec(b / 1000.0, 0))),
        ));
        out.push((
            "Images perdues",
            num("frame-drop-count").map_or_else(dash, |n| format!("{n}")),
        ));
        out.push((
            "Images perdues au décodage",
            num("decoder-frame-drop-count").map_or_else(dash, |n| format!("{n}")),
        ));
        out.push((
            "Mémoire tampon",
            num("demuxer-cache-duration").map_or_else(dash, |s| {
                crate::i18n::tr("{n} s").replace("{n}", &dec(s, 1))
            }),
        ));
        out.push((
            "Format vidéo",
            p.get_property("video-format").unwrap_or_else(dash),
        ));
        let hw = p
            .get_property("hwdec-current")
            .filter(|h| !h.is_empty() && h != "no");
        out.push((
            "Décodage",
            hw.unwrap_or_else(|| crate::i18n::tr("logiciel").to_string()),
        ));
        self.tech_cache = Some((Instant::now(), out.clone()));
        out
    }

    /// Page montrée quand le lecteur s'arrête : « VOD » pour une VOD, sinon la dernière page hors du lecteur. Retour : `go_back`.
    pub(in crate::app) fn page_retour(&self) -> View {
        if self.watch.as_ref().is_some_and(|w| w.vod.is_some()) {
            View::Vod
        } else {
            self.prev_view
        }
    }

    pub(in crate::app) fn stop_watch(&mut self, ctx: &egui::Context) {
        self.leave_immersive(ctx);
        self.generation += 1;
        self.chat_epoch += 1;
        self.stop_stream();
        self.chat_client = None;
        // VOD arrêtée : retour à la page « VOD », sur la chaîne et à la hauteur où elle a été ouverte.
        let page = self.page_retour();
        let vod = self.watch.take().is_some_and(|w| w.vod.is_some());
        if self.view == View::Watch {
            self.view = page;
        }
        if vod {
            self.oublier_vod_lecture();
        }
    }

    /// Vitesse de lecture : celle des VOD (`vod_vitesse`) pour une VOD ou un clip, toujours 1× pour un live.
    pub(in crate::app) fn appliquer_vitesse(&self) {
        let vod = self.watch.as_ref().is_some_and(|w| w.vod.is_some());
        let v = if vod {
            VITESSES_VOD[usize::from(self.settings.vod_vitesse.min(5))]
        } else {
            1.0
        };
        if let Some(p) = &self.player {
            let _ = p.set_property("speed", &format!("{v}"));
        }
    }

    /// Netteté et agrandissement de l'image (Réglages). Tant qu'aucune des deux options n'a été activée,
    /// le lecteur n'est pas modifié (comportement d'origine).
    pub(in crate::app) fn apply_video_options(&mut self) {
        self.appliquer_vitesse();
        let (sharpen, upscale) = (
            self.settings.video_sharpen.min(3),
            self.settings.video_upscale,
        );
        if sharpen == 0 && !upscale && !self.video_opts_set {
            return;
        }
        let Some(p) = &self.player else {
            return;
        };
        self.video_opts_set = true;
        let base = self
            .scale_default
            .get_or_insert_with(|| {
                p.agrandissement
                    .clone()
                    .unwrap_or_else(|| "bilinear".to_string())
            })
            .clone();
        let scale = if upscale {
            "ewa_lanczossharp"
        } else {
            base.as_str()
        };
        if let Err(e) = p.set_property("scale", scale) {
            crate::logging::log(&format!("Agrandissement : {e}"));
        }
        let shader = if sharpen == 0 {
            Some(String::new())
        } else {
            sharpen_shader(sharpen)
        };
        match shader {
            Some(path) => {
                if let Err(e) = p.set_property("glsl-shaders", &path) {
                    crate::logging::log(&format!("Netteté : {e}"));
                }
            }
            None => crate::logging::log("Netteté : fichier du filtre impossible à écrire"),
        }
    }

    /// Décodage vidéo matériel (Réglages > Lecture vidéo), avant chaque chargement de flux ; les Réglages relancent les lives en cours
    /// quand il change.
    pub(in crate::app) fn apply_hwdec(&self) {
        if let Some(p) = &self.player {
            let _ = p.set_property("hwdec", crate::mpv::decodage(self.settings.hw_decode));
        }
    }

    /// Après « Réinitialiser » : ce que mpv et egui gardent de leur côté. Les lives du multistream continuent ; ils ne sont relancés que si
    /// leur flux n'est plus celui demandé, comme quand on change le réglage à la main.
    pub(in crate::app) fn reappliquer_les_reglages(
        &mut self,
        ctx: &egui::Context,
        avant: &crate::config::Settings,
    ) {
        apply_animations(ctx, &self.settings);
        apply_scroll_speed(ctx, self.settings.scroll_speed);
        self.sleep_deadline = None;
        (self.audio_dev_lost, self.shot_dir_lost, self.shot_dir_err) = (false, false, false);
        for s in &mut self.multi {
            s.volume = 100;
        }
        self.apply_volume();
        self.apply_audio_filter();
        self.apply_audio_device();
        self.multi_appliquer_sortie();
        self.apply_video_options();
        self.apply_hwdec();
        let flux = |s: &crate::config::Settings| {
            (
                s.multi_quality,
                s.low_latency,
                s.hw_decode,
                s.codecs_avances,
            )
        };
        if flux(avant) != flux(&self.settings) {
            self.multi_restart_streams(ctx);
        }
    }

    /// VOD ou clip : plus rien à lire (`keep-open=yes` : la dernière image reste affichée). C'est sa fin, ou une coupure du réseau
    /// (`tick_fin_vod`).
    pub(in crate::app) fn vod_finie(&self) -> bool {
        self.player
            .as_ref()
            .and_then(|p| p.get_property(crate::mpv::AU_BOUT))
            .as_deref()
            == Some("yes")
    }

    /// mpv accepte toute adresse, et dit seulement ensuite qu'il ne peut pas la lire. Un live, lui, a les messages de Streamlink.
    fn vod_en_erreur(&self) -> bool {
        self.watch
            .as_ref()
            .is_some_and(|w| w.vod.is_some() && w.state == WatchState::Playing)
            && self.player.as_ref().is_some_and(Player::en_erreur)
    }

    /// Valeurs de mpv gardées fraîches. La position d'une VOD l'est toujours : elle est notée quand on la quitte.
    pub(in crate::app) fn tenir_les_lecteurs_a_jour(&mut self) {
        let vod = self.watch.as_ref().is_some_and(|w| w.vod.is_some());
        if let Some(p) = &self.player {
            if vod {
                p.get_property("time-pos");
                p.get_property(crate::mpv::AU_BOUT);
            }
            p.tenir_a_jour();
        }
        for p in self.multi.iter().filter_map(|s| s.player.as_ref()) {
            p.tenir_a_jour();
        }
    }

    /// VOD terminée : mpv s'est mis en pause sur la dernière image, `paused` suit. Coupée en route par le réseau, mpv le dit de la même
    /// façon : on le dit, et elle repart au même endroit quand il revient (`tick_connection`).
    pub(in crate::app) fn tick_fin_vod(&mut self) {
        self.tenir_les_lecteurs_a_jour();
        if self.vod_en_erreur() {
            crate::logging::log("VOD ou clip : le lecteur n'a pas pu lire l'adresse reçue");
            self.stop_stream();
            self.set_state(WatchState::Error(
                crate::i18n::tr("Cette vidéo n'a pas pu être lue.").into(),
            ));
            return;
        }
        if self.paused || !self.vod_finie() {
            return;
        }
        let Some(v) = self.watch.as_ref().and_then(|w| w.vod.as_ref()) else {
            return;
        };
        let (id, deja) = (v.id.clone(), self.vod_coupee.take());
        let deja = deja
            .filter(|(i, ..)| *i == id)
            .map(|(_, ou, fois)| (ou, fois));
        match self.temps_vod().and_then(|t| coupee_a(t, deja)) {
            Some((ou, fois)) => {
                crate::logging::log("VOD arrêtée avant sa fin : reprise dès que le réseau revient");
                self.vod_coupee = Some((id, ou, fois));
                self.save_vod_position();
                self.stop_stream();
                self.net_probe_at = None;
                self.set_state(WatchState::Error(
                    crate::i18n::tr("La connexion Internet s'est coupée.").into(),
                ));
            }
            None => self.paused = true,
        }
    }

    /// VOD ou clip : position et durée (secondes), lues dans mpv ; la durée de Twitch sert tant que mpv ne la connaît pas.
    /// L'affichage est à redemander pour suivre la lecture (`request_repaint_after`).
    pub(in crate::app) fn temps_vod(&self) -> Option<(f64, f64)> {
        let v = self.watch.as_ref()?.vod.as_ref()?;
        let lire = |nom: &str| {
            self.player
                .as_ref()
                .and_then(|p| p.get_property(nom))
                .and_then(|s| s.parse::<f64>().ok())
        };
        let duree = lire("duration")
            .filter(|d| *d > 0.0)
            .unwrap_or(v.length_secs as f64);
        let position = self.player.as_ref().and_then(Player::position);
        Some((position.unwrap_or(0.0).clamp(0.0, duree), duree))
    }

    /// VOD ou clip : va à cet instant (secondes).
    pub(in crate::app) fn aller_a(&mut self, secs: f64) {
        let secs = avant_la_fin(secs, self.temps_vod().map(|(_, duree)| duree));
        if let Some(p) = &self.player {
            let _ = p.command(&["seek", &format!("{secs:.1}"), "absolute"]);
        }
    }

    /// Bouton « Réessayer » : la même VOD, ou le même live.
    pub(in crate::app) fn reessayer(&mut self, ctx: &egui::Context) {
        let Some((login, vod)) = self
            .watch
            .as_ref()
            .map(|w| (w.login.clone(), w.vod.clone()))
        else {
            return;
        };
        match vod {
            Some(v) => self.start_vod(ctx, login, v),
            None => {
                let ferme = self.chat_ferme_pour.take();
                self.start_watch(ctx, login);
                self.chat_ferme_pour = ferme;
            }
        }
    }

    /// Live prévu ouvert avant l'heure : personne ne parle encore, le chat reste fermé. En direct, il est comme d'habitude.
    pub(in crate::app) fn ouvrir_live_prevu(&mut self, ctx: &egui::Context, login: String) {
        let en_direct = matches!(
            self.status_cache.get(&login),
            Some((_, LiveStatus::Live { .. }))
        );
        self.start_watch(ctx, login.clone());
        let joue = matches!(&self.watch, Some(w) if w.state == WatchState::Playing);
        self.chat_ferme_pour = (!en_direct && !joue).then_some(login);
    }

    /// Le chat est ouvert à côté du lecteur.
    pub(in crate::app) fn chat_ouvert_ici(&self) -> bool {
        let ferme = self.chat_ferme_pour.as_deref();
        self.settings.chat_visible && (ferme.is_none() || ferme != self.watching_login())
    }

    /// « Suivre le raid » : ouvre la chaîne vers laquelle part le raid annoncé (`chat.raid`).
    pub(in crate::app) fn suivre_raid(&mut self, ctx: &egui::Context) {
        if let Some((vers, _, _)) = self.chat.raid.take() {
            self.start_watch(ctx, vers);
        }
    }

    pub(in crate::app) fn toggle_pause(&mut self) {
        // « Lecture » à la fin d'une VOD : elle repart du début.
        if self.paused && self.vod_finie() {
            if self
                .temps_vod()
                .is_some_and(|t| coupee_a(t, None).is_some())
            {
                // Restée arrêtée en route : de nouveaux essais (`tick_fin_vod`).
                self.vod_coupee = None;
            } else {
                self.aller_a(0.0);
            }
        }
        self.paused = !self.paused;
        if let Some(p) = &self.player {
            p.set_pause(self.paused);
        }
    }

    /// Format (largeur / hauteur) de l'image du live : lu dans mpv (au plus deux fois par seconde), sinon le dernier
    /// connu, sinon 16/9.
    pub(in crate::app) fn video_ratio(&mut self, ctx: &egui::Context) -> f32 {
        // Le dernier format connu (lu avec les réglages) sert dès l'ouverture : aucun saut quand le flux démarre.
        let mut ratio = if self.settings.video_ratio.is_finite() && self.settings.video_ratio > 0.2
        {
            self.settings.video_ratio
        } else {
            16.0 / 9.0
        };
        if let Some(p) = &self.player {
            let id = egui::Id::unique("video_ratio");
            let now = ctx.input(|i| i.time);
            let cached: Option<(Option<f32>, f64)> = ctx.data(|d| d.get_temp(id));
            let live = match cached {
                // Pas encore reçu : bientôt.
                Some((r, t0)) if now - t0 < if r.is_some() { 0.5 } else { 0.05 } => r,
                _ => {
                    let num = |name: &str| {
                        p.get_property(name)
                            .and_then(|v| v.parse::<f32>().ok())
                            .filter(|v| *v > 0.0)
                    };
                    let r = match (num("dwidth"), num("dheight")) {
                        (Some(w), Some(h)) => Some(w / h),
                        _ => None,
                    };
                    ctx.data_mut(|d| d.insert_temp(id, (r, now)));
                    r
                }
            };
            if let Some(r) = live {
                if (r - ratio).abs() / ratio > 0.005 {
                    self.settings.video_ratio = r;
                }
                ratio = r;
            }
        }
        ratio
    }
}

/// Écart de format sous lequel l'image prend toute sa place : l'étirer d'aussi peu ne se voit pas, un filet noir au bord, si.
/// Le même que celui de la fenêtre flottante (`pip_fit_ratio`).
pub(in crate::app) const FORMAT_PROCHE: f32 = 0.01;

/// Plus grand rectangle de ce format, centré dans `rect`, sur des pixels entiers (`ppp` par point). Tout `rect` si le format est le
/// même, à l'arrondi près.
pub(in crate::app) fn fit_ratio(rect: egui::Rect, ratio: f32, ppp: f32) -> egui::Rect {
    let rect = rect.round_to_pixels(ppp);
    if ratio <= 0.0 || rect.width() < 1.0 || rect.height() < 1.0 {
        return rect;
    }
    let place = rect.size() * ppp;
    let l = place.x.min(place.y * ratio);
    let image = egui::vec2(l, l / ratio);
    // Un pixel de chaque côté peut venir du seul arrondi de `rect`.
    let ecart = place - image;
    let proche = |ecart: f32, place: f32| ecart <= (FORMAT_PROCHE * place).max(2.0);
    if proche(ecart.x, place.x) && proche(ecart.y, place.y) {
        return rect;
    }
    let coin = rect.min * ppp + ecart / 2.0;
    egui::Rect::from_min_size(coin.round() / ppp, image.round() / ppp)
}

/// Filtre de netteté (masque flou sur l'image agrandie, calculé par la carte graphique) écrit dans le
/// dossier de l'application ; renvoie son chemin.
fn sharpen_shader(level: u8) -> Option<String> {
    let force = [0.0, 0.15, 0.3, 0.5][usize::from(level.min(3))];
    let code = format!(
        "//!HOOK SCALED\n//!BIND HOOKED\n//!DESC Velka : nettete\n\
         vec4 hook() {{\n\
         vec4 c = HOOKED_tex(HOOKED_pos);\n\
         vec4 n = HOOKED_texOff(vec2(0.0, -1.0)) + HOOKED_texOff(vec2(0.0, 1.0)) + HOOKED_texOff(vec2(-1.0, 0.0)) + HOOKED_texOff(vec2(1.0, 0.0));\n\
         vec3 s = c.rgb + {force:.2} * (4.0 * c.rgb - n.rgb);\n\
         return vec4(clamp(s, 0.0, 1.0), c.a);\n\
         }}\n"
    );
    let dir = crate::logging::data_dir().join("shaders");
    let path = dir.join(format!("nettete-{level}.glsl"));
    if std::fs::read_to_string(&path).ok().as_deref() != Some(code.as_str()) {
        std::fs::create_dir_all(&dir).ok()?;
        std::fs::write(&path, &code).ok()?;
    }
    Some(path.to_string_lossy().into_owned())
}

/// Un saut à la fin d'une VOD, ou un rien après (la cible est arrondie au dixième), ne finit jamais : mpv attend une suite qui n'existe
/// pas, sans dire qu'il est au bout. On vise juste avant, et elle se termine d'elle-même.
fn avant_la_fin(secs: f64, duree: Option<f64>) -> f64 {
    const JUSTE_AVANT: f64 = 0.5;
    duree.map_or(secs, |d| secs.min(d - JUSTE_AVANT)).max(0.0)
}

/// Une VOD s'est arrêtée à `position` sur `duree` : où, si ce n'est pas sa fin, et combien de fois de suite. `deja` : sa dernière coupure.
/// Trop souvent au même endroit, ce n'est plus le réseau : la vidéo s'arrête là, la relancer encore ne servirait à rien.
fn coupee_a((position, duree): (f64, f64), deja: Option<(f64, u8)>) -> Option<(f64, u8)> {
    const PRES: f64 = 10.0;
    const ESSAIS: u8 = 3;
    let au_meme = deja.filter(|(d, _)| (d - position).abs() < PRES);
    let fois = au_meme.map_or(1, |(_, n)| n + 1);
    (position + PRES < duree && fois <= ESSAIS).then_some((position, fois))
}

#[cfg(test)]
mod tests {
    use super::{libelle_vitesse, reprendre, VITESSES_VOD};

    #[test]
    fn saut_jamais_apres_la_fin() {
        // 38 481,366 s, arrondi au dixième, tombait 34 ms après la fin.
        for (secs, duree) in [(38_481.366, 38_481.366), (9e9, 12.04), (0.2, 0.3)] {
            let cible: f64 = format!("{:.1}", super::avant_la_fin(secs, Some(duree)))
                .parse()
                .unwrap();
            assert!((0.0..duree).contains(&cible), "{secs} / {duree} : {cible}");
        }
        assert_eq!(super::avant_la_fin(600.0, Some(7200.0)), 600.0);
        assert_eq!(super::avant_la_fin(600.0, None), 600.0);
    }

    #[test]
    fn fin_ou_coupure_d_une_vod() {
        assert_eq!(super::coupee_a((3599.6, 3600.0), None), None, "sa fin");
        let c = super::coupee_a((1200.0, 3600.0), None);
        assert_eq!(c, Some((1200.0, 1)));
        let c = super::coupee_a((1201.0, 3600.0), c);
        let c = super::coupee_a((1202.0, 3600.0), c);
        assert_eq!(c, Some((1202.0, 3)));
        assert_eq!(
            super::coupee_a((1203.0, 3600.0), c),
            None,
            "au même endroit"
        );
        assert_eq!(super::coupee_a((1900.0, 3600.0), c), Some((1900.0, 1)));
    }

    #[test]
    fn libelles_des_vitesses() {
        crate::i18n::set(0);
        let v: Vec<String> = VITESSES_VOD.iter().map(|&x| libelle_vitesse(x)).collect();
        assert_eq!(v, ["0,5×", "0,75×", "1×", "1,25×", "1,5×", "2×"]);
        crate::i18n::set(1);
        assert_eq!(libelle_vitesse(0.75), "0.75×");
        crate::i18n::set(0);
        assert_eq!(
            VITESSES_VOD[2], 1.0,
            "rang par défaut (2) = vitesse normale"
        );
    }

    /// L'image va jusqu'au bord de sa place, sur des pixels entiers, à toutes les tailles et échelles ; un autre format garde ses bandes.
    #[test]
    fn pas_de_filet_autour_de_l_image() {
        use super::fit_ratio;
        use eframe::egui::{self, emath::GuiRounding};
        let (large, ancien) = (16.0 / 9.0, 4.0 / 3.0);
        let pareils = |a: egui::Rect, b: egui::Rect| {
            (a.min - b.min).length() < 0.01 && (a.max - b.max).length() < 0.01
        };
        for ppp in [0.8, 1.0, 1.1, 1.25, 1.5, 2.0] {
            for l in 320..1400 {
                // Une place au format, posée n'importe où, comme dans le lecteur.
                let l = l as f32 / ppp;
                for ratio in [large, ancien, 852.0 / 480.0] {
                    let coin = egui::pos2(80.3, 43.7);
                    let place = egui::Rect::from_min_size(coin, egui::vec2(l, l / large));
                    let entiers = place.round_to_pixels(ppp);
                    let image = fit_ratio(place, ratio, ppp);
                    if ratio != ancien {
                        assert!(pareils(image, entiers), "{l} à {ppp}");
                        continue;
                    }
                    assert!(pareils(image, image.round_to_pixels(ppp)), "{l} à {ppp}");
                    assert!((image.height() - entiers.height()).abs() * ppp < 0.1);
                    let bandes = [
                        image.left() - entiers.left(),
                        entiers.right() - image.right(),
                    ];
                    assert!(bandes[0] > 0.0 && (bandes[0] - bandes[1]).abs() * ppp < 1.6);
                    assert!((image.aspect_ratio() - ancien).abs() < 0.01);
                }
            }
        }
    }

    #[test]
    fn chats_quittes_retrouves_au_retour() {
        let mut gardes: Vec<(String, &str)> = Vec::new();
        // A quitté pour B : B est neuf ; retour sur A : ses messages et son brouillon reviennent.
        let b = reprendre(&mut gardes, Some(("a".into(), "chat de a")), "b", 2, || {
            "neuf"
        });
        assert_eq!(b, "neuf");
        let a = reprendre(&mut gardes, Some(("b".into(), "chat de b")), "a", 2, || {
            "neuf"
        });
        assert_eq!(a, "chat de a");
        assert_eq!(gardes, [("b".to_string(), "chat de b")]);
        // VOD (sans nom) : chat neuf, celui du live attend son retour.
        let mut avec_vod = Vec::new();
        let vod = reprendre(&mut avec_vod, Some(("a".into(), "live a")), "", 2, || "vod");
        assert_eq!(vod, "vod");
        assert_eq!(reprendre(&mut avec_vod, None, "a", 2, || "neuf"), "live a");
        // Au plus 2 gardés : le plus ancien part.
        reprendre(&mut gardes, Some(("a".into(), "a2")), "c", 2, || "neuf");
        reprendre(&mut gardes, Some(("c".into(), "c1")), "d", 2, || "neuf");
        assert_eq!(
            gardes.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>(),
            ["a", "c"]
        );
    }
}
