//! Lecteur : la vidéo et ses informations à gauche, le chat à côté. Plein écran et fenêtre flottante (PiP) : la vidéo seule.
mod arret;
mod commandes;
mod infos;
pub(super) mod options;
pub(super) mod video;

use super::chat::{self, Action, Saisie};
use super::composants::{self as c, Role};
use super::icones::Icone;
use super::style::{self, Texte};
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{emath::GuiRounding, pos2, vec2, Rect, Sense, Ui, Vec2};

/// Place du chat : au moins, et sa plus grande part de la page.
const CHAT_MIN: f32 = 240.0;
const CHAT_PART: f32 = 0.35;
/// Chat en plein écran : sa plus grande part de l'écran.
const CHAT_PART_PLEIN: f32 = 0.4;
/// Tiré de tant de points sous son minimum, le chat se ferme.
const CHAT_FERMETURE: f32 = 80.0;
/// Entre la vidéo et le chat : c'est aussi ce qu'on tire pour changer la largeur du chat.
const ECART: f32 = style::E20;
/// En-tête du chat.
const ENTETE: f32 = 48.0;
/// Poignée montrée dans cet écart.
const POIGNEE: Vec2 = vec2(style::E4, 44.0);
/// Espace sous la ligne de la chaîne, jusqu'au bas de la fenêtre.
const SOUS_LES_INFOS: f32 = style::MARGE;
/// La vidéo ne descend pas sous cette hauteur, et ses informations pas sous cette largeur.
const IMAGE_MIN: f32 = 120.0;
const INFOS_MIN: f32 = 320.0;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Page,
    PleinEcran,
    Flottante,
}

/// (vidéo et informations, écart, chat).
fn partage(zone: Rect, chat: f32, a_gauche: bool) -> (Rect, Rect, Rect) {
    if a_gauche {
        let (panneau, reste) = zone.split_left_right_at_x(zone.left() + chat);
        let (ecart, colonne) = reste.split_left_right_at_x(reste.left() + ECART);
        (colonne, ecart, panneau)
    } else {
        let (reste, panneau) = zone.split_left_right_at_x(zone.right() - chat);
        let (colonne, ecart) = reste.split_left_right_at_x(reste.right() - ECART);
        (colonne, ecart, panneau)
    }
}

/// La vidéo à son format, la plus grande possible, et la carte dessous.
fn placer(colonne: Rect, ratio: f32) -> (Rect, Rect) {
    let en_bas = colonne.width().min(INFOS_MIN);
    let largeur = |carte: f32| {
        let h = (colonne.height() - infos::hauteur(carte)).max(IMAGE_MIN);
        colonne.width().min(h * ratio)
    };
    // La hauteur de la carte dépend de sa largeur, qui est celle de la vidéo.
    let l = largeur(largeur(colonne.width()).max(en_bas));
    let image = Rect::from_min_size(
        pos2(colonne.center().x - l / 2.0, colonne.top()),
        vec2(l, l / ratio),
    );
    let l = l.max(en_bas);
    let infos = Rect::from_min_size(
        pos2(colonne.center().x - l / 2.0, image.bottom()),
        vec2(l, infos::hauteur(l)),
    );
    (image, infos)
}

