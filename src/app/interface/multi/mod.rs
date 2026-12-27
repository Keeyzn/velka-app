//! Multistream : les lives remplissent la fenêtre, sans menu. Les commandes communes sont dans une barre en bas, celles d'un live sur son
//! image ; tout s'efface quand la souris ne bouge plus. Sans live : une page pour en choisir (`choisir`).
mod barre;
mod choisir;
mod groupes;
mod passage;
mod places;
mod vignettes;

use super::composants::{self as c, Role};
use super::icones::Icone;
use super::style;
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{vec2, Rect, Sense, Ui, Vec2};

/// Le second clic d'un double clic qui vient d'ouvrir les lives ne touche rien pendant ce temps (secondes).
const CLIC_EN_TROP: f64 = 0.4;
/// Au-dessus de Retour. Sur Mac, il reste à la hauteur des boutons de la fenêtre, qui sont à sa gauche.
const HAUT_DE_RETOUR: f32 = if crate::cadre::MACOS {
    style::E4
} else {
    style::E12
};
/// Bande du haut : Retour, et un peu d'air dessous.
const HAUT_DES_LIVES: f32 = HAUT_DE_RETOUR + style::H_BOUTON + style::E4;

/// Une page vient de s'ouvrir : elle n'était pas dessinée à l'image d'avant.
pub(super) fn vient_de_s_ouvrir(ctx: &egui::Context, page: &str) -> bool {
    let cle = egui::Id::unique(("derniere_image_de", page));
    let passe = ctx.cumulative_pass_nr();
    let avant: Option<u64> = ctx.data(|d| d.get_temp(cle));
    ctx.data_mut(|d| d.insert_temp(cle, passe));
    avant.is_none_or(|a| a + 1 < passe)
}

