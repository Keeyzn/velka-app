//! Tâches de chaque image, sans dessin : messages des fils, statuts, chat, compte, mises à jour, raccourcis, fenêtre.
use crate::app::*;

impl VelkaApp {
    /// Appelée par `ui()` à chaque image, avant le dessin. L'ordre des appels compte : ne pas le changer.
    pub(in crate::app) fn tick_all(&mut self, ctx: &egui::Context) {
        crate::smoke::tick(ctx, self.get_proc.as_ref());
        self.poll(ctx);
        self.tick_installation(ctx);
        self.tick_rejeu(ctx);
        self.attendre_image(ctx);
        self.multi_attendre_images(ctx);
        self.multi_suivre_direct();
        self.tick_fin_vod();
        self.tick_tray(ctx);
        self.tick_redemarrage(ctx);
        // Chaîne choisie pour le démarrage : ouverte systématiquement, une seule fois, dès que l'accueil est affiché (ni
        // activation, ni didacticiel). Hors ligne, la page du lecteur affiche son message habituel avec « Réessayer ».
        if !self.startup_ch_done && self.view == View::Home && !self.onboarding_active() {
            self.startup_ch_done = true;
            if let Some(login) = crate::login::normalize(&self.settings.startup_channel) {
                if self.watch.is_none() && self.pending_channel.is_none() {
                    self.start_watch(ctx, login);
                }
            }
        }
        if self.view != View::Settings {
            self.startup_editing = false;
        }
        // Premier lancement après une mise à jour de l'application : on contrôle l'état des composants.
        if !std::mem::replace(&mut self.tools_boot_checked, true) {
            let current = env!("CARGO_PKG_VERSION");
            let version_changed = self.settings.tools_checked_version != current;
            if version_changed {
                self.settings.tools_checked_version = current.to_string();
            }
            if version_changed || self.tools_update_after_check {
                self.start_tools_check(ctx, true);
            }
        }
        {
            // Clic sur la notification d'un live : la fenêtre revient au premier plan et la chaîne s'ouvre.
            if let Some(login) = crate::procs::take_notification_click() {
                self.restore_from_tray(ctx);
                self.start_watch(ctx, login);
            }
            // Changement de page : les lives sont revérifiés tout de suite, pour ne pas ouvrir une chaîne qui vient
            // de finir (au plus une fois toutes les `NAV_RELEVE`).
            // Actualisation manuelle : rien d'automatique, comme avant.
            if std::mem::replace(&mut self.vue_relevee, self.view) != self.view
                && self.settings.refresh_interval().is_some()
            {
                let vieux = |t: Option<Instant>| t.is_some_and(|t| t.elapsed() >= NAV_RELEVE);
                if vieux(self.last_status_req) {
                    self.last_status_req = None;
                }
                if vieux(self.follows_at) {
                    self.follows_at = None;
                }
            }
            // Statuts relevés sur toutes les pages : la barre latérale y montre les lives.
            self.tick_status(ctx);
            self.tick_notify_poll(ctx);
            self.emotes.set_animate(self.settings.chat_animated);
            self.emotes.poll(ctx);
            self.tick_multi_page(ctx);
            self.tick_multi_chat(ctx);
            self.tick_chat_extras(ctx);
            self.tick_autour_du_chat(ctx);
            self.avatars.poll(ctx);
            self.thumbs.poll(ctx);
            self.request_avatars();
            self.tick_suggest(ctx);
            self.tick_jeux(ctx);
            self.tick_injoignable(ctx);
            self.tick_follows(ctx);
            self.tick_identity();
            self.tick_update(ctx);
            self.tick_streamlink(ctx);
            self.run_pending(ctx);
            self.tick_nav(ctx);
            self.handle_shortcuts(ctx);
            self.tick_sleep(ctx);
            self.tick_connection(ctx);
            self.tick_multi_reseau(ctx);
            self.tick_audio_device(ctx);
            self.tick_screenshot(ctx);
            self.tick_screenshot_dir(ctx);
            self.tick_reserve(ctx);
            self.tick_avance(ctx);
        }
        if self.pip {
            self.pip_fit_ratio(ctx);
        }
        self.fit_window_to_screen(ctx);
        self.track_window(ctx);
    }

    /// Appelée par `ui()` à chaque image, après le dessin.
    pub(in crate::app) fn apres_dessin(&mut self, ctx: &egui::Context) {
        // Vidéos non dessinées à cette image (autre page…) : mpv continue d'avancer, pour rester au direct.
        if self.watch.is_some() {
            if let Some(p) = &self.player {
                p.keep_live(ctx);
            }
        }
        self.multi_keep_live(ctx);
        self.update_cursor(ctx);
        let pris = ctx.text_edit_focused() || ctx.dragged_id().is_some();
        ctx.data_mut(|d| d.insert_temp(crate::app::logique::fenetre::id_echap_pris(), pris));
        if !self.fullscreen && !self.pip {
            crate::cadre::redimensionner_aux_bords(ctx);
        }
        self.appliquer_zoom_choisi(ctx);
        crate::polices::ensure(ctx, self.lang_list_shown);
        self.save_settings_if_changed(ctx);
    }

    /// Fermeture demandée par `restart_app`, après `RESTART_SHOW` : le temps de montrer l'attente (`restarting`).
    fn tick_redemarrage(&mut self, ctx: &egui::Context) {
        const RESTART_SHOW: Duration = Duration::from_millis(1400);
        let Some(start) = self.restarting else {
            return;
        };
        ctx.request_repaint();
        if start.elapsed() >= RESTART_SHOW {
            self.quitting = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Fenêtre réduite : eframe n'appelle plus `ui`, seulement `App::logic`, avec l'entrée de la dernière image
    /// affichée (rien ici ne lit le clavier ni la souris). Continuent : messages des fils (chat, relevés), relevé des
    /// favoris et notifications de live, zone de notification, jeton, demandes d'une seconde instance, minuteur de veille,
    /// reprise après une coupure.
    pub(in crate::app) fn tick_fond(&mut self, ctx: &egui::Context) {
        self.poll(ctx);
        self.tick_tray(ctx);
        if let Some(login) = crate::procs::take_notification_click() {
            self.restore_from_tray(ctx);
            self.start_watch(ctx, login);
        }
        self.tick_status(ctx);
        self.tick_notify_poll(ctx);
        self.tick_identity();
        self.run_pending(ctx);
        // Rien à préparer pour une fenêtre réduite : leur mémoire est rendue.
        self.reserve.clear();
        self.avance.vider();
        self.tick_fin_vod();
        // Une seule fenêtre : son contexte OpenGL reste courant même quand elle est cachée.
        self.multi_free_one(ctx);
        // Le son continue : le minuteur doit l'arrêter, et une coupure se rattraper, comme fenêtre ouverte.
        self.tick_sleep(ctx);
        self.tick_connection(ctx);
        self.tick_multi_reseau(ctx);
        // Rien n'est dessiné : la vidéo des lecteurs s'arrête après quelques secondes, le son continue.
        if self.watch.is_some() {
            if let Some(p) = &self.player {
                p.couper_si_cachee(crate::mpv::COUPER_VIDEO_REDUITE);
            }
        }
        for s in &self.multi {
            if let Some(p) = &s.player {
                p.couper_si_cachee(crate::mpv::COUPER_VIDEO_REDUITE);
            }
        }
    }
}
