//! Multistream qui continue pendant qu'on est sur une autre page, dans le menu de gauche : ses chaînes, et un mini-écran avec leurs aperçus,
//! qui y ramène, règle le volume et arrête tout.
use super::barre::H_LIGNE;
use super::composants::{self as c, Role};
use super::icones::{self, Icone};
use super::style::{self, Texte};
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{emath::GuiRounding, pos2, vec2, Rect, Sense, Ui, Vec2};

/// Une chaîne.
const H_CHAINE: f32 = 28.0;
/// Croix et son sur le mini-écran.
const COMMANDE: f32 = 28.0;
/// Le rond du milieu, et la hauteur du mini-écran sous laquelle il toucherait le volume.
const ROND: f32 = style::H_PRINCIPAL;
const AVEC_ROND: f32 = ROND + 2.0 * COMMANDE;
/// Mini-écran au plus bas, dans une petite fenêtre : la croix au-dessus du volume.
const H_MIN: f32 = 2.0 * COMMANDE + 2.0 * style::E4;
const RAYON: u8 = style::R_LIGNE;

/// Hauteur du mini-écran large de `largeur`, et s'il reste la place des noms de `n` chaînes au-dessus, dans un bloc de `reste` au plus.
/// `liste` : la hauteur à laisser dessous aux chaînes en direct ; les noms partent avant elles.
fn hauteur(largeur: f32, n: usize, reste: f32, liste: f32) -> (f32, bool) {
    let entier = (largeur / c::SEIZE_NEUVIEMES).round();
    let libre = reste - 2.0 * style::E8;
    let noms = n as f32 * H_CHAINE + style::E8;
    if libre - liste >= noms + entier {
        (entier, true)
    } else {
        (libre.clamp(H_MIN, entier), false)
    }
}

/// Places des aperçus de `n` lives dans `r`, comme dans la Grille : tous à la même taille, le dernier rang au milieu.
fn places(r: Rect, n: usize) -> Vec<Rect> {
    let colonnes = if n > 1 { 2 } else { 1 };
    let rangs = n.div_ceil(colonnes).max(1);
    let l = (r.width() / colonnes as f32).min(r.height() / rangs as f32 * c::SEIZE_NEUVIEMES);
    let t = vec2(l, l / c::SEIZE_NEUVIEMES);
    let haut = r.center().y - t.y * rangs as f32 / 2.0;
    (0..n)
        .map(|i| {
            let (rang, col) = (i / colonnes, i % colonnes);
            let ici = (n - rang * colonnes).min(colonnes) as f32;
            let x = r.center().x - t.x * ici / 2.0 + t.x * col as f32;
            Rect::from_min_size(pos2(x, haut + t.y * rang as f32), t)
        })
        .collect()
}

impl VelkaApp {
    /// Menu réduit : sous l'icône du multistream, couper le son et tout arrêter.
    pub(super) fn multi_en_fond_reduit(&mut self, ui: &mut Ui) {
        let l = ui.available_width();
        let joue = !self.multi.is_empty();
        let n = if joue { 2.0 } else { 1.0 };
        let (r, _) = ui.allocate_exact_size(vec2(l, n * H_LIGNE), Sense::hover());
        ui.painter()
            .rect_filled(r, style::R_LIGNE, style::palette().puce);
        let mut zone = Rect::from_min_size(r.min, vec2(l, H_LIGNE));
        let id = ui.scope_id().with("multi en fond");
        if joue {
            let muet = self.multi_son_coupe();
            let nom = if muet {
                tr("Réactiver le son")
            } else {
                tr("Couper tous les sons")
            };
            let b = c::son_a_cote(ui, zone, id.with("son"), muet, nom);
            if b.clicked() {
                self.multi_toggle_all_sound();
            }
            zone = zone.translate(vec2(0.0, H_LIGNE));
        }
        let nom = tr("Tout arrêter");
        let b = c::rond_a_cote(ui, zone, id.with("arret"), false, Icone::Fermer, nom);
        if b.clicked() {
            self.multi_stop_all();
        }
    }

