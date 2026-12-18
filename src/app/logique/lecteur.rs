//! Lecteur : démarrage et arrêt du flux, son, plein écran et picture-in-picture.
use crate::app::*;

impl VelkaApp {
    /// Crée le lecteur au premier besoin (le contexte OpenGL est courant pendant `ui`).
    pub(in crate::app) fn ensure_player(&mut self, ctx: &egui::Context) -> Result<(), String> {
        if self.player.is_some() {
            return Ok(());
        }
        let dll = tools::detect(Tool::Libmpv, &self.settings.libmpv_path).ok_or(
            crate::i18n::tr("libmpv est introuvable. Réinstallez les outils depuis les réglages."),
        )?;
        let get_proc = self
            .get_proc
            .clone()
            .ok_or(crate::i18n::tr("Le rendu OpenGL n'est pas disponible."))?;
        // Journal du lecteur seulement avec `--diag` ; sinon celui d'une session précédente est supprimé.
        let log = crate::logging::mpv_log(crate::cli::current().diag);
        let player = Player::new(
            get_proc,
            ctx,
            &dll,
            log.as_deref(),
            &crate::mpv::default_options(),
        )?;
        player.set_background(crate::ui::theme::BG());
        self.player = Some(player);
        Ok(())
    }

    pub(in crate::app) fn start_watch(&mut self, ctx: &egui::Context, login: String) {
        // Un live ouvert dans le lecteur principal met le multistream de côté : un seul ensemble de lives joue à la fois,
        // et les lives du multistream sont relancés au retour sur sa page. Un live qui jouait dans le multistream passe
        // tel quel au lecteur principal, sans reconnexion.
        let gardee = self.multi_suspend_sauf(Some(&login));
        self.start_token_refresh(ctx);
        // Chaîne déjà connue pour ne pas exister (faute de frappe) : un live en cours (page ou mini-lecteur)
        // continue, seul un message est affiché. Sans live en cours, la page du lecteur affichera l'erreur.
        if self.watch.is_some()
            && matches!(
                self.status_cache.get(&login),
                Some((_, LiveStatus::Missing))
            )
        {
            self.info_toast = Some((
                Instant::now(),
                crate::i18n::tr("Cette chaîne n'existe pas.").to_string(),
            ));
            self.multi_release(gardee.into_iter().collect());
            return;
        }
        // La recherche a servi : le champ ne garde pas le nom saisi quand on revient du lecteur.
        self.input.clear();
        // Même chaîne déjà ouverte (mini-lecteur) : on la rouvre simplement en grand.
        if let Some(w) = &self.watch {
            if w.login == login && !matches!(w.state, WatchState::Error(_)) {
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
        self.chat_epoch += 1;
        let (gen, epoch) = (self.generation, self.chat_epoch);
        self.paused = false;
        self.controls_seen = Instant::now();
        // Nouveau live : le minuteur de veille repart sur « Désactivé » (il ne se garde pas d'un live à l'autre).
        self.settings.sleep_timer = 0;
        self.sleep_deadline = None;
        // L'historique (« Récents ») n'est complété qu'une fois le statut de la chaîne connu (`remember_channel`).
        self.chat = ChatState::new();
        self.chat_reply = None;
        self.chat_extras = None;
        {
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            self.chat_client = Some(ChatClient::start(&login, self.chat_token(), move |ev| {
                let _ = tx.send(Msg::Chat(epoch, ev));
                // Rafraîchissement limité : le chat ne doit jamais ralentir la vidéo.
                ctx.request_repaint_after(Duration::from_millis(50));
            }));
        }
        let mut watch = Watch {
            login: login.clone(),
            state: WatchState::Checking,
            status: None,
            on_break: false,
            image_attendue: None,
            vod: None,
            reprise: None,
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
        std::thread::spawn(move || {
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

    /// Ouvre une VOD (ancien live) dans le lecteur : même lecteur que le direct, sans chat ni requête de statut.
    pub(in crate::app) fn start_vod(
        &mut self,
        ctx: &egui::Context,
        login: String,
        vod: twitch::Vod,
    ) {
        self.multi_suspend();
        if let Some(w) = &self.watch {
            if w.vod.as_ref().is_some_and(|v| v.id == vod.id)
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
        self.generation += 1;
        self.chat_epoch += 1;
        self.paused = false;
        self.controls_seen = Instant::now();
        self.settings.sleep_timer = 0;
        self.sleep_deadline = None;
        self.chat = ChatState::new();
        self.chat_reply = None;
        self.chat_extras = None;
        self.chat_client = None;
        let mut watch = Watch {
            login,
            state: WatchState::Starting,
            status: None,
            on_break: false,
            image_attendue: None,
            vod: Some(vod),
            reprise: None,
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
        if let Err(e) = self.history.save() {
            crate::logging::log(&format!("Historique non enregistré : {e}"));
        }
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
        let pos = self
            .player
            .as_ref()
            .and_then(|p| p.get_property("time-pos"))
            .and_then(|s| s.parse::<f64>().ok());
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
            Stream::start(&exe, &args, move |ev| {
                let _ = tx.send(Msg::Stream(gen, ev));
                ctx.request_repaint();
            })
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
        std::thread::spawn(move || {
            let r = stream::resolve_vod(&exe, &args, &stop);
            // Recherche abandonnée (autre VOD, arrêt) : aucun message.
            if !stop.load(std::sync::atomic::Ordering::Relaxed) {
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
            w.state = state;
        }
    }

    /// Première image du flux : mpv a configuré sa sortie vidéo (ou 10 s écoulées, ou audio seul). Jusque-là, la vue
    /// garde l'écran d'attente de l'état précédent au lieu d'une zone vide. Vidéo rétablie après une coupure (fenêtre
    /// réduite, page quittée) : même écran d'attente jusqu'à sa première image (`Player::image_complete`, 4 s au plus).
    pub(in crate::app) fn attendre_image(&mut self, ctx: &egui::Context) {
        let audio_seul = self.settings.quality == 3;
        let (Some(w), Some(p)) = (&mut self.watch, &self.player) else {
            return;
        };
        if w.image_attendue.is_none() && p.en_reprise() && w.state == WatchState::Playing {
            w.image_attendue = Some((WatchState::Starting, Instant::now()));
        }
        let Some((_, depuis)) = &w.image_attendue else {
            return;
        };
        let delai = Duration::from_secs(if p.en_reprise() { 4 } else { 10 });
        if audio_seul || depuis.elapsed() > delai || p.image_complete() {
            w.image_attendue = None;
            p.fin_reprise();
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
            self.multi_dying.push((old, Instant::now()));
        }
        player.set_background(crate::ui::theme::BG());
        // Seul lecteur rendu : l'attente de l'heure d'affichage (coupée en multistream) revient, valeur par défaut de mpv.
        let _ = player.set_property("video-timing-offset", "0.05");
        self.player = Some(player);
        self.stream = Some(stream);
        self.multi_adopte = Some((slot.id, slot.launch));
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

    pub(in crate::app) fn stop_stream(&mut self) {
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
        // VOD : pas de chat, donc pas d'emotes à télécharger.
        let Some(login) = self
            .watch
            .as_ref()
            .filter(|w| w.vod.is_none())
            .map(|w| w.login.clone())
        else {
            return;
        };
        let req = (self.chat_epoch, emotes, badges);
        if self.extras_req == Some(req) {
            return;
        }
        self.extras_req = Some(req);
        let (tx, ctx, epoch) = (self.tx.clone(), ctx.clone(), self.chat_epoch);
        std::thread::spawn(move || {
            let extras = crate::chat::extra::fetch(&login, emotes, badges);
            crate::logging::log(&format!(
                "Chat : {} emotes externes, {} badges",
                extras.emotes.len(),
                extras.badges.len()
            ));
            let _ = tx.send(Msg::ChatExtras(epoch, extras));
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
        if ecoule < VITE {
            ctx.request_repaint_after(VITE - ecoule);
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
        std::thread::spawn(move || {
            let _ = tx.send(Msg::NetProbe(gen, crate::net::internet_up()));
            ctx.request_repaint();
        });
    }

    /// Minuteur de veille : arrête le live une fois le délai écoulé.
    /// Le décompte du minuteur de veille repart de zéro pour le live en cours (changement de durée, depuis les Réglages
    /// ou le menu du lecteur : même fonction, même réglage `sleep_timer`).
    pub(in crate::app) fn reset_sleep_timer(&mut self) {
        self.sleep_deadline = self
            .watch
            .as_ref()
            .and(self.settings.sleep_after())
            .map(|d| Instant::now() + d);
    }

    pub(in crate::app) fn tick_sleep(&mut self, ctx: &egui::Context) {
        let Some(deadline) = self.sleep_deadline else {
            return;
        };
        if self.watch.is_none() {
            self.sleep_deadline = None;
            return;
        }
        let now = Instant::now();
        if now >= deadline {
            crate::logging::log("Minuteur de veille : lecture arrêtée");
            self.sleep_deadline = None;
            self.stop_watch(ctx);
        } else {
            ctx.request_repaint_after(deadline - now);
        }
    }

    /// Enregistre l'image en cours dans le dossier des captures (par défaut « Images\Velka », touche S).
    pub(in crate::app) fn take_screenshot(&mut self) {
        let playing = self
            .watch
            .as_ref()
            .is_some_and(|w| w.state == WatchState::Playing);
        if self.player.is_none() || !playing {
            return;
        }
        let login = self
            .watch
            .as_ref()
            .map(|w| w.login.clone())
            .unwrap_or_default();
        let dir = self.screenshot_dir();
        let Some(player) = &self.player else {
            return;
        };
        let file = dir.join(format!("{login}_{}.png", crate::procs::local_stamp()));
        let res = std::fs::create_dir_all(&dir)
            .map_err(|e| e.to_string())
            .and_then(|()| {
                player.command(&[
                    "async",
                    "screenshot-to-file",
                    &file.to_string_lossy(),
                    "video",
                ])
            });
        let text = match res {
            Ok(()) => {
                crate::logging::log("Capture d'écran demandée");
                self.shot_check = Some((file, Instant::now()));
                format!(
                    "{} {}",
                    crate::i18n::tr("Capture enregistrée :"),
                    dir.display()
                )
            }
            Err(e) => {
                crate::logging::log(&format!("Capture d'écran impossible : {e}"));
                crate::i18n::tr("Capture impossible.").to_string()
            }
        };
        self.info_toast = Some((Instant::now(), text));
    }

    /// Dossier des captures : celui des Réglages s'il existe et accepte l'écriture, sinon le dossier par défaut (le
    /// réglage est alors vidé, avec un message clair).
    pub(in crate::app) fn screenshot_dir(&mut self) -> PathBuf {
        if self.settings.screenshot_dir.is_empty() {
            return default_screenshot_dir();
        }
        let chosen = PathBuf::from(&self.settings.screenshot_dir);
        if dir_writable(&chosen) {
            return chosen;
        }
        crate::logging::log(&format!(
            "Dossier des captures indisponible : {}",
            chosen.display()
        ));
        self.settings.screenshot_dir.clear();
        self.shot_dir_lost = true;
        self.info_toast = Some((Instant::now(), crate::i18n::tr(SHOT_DIR_LOST).to_string()));
        default_screenshot_dir()
    }

    /// Réglages > Lecture vidéo > Captures d'écran : contrôle du dossier choisi toutes les 2 s tant que la page est visible.
    pub(in crate::app) fn check_screenshot_dir(&mut self, ctx: &egui::Context) {
        if self.settings.screenshot_dir.is_empty() {
            return;
        }
        const EVERY: Duration = Duration::from_secs(2);
        if self.shot_dir_check.elapsed() >= EVERY {
            self.shot_dir_check = Instant::now();
            let _ = self.screenshot_dir();
        }
        ctx.request_repaint_after(EVERY);
    }

    /// Ouvre la fenêtre de choix d'un dossier (fil dédié) ; la réponse est reprise par `tick_screenshot_dir`.
    pub(in crate::app) fn browse_screenshot_dir(&mut self) {
        if self.shot_pick.is_some() {
            return;
        }
        let start = if self.settings.screenshot_dir.is_empty() {
            default_screenshot_dir()
        } else {
            PathBuf::from(&self.settings.screenshot_dir)
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let start = if start.is_dir() {
                Some(start)
            } else {
                start.parent().filter(|p| p.is_dir()).map(PathBuf::from)
            };
            let _ = tx.send(crate::procs::pick_folder(start.as_deref()));
        });
        self.shot_pick = Some(rx);
    }

    /// Reprend le dossier choisi dans la fenêtre : il n'est enregistré que s'il accepte l'écriture.
    pub(in crate::app) fn tick_screenshot_dir(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.shot_pick else {
            return;
        };
        match rx.try_recv() {
            Ok(Some(path)) => {
                self.shot_pick = None;
                if dir_writable(&path) {
                    let same_as_default = path
                        .to_string_lossy()
                        .eq_ignore_ascii_case(&default_screenshot_dir().to_string_lossy());
                    self.settings.screenshot_dir = if same_as_default {
                        String::new()
                    } else {
                        path.to_string_lossy().into_owned()
                    };
                    self.shot_dir_err = false;
                    self.shot_dir_lost = false;
                } else {
                    crate::logging::log(&format!(
                        "Dossier des captures refusé (écriture impossible) : {}",
                        path.display()
                    ));
                    self.shot_dir_err = true;
                }
            }
            Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => self.shot_pick = None,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(200))
            }
        }
    }

    /// La capture est écrite en arrière-plan : si le fichier n'existe toujours pas après 4 s, on le signale.
    pub(in crate::app) fn tick_screenshot(&mut self, ctx: &egui::Context) {
        let Some((file, t0)) = &self.shot_check else {
            return;
        };
        if file.exists() {
            self.shot_check = None;
        } else if t0.elapsed() >= Duration::from_secs(4) {
            crate::logging::log("Capture d'écran : fichier absent");
            self.shot_check = None;
            self.info_toast = Some((
                Instant::now(),
                crate::i18n::tr("Capture impossible.").to_string(),
            ));
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    /// Valeurs du panneau d'infos techniques (libellé, valeur), relues au plus deux fois par seconde.
    pub(in crate::app) fn tech_values(&mut self) -> Vec<(&'static str, String)> {
        if let Some((t0, v)) = &self.tech_cache {
            if t0.elapsed() < Duration::from_millis(500) {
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
            num("demuxer-cache-duration").map_or_else(dash, |s| format!("{} s", dec(s, 1))),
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

    pub(in crate::app) fn stop_watch(&mut self, ctx: &egui::Context) {
        self.leave_immersive(ctx);
        self.generation += 1;
        self.chat_epoch += 1;
        self.stop_stream();
        self.chat_client = None;
        // VOD arrêtée : retour à la page « VOD », sur la chaîne et à la hauteur où elle a été ouverte.
        let vod = self.watch.take().is_some_and(|w| w.vod.is_some());
        self.anim = None;
        if self.view == View::Watch {
            self.view = if vod { View::Vod } else { View::Home };
        }
        if vod {
            self.oublier_vod_lecture();
        }
    }

    pub(in crate::app) fn apply_volume(&self) {
        if let Some(p) = &self.player {
            p.set_volume(self.settings.volume);
        }
    }

    /// Netteté et agrandissement de l'image (Réglages). Tant qu'aucune des deux options n'a été activée,
    /// le lecteur n'est pas modifié (comportement d'origine).
    pub(in crate::app) fn apply_video_options(&mut self) {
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
                p.get_property("scale")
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

    /// Décodage vidéo matériel (Réglages > Lecture vidéo). « Automatique » ne touche à rien : le lecteur garde la valeur
    /// de `mpv::MPV_OPTIONS` (`auto-safe`). « Activé » = `auto` (essaie tous les décodeurs de la carte graphique ; mpv revient seul
    /// au décodage normal s'ils échouent), « Désactivé » = `no`. Appelé avant chaque chargement de flux ; les Réglages
    /// relancent le live en cours quand ce réglage change. Revenir sur « Automatique » restaure la valeur d'origine relue au premier changement.
    pub(in crate::app) fn apply_hwdec(&mut self) {
        let mode = self.settings.hw_decode.min(2);
        if mode == 0 && !self.hwdec_set {
            return;
        }
        let Some(p) = &self.player else {
            return;
        };
        let base = self
            .hwdec_default
            .get_or_insert_with(|| {
                p.get_property("hwdec")
                    .unwrap_or_else(|| "auto-safe".to_string())
            })
            .clone();
        let value = match mode {
            1 => "auto",
            2 => "no",
            _ => base.as_str(),
        };
        match p.set_property("hwdec", value) {
            Ok(()) => self.hwdec_set = mode != 0,
            Err(e) => crate::logging::log(&format!("Décodage matériel : {e}")),
        }
    }

    /// Relit la liste des périphériques de sortie connus de mpv ; `false` si le lecteur n'existe pas ou ne répond pas.
    fn refresh_audio_devices(&mut self) -> bool {
        let Some(list) = self
            .player
            .as_ref()
            .and_then(|p| p.get_property("audio-device-list"))
        else {
            return false;
        };
        self.audio_devices = parse_audio_devices(&list);
        self.audio_dev_check = Instant::now();
        true
    }

    /// Applique le périphérique de sortie choisi (Réglages > Lecture vidéo > Audio). Vide = périphérique par défaut :
    /// rien n'est touché tant que l'utilisateur n'a rien choisi (comportement d'origine), puis `auto` est remis si besoin.
    /// Un périphérique absent de la liste (casque débranché) est abandonné : retour au choix par défaut et message discret.
    pub(in crate::app) fn apply_audio_device(&mut self) {
        if self.settings.audio_device.is_empty() && !self.audio_dev_set {
            return;
        }
        if !self.settings.audio_device.is_empty()
            && self.refresh_audio_devices()
            && !self
                .audio_devices
                .iter()
                .any(|(n, _)| *n == self.settings.audio_device)
        {
            self.settings.audio_device.clear();
            self.audio_dev_lost = true;
            self.info_toast = Some((
                Instant::now(),
                crate::i18n::tr(AUDIO_DEVICE_LOST).to_string(),
            ));
        }
        let Some(p) = &self.player else {
            return;
        };
        let name = if self.settings.audio_device.is_empty() {
            "auto"
        } else {
            self.settings.audio_device.as_str()
        };
        match p.set_property("audio-device", name) {
            Ok(()) => self.audio_dev_set = !self.settings.audio_device.is_empty(),
            Err(e) => crate::logging::log(&format!("Périphérique audio : {e}")),
        }
    }

    /// Surveille la liste des périphériques toutes les 2 s, seulement si un périphérique précis est choisi ou si la page
    /// « Lecture vidéo » des Réglages est ouverte (liste à jour au branchement). Aucun réveil en fond pour le choix par défaut.
    pub(in crate::app) fn tick_audio_device(&mut self, ctx: &egui::Context) {
        let settings_open = self.view == View::Settings
            && self.settings_tab == crate::app::logique::recherche::TAB_PLAYBACK;
        if self.player.is_none() && settings_open && !self.audio_dev_tried {
            // Le lecteur est créé ici pour pouvoir lister les périphériques sans avoir ouvert de live.
            self.audio_dev_tried = true;
            let _ = self.ensure_player(ctx);
        }
        let chosen = !self.settings.audio_device.is_empty();
        if self.player.is_none() || !(chosen || settings_open) {
            return;
        }
        const EVERY: Duration = Duration::from_secs(2);
        if self.audio_dev_check.elapsed() < EVERY {
            ctx.request_repaint_after(EVERY - self.audio_dev_check.elapsed());
            return;
        }
        if !self.refresh_audio_devices() {
            return;
        }
        if chosen
            && !self
                .audio_devices
                .iter()
                .any(|(n, _)| *n == self.settings.audio_device)
        {
            self.apply_audio_device();
        }
        ctx.request_repaint_after(EVERY);
    }

    /// Applique (ou retire) la normalisation du son sur le flux en cours.
    pub(in crate::app) fn apply_audio_filter(&self) {
        if let Some(p) = &self.player {
            if let Err(e) = p.set_property("af", audio_filter(self.settings.normalize_audio)) {
                crate::logging::log(&format!("Filtre audio : {e}"));
            }
        }
    }

    /// Change le volume (molette, flèches) et affiche l'indication sur la vidéo.
    pub(in crate::app) fn change_volume(&mut self, delta: f32) {
        self.volume_acc += delta;
        let whole = self.volume_acc.trunc();
        if whole != 0.0 {
            self.volume_acc -= whole;
            let v = (f32::from(self.settings.volume) + whole)
                .clamp(0.0, f32::from(self.settings.volume_max));
            self.settings.volume = v as u8;
            self.apply_volume();
        }
        self.volume_toast = Some(Instant::now());
    }

    /// VOD ou clip lu jusqu'au bout (`keep-open=yes` : la dernière image reste affichée).
    pub(in crate::app) fn vod_finie(&self) -> bool {
        self.player
            .as_ref()
            .and_then(|p| p.get_property("eof-reached"))
            .as_deref()
            == Some("yes")
    }

    pub(in crate::app) fn toggle_pause(&mut self) {
        // « Lecture » à la fin d'une VOD : elle repart du début.
        if self.paused && self.vod_finie() {
            if let Some(p) = &self.player {
                let _ = p.command(&["seek", "0", "absolute"]);
            }
        }
        self.paused = !self.paused;
        if let Some(p) = &self.player {
            p.set_pause(self.paused);
        }
    }

    pub(in crate::app) fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        if let Some(p) = &self.player {
            let _ = p.set_property("mute", if self.muted { "yes" } else { "no" });
        }
    }

    pub(in crate::app) fn set_fullscreen(&mut self, ctx: &egui::Context, on: bool) {
        if on && self.pip {
            self.exit_pip(ctx);
        }
        if on {
            self.pip_wait = None; // plein écran redemandé pendant l'attente du PiP (macOS) : le PiP est abandonné
        }
        self.fullscreen = on;
        self.geometry_hold = Instant::now() + Duration::from_millis(1200);
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
        crate::procs::set_window_corners(!on);
    }

    pub(in crate::app) fn toggle_pip(&mut self, ctx: &egui::Context) {
        if self.pip {
            self.exit_pip(ctx);
        } else {
            self.enter_pip(ctx);
        }
    }

    pub(in crate::app) fn enter_pip(&mut self, ctx: &egui::Context) {
        self.pip_wait = None;
        // macOS : le plein écran (celui de l'appli comme celui du bouton vert) est un Bureau à part, quitté avec une
        // animation. Réduire la fenêtre pendant celle-ci la laisse dans ce Bureau, sur fond noir, impossible à déplacer :
        // on quitte d'abord le plein écran, et le PiP suit quand la fenêtre a fini de bouger (`tick_pip_wait`).
        if theme::NATIVE_FRAME
            && (self.fullscreen || ctx.input(|i| i.viewport().fullscreen == Some(true)))
        {
            if self.fullscreen {
                self.set_fullscreen(ctx, false);
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            let now = Instant::now();
            self.pip_wait = Some((now, egui::Vec2::ZERO, now));
            ctx.request_repaint();
            return;
        }
        if self.fullscreen {
            self.set_fullscreen(ctx, false);
        }
        let (size, pos, monitor, maximized) = ctx.input(|i| {
            let v = i.viewport();
            (
                v.inner_rect.map(|r| r.size()),
                v.outer_rect.map(|r| r.min),
                v.monitor_size,
                v.maximized.unwrap_or(false),
            )
        });
        self.pip_restore = size.map(|s| (s, pos));
        self.pip_was_maximized = maximized;
        // Taille et position de la dernière fois, si elles sont encore raisonnables pour l'écran actuel.
        let pip_size = self
            .settings
            .pip_size
            .map(|s| egui::vec2(s[0].clamp(320.0, 3840.0), s[1].clamp(180.0, 2160.0)))
            .filter(|s| monitor.is_none_or(|m| s.x < m.x * 0.8 && s.y < m.y * 0.8))
            .unwrap_or(egui::vec2(480.0, 270.0));
        let saved_pos = self
            .settings
            .pip_pos
            .map(|p| egui::pos2(p[0], p[1]))
            .filter(|p| {
                monitor.is_some_and(|m| {
                    p.x > -m.x && p.x <= 2.0 * m.x - 100.0 && p.y > -m.y && p.y <= 2.0 * m.y - 100.0
                })
            });
        self.pip = true;
        // Le réglage « au format de la vidéo » attend que la nouvelle taille soit appliquée (sinon il part de l'ancienne).
        self.pip_fit_at = Instant::now();
        self.geometry_hold = Instant::now() + Duration::from_millis(1200);
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
        // macOS : le cadre natif reste (boutons ronds au-dessus de la vidéo) ; le retirer puis le remettre perdrait le
        // contenu pleine hauteur (voir `theme::window_frame`). Windows : la fenêtre n'a déjà aucune bordure.
        if !theme::NATIVE_FRAME {
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
        }
        self.pip_on_top = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
            egui::WindowLevel::AlwaysOnTop,
        ));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
            320.0, 180.0,
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(pip_size));
        if let Some(p) = saved_pos {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(p));
        } else if let Some(m) = monitor {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                (m.x - pip_size.x - 24.0).max(0.0),
                (m.y - pip_size.y - 64.0).max(0.0),
            )));
        }
    }

    /// Option « Fenêtre PiP au format de la vidéo » : ajuste la hauteur (ou la largeur, au minimum) de la fenêtre au
    /// format du live. Vérifié deux fois par seconde, jamais pendant un déplacement ou un redimensionnement.
    pub(in crate::app) fn pip_fit_ratio(&mut self, ctx: &egui::Context) {
        if !self.settings.pip_fit
            || self.pip_fit_at.elapsed() < Duration::from_millis(500)
            || ctx.input(|i| i.pointer.any_down())
        {
            return;
        }
        self.pip_fit_at = Instant::now();
        let Some(p) = &self.player else { return };
        let num = |name: &str| {
            p.get_property(name)
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| *v > 0.0)
        };
        let (Some(vw), Some(vh)) = (num("dwidth"), num("dheight")) else {
            return;
        };
        let ratio = vw / vh;
        let cur = ctx.content_rect().size();
        if cur.x < 1.0 || cur.y < 1.0 || (cur.x / cur.y - ratio).abs() / ratio < 0.01 {
            return;
        }
        let (mut w, mut h) = (cur.x, cur.x / ratio);
        if h < 180.0 {
            h = 180.0;
            w = h * ratio;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
            w.round(),
            h.round(),
        )));
    }

    /// Lecteur au format de la vidéo : réduit la zone vidéo au format du live, centrée dans la place
    /// disponible (sans bandes autour de l'image). Sans format connu, la zone reste entière.
    pub(in crate::app) fn fit_video_rect(
        &mut self,
        ctx: &egui::Context,
        rect: egui::Rect,
    ) -> egui::Rect {
        let ratio = self.video_ratio(ctx);
        fit_ratio(rect, ratio)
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
                Some((r, t0)) if now - t0 < 0.5 => r,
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

    pub(in crate::app) fn exit_pip(&mut self, ctx: &egui::Context) {
        if !self.pip {
            return;
        }
        self.pip = false;
        // Mémorise la mini-fenêtre telle que l'utilisateur l'a placée.
        let (size, pos) = ctx.input(|i| {
            let v = i.viewport();
            (v.inner_rect.map(|r| r.size()), v.outer_rect.map(|r| r.min))
        });
        // Rien n'est mémorisé si la fenêtre n'a pas changé de taille (le passage en PiP n'a pas eu lieu).
        let unchanged = size
            .zip(self.pip_restore.map(|(s, _)| s))
            .is_some_and(|(a, b)| (a.x - b.x).abs() < 2.0 && (a.y - b.y).abs() < 2.0);
        if let (Some(s), Some(p), false) = (size, pos, unchanged) {
            self.settings.pip_size = Some([s.x.round(), s.y.round()]);
            self.settings.pip_pos = Some([p.x.round(), p.y.round()]);
        }
        self.geometry_hold = Instant::now() + Duration::from_millis(1200);
        apply_on_top(ctx, self.settings.on_top);
        // Taille minimale normale (réduite sur un petit écran) : renvoyée à l'image suivante.
        self.min_size_sent = None;
        if let Some((size, pos)) = self.pip_restore.take() {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            if let Some(p) = pos {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(p));
            }
        }
        if std::mem::take(&mut self.pip_was_maximized) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
    }

    /// macOS : PiP demandé depuis le plein écran. Il est appliqué au moins 1 s après la demande de sortie (durée de
    /// l'animation du système, que winit ne signale pas : il annonce la sortie dès la demande) et quand la taille de la
    /// fenêtre n'a plus bougé depuis 0,3 s ; abandonné si le live est fermé, ou si le plein écran n'est toujours pas
    /// quitté au bout de 4 s.
    pub(in crate::app) fn tick_pip_wait(&mut self, ctx: &egui::Context) {
        const CALME: Duration = Duration::from_millis(300);
        const ANIMATION: Duration = Duration::from_millis(1000);
        let Some((start, last, changed)) = self.pip_wait else {
            return;
        };
        if self.view != View::Watch || self.watch.is_none() || self.pip {
            self.pip_wait = None;
            return;
        }
        let (fullscreen, size) = ctx.input(|i| {
            let v = i.viewport();
            (
                v.fullscreen.unwrap_or(false),
                v.inner_rect.map_or(last, |r| r.size()),
            )
        });
        let now = Instant::now();
        let changed = if (size - last).length() > 0.5 {
            now
        } else {
            changed
        };
        self.pip_wait = Some((start, size, changed));
        if !fullscreen
            && now.duration_since(changed) >= CALME
            && now.duration_since(start) >= ANIMATION
        {
            self.pip_wait = None;
            self.enter_pip(ctx);
        } else if now.duration_since(start) >= Duration::from_secs(4) {
            self.pip_wait = None;
            crate::logging::log(if fullscreen {
                "PiP abandonné : le plein écran n'a pas été quitté"
            } else {
                "PiP appliqué après 4 s d'attente de la fin du plein écran"
            });
            if !fullscreen {
                self.enter_pip(ctx);
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    pub(in crate::app) fn leave_immersive(&mut self, ctx: &egui::Context) {
        if self.fullscreen {
            self.set_fullscreen(ctx, false);
        }
        self.exit_pip(ctx);
    }
}

/// Plus grand rectangle de ce format, centré dans `rect`.
pub(in crate::app) fn fit_ratio(rect: egui::Rect, ratio: f32) -> egui::Rect {
    if ratio <= 0.0 || rect.width() < 1.0 || rect.height() < 1.0 {
        return rect;
    }
    let (mut w, mut h) = (rect.width(), rect.width() / ratio);
    if h > rect.height() {
        h = rect.height();
        w = h * ratio;
    }
    egui::Rect::from_center_size(rect.center(), egui::vec2(w.floor(), h.floor()))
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

/// Texte du message (bulle et Réglages) quand le dossier des captures choisi a disparu.
pub(in crate::app) const SHOT_DIR_LOST: &str =
    "Le dossier des captures n'est plus disponible : retour au dossier par défaut.";

/// Texte affiché quand le dossier choisi dans la fenêtre n'accepte pas l'écriture (il n'est pas retenu).
pub(in crate::app) const SHOT_DIR_REFUSED: &str =
    "Ce dossier n'accepte pas l'écriture : choisissez-en un autre.";

/// Dossier d'origine des captures : « Images\Velka » (à défaut, un dossier « captures » des données de l'application).
pub(in crate::app) fn default_screenshot_dir() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|d| d.picture_dir().map(|p| p.join("Velka")))
        .unwrap_or_else(|| crate::logging::data_dir().join("captures"))
}

/// Vrai si le dossier existe et accepte l'écriture (un petit fichier d'essai est créé puis supprimé).
pub(in crate::app) fn dir_writable(dir: &std::path::Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let probe = dir.join(format!(".velka-ecriture-{}.tmp", std::process::id()));
    let ok = std::fs::write(&probe, b"x").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// Texte du message (bulle et Réglages) quand le périphérique audio choisi a disparu.
pub(in crate::app) const AUDIO_DEVICE_LOST: &str =
    "Le périphérique audio choisi n'est plus disponible : retour au périphérique par défaut.";

/// Périphériques réels (nom mpv, description) d'après la propriété `audio-device-list` (JSON). L'entrée `auto` (choix
/// par défaut de mpv) est écartée : elle correspond à « Périphérique par défaut du système ». JSON illisible : liste vide.
pub(in crate::app) fn parse_audio_devices(json: &str) -> Vec<(String, String)> {
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(json)
    else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|d| {
            let name = d.get("name")?.as_str()?;
            if name.is_empty() || name == "auto" {
                return None;
            }
            let desc = d
                .get("description")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(name);
            Some((name.to_string(), desc.to_string()))
        })
        .collect()
}

/// Avance du cache au-delà de laquelle un live repris après un blocage saute vers le direct, et ce qu'il en garde.
const RETARD_MAX: f64 = 8.0;
const RETARD_GARDE: f64 = 2.0;
/// Sauts au plus par blocage : le cache de mpv se remplit de nouveau tant que Streamlink a du retard en réserve
/// (cache plein à 16 Mio, environ 15 s de 1080p60 ; 30 s de retard en tout après un blocage de 30 s).
const SAUTS_MAX: u8 = 4;

/// Suivi d'un live qui joue : image arrêtée (attente de données) et retour au direct après un blocage. Quand les
/// données reviennent, Streamlink livre d'un coup tout ce qu'il a reçu entre-temps et le live reprenait d'autant en
/// retard sur le direct, jusqu'à la fin (mesuré le 18/12/2026 : 15 s de retard après un flux bloqué 30 s ou 2 min).
#[derive(Default)]
pub(in crate::app) struct SuiviDirect {
    pos: Option<String>,
    at: Option<Instant>,
    /// Heure murale du relevé : elle avance aussi pendant une veille du système ou une appli suspendue.
    vu: Option<std::time::SystemTime>,
    fige: bool,
    /// Image arrêtée hors pause constatée ; reste vrai jusqu'à quelques relevés fluides sans retard ou `SAUTS_MAX`.
    apres_blocage: bool,
    fluides: u8,
    sauts: u8,
}

impl SuiviDirect {
    /// Relevé (au plus une fois par seconde) ; vrai si l'image n'avance plus hors pause. Saute vers le direct après
    /// un blocage si le cache dépasse `RETARD_MAX` (live seulement : une VOD télécharge en avance normalement).
    pub(in crate::app) fn releve(&mut self, p: &Player, en_pause: bool, direct: bool) -> bool {
        if self
            .at
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            return self.fige;
        }
        self.at = Some(Instant::now());
        // Plus de 5 s entre deux relevés (au plus une seconde d'habitude pendant un live) : veille ou appli figée.
        let now = std::time::SystemTime::now();
        let reveil = self
            .vu
            .replace(now)
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|d| d > Duration::from_secs(5));
        let cache = p
            .get_property("demuxer-cache-duration")
            .and_then(|s| s.parse::<f64>().ok());
        if let Some(saut) = self.decide(p.get_property("time-pos"), cache, en_pause, direct, reveil)
        {
            crate::logging::log(&format!(
                "Live repris après un blocage : {saut:.0} s de retard rattrapées"
            ));
            let _ = p.command(&["seek", &format!("{saut:.1}"), "relative"]);
        }
        self.fige
    }

    /// Partie testable de `releve` : saut à faire (secondes), ou rien. `reveil` : long écart depuis le relevé précédent.
    fn decide(
        &mut self,
        pos: Option<String>,
        cache: Option<f64>,
        en_pause: bool,
        direct: bool,
        reveil: bool,
    ) -> Option<f64> {
        if en_pause {
            *self = Self {
                at: self.at,
                vu: self.vu,
                ..Self::default()
            };
            return None;
        }
        self.fige = pos.is_some() && pos == self.pos;
        self.pos = pos;
        if self.fige || reveil {
            self.apres_blocage = true;
            self.fluides = 0;
            self.sauts = 0;
            return None;
        }
        if !self.apres_blocage {
            return None;
        }
        match cache {
            Some(c) if direct && c > RETARD_MAX => {
                self.sauts += 1;
                self.fluides = 0;
                self.apres_blocage = self.sauts < SAUTS_MAX;
                Some(c - RETARD_GARDE)
            }
            _ => {
                // Données revenues sans grand retard : au bout de quelques relevés, plus rien à rattraper.
                self.fluides += 1;
                if self.fluides >= 5 {
                    self.apres_blocage = false;
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{dir_writable, parse_audio_devices, SuiviDirect};

    #[test]
    fn retour_au_direct_apres_un_blocage() {
        let p = |s: &str| Some(s.to_string());
        let mut s = SuiviDirect::default();
        assert_eq!(s.decide(p("10.0"), Some(0.5), false, true, false), None);
        assert_eq!(
            s.decide(p("11.0"), Some(15.0), false, true, false),
            None,
            "sans blocage : rien"
        );
        assert_eq!(s.decide(p("11.0"), Some(0.0), false, true, false), None);
        assert!(s.fige, "image arrêtée hors pause");
        assert_eq!(s.decide(p("11.0"), Some(0.0), false, true, false), None);
        // Données revenues : le cache se remplit, puis saut en gardant 2 s.
        assert_eq!(s.decide(p("11.5"), Some(5.0), false, true, false), None);
        assert!(!s.fige);
        assert_eq!(
            s.decide(p("12.5"), Some(15.5), false, true, false),
            Some(13.5)
        );
        // Streamlink avait encore du retard en réserve : le cache s'est rempli de nouveau.
        assert_eq!(
            s.decide(p("26.5"), Some(14.8), false, true, false),
            Some(12.8)
        );
        assert_eq!(s.decide(p("40.0"), Some(2.5), false, true, false), None);
        for i in 0..5 {
            s.decide(Some(format!("4{i}.5")), Some(2.5), false, true, false);
        }
        assert_eq!(
            s.decide(p("46.0"), Some(9.0), false, true, false),
            None,
            "retard rattrapé : fini"
        );
        // Au plus `SAUTS_MAX` sauts par blocage.
        let mut s = SuiviDirect::default();
        s.decide(p("1.0"), Some(0.0), false, true, false);
        s.decide(p("1.0"), Some(0.0), false, true, false);
        let sauts = (0..10)
            .filter(|i| {
                s.decide(Some(format!("{i}.5")), Some(15.0), false, true, false)
                    .is_some()
            })
            .count();
        assert_eq!(sauts, 4);

        // Pause de l'utilisateur : ni blocage ni saut au retour.
        let mut s = SuiviDirect::default();
        assert_eq!(s.decide(p("10.0"), Some(0.5), false, true, false), None);
        assert_eq!(s.decide(p("10.0"), Some(9.0), true, true, false), None);
        assert_eq!(s.decide(p("10.0"), Some(20.0), true, true, false), None);
        assert!(!s.fige);
        assert_eq!(s.decide(p("11.0"), Some(20.0), false, true, false), None);

        // VOD : blocage vu, jamais de saut.
        let mut s = SuiviDirect::default();
        s.decide(p("5.0"), Some(1.0), false, false, false);
        s.decide(p("5.0"), Some(0.0), false, false, false);
        assert!(s.fige);
        assert_eq!(s.decide(p("6.0"), Some(60.0), false, false, false), None);

        // Rien de chargé (`time-pos` absente) : pas un blocage.
        let mut s = SuiviDirect::default();
        s.decide(None, None, false, true, false);
        assert_eq!(s.decide(None, None, false, true, false), None);
        assert!(!s.fige);

        // Veille du système ou appli figée : l'image avance au réveil, mais le cache déborde (trou de 90 s).
        let mut s = SuiviDirect::default();
        s.decide(p("100.0"), Some(1.0), false, true, false);
        assert_eq!(
            s.decide(p("104.0"), Some(105.5), false, true, true),
            None,
            "le cache se remplit"
        );
        assert_eq!(
            s.decide(p("105.0"), Some(105.5), false, true, false),
            Some(103.5)
        );
    }

    /// `dynaudnorm` retient environ `f × g` ms d'audio avant sa première sortie, et la première image n'apparaît qu'ensuite
    /// (mesuré : `f=250:g=31` = 6 à 7 s de vidéo figée à chaque live). Ce garde-fou empêche d'y revenir sans le voir.
    #[test]
    fn normalisation_audio_sans_attente_au_demarrage() {
        let filtre = crate::app::NORMALIZE_FILTER;
        let valeur = |cle: &str| -> u32 {
            let debut = filtre.find(cle).expect(cle) + cle.len();
            filtre[debut..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .expect(cle)
        };
        let (f, g) = (valeur("f="), valeur(":g="));
        assert!(f * g <= 2000, "retenue d'environ {} ms : {filtre}", f * g);
    }

    #[test]
    fn dossier_des_captures_doit_accepter_l_ecriture() {
        let dir = std::env::temp_dir().join(format!("velka-test-captures-{}", std::process::id()));
        assert!(!dir_writable(&dir), "dossier absent");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(dir_writable(&dir));
        assert!(
            std::fs::read_dir(&dir).unwrap().next().is_none(),
            "le fichier d'essai est supprimé"
        );
        let file = dir.join("fichier.txt");
        std::fs::write(&file, "x").unwrap();
        assert!(!dir_writable(&file), "un fichier n'est pas un dossier");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn liste_des_peripheriques_audio() {
        let json = r#"[{"name":"auto","description":"Autoselect device"},
            {"name":"wasapi/{1}","description":"Haut-parleurs (Realtek)"},
            {"name":"wasapi/{2}","description":""},
            {"description":"sans nom"}]"#;
        let l = parse_audio_devices(json);
        assert_eq!(
            l,
            vec![
                (
                    "wasapi/{1}".to_string(),
                    "Haut-parleurs (Realtek)".to_string()
                ),
                ("wasapi/{2}".to_string(), "wasapi/{2}".to_string())
            ]
        );
        assert!(parse_audio_devices("pas du json").is_empty());
        assert!(parse_audio_devices("{}").is_empty());
        assert!(parse_audio_devices("[]").is_empty());
    }
}
