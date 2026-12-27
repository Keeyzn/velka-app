//! Raccourcis clavier, géométrie de la fenêtre et sauvegarde des réglages.
use crate::app::*;
use crate::i18n::tr;

/// À la fin de l'image d'avant, un champ de texte avait le focus, ou un glisser était en cours : Échap est pour eux.
pub(in crate::app) fn id_echap_pris() -> egui::Id {
    egui::Id::unique("echap_pris")
}

/// Touches d'un bouton ou d'un curseur atteint au clavier : appuyer dessus, le régler, passer au suivant.
fn touche_du_focus(k: egui::Key) -> bool {
    use egui::Key::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Enter, Space, Tab};
    matches!(
        k,
        Space | Enter | Tab | ArrowUp | ArrowDown | ArrowLeft | ArrowRight
    )
}

impl VelkaApp {
    /// Touche d'une action ; aucune si elle sert d'abord à l'élément qui a le focus du clavier.
    fn touche_libre(&self, ctx: &egui::Context, action: &str) -> Option<egui::Key> {
        let focus = ctx.memory(|m| m.focused().is_some());
        self.shortcut_key(action)
            .filter(|k| !focus || !touche_du_focus(*k))
    }

    pub(in crate::app) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        // Un overlay modal (Réglages, présentation, redémarrage) garde le clavier : rien n'atteint le lecteur dessous.
        if ctx.memory(|m| m.top_modal_layer().is_some()) {
            return;
        }
        // Un menu ouvert (qualité, options du lecteur) garde l'Échap : il se ferme avant que le plein écran ne le soit.
        // Un champ de texte aussi (recherche, chat) : egui lui a déjà retiré le focus, d'où la mémoire de l'image d'avant.
        let echap_pris = egui::Popup::is_any_open(ctx)
            || ctx.data(|d| d.get_temp(id_echap_pris())).unwrap_or(false);
        // Multistream : le plein écran (sa touche, et Échap pour en sortir) et la touche du chat (son panneau).
        if self.view == View::Multi
            && !self.multi_choix
            && !self.multi.is_empty()
            && !ctx.text_edit_focused()
        {
            let none = egui::Modifiers::NONE;
            let [plein, chat, muet, monter, baisser] =
                ["fullscreen", "chat", "mute", "volume_up", "volume_down"]
                    .map(|a| self.touche_libre(ctx, a));
            let (toggle, esc, chat, muet, cran) = ctx.input_mut(|i| {
                let mut appui = |k: Option<egui::Key>| k.is_some_and(|k| i.consume_key(none, k));
                let (toggle, chat, muet) = (appui(plein), appui(chat), appui(muet));
                let cran = i16::from(appui(monter)) - i16::from(appui(baisser));
                let esc = !echap_pris && i.consume_key(none, egui::Key::Escape);
                (toggle, esc, chat, muet, cran)
            });
            if muet {
                self.basculer_le_son_du_multistream();
            }
            if cran != 0 {
                self.multi_changer_le_volume(cran * 5);
            }
            if esc && !self.fullscreen {
                self.go_back(ctx);
                return;
            }
            if chat {
                self.settings.multi_chat = !self.settings.multi_chat;
            }
            if toggle || esc {
                self.multi_solo = None;
                self.set_fullscreen(ctx, !self.fullscreen);
            }
            return;
        }
        if ctx.text_edit_focused() {
            return;
        }
        if self.view != View::Watch {
            return self.raccourcis_hors_du_lecteur(ctx, echap_pris);
        }
        use egui::{Key, Modifiers};
        let none = Modifiers::NONE;
        let keys: Vec<(&'static str, Option<Key>)> = SHORTCUTS
            .iter()
            .map(|(id, _, _)| (*id, self.touche_libre(ctx, id)))
            .collect();
        let (fired, esc) = ctx.input_mut(|i| {
            let fired: Vec<&'static str> = keys
                .iter()
                .filter(|(_, k)| k.is_some_and(|k| i.consume_key(none, k)))
                .map(|(id, _)| *id)
                .collect();
            (fired, !echap_pris && i.consume_key(none, Key::Escape))
        });
        for action in fired {
            match action {
                "pause" => self.toggle_pause(),
                "mute" => {
                    self.toggle_mute();
                    self.volume_toast = Some(Instant::now());
                }
                "volume_up" => self.change_volume(5.0),
                "volume_down" => self.change_volume(-5.0),
                "fullscreen" => self.set_fullscreen(ctx, !self.fullscreen),
                "chat" => self.montrer_le_chat(!self.chat_montre()),
                "pip" => self.toggle_pip(ctx),
                "screenshot" => self.take_screenshot(),
                "tech_info" => {
                    self.tech_info = !self.tech_info;
                    self.tech_cache = None;
                }
                _ => {}
            }
        }
        if esc && !self.sortir_du_plein(ctx) {
            self.go_back(ctx);
        }
    }