    /// Menu ouvert. `reste` : la hauteur qu'il peut prendre, dont `liste` pour les chaînes en direct dessous ; les noms partent d'abord,
    /// puis le mini-écran se tasse.
    pub(super) fn multi_en_fond_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        [reste, liste]: [f32; 2],
    ) {
        let suspendu = self.multi.is_empty();
        // Le nom, si on l'entend, et s'il a un aperçu (hors ligne, c'est un dessin de Twitch).
        let chaines: Vec<(String, bool, bool)> = if suspendu {
            let l = self.multi_saved.iter();
            l.map(|l| (l.clone(), false, true)).collect()
        } else {
            let l = self.multi.iter();
            l.map(|s| {
                let image = s.erreur().is_none();
                (s.login.clone(), self.multi_entendu(s.id), image)
            })
            .collect()
        };
        egui::Frame::NONE
            .fill(style::palette().puce)
            .corner_radius(style::R_LIGNE)
            .inner_margin(style::E8)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let l = ui.available_width();
                let (h, noms) = hauteur(l, chaines.len(), reste, liste);
                if noms {
                    for (login, son, _) in &chaines {
                        self.chaine_en_fond(ui, login, *son);
                    }
                    ui.add_space(style::E8);
                }
                let (r, _) = ui.allocate_exact_size(vec2(l, h), Sense::hover());
                self.mini_ecran(ui, ctx, r, &chaines, suspendu);
            });
    }

    fn chaine_en_fond(&mut self, ui: &mut Ui, login: &str, son: bool) {
        let pal = style::palette();
        let taille = vec2(ui.available_width(), H_CHAINE);
        let (r, rep) = ui.allocate_exact_size(taille, Sense::hover());
        rep.widget_info(|| {
            let etat = if son { tr("son activé") } else { "" };
            egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{login} {etat}"))
        });
        let photo = Rect::from_center_size(
            pos2(r.left() + style::PHOTO_MINI / 2.0, r.center().y),
            Vec2::splat(style::PHOTO_MINI),
        );
        c::photo(ui.painter(), photo, self.avatars.get(login), login);
        let x = photo.right() + style::E10;
        let fin = r.right() - if son { style::E24 } else { 0.0 };
        let g = pos2(x, r.center().y);
        c::ligne(ui.painter(), g, login, Texte::Corps, pal.texte, fin - x);
        if son {
            let i = Rect::from_center_size(
                pos2(r.right() - style::E8, r.center().y),
                Vec2::splat(style::ICONE_PETITE),
            );
            icones::dessiner(ui.painter(), i, Icone::Volume, pal.discret);
        }
    }

    /// Les aperçus des lives. Un clic y ramène ; la croix arrête tout ; en bas, le volume général, dont chaque live prend sa part.
    /// `suspendu` : lives mis de côté, rien ne joue.
    fn mini_ecran(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        r: Rect,
        chaines: &[(String, bool, bool)],
        suspendu: bool,
    ) {
        // Au pixel près, et rien ne dépasse : sinon un filet de l'image reste sous le voile.
        let r = r.round_to_pixels(ctx.pixels_per_point());
        let dedans = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        let id = ui.scope_id().with("mini ecran");
        let revenir = ui.interact(r, id, Sense::click_and_drag());
        let nom = tr("Revenir au Multistream");
        revenir.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, nom));
        let bas = Rect::from_min_max(pos2(r.left(), r.bottom() - COMMANDE - style::E4), r.max);

        ui.painter().rect_filled(r, RAYON, style::FOND_IMAGE);
        for ((login, _, image), place) in chaines.iter().zip(places(r, chaines.len())) {
            self.apercu_en_fond(&dedans, place, login, *image);
        }
        // Plus léger en haut, pour la croix.
        let haut = r.with_max_y(r.center().y);
        let [rien, leger] = [0.0, style::VOILE_BOUTONS].map(style::voile);
        c::degrade(&dedans, haut, leger, rien, false);
        let voile = style::voile(style::VOILE_TEXTE);
        let fondu = bas.with_min_y(bas.top() - style::E24).with_max_y(bas.top());
        c::degrade(&dedans, fondu, rien, voile, false);
        // Un dégradé aussi : un rectangle laisserait un trait clair entre les deux.
        c::degrade(&dedans, bas, voile, voile, false);
        let p = ui.painter();
        c::arrondir(p, r, RAYON, style::palette().puce);
        if r.height() >= AVEC_ROND {
            let k = if revenir.is_pointer_button_down_on() {
                1.0
            } else {
                c::survol(ui, &revenir)
            };
            let [repos, dessus] = [false, true].map(style::fond_sur_image);
            p.circle_filled(r.center(), ROND / 2.0, style::melange(repos, dessus, k));
            let place = Rect::from_center_size(r.center(), Vec2::splat(style::ICONE));
            icones::dessiner(p, place, Icone::Agrandir, style::BLANC);
        }
        c::anneau(ui, &revenir, r, RAYON, true);
        if c::aide(revenir, nom).clicked() {
            self.aller(ctx, View::Multi);
        }

        let croix = Rect::from_min_size(
            pos2(r.right() - style::E4 - COMMANDE, r.top() + style::E4),
            Vec2::splat(COMMANDE),
        );
        let (role, nom) = (Role::Image, tr("Tout arrêter"));
        if c::bouton_rond_ici(ui, croix, id.with("arret"), role, Icone::Fermer, nom).clicked() {
            self.multi_stop_all();
        }
        if !suspendu {
            // À côté du volume, un clic ne quitte pas la page.
            ui.interact(bas, id.with("bas"), Sense::CLICK | Sense::DRAG);
            let rang = bas.with_max_y(bas.top() + COMMANDE);
            let son = Rect::from_min_size(
                pos2(rang.left() + style::E4, rang.top()),
                Vec2::splat(COMMANDE),
            );
            let muet = self.multi_son_coupe();
            let nom = if muet {
                tr("Réactiver le son")
            } else {
                tr("Couper tous les sons")
            };
            let role = Role::ImageVoilee;
            if c::bouton_du_son_ici(ui, son, id.with("son"), role, muet, nom).clicked() {
                self.multi_toggle_all_sound();
            }
            let curseur = rang
                .with_min_x(son.right() + style::E4)
                .with_max_x(rang.right() - style::E8);
            c::rangee(ui, curseur, false, |ui| {
                self.curseur_du_general(ui, [curseur.width(), COMMANDE]);
            });
        } else {
            let g = pos2(bas.left() + style::E12, bas.top() + COMMANDE / 2.0);
            let l = bas.width() - 2.0 * style::E12;
            c::ligne(ui.painter(), g, tr("Pause"), Texte::Second, style::BLANC, l);
        }
    }

    /// Aperçu d'un live, ou la photo de la chaîne tant qu'il n'est pas là.
    fn apercu_en_fond(&mut self, p: &egui::Painter, r: Rect, login: &str, image: bool) {
        let montre = image && self.settings.show_thumbnails;
        let apercu = montre.then(|| self.thumbs.get(login)).flatten();
        if let Some(t) = apercu {
            let uv = c::uv_couvrir(r.size(), 0.5);
            c::image(p, r, t, egui::CornerRadius::ZERO, uv);
            return;
        }
        let photo = Rect::from_center_size(r.center(), Vec2::splat(style::PHOTO_MINI));
        c::photo(p, photo, self.avatars.get(login), login);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Aperçus au format, dans le mini-écran, sans se recouvrir, à toute hauteur.
    #[test]
    fn apercus_a_leur_place() {
        for h in [H_MIN, 80.0, 99.0] {
            let r = Rect::from_min_size(pos2(20.0, 300.0), vec2(176.0, h));
            for n in 1..=crate::config::MULTI_MAX {
                let v = places(r, n);
                assert_eq!(v.len(), n);
                for (i, a) in v.iter().enumerate() {
                    assert!(r.expand(0.1).contains_rect(*a), "{n} {h} {a:?}");
                    assert!((a.width() / a.height() - c::SEIZE_NEUVIEMES).abs() < 0.01);
                    assert!(v[i + 1..].iter().all(|b| !a.shrink(0.1).intersects(*b)));
                }
            }
        }
    }

    /// Le bloc tient dans la hauteur donnée : les noms partent d'abord, puis le mini-écran se tasse.
    #[test]
    fn tient_dans_le_menu() {
        for n in 1..=crate::config::MULTI_MAX {
            for liste in [0.0, 116.0] {
                let mut avant = (0.0, false);
                for reste in (80..600).map(|r| r as f32) {
                    let (h, noms) = hauteur(176.0, n, reste, liste);
                    let pris = h + 2.0 * style::E8;
                    let pris = pris
                        + if noms {
                            n as f32 * H_CHAINE + style::E8
                        } else {
                            0.0
                        };
                    assert!(pris <= reste, "{n} {reste} : {pris}");
                    assert!(
                        !noms || pris + liste <= reste,
                        "{n} {reste} : la liste d'abord"
                    );
                    assert!(h >= avant.0 && noms >= avant.1, "{n} {reste}");
                    avant = (h, noms);
                }
                assert_eq!(avant, (99.0, true));
            }
        }
    }
}
