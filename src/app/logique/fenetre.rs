//! Raccourcis clavier, géométrie de la fenêtre et sauvegarde des réglages.
use crate::app::*;

impl VelkaApp {
    pub(in crate::app) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        // Un overlay modal (Réglages, présentation, redémarrage) garde le clavier : rien n'atteint le lecteur dessous.
        if ctx.memory(|m| m.top_modal_layer().is_some()) {
            return;
        }
        // Multistream : seulement le plein écran (sa touche, et Échap pour en sortir, sauf pendant un glisser). Échap quitte
        // aussi « Remplir la fenêtre » (après le plein écran, s'il y était entré depuis ce mode).
        if self.view == View::Multi && !self.multi.is_empty() && !ctx.egui_wants_keyboard_input() {
            let none = egui::Modifiers::NONE;
            let key = self.shortcut_key("fullscreen");
            let esc_libre = (self.fullscreen || self.multi_fenetre) && self.multi_drag.is_none();
            let (toggle, esc) = ctx.input_mut(|i| {
                (
                    key.is_some_and(|k| i.consume_key(none, k)),
                    esc_libre && i.consume_key(none, egui::Key::Escape),
                )
            });
            if esc && !self.fullscreen {
                self.multi_fenetre = false;
            } else if toggle || esc {
                self.multi_solo = None;
                self.toggle_fullscreen(ctx, !self.fullscreen);
            }
            return;
        }
        if self.view != View::Watch || ctx.egui_wants_keyboard_input() {
            return;
        }
        use egui::{Key, Modifiers};
        let none = Modifiers::NONE;
        let keys: Vec<(&'static str, Option<Key>)> = SHORTCUTS
            .iter()
            .map(|(id, _, _)| (*id, self.shortcut_key(id)))
            .collect();
        // Un menu ouvert (qualité, options du lecteur) garde l'Échap : il se ferme avant que le plein écran ne le soit.
        let menu_open = egui::Popup::is_any_open(ctx);
        let (fired, esc) = ctx.input_mut(|i| {
            let fired: Vec<&'static str> = keys
                .iter()
                .filter(|(_, k)| k.is_some_and(|k| i.consume_key(none, k)))
                .map(|(id, _)| *id)
                .collect();
            (fired, !menu_open && i.consume_key(none, Key::Escape))
        });
        for action in fired {
            match action {
                "pause" => self.toggle_pause(),
                "mute" => self.toggle_mute(),
                "volume_up" => self.change_volume(5.0),
                "volume_down" => self.change_volume(-5.0),
                "fullscreen" => self.toggle_fullscreen(ctx, !self.fullscreen),
                "chat" => self.settings.chat_visible = !self.settings.chat_visible,
                "pip" => self.toggle_pip(ctx),
                "screenshot" => self.take_screenshot(),
                "tech_info" => {
                    self.tech_info = !self.tech_info;
                    self.tech_cache = None;
                }
                _ => {}
            }
        }
        if esc {
            if self.fullscreen {
                self.toggle_fullscreen(ctx, false);
            } else if self.pip {
                self.exit_pip(ctx);
            } else if matches!(
                self.watch.as_ref().map(|w| &w.state),
                Some(WatchState::Error(_))
            ) {
                self.stop_watch(ctx);
            } else {
                self.minimize_watch(ctx, View::Home);
            }
        }
    }

    /// Bords de la fenêtre sans bordure : redimensionnement à la souris (sauf agrandie), et liseré fin quand elle
    /// flotte (Windows 11 dessine en plus ses coins arrondis).
    pub(in crate::app) fn window_edges(&mut self, ctx: &egui::Context) {
        if self.fullscreen || self.pip {
            return;
        }
        theme::window_edges(ctx);
    }