impl VelkaApp {
    /// Les lives, sur toute la fenêtre.
    /// `vives` : les couleurs du live mis en avant, pour la lueur.
    pub(super) fn multi_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        vives: Option<[egui::Color32; 2]>,
    ) {
        // Posé sur des vidéos : toujours en thème noir.
        let _sombre = style::Sombre::entrer();
        let zone = ui.max_rect();
        ui.painter().rect_filled(zone, 0.0, style::palette().fond);
        let places = self.places_du_multistream(zone);
        let (barre, tient) = self.place_de_la_barre(ui, places.barre);
        let ids: Vec<u64> = match self.multi_seul() {
            Some(id) => vec![id],
            None => self.multi.iter().map(|s| s.id).collect(),
        };
        let bouge = self.settings.motion_level() == 0;
        let montre = passage::montrer(ctx, zone, ids, places, bouge);
        let chat = montre.chat;
        let lueur = vives.map(style::Lueur::new);
        if let Some(l) = &lueur {
            // Plus forte autour des lives, quels qu'ils soient : quand le live mis en avant change, seules les couleurs glissent.
            let foyer = montre.lives.iter();
            let foyer = foyer.fold(Rect::NOTHING, |a, (_, r)| a.union(*r));
            ui.painter().add(c::lueur(zone, foyer, l));
        }
        let rien_ne_joue = !self.multi.iter().any(vignettes::joue);
        // Sur le chat, la souris ne commande pas les lives : elle y reste visible.
        let sur_le_chat = |c: Rect| ctx.pointer_hover_pos().is_some_and(|p| c.contains(p));
        let sensible = if chat.is_some_and(sur_le_chat) {
            Rect::NOTHING
        } else {
            zone
        };
        let k = self.commandes_visibles(ctx, sensible, rien_ne_joue, false);
        self.vignettes_ui(
            ui,
            ctx,
            [montre.lives, montre.arrivees],
            barre,
            k,
            tient.live(),
        );

        let bande = zone.with_max_y(self.haut_des_lives(zone) - style::E4);
        if !self.fullscreen {
            super::titre::zone_de_deplacement(ui, ctx, bande, "multistream");
        }
        let k_barre = k * Self::barre_arrivee(ctx, barre, bouge);
        if k_barre > 0.0 {
            ui.scope(|ui| {
                ui.set_opacity(k_barre);
                self.barre_des_lives(ui, ctx, barre, &tient);
            });
        }
        if let Some(r) = chat {
            self.multi_chat_ui(ui, ctx, r, lueur);
        }
        // Les lives commencent dessous : rien n'est caché, sans voile. Chat fermé, ils s'effacent avec le reste ; ouvert, ils restent.
        if !self.fullscreen && (chat.is_some() || k > 0.0) {
            ui.scope(|ui| {
                if chat.is_none() {
                    ui.set_opacity(k);
                }
                self.retour_ui(ui, ctx, zone);
                super::titre::boutons_de_fenetre(ui, ctx, zone, style::palette().texte);
            });
        }
        Self::retenir_le_clic_en_trop(ui, ctx, zone);
    }

    /// La barre change de place avec la disposition : elle réapparaît en fondu là où elle est.
    fn barre_arrivee(ctx: &egui::Context, barre: Rect, bouge: bool) -> f32 {
        const FONDU: f64 = style::OUVERTURE as f64;
        let cle = egui::Id::unique("place_de_la_barre");
        let t = ctx.input(|i| i.time);
        let ecran = ctx.content_rect();
        let avant: Option<(Rect, Rect, f64)> = ctx.data(|d| d.get_temp(cle));
        let depuis = match avant {
            Some((r, _, depuis)) if r == barre => depuis,
            // La fenêtre change de taille, ou s'ouvre : elle suit.
            Some((_, e, _)) if e == ecran && bouge => t,
            _ => t - FONDU,
        };
        ctx.data_mut(|d| d.insert_temp(cle, (barre, ecran, depuis)));
        let k = style::courbe(((t - depuis) / FONDU) as f32);
        if k < 1.0 {
            ctx.request_repaint();
        }
        k
    }

    /// Par-dessus tout, juste après l'ouverture : la barre et les lives arrivent sous le bouton qu'on vient de cliquer.
    fn retenir_le_clic_en_trop(ui: &Ui, ctx: &egui::Context, zone: Rect) {
        let cle = egui::Id::unique("ouverture_des_lives");
        let t = ctx.input(|i| i.time);
        if vient_de_s_ouvrir(ctx, "lives") {
            ctx.data_mut(|d| d.insert_temp(cle, t));
        }
        if t - ctx.data(|d| d.get_temp(cle)).unwrap_or(t) < CLIC_EN_TROP {
            ui.interact(zone, cle, Sense::CLICK | Sense::DRAG);
        }
    }

    /// Retour, dans la bande du haut de la fenêtre : jamais sur un live. En plein écran, celui de la barre et Échap en sortent d'abord.
    fn retour_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, zone: Rect) {
        // Sur Mac, les boutons de la fenêtre sont à gauche. Ailleurs, il est dans le coin : à la même distance des deux bords.
        let x = if crate::cadre::MACOS {
            super::titre::apres_les_boutons_du_mac(ctx) + style::E8
        } else {
            style::E12
        };
        let coin = zone.min + vec2(x, HAUT_DE_RETOUR);
        let r = Rect::from_min_size(coin, Vec2::splat(style::H_BOUTON));
        let id = ui.scope_id().with("retour du multistream");
        if c::bouton_rond_ici(ui, r, id, Role::Image, Icone::Retour, tr("Retour")).clicked() {
            self.go_back(ctx);
        }
    }

    /// Les lives et le chat commencent à la même hauteur, sous Retour et les boutons de la fenêtre.
    fn haut_des_lives(&self, zone: Rect) -> f32 {
        if !self.fullscreen {
            zone.top() + HAUT_DES_LIVES
        } else {
            zone.top() + style::E12
        }
    }

    fn places_du_multistream(&self, zone: Rect) -> places::Places {
        let seul = self.multi_seul().is_some();
        let demande = places::Demande {
            zone,
            haut: self.haut_des_lives(zone),
            bord_a_bord: self.fullscreen,
            n: if seul { 1 } else { self.multi.len() },
            focus: self.settings.multi_focus,
            chat: self
                .multi_chat
                .is_some()
                .then_some(self.settings.chat_width),
        };
        let mut p = demande.places();
        if seul {
            // Regardé seul : tout l'écran, sauf le chat.
            let mut r = zone;
            r.max.x = p.chat.map_or(zone.right(), |c| c.left() - style::E12);
            p.lives = vec![r];
        }
        p
    }

    /// Chat d'un des lives : sa photo est entourée ; une autre l'ouvre à la place.
    fn multi_chat_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        r: Rect,
        lueur: Option<style::Lueur>,
    ) {
        self.panneau_du_chat(ui, ctx, r, false, lueur, |app, ui| {
            Self::entete_du_chat(ui, tr("Chat"));
            let marge = egui::Margin {
                left: style::E4 as i8,
                right: style::E4 as i8,
                top: 0,
                bottom: style::E8 as i8,
            };
            let mut voulu = None;
            egui::Frame::NONE.inner_margin(marge).show(ui, |ui| {
                // Les photos sont alignées sur le titre ; « Suivre le son » est au bout de leur ligne, ou dessous si c'est étroit.
                let logins: Vec<String> = app.multi.iter().map(|s| s.login.clone()).collect();
                let suivre = tr("Suivre le son");
                // Pas d'espace après la dernière : l'interrupteur a déjà le sien.
                let l_photos = style::E4 + logins.len() as f32 * (style::H_BOUTON + style::E4);
                let l_suivre = c::largeur_interrupteur(ui, suivre);
                let ligne = ui.available_width();
                let a_cote = l_photos + l_suivre <= ligne;
                ui.horizontal(|ui| {
                    ui.add_space(style::E8);
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (i, l) in logins.into_iter().enumerate() {
                        if i > 0 {
                            ui.add_space(style::E4);
                        }
                        let choisi = app.multi_chat.as_ref() == Some(&l);
                        if app.photo_a_choisir(ui, &l, choisi).clicked() {
                            voulu = Some(l);
                        }
                    }
                    if a_cote {
                        ui.add_space(ligne - l_photos - l_suivre);
                        app.suivre_le_son_ui(ui, suivre);
                    }
                });
                if !a_cote {
                    ui.add_space(style::E8);
                    app.suivre_le_son_ui(ui, suivre);
                }
            });
            if let Some(l) = voulu {
                app.multi_chat_choisir(ctx, l);
            }
        });
    }

    fn suivre_le_son_ui(&mut self, ui: &mut Ui, nom: &str) {
        let suit = &mut self.settings.multi_chat_son;
        if c::interrupteur(ui, None, nom, *suit).clicked() {
            *suit = !*suit;
        }
    }

    /// Photo ronde d'un live qu'on choisit ; `choisi` : entourée.
    fn photo_a_choisir(&mut self, ui: &mut Ui, login: &str, choisi: bool) -> egui::Response {
        let cote = Vec2::splat(style::H_BOUTON);
        let (r, rep) = ui.allocate_exact_size(cote, Sense::click_and_drag());
        rep.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, true, choisi, login)
        });
        let p = ui.painter();
        let photo = Rect::from_center_size(r.center(), Vec2::splat(style::PHOTO));
        c::photo(p, photo, self.avatars.get(login), login);
        let force = if choisi {
            1.0
        } else {
            c::survol(ui, &rep) / 2.0
        };
        let trait_ = egui::Stroke::new(
            style::TRAIT_FORT,
            style::palette().texte.gamma_multiply(force),
        );
        p.circle_stroke(r.center(), style::H_BOUTON / 2.0 - style::TRAIT, trait_);
        c::anneau(ui, &rep, r, style::R_PILULE, false);
        c::aide(rep, login)
    }
}
