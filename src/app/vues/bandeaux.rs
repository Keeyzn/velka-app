//! Bandeaux et barres communs à plusieurs écrans : mise à jour, soutien, barre de titre, voile de redémarrage.
use crate::app::*;

impl VelkaApp {
    /// Bandeau de mise à jour (accueil et réglages).
    pub(in crate::app) fn update_banner(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(info) = self.update_info.clone() else {
            return;
        };
        let tr = crate::i18n::tr;
        let mut go = false;
        egui::Frame::new()
            .fill(theme::SURFACE_1())
            .corner_radius(egui::CornerRadius::same(crate::ui::style::R_CARTE))
            .inner_margin(egui::Margin::symmetric(16, 12))
            .show(ui, |ui| {
                // Largeur du contenu seulement (texte et bouton), pas toute la page.
                ui.horizontal(|ui| {
                    if let Some(f) = self.update_progress {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} {:.0} %",
                                tr("Téléchargement de la mise à jour…"),
                                f * 100.0
                            ))
                            .color(theme::TEXT()),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} {}",
                                tr("Nouvelle version disponible :"),
                                info.version
                            ))
                            .color(theme::TEXT()),
                        );
                        let label = if self.update_error.is_some() {
                            tr("Réessayer")
                        } else {
                            tr("Mettre à jour")
                        };
                        go = theme::icon_text_button(
                            ui,
                            theme::BtnKind::Primary,
                            theme::NavIcon::Download,
                            label,
                        )
                        .clicked();
                    }
                });
                if let Some(e) = &self.update_error {
                    ui.label(
                        egui::RichText::new(format!("{} {e}", tr("Mise à jour impossible :")))
                            .font(crate::ui::style::police(
                                crate::ui::style::T_PETIT,
                                crate::ui::style::Graisse::Normal,
                            ))
                            .color(theme::NEGATIVE()),
                    );
                }
            });
        ui.add_space(theme::SP_M);
        if go {
            self.start_update(ctx);
        }
    }
}

impl VelkaApp {
    /// Bandeau de soutien (accueil et multistream), avec le bouton vers la page de don.
    pub(in crate::app) fn support_banner(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if !self.support_visible {
            return;
        }
        let tr = crate::i18n::tr;
        let (mut support, mut later) = (false, false);
        egui::Frame::new()
            .fill(theme::SURFACE_1())
            .corner_radius(egui::CornerRadius::same(crate::ui::style::R_CARTE))
            .inner_margin(egui::Margin::symmetric(16, 12))
            .show(ui, |ui| {
                // Largeur du contenu seulement, comme le bandeau de mise à jour (le texte revient à la ligne si besoin).
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(tr("Velka est gratuit et le restera. Si l'application vous plaît, un petit don aide à la faire vivre."))
                            .color(theme::TEXT()),
                    );
                    support = theme::icon_text_button(ui, theme::BtnKind::Primary, theme::NavIcon::Star, tr("Soutenir le projet")).clicked();
                    later = theme::icon_text_button(ui, theme::BtnKind::Secondary, theme::NavIcon::Close, tr("Plus tard")).clicked();
                });
            });
        ui.add_space(theme::SP_M);
        if support {
            ctx.open_url(egui::OpenUrl::new_tab(soutien::SUPPORT_URL));
        }
        if support || later {
            self.support_visible = false;
        }
    }
}

impl VelkaApp {
    /// Barre de titre intégrée (la fenêtre n'a pas de bordure Windows) : zone de déplacement (double-clic = agrandir
    /// ou restaurer) et boutons Réduire, Agrandir / Restaurer, Fermer en haut à droite, comme ceux de Windows.
    /// `salt` distingue les identifiants quand la barre est aussi dessinée au-dessus de l'overlay des Réglages.
    pub(in crate::app) fn title_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, salt: &str) {
        let tr = crate::i18n::tr;
        crate::ui::composants::barre_de_titre(
            ui,
            ctx,
            salt,
            [tr("Réduire"), tr("Agrandir"), tr("Restaurer"), tr("Fermer")],
        );
    }

    /// Barre de titre posée en haut de la zone restante (toute la largeur, ou à droite de la barre latérale).
    pub(in crate::app) fn title_bar_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Panel::top("title_bar")
            .exact_size(TITLE_BAR_H)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.title_bar(ui, ctx, "bar"));
    }
}

impl VelkaApp {
    /// Redémarrage en cours : voile noir sur toute la fenêtre (clics et clavier bloqués) et barre de chargement blanche
    /// qui tourne en boucle ; la fenêtre se ferme quand `RESTART_SHOW` est écoulé et le processus caché relance l'appli.
    pub(in crate::app) fn restart_overlay(&mut self, ctx: &egui::Context) {
        const RESTART_SHOW: Duration = Duration::from_millis(1400);
        let Some(start) = self.restarting else {
            return;
        };
        let screen = ctx.content_rect();
        let id = egui::Id::unique("restart_overlay");
        ctx.memory_mut(|m| m.set_modal_layer(egui::LayerId::new(egui::Order::Tooltip, id)));
        let k = (start.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0);
        egui::Area::new(id)
            .order(egui::Order::Tooltip)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
                let p = ui.painter();
                p.rect_filled(
                    r,
                    egui::CornerRadius::ZERO,
                    egui::Color32::from_black_alpha((225.0 * k) as u8),
                );
                // Barre indéterminée : un segment blanc traverse la piste en boucle (blanc et non l'accent, noir en Clair
                // et invisible sur le voile).
                let track = egui::Rect::from_center_size(r.center(), egui::vec2(240.0, 6.0));
                p.rect_filled(
                    track,
                    egui::CornerRadius::same(3),
                    egui::Color32::from_white_alpha((36.0 * k) as u8),
                );
                let phase = ((ctx.input(|i| i.time) * 0.9) % 1.0) as f32;
                let seg = track.width() * 0.35;
                let x0 = track.left() - seg + phase * (track.width() + seg);
                let part = egui::Rect::from_min_max(
                    egui::pos2(x0.max(track.left()), track.top()),
                    egui::pos2((x0 + seg).min(track.right()), track.bottom()),
                );
                if part.width() > 0.0 {
                    p.rect_filled(
                        part,
                        egui::CornerRadius::same(3),
                        egui::Color32::WHITE.gamma_multiply(k),
                    );
                }
            });
        ctx.request_repaint();
        if start.elapsed() >= RESTART_SHOW {
            self.quitting = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// Hauteur de la barre de titre intégrée (définie dans `theme.rs`, partagée avec l'outil d'admin).
pub(in crate::app) const TITLE_BAR_H: f32 = theme::TITLE_BAR_H;