    /// Petit écran : taille minimale réduite pour tenir dans l'écran (`config::min_window_for`), et fenêtre flottante
    /// plus grande que l'écran ramenée à sa taille. Recalculé à chaque image (changement d'écran ou de zoom), appliqué
    /// seulement quand le minimum change : une fenêtre étirée exprès sur deux écrans n'est pas rétrécie en continu.
    /// Hors PiP, qui a sa propre taille minimale.
    pub(in crate::app) fn fit_window_to_screen(&mut self, ctx: &egui::Context) {
        if self.pip {
            return;
        }
        let vp = ctx.input(|i| i.viewport().clone());
        let min = egui::Vec2::from(crate::config::min_window_for(
            vp.monitor_size.map(|m| [m.x, m.y]),
        ));
        if self.min_size_sent == Some(min) {
            return;
        }
        self.min_size_sent = Some(min);
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(min));
        let floating = !self.fullscreen
            && vp.maximized != Some(true)
            && vp.fullscreen != Some(true)
            && vp.minimized != Some(true);
        if let (true, Some(monitor), Some(inner)) = (floating, vp.monitor_size, vp.inner_rect) {
            let fit = inner
                .size()
                .min((monitor - egui::vec2(40.0, 90.0)).max(min));
            if inner.width() > fit.x + 2.0 || inner.height() > fit.y + 2.0 {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(fit));
            }
        }
    }

    /// Mémorise taille, position et état maximisé (hors plein écran et PiP).
    pub(in crate::app) fn track_window(&mut self, ctx: &egui::Context) {
        if self.fullscreen || self.pip || Instant::now() < self.geometry_hold {
            return;
        }
        let vp = ctx.input(|i| i.viewport().clone());
        if vp.minimized == Some(true) {
            return;
        }
        let maximized = vp.maximized.unwrap_or(false);
        let s = &mut self.settings;
        s.window_maximized = maximized;
        if !maximized {
            if let (Some(inner), Some(outer)) = (vp.inner_rect, vp.outer_rect) {
                // Points d'écran réels (ceux qu'on repasse à l'ouverture) : les points d'egui sont divisés par le zoom de
                // l'interface, la fenêtre rétrécissait et glissait à chaque lancement.
                let zoom = ctx.zoom_factor();
                let size = [
                    (inner.width() * zoom).round(),
                    (inner.height() * zoom).round(),
                ];
                let pos = [(outer.min.x * zoom).round(), (outer.min.y * zoom).round()];
                if s.window_size != Some(size) {
                    s.window_size = Some(size);
                }
                if s.window_pos != Some(pos) {
                    s.window_pos = Some(pos);
                }
                s.window_ppp = vp.native_pixels_per_point.unwrap_or(1.0);
            }
        }
    }

    /// Option « Réduire dans la zone de notification à la fermeture » : icône permanente, menu de l'icône, et la croix
    /// de fermeture qui cache la fenêtre au lieu de quitter. Sans l'option, rien de tout cela n'existe.
    pub(in crate::app) fn tick_tray(&mut self, ctx: &egui::Context) {
        let tr = crate::i18n::tr;
        let want = self.settings.close_to_tray;
        if want && (!self.tray_on || self.tray_lang != self.settings.language) {
            crate::procs::tray_enable(tr("Ouvrir Velka"), tr("Quitter"));
            self.tray_on = true;
            self.tray_lang = self.settings.language;
        } else if !want && self.tray_on {
            crate::procs::tray_disable();
            self.tray_on = false;
            if self.hidden_in_tray.is_some() {
                self.restore_from_tray(ctx);
            }
        }
        // Fenêtre réaffichée par un autre moyen (seconde instance lancée) : on n'est plus cachés.
        if self
            .hidden_in_tray
            .is_some_and(|t| t.elapsed() > Duration::from_secs(1))
            && crate::procs::own_window_visible()
        {
            self.hidden_in_tray = None;
        }
        match crate::procs::take_tray_command() {
            crate::procs::TRAY_OPEN => self.restore_from_tray(ctx),
            crate::procs::TRAY_QUIT => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            _ => {}
        }
        if self.tray_on && !self.quitting && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_in_tray(ctx);
        }
    }

    /// Cache la fenêtre dans la zone de notification : le live est coupé, l'application reste active (notifications).
    fn hide_in_tray(&mut self, ctx: &egui::Context) {
        if self.watch.is_some() {
            self.stop_watch(ctx);
        }
        self.multi_suspend();
        self.player = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        self.hidden_in_tray = Some(Instant::now());
        crate::logging::log("Fenêtre cachée dans la zone de notification");
        // Première fois seulement : on explique où l'application est passée.
        if !self.settings.tray_hint_shown {
            self.settings.tray_hint_shown = true;
            crate::procs::notify(
                "Velka",
                crate::i18n::tr("Velka reste actif dans la zone de notification. Clic droit sur l'icône pour quitter."),
                "",
            );
        }
    }

    /// Réaffiche la fenêtre (icône de la zone de notification, clic sur une notification de live).
    pub(in crate::app) fn restore_from_tray(&mut self, ctx: &egui::Context) {
        self.hidden_in_tray = None;
        crate::procs::show_own_window();
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    /// Réglages à écrire sur le disque : les options de la ligne de commande, tant que
    /// l'utilisateur ne les a pas changées lui-même, ne sont pas mémorisées.
    pub(in crate::app) fn persistable(&self) -> Settings {
        let mut s = self.settings.clone();
        if let Some((before, after)) = &self.cli_guard {
            macro_rules! guard {
                ($($f:ident),*) => { $( if s.$f == after.$f { s.$f = before.$f.clone(); } )* };
            }
            guard!(
                volume,
                quality,
                on_top,
                chat_left,
                chat_visible,
                low_latency
            );
        }
        s
    }

    /// Enregistre les réglages modifiés (sans écrire à chaque image pendant un glissement).
    pub(in crate::app) fn save_settings_if_changed(&mut self, ctx: &egui::Context) {
        if crate::app::apercu_outils() {
            return; // aperçu : aucun réglage écrit
        }
        if self.settings.on_top != self.saved_settings.on_top {
            apply_on_top(ctx, self.settings.on_top);
        }
        if save_due(
            self.settings != self.saved_settings,
            self.save_failed,
            self.last_save.elapsed(),
        ) && !ctx.input(|i| i.pointer.any_down())
        {
            self.last_save = Instant::now();
            match self.persistable().save() {
                Ok(()) => {
                    self.saved_settings = self.settings.clone();
                    self.save_failed = false;
                }
                Err(e) => {
                    if !self.save_failed {
                        crate::logging::log(&format!("Réglages non enregistrés : {e}"));
                    }
                    self.save_failed = true;
                    self.saved_settings = self.settings.clone(); // inutile de réessayer à chaque image
                }
            }
        }
    }
}

/// Enregistrement des réglages à faire : changement à enregistrer (au plus toutes les 800 ms), ou nouvel essai toutes
/// les 30 s après un échec (disque momentanément inaccessible), sans quoi le changement attendrait la fermeture.
fn save_due(changed: bool, failed: bool, since_last: Duration) -> bool {
    (changed && since_last > Duration::from_millis(800))
        || (failed && since_last > Duration::from_secs(30))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enregistrement_reessaye_apres_un_echec() {
        let ms = Duration::from_millis;
        assert!(save_due(true, false, ms(900)));
        assert!(!save_due(true, false, ms(500)), "au plus toutes les 800 ms");
        assert!(!save_due(false, false, ms(60_000)), "rien à enregistrer");
        assert!(
            !save_due(false, true, ms(10_000)),
            "pas de nouvel essai à chaque image"
        );
        assert!(
            save_due(false, true, ms(31_000)),
            "nouvel essai après un échec"
        );
    }
}