    fn basculer_le_son_du_multistream(&mut self) {
        self.multi_toggle_all_sound();
        self.dire(if self.multi_audio.is_empty() {
            tr("Son coupé")
        } else {
            tr("Son rétabli")
        });
    }

    /// La touche du son, hors du lecteur et sous les Réglages : le live ouvert, sinon le multistream.
    pub(in crate::app) fn couper_ce_qui_joue(&mut self) {
        if self.watch.is_some() {
            self.toggle_mute();
            self.volume_toast = Some(Instant::now());
        } else if !self.multi.is_empty() {
            self.basculer_le_son_du_multistream();
        }
    }

    /// Sur les autres pages : couper le son de ce qui joue (mini-lecteur, ou multistream resté en fond), et Échap pour sortir d'une
    /// catégorie, des VOD d'une chaîne qu'on est venu voir, ou des Réglages.
    fn raccourcis_hors_du_lecteur(&mut self, ctx: &egui::Context, echap_pris: bool) {
        let muet = self.touche_libre(ctx, "mute");
        let (muet, esc) = ctx.input_mut(|i| {
            let mut appui = |k| i.consume_key(egui::Modifiers::NONE, k);
            let categorie = self.view == View::Parcourir && self.parcourir.categorie.is_some();
            let visite = self.view == View::Vod && self.vod_visite.is_some();
            let a_quitter = categorie || visite || self.view == View::Settings;
            (
                muet.is_some_and(&mut appui),
                a_quitter && !echap_pris && appui(egui::Key::Escape),
            )
        });
        if muet {
            self.couper_ce_qui_joue();
        }
        if esc {
            self.go_back(ctx);
        }
    }

    /// Zoom au clavier (Ctrl + / Ctrl − / Ctrl 0), géré ici et non par egui, qui l'applique en fin d'image : aux bornes 80 %
    /// et 150 %, une image à 160 % ou 70 % s'affichait avant le retour. Ctrl 0 : taille par défaut (`DEFAULT_UI_ZOOM`) ;
    /// sur un clavier AZERTY, la touche 0 donne « à » sans Maj, la touche physique est donc lue aussi.
    pub(in crate::app) fn tick_zoom(&mut self, ctx: &egui::Context) {
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let (zoom_in, zoom_out, reset_zoom) = ctx.input_mut(|i| {
            use egui::{Key, KeyboardShortcut as Sc, Modifiers as M};
            let zin = i.consume_shortcut(&Sc::new(M::COMMAND, Key::Plus))
                | i.consume_shortcut(&Sc::new(M::COMMAND, Key::Equals));
            let zout = i.consume_shortcut(&Sc::new(M::COMMAND, Key::Minus));
            let reset = i.consume_shortcut(&Sc::new(M::COMMAND, Key::Num0))
                | i.events.iter().any(|e| {
                    matches!(e, egui::Event::Key { physical_key: Some(Key::Num0), pressed: true, modifiers, .. } if modifiers.command)
                });
            (zin, zout, reset)
        });
        let current = ctx.zoom_factor();
        let target = if reset_zoom {
            crate::config::DEFAULT_UI_ZOOM
        } else if zoom_in {
            ((current + 0.1).clamp(0.8, 1.5) * 10.0).round() / 10.0
        } else if zoom_out {
            ((current - 0.1).clamp(0.8, 1.5) * 10.0).round() / 10.0
        } else {
            return;
        };
        ctx.set_zoom_factor(target);
        self.settings.ui_zoom = target;
        self.zoom_applied = target;
    }

    /// Taille choisie dans les Réglages : appliquée au relâchement du curseur (au clavier : tout de suite).
    pub(in crate::app) fn appliquer_zoom_choisi(&mut self, ctx: &egui::Context) {
        if (self.settings.ui_zoom - self.zoom_applied).abs() > 0.001
            && !ctx.input(|i| i.pointer.any_down())
        {
            ctx.set_zoom_factor(self.settings.ui_zoom);
            self.zoom_applied = self.settings.ui_zoom;
        }
    }