impl VelkaApp {
    /// Le lecteur dans sa page, sous la barre du haut et à droite du menu réduit.
    pub(super) fn lecteur_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        lueur: Option<style::Lueur>,
    ) {
        let page = ui.max_rect();
        // La vidéo et le chat commencent à la même hauteur, sous les boutons de la fenêtre : ils ne sont ni au chat, ni à la vidéo.
        let mut zone = Rect::from_min_max(
            page.min + vec2(style::E20, style::E12),
            page.max - Vec2::splat(style::E12),
        );
        if super::titre::largeur_des_boutons() > 0.0 {
            zone.min.y = page.top() + style::H_PRINCIPAL + style::E4;
        }
        let chat = self.chat_dans_la_page().then(|| {
            let plafond = (zone.width() * CHAT_PART).max(CHAT_MIN);
            let l = self.settings.chat_width.clamp(CHAT_MIN, plafond);
            (partage(zone, l, self.settings.chat_left), plafond)
        });
        if chat.is_none() {
            // Autant d'espace à droite qu'à gauche.
            zone.max.x = page.right() - style::E20;
        }
        let mut colonne = chat.map_or(zone, |((colonne, _, _), _)| colonne);
        // Le panneau du chat descend plus bas : la ligne de la chaîne, elle, ne touche pas le bas de la fenêtre.
        colonne.max.y = page.bottom() - SOUS_LES_INFOS;
        if let Some(raison) = self.raison_de_l_arret() {
            // Ce qui défile va jusqu'au bas de la fenêtre.
            colonne.max.y = page.bottom();
            super::dans(ui, colonne, |ui| {
                self.arret_ui(ui, ctx, &raison);
            });
        } else {
            let (image, infos) = placer(colonne, self.video_ratio(ctx));
            // Sur des pixels entiers : sinon un filet de l'image dépasse des voiles posés dessus.
            let image = image.round_to_pixels(ctx.pixels_per_point());
            self.video_ui(ui, ctx, image, Mode::Page);
            super::dans(ui, infos, |ui| self.infos_ui(ui, ctx, lueur));
        }
        if let Some(((_, ecart, panneau), plafond)) = chat {
            self.tirer_le_chat(ui, zone, ecart, plafond);
            self.chat_du_live(ui, ctx, panneau, false, lueur);
        }
        let encre = style::palette().texte;
        super::titre::boutons_de_fenetre(ui, ctx, page, encre);
    }

    /// Un clip n'a pas de chat ; une rediffusion a le sien, rejoué.
    fn chat_dans_la_page(&self) -> bool {
        let vod = self.watch.as_ref().and_then(|w| w.vod.as_ref());
        self.chat_ouvert_ici() && !vod.is_some_and(|v| v.clip)
    }

    /// Toute la fenêtre : plein écran, avec le chat par-dessus si on l'a choisi, ou fenêtre flottante.
    pub(super) fn lecteur_plein(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let zone = ui.max_rect();
        let mode = if self.pip {
            Mode::Flottante
        } else {
            Mode::PleinEcran
        };
        if let Some(raison) = self.raison_de_l_arret() {
            let marge = if self.pip {
                style::E8
            } else {
                super::titre::HAUTEUR
            };
            super::dans(ui, zone.shrink(marge), |ui| self.arret_ui(ui, ctx, &raison));
            if self.pip {
                self.deplacer_la_fenetre(ui, ctx, zone);
            }
            return;
        }
        self.video_ui(ui, ctx, zone, mode);
        if let Some(r) = self.chat_sur_la_video(zone, mode) {
            self.chat_du_live(ui, ctx, r, true, None);
        }
    }

    /// Place du chat posé sur la vidéo en plein écran, s'il y est.
    fn chat_sur_la_video(&self, zone: Rect, mode: Mode) -> Option<Rect> {
        let clip = |v: &twitch::Vod| v.clip;
        let montre = mode == Mode::PleinEcran
            && self.chat_montre()
            && !self.watch.as_ref()?.vod.as_ref().is_some_and(clip);
        montre.then(|| {
            let r = zone.shrink(style::E16);
            let l = self.settings.chat_width.min(zone.width() * CHAT_PART_PLEIN);
            Rect::from_min_max(pos2(r.right() - l, r.top()), r.max)
        })
    }

    /// Le chat est montré : dans la page, ou sur la vidéo en plein écran (choix à part, coupé au départ).
    pub(in crate::app) fn chat_montre(&self) -> bool {
        self.chat_ouvert_ici() && (!self.fullscreen || self.settings.fullscreen_chat_overlay)
    }

    pub(in crate::app) fn montrer_le_chat(&mut self, on: bool) {
        // Les commandes se montrent, avec le bouton qui fait l'inverse.
        self.controls_seen = Instant::now();
        self.chat_ferme_pour = None;
        if self.fullscreen {
            self.settings.fullscreen_chat_overlay = on;
        }
        if on || !self.fullscreen {
            self.settings.chat_visible = on;
        }
    }

    /// L'écart entre la vidéo et le chat se tire : le chat s'arrête à son minimum, et se ferme si on insiste.
    fn tirer_le_chat(&mut self, ui: &Ui, zone: Rect, ecart: Rect, plafond: f32) {
        let r = ui.interact(ecart, egui::Id::unique("largeur_du_chat"), Sense::DRAG);
        let depart = r.id.with("depart");
        if r.drag_started() {
            ui.data_mut(|d| d.insert_temp(depart, self.settings.chat_width));
        }
        if r.hovered() || r.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            let poignee = Rect::from_center_size(ecart.center(), POIGNEE);
            let gris = style::palette().discret;
            ui.painter().rect_filled(poignee, style::R_PILULE, gris);
        }
        let Some(p) = r.interact_pointer_pos().filter(|_| r.dragged()) else {
            return;
        };
        let voulue = if self.settings.chat_left {
            p.x - zone.left()
        } else {
            zone.right() - p.x
        } - ECART / 2.0;
        if voulue < CHAT_MIN - CHAT_FERMETURE {
            // Fermé en tirant : il se rouvrira à sa largeur d'avant.
            self.settings.chat_visible = false;
            if let Some(l) = ui.data(|d| d.get_temp(depart)) {
                self.settings.chat_width = l;
            }
        } else {
            self.settings.chat_width = voulue.clamp(CHAT_MIN, plafond);
        }
    }

    /// Chat du live dans `r`. `verre` : posé sur la vidéo.
    fn chat_du_live(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        r: Rect,
        verre: bool,
        lueur: Option<style::Lueur>,
    ) {
        self.panneau_du_chat(ui, ctx, r, verre, lueur, |app, ui| {
            let rejoue = app.watch.as_ref().is_some_and(|w| w.vod.is_some());
            let titre = if rejoue {
                tr("Chat rejoué")
            } else {
                tr("Chat")
            };
            Self::entete_du_chat(ui, titre);
        });
    }

    /// Panneau d'un chat : `entete`, raid annoncé, messages et saisie.
    pub(super) fn panneau_du_chat(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        r: Rect,
        verre: bool,
        lueur: Option<style::Lueur>,
        entete: impl FnOnce(&mut Self, &mut Ui),
    ) {
        let _sombre = verre.then(style::Sombre::entrer);
        let pal = style::palette();
        let (surface, fond) = if verre {
            (style::verre(), style::verre_au_pire())
        } else {
            lueur.map_or((pal.cote, pal.cote), |l| l.panneau(pal.cote))
        };
        // Rien ne traverse le panneau : ni clic, ni double-clic vers la vidéo.
        ui.interact(r, ui.scope_id().with("chat"), Sense::CLICK | Sense::DRAG);
        ui.painter().rect_filled(r, style::R_LISTE, surface);
        if style::contraste_eleve() {
            let trait_ = egui::Stroke::new(style::TRAIT, pal.trait_);
            ui.painter()
                .rect_stroke(r, style::R_LISTE, trait_, egui::StrokeKind::Inside);
        }
        let rejoue = self.watch.as_ref().is_some_and(|w| w.vod.is_some());
        let extras = self.chat_extras.clone();
        let options = chat::Options {
            echelle: self.settings.chat_font_scale,
            heures: self.settings.chat_timestamps,
            badges: extras.clone().filter(|_| self.settings.chat_badges),
            extras: extras.filter(|_| self.settings.chat_third_party),
            reserve: self.followers_locked(),
            lecture_seule: rejoue,
            connexion: self.auth_cancel.is_some() && self.auth_code.is_none(),
            code: self.auth_code.as_ref().map(|c| c.user_code.clone()),
            avis: if self.auth_cancel.is_some() && self.auth_code.is_none() {
                Some(tr("Connexion à Twitch…").to_owned())
            } else {
                self.login_notice(ctx).map(|(t, _)| t)
            },
            fond,
            fondu: surface == fond,
        };
        let mut action = None;
        super::dans(ui, r, |ui| {
            entete(self, ui);
            self.punaise(ui, r);
            self.raid_ui(ui, ctx);
            let saisie = Saisie {
                texte: &mut self.chat_input,
                reponse: &mut self.chat_reply,
                en_bas: &mut self.chat_jump,
            };
            action = chat::chat(ui, &self.chat, &mut self.emotes, saisie, &options);
        });
        match action {
            Some(Action::Envoyer(t)) => self.send_chat(&t),
            Some(Action::Connexion) => self.start_login(ctx),
            Some(Action::AnnulerConnexion) => self.cancel_login(),
            Some(Action::OuvrirChaine(l)) => self.start_watch(ctx, l),
            Some(Action::Ignorer(l)) => self.ignorer_pseudo(&l),
            Some(Action::FermerEpingle) => {
                self.chat.epingle_ferme = self.chat.epingle.as_ref().map(|e| e.id.clone());
                self.chat.epingle_deplie = false;
            }
            Some(Action::DeplierEpingle(oui)) => self.chat.epingle_deplie = oui,
            None => {}
        }
    }

    /// Titre du chat. Rien d'autre : il se ferme par le bouton des commandes (`bouton_du_chat`).
    pub(super) fn entete_du_chat(ui: &mut Ui, titre: &str) {
        let taille = vec2(ui.available_width(), ENTETE);
        let (r, _) = ui.allocate_exact_size(taille, Sense::hover());
        let r = r.shrink2(vec2(style::E16, 0.0));
        let encre = style::palette().texte;
        let g = r.left_center();
        c::ligne(ui.painter(), g, titre, Texte::Fort, encre, r.width());
    }

    /// Message épinglé fermé : de quoi le remontrer, au bout de l'en-tête du panneau `r`.
    fn punaise(&mut self, ui: &Ui, r: Rect) {
        let epingle = self.chat.epingle.as_ref().map(|e| &e.id);
        if epingle.is_none() || epingle != self.chat.epingle_ferme.as_ref() {
            return;
        }
        let cote = style::H_BOUTON;
        // Aussi loin du bord droit que du haut.
        let centre = r.right_top() + vec2(-ENTETE / 2.0, ENTETE / 2.0);
        let zone = Rect::from_center_size(centre, Vec2::splat(cote));
        let (id, nom) = (
            ui.scope_id().with("punaise"),
            tr("Afficher le message épinglé"),
        );
        if c::bouton_rond_ici(ui, zone, id, Role::Panneau, Icone::Epingle, nom).clicked() {
            self.chat.epingle_ferme = None;
        }
    }

    /// Raid parti de la chaîne regardée : le suivre, ou fermer.
    fn raid_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let Some((_, nom, _)) = self.chat.raid.clone() else {
            return;
        };
        let (mut suivre, mut fermer) = (false, false);
        egui::Frame::NONE
            .fill(style::survol(1.0))
            .corner_radius(style::R_LIGNE)
            .inner_margin(style::E8)
            .outer_margin(egui::Margin::symmetric(style::E8 as i8, 0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = Vec2::splat(style::E8);
                c::texte(
                    ui,
                    Texte::Fort,
                    &tr("Raid vers {nom}").replace("{nom}", &nom),
                );
                ui.horizontal_wrapped(|ui| {
                    let t = tr("Suivre le raid");
                    suivre = c::bouton(ui, Role::Principal, None, t).clicked();
                    fermer = c::bouton(ui, Role::Discret, None, tr("Fermer")).clicked();
                });
            });
        ui.add_space(style::E8);
        if suivre {
            self.suivre_raid(ctx);
        } else if fermer {
            self.chat.raid = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La vidéo garde son format, tient dans sa colonne avec ses informations dès qu'il y a la place, et le partage avec le
    /// chat ne perd ni ne recouvre rien, des deux côtés.
    #[test]
    fn disposition() {
        for (l, h) in [
            (579.0, 370.0),
            (1108.0, 641.0),
            (1828.0, 1012.0),
            (2468.0, 900.0),
        ] {
            let zone = Rect::from_min_size(pos2(80.0, 56.0), vec2(l, h));
            for a_gauche in [false, true] {
                let (colonne, ecart, chat) = partage(zone, CHAT_MIN, a_gauche);
                assert_eq!(colonne.width() + ecart.width() + chat.width(), l);
                assert!(!colonne.shrink(0.1).intersects(chat));
                for ratio in [16.0 / 9.0, 4.0 / 3.0, 21.0 / 9.0, 9.0 / 16.0] {
                    let (image, infos) = placer(colonne, ratio);
                    assert!((image.width() / image.height() - ratio).abs() < 0.01);
                    assert!(colonne.expand(0.1).contains_rect(image), "{l}×{h}");
                    assert!(colonne.expand(0.1).contains_rect(infos), "{l}×{h}");
                    assert!(infos.top() >= image.bottom());
                }
            }
        }
    }
}
