//! Galerie du style « Pilule » (version de développement seulement, `VELKA_APERCU_STYLE=1`) : couleurs, textes,
//! chiffres, icônes et composants, pour juger le socle visuel avant de refaire les écrans.
use crate::app::VelkaApp;
use crate::ui::composants as c;
use crate::ui::icones::{self, Icone};
use crate::ui::style::{self, Graisse};
use eframe::egui::{self, vec2, CornerRadius, RichText, Sense};

fn titre(ui: &mut egui::Ui, texte: &str) {
    ui.add_space(style::espace(6));
    ui.label(
        RichText::new(texte)
            .font(style::police(style::T_TITRE, Graisse::Gras))
            .color(style::palette().texte),
    );
    ui.add_space(style::espace(3));
}

impl VelkaApp {
    pub(in crate::app) fn galerie_ui(&mut self, ui: &mut egui::Ui) {
        let p = style::palette();
        // Deux vraies vignettes si des chaînes suivies ou favorites sont en direct.
        let mut logins = self.live_followed(4);
        logins.extend(self.settings.favorites.iter().cloned());
        let lives = self.live_infos(logins, true);
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.set_max_width(1000.0);
                ui.add_space(style::espace(6));
                ui.label(
                    RichText::new("Velka")
                        .font(style::police(style::T_GRAND, Graisse::Gras))
                        .color(p.texte),
                );

                titre(ui, "Couleurs");
                ui.horizontal(|ui| {
                    for (nom, col) in [
                        ("fond", p.fond),
                        ("surface", p.surface),
                        ("texte", p.texte),
                        ("discret", p.discret),
                        ("trait", p.trait_),
                        ("live", p.live),
                    ] {
                        ui.vertical(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(64.0, 40.0), Sense::hover());
                            ui.painter().rect(
                                r,
                                CornerRadius::same(8),
                                col,
                                egui::Stroke::new(1.0, p.trait_),
                                egui::StrokeKind::Inside,
                            );
                            ui.label(
                                RichText::new(nom)
                                    .font(style::police(style::T_PETIT, Graisse::Normal))
                                    .color(p.discret),
                            );
                        });
                    }
                });

                titre(ui, "Textes");
                for taille in [
                    style::T_GRAND,
                    style::T_TITRE,
                    style::T_TEXTE,
                    style::T_PETIT,
                ] {
                    ui.horizontal(|ui| {
                        for g in [
                            Graisse::Normal,
                            Graisse::Moyen,
                            Graisse::DemiGras,
                            Graisse::Gras,
                        ] {
                            ui.label(
                                RichText::new("Camille joue")
                                    .font(style::police(taille, g))
                                    .color(p.texte),
                            );
                            ui.add_space(style::espace(4));
                        }
                    });
                }
                ui.label(
                    RichText::new("Récents · Réglages · Привет · Xin chào · Γειά")
                        .font(style::police(style::T_TEXTE, Graisse::Normal))
                        .color(p.discret),
                );

                titre(ui, "Chiffres");
                ui.label(
                    RichText::new("3,4 k · 860 · 1080p60 · 2")
                        .font(style::chiffres(style::T_TITRE))
                        .color(p.texte),
                );
                ui.label(
                    RichText::new("3,4 k · 860 · 1080p60 · 2")
                        .font(style::chiffres(style::T_PETIT))
                        .color(p.discret),
                );

                titre(ui, "Icônes");
                for taille in [16.0_f32, 20.0, 48.0] {
                    ui.horizontal(|ui| {
                        for i in icones::TOUTES {
                            let (r, _) = ui.allocate_exact_size(
                                vec2(taille.max(24.0), taille.max(24.0)),
                                Sense::hover(),
                            );
                            icones::dessiner(
                                ui.painter(),
                                egui::Rect::from_center_size(r.center(), vec2(taille, taille)),
                                i,
                                p.texte,
                            );
                            ui.add_space(style::espace(3));
                        }
                    });
                }

                titre(ui, "Boutons et pastilles");
                ui.horizontal(|ui| {
                    c::bouton_principal(ui, crate::i18n::tr("Regarder"));
                    ui.add_space(style::espace(4));
                    for (i, nom) in ["Tous", "Valorant", "Just Chatting", "Minecraft"]
                        .into_iter()
                        .enumerate()
                    {
                        c::pastille(ui, nom, i == 0);
                    }
                    ui.add_space(style::espace(4));
                    for i in [
                        Icone::Reglages,
                        Icone::Volume,
                        Icone::Chat,
                        Icone::PleinEcran,
                    ] {
                        c::bouton_icone(ui, i, crate::i18n::tr("Réglages"), false);
                    }
                });

                titre(ui, "Barre latérale");
                let (zone, _) = ui.allocate_exact_size(vec2(280.0, 420.0), Sense::hover());
                ui.painter()
                    .rect_filled(zone, CornerRadius::same(style::R_CARTE), p.surface);
                let mut barre =
                    ui.new_child(egui::UiBuilder::new().max_rect(zone.shrink(style::espace(3))));
                barre.label(
                    RichText::new("Velka")
                        .font(style::police(style::T_TITRE, Graisse::Gras))
                        .color(p.texte),
                );
                barre.add_space(style::espace(2));
                let mut recherche = barre
                    .data(|d| d.get_temp::<String>(egui::Id::unique("galerie_recherche")))
                    .unwrap_or_default();
                c::champ_recherche(
                    &mut barre,
                    &mut recherche,
                    crate::i18n::tr("Rechercher"),
                    egui::Id::unique("galerie_champ"),
                );
                barre.data_mut(|d| d.insert_temp(egui::Id::unique("galerie_recherche"), recherche));
                barre.add_space(style::espace(2));
                c::ligne_nav(
                    &mut barre,
                    Icone::Maison,
                    crate::i18n::tr("Accueil"),
                    true,
                    None,
                );
                c::ligne_nav(
                    &mut barre,
                    Icone::Grille,
                    crate::i18n::tr("Multistream"),
                    false,
                    Some(2),
                );
                c::ligne_nav(
                    &mut barre,
                    Icone::Reglages,
                    crate::i18n::tr("Réglages"),
                    false,
                    None,
                );
                barre.add_space(style::espace(2));
                for (i, live) in lives.iter().take(3).enumerate() {
                    let (r, _) = barre
                        .allocate_exact_size(vec2(barre.available_width(), 40.0), Sense::hover());
                    let a =
                        egui::Rect::from_min_size(r.left_top() + vec2(8.0, 6.0), vec2(28.0, 28.0));
                    c::avatar(
                        barre.painter(),
                        a,
                        live.avatar,
                        live.login.chars().next().unwrap_or('?'),
                        true,
                        i == 0,
                    );
                    barre.painter().text(
                        a.right_center() + vec2(12.0, -7.0),
                        egui::Align2::LEFT_CENTER,
                        &live.login,
                        style::police(style::T_TEXTE, Graisse::Moyen),
                        p.texte,
                    );
                    barre.painter().text(
                        a.right_center() + vec2(12.0, 9.0),
                        egui::Align2::LEFT_CENTER,
                        &live.game,
                        style::police(style::T_PETIT, Graisse::Normal),
                        p.discret,
                    );
                }

                titre(ui, "Vedette");
                let (bande, _) = ui.allocate_exact_size(
                    vec2(ui.available_width().min(900.0), 220.0),
                    Sense::hover(),
                );
                ui.painter()
                    .rect_filled(bande, CornerRadius::same(style::R_CARTE), p.surface);
                let img = egui::Rect::from_min_max(
                    egui::pos2(bande.center().x, bande.top() + style::espace(2)),
                    bande.right_bottom() - vec2(style::espace(2), style::espace(2)),
                );
                match lives.first().and_then(|l| l.thumb) {
                    Some(t) => c::apercu(ui.painter(), img, t, style::R_IMAGE_VEDETTE),
                    None => {
                        ui.painter().rect_filled(
                            img,
                            CornerRadius::same(style::R_IMAGE_VEDETTE),
                            p.trait_,
                        );
                    }
                }
                let nom = lives.first().map_or("Camille", |l| l.login.as_str());
                ui.painter().text(
                    bande.left_center() + vec2(style::espace(6), -style::espace(6)),
                    egui::Align2::LEFT_CENTER,
                    nom,
                    style::police(style::T_GRAND, Graisse::Gras),
                    p.texte,
                );
                c::ligne_jeu(
                    ui.painter(),
                    bande.left_center() + vec2(style::espace(6), style::espace(1)),
                    img.left(),
                    lives.first().map_or("Valorant", |l| l.game.as_str()),
                    Some(lives.first().map_or(3400, |l| l.viewers)),
                    p.discret,
                );

                titre(ui, "Cartes");
                ui.horizontal(|ui| {
                    if lives.is_empty() {
                        c::carte(
                            ui,
                            264.0,
                            None,
                            None,
                            "Camille",
                            "Classées ce soir",
                            "Valorant",
                            Some(3400),
                        );
                        c::carte(
                            ui,
                            264.0,
                            None,
                            None,
                            "Tom",
                            "On discute",
                            "Just Chatting",
                            Some(1200),
                        );
                    }
                    for l in lives.iter().take(3) {
                        c::carte(
                            ui,
                            264.0,
                            l.thumb,
                            l.avatar,
                            &l.login,
                            &l.title,
                            &l.game,
                            Some(l.viewers),
                        );
                        ui.add_space(style::espace(4));
                    }
                });
                ui.add_space(style::espace(12));
            });
    }
}