    /// Petit écran : taille minimale réduite pour tenir dans l'écran (`config::min_window_for`), et fenêtre flottante
    /// plus grande que l'écran ramenée à sa taille. Recalculé à chaque image (changement d'écran ou de zoom), appliqué
    /// seulement quand le minimum change : une fenêtre étirée exprès sur deux écrans n'est pas rétrécie en continu.
    /// Hors PiP, qui a sa propre taille minimale.
    pub(in crate::app) fn fit_window_to_screen(&mut self, ctx: &egui::Context) {
        // Le zoom de l'interface compte à partir de la deuxième image : calculée à la première, la taille était appliquée agrandie
        // d'autant (à 110 %, une fenêtre trop grande dépassait encore l'écran de 127 points sur un MacBook Air).
        if self.pip || ctx.cumulative_pass_nr() == 0 {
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
        self.reserve.clear();
        self.avance.vider();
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
        sans_la_ligne_de_commande(&self.settings, self.cli_guard.as_ref())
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
            crate::config::ecriture_ratee(),
            self.last_save.elapsed(),
        ) && !ctx.input(|i| i.pointer.any_down())
        {
            self.last_save = Instant::now();
            self.persistable().enregistrer();
            self.saved_settings = self.settings.clone();
        }
    }
}

/// Partie testable de `persistable`. `garde` : réglages avant et après la dernière ligne de commande.
fn sans_la_ligne_de_commande(actuels: &Settings, garde: Option<&(Settings, Settings)>) -> Settings {
    let mut s = actuels.clone();
    if let Some((before, after)) = garde {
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

/// Enregistrement des réglages à faire : changement à enregistrer (au plus toutes les 800 ms), ou nouvel essai toutes
/// les 30 s après un échec (disque momentanément inaccessible), sans quoi le changement attendrait la fermeture.
fn save_due(changed: bool, failed: bool, since_last: Duration) -> bool {
    (changed && since_last > Duration::from_millis(800))
        || (failed && since_last > Duration::from_secs(30))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Velka relancé alors qu'il est ouvert : ce qui a été réglé depuis le démarrage reste, les options de la ligne de commande non.
    #[test]
    fn seconde_ouverture_sans_perte() {
        use crate::cli::Cli;
        let ouvrir = |s: &mut Settings, g: Option<(Settings, Settings)>, cli: &Cli| {
            let avant = sans_la_ligne_de_commande(s, g.as_ref());
            cli.apply(s);
            Some((avant, s.clone()))
        };
        let mut s = Settings {
            volume: 30,
            quality: 0,
            ..Settings::default()
        };
        let garde = ouvrir(&mut s, None, &Cli::default());
        (s.volume, s.quality) = (60, 1);
        let garde = ouvrir(&mut s, garde, &Cli::default());
        let e = sans_la_ligne_de_commande(&s, garde.as_ref());
        assert_eq!((e.volume, e.quality), (60, 1), "réglés à la main : gardés");
        let fort = Cli {
            volume: Some(80),
            ..Cli::default()
        };
        let garde = ouvrir(&mut s, garde, &fort);
        assert_eq!(s.volume, 80);
        let e = sans_la_ligne_de_commande(&s, garde.as_ref());
        assert_eq!((e.volume, e.quality), (60, 1), "--volume : pas mémorisé");
        let garde = ouvrir(&mut s, garde, &Cli::default());
        assert_eq!(sans_la_ligne_de_commande(&s, garde.as_ref()).volume, 60);
    }

    /// Avec le focus du clavier sur un bouton, F, M et C commandent toujours le lecteur ; Espace appuie sur le bouton.
    #[test]
    fn touches_laissees_au_focus() {
        let gardees = |a: &str| {
            let (_, _, k) = SHORTCUTS.iter().find(|(id, _, _)| *id == a).unwrap();
            touche_du_focus(*k)
        };
        for a in [
            "mute",
            "fullscreen",
            "chat",
            "pip",
            "screenshot",
            "tech_info",
        ] {
            assert!(!gardees(a), "{a}");
        }
        assert!(gardees("pause") && gardees("volume_up") && gardees("volume_down"));
    }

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
