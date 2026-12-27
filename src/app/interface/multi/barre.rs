//! La barre du multistream : les lives, en ajouter un, le son, la disposition, le chat, le plein écran, et le reste dans un menu.
use crate::app::interface::composants::{self as c, Role};
use crate::app::interface::icones::Icone;
use crate::app::interface::lecteur::options::menu_et_qualites;
use crate::app::interface::recherche;
use crate::app::interface::style::{self, Texte};
use crate::app::logique::multi::MULTI_MAX;
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{pos2, vec2, Rect, Sense, Ui};

const BOUTON: f32 = style::H_BOUTON;
/// Autour des boutons : la barre reste parallèle à leurs bords ronds.
const BORD: f32 = style::E8;
const VOLUME: f32 = 84.0;
const PAS_VOLUME: f32 = 0.05;
/// Nom du live regardé seul, au plus.
const NOM: f32 = 200.0;
/// Trait entre deux groupes de commandes, avec son espace.
const SEPARATION: f32 = style::E8 + style::TRAIT;
/// Entre la barre et le bas de la fenêtre.
const DESSOUS: f32 = style::E20;
const LARGEUR_MENU: f32 = 300.0;
/// Hauteur prise en bas de la fenêtre, avec un peu d'air au-dessus.
pub(super) const PLACE: f32 = DESSOUS + BOUTON + 2.0 * BORD + style::E8;

/// Ce que montre la barre, selon la place.
#[derive(Debug, PartialEq, Default)]
pub(super) struct Tient {
    ajouter: bool,
    disposition: bool,
    volume: bool,
    lives: bool,
    /// Le son, le volume et le nom du live regardé seul : la largeur du nom.
    live: Option<f32>,
}

impl Tient {
    pub(super) fn live(&self) -> bool {
        self.live.is_some()
    }
}

/// Contenu et largeur de la barre dans `place`, pour `n` lives. Toujours : ajouter (s'il reste une place), son, chat, plein écran,
/// menu. La disposition va dans le menu quand elle ne tient pas. `disposition` : sa largeur (0 : un seul live).
/// `seul` : largeurs du nom du live regardé seul, et de « Général », qui distingue alors les deux volumes.
fn ce_qui_tient(place: f32, n: usize, disposition: f32, seul: Option<[f32; 2]>) -> (Tient, f32) {
    let ajouter = n < MULTI_MAX;
    let toujours = (4 + usize::from(ajouter)) as f32;
    let mut l = 2.0 * BORD + toujours * BOUTON + (toujours - 1.0) * style::E8;
    let mut prend = |de_plus: f32| {
        let tient = l + de_plus <= place;
        if tient {
            l += de_plus;
        }
        tient
    };
    let disposition = disposition > 0.0 && prend(disposition + style::E8 + 2.0 * SEPARATION);
    let live = seul.filter(|[nom, general]| {
        let ecarts = 2.0 * style::E16;
        prend(BOUTON + VOLUME + nom + general + ecarts + SEPARATION)
    });
    let volume = prend(VOLUME + style::E8);
    let lives = prend(n as f32 * (BOUTON + style::E8) + SEPARATION);
    let tient = Tient {
        ajouter,
        disposition,
        volume,
        lives,
        live: live.map(|[nom, _]| nom),
    };
    (tient, l)
}

impl VelkaApp {
    /// La barre, en bas au milieu de `zone`.
    pub(super) fn place_de_la_barre(&self, ui: &Ui, zone: Rect) -> (Rect, Tient) {
        let disposition = if self.multi.len() > 1 && self.multi_seul().is_none() {
            let l = |t| c::largeur_choix(ui, tr(t));
            l("Grille") + style::E8 + l("Focus")
        } else {
            0.0
        };
        let place = zone.width() - 2.0 * style::E12;
        // Son image reste libre : ses commandes sont ici. En erreur, elles restent sur elle, avec Réessayer.
        let seul = self.multi_seul();
        let seul = self.multi.iter().find(|s| Some(s.id) == seul);
        let seul = seul.filter(|s| s.erreur().is_none()).map(|s| {
            let nom = c::largeur_texte(ui, &s.login, Texte::Fort).ceil();
            let general = c::largeur_texte(ui, tr("Général"), Texte::Second).ceil();
            [nom.min(NOM), general]
        });
        let (tient, l) = ce_qui_tient(place, self.multi.len(), disposition, seul);
        let taille = vec2(l, BOUTON + 2.0 * BORD);
        let centre = pos2(zone.center().x, zone.bottom() - DESSOUS - taille.y / 2.0);
        (Rect::from_center_size(centre, taille), tient)
    }

    pub(super) fn barre_des_lives(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        r: Rect,
        tient: &Tient,
    ) {
        // Un clic entre deux boutons n'atteint pas le live dessous.
        ui.interact(r, ui.scope_id().with("barre"), Sense::CLICK | Sense::DRAG);
        let trait_ = egui::Stroke::new(style::TRAIT, style::palette().trait_);
        let p = ui.painter();
        p.rect_filled(r, style::R_PILULE, style::verre());
        p.rect_stroke(r, style::R_PILULE, trait_, egui::StrokeKind::Inside);
        c::rangee(ui, r.shrink(BORD), false, |ui| {
            if tient.lives {
                self.lives_de_la_barre(ui);
            }
            if tient.ajouter {
                Self::ajouter_un_live(ui, ctx);
            }
            let separer = |ui: &mut Ui| {
                let (z, _) = ui.allocate_exact_size(vec2(style::TRAIT, BOUTON), Sense::hover());
                let y = z.y_range().shrink(style::E8);
                ui.painter().vline(z.center().x, y, trait_);
            };
            if tient.lives {
                separer(ui);
            }
            if let (Some(nom), Some(id)) = (tient.live, self.multi_seul()) {
                self.live_de_la_barre(ui, id, nom);
                separer(ui);
                c::texte(ui, Texte::Second, tr("Général"));
            }
            self.son_de_la_barre(ui, tient.volume);
            // « Grille » et « Focus » vont ensemble : le chat, à côté, n'est pas un troisième choix.
            if tient.disposition {
                separer(ui);
                self.choix_de_la_disposition(ui);
                separer(ui);
            }
            self.reste_de_la_barre(ui, ctx, tient);
        });
    }

    fn ajouter_un_live(ui: &mut Ui, ctx: &egui::Context) {
        let nom = tr("Ajouter une chaîne");
        if c::bouton_rond(ui, Role::Discret, Icone::Plus, false, nom).clicked() {
            recherche::ouvrir(ctx, true);
        }
    }

    fn choix_de_la_disposition(&mut self, ui: &mut Ui) {
        let noms = [tr("Grille"), tr("Focus")];
        if let Some(i) = c::choix(ui, &noms, usize::from(self.settings.multi_focus)) {
            self.multi_disposition(i == 1);
        }
    }

    /// Le chat, le plein écran, et le menu.
    fn reste_de_la_barre(&mut self, ui: &mut Ui, ctx: &egui::Context, tient: &Tient) {
        if c::bouton_du_chat(ui, self.settings.multi_chat, false).clicked() {
            self.settings.multi_chat = !self.settings.multi_chat;
        }
        let (icone, nom) = if self.fullscreen {
            (Icone::QuitterPleinEcran, tr("Quitter le plein écran"))
        } else {
            (Icone::PleinEcran, tr("Plein écran"))
        };
        if c::bouton_rond(ui, Role::Nu, icone, false, nom).clicked() {
            self.multi_plein_ecran(ctx, None);
        }
        let nom = tr("Plus d'actions");
        let mut b = c::bouton_rond(ui, Role::Nu, Icone::Points, false, nom);
        // Le menu s'ouvre au-dessus de la barre, calé sur son bord, sans la toucher.
        b.interact_rect = b.interact_rect.expand(BORD);
        b.rect = b.rect.expand(BORD);
        self.menu_de_la_barre(ctx, &b, tient);
    }

    /// Les photos des lives ; celui qu'on entend (ou qu'on regarde seul) est entouré. Un clic lui donne le son et, en Focus, la grande place.
    fn lives_de_la_barre(&mut self, ui: &mut Ui) {
        let lives: Vec<(u64, String)> =
            self.multi.iter().map(|s| (s.id, s.login.clone())).collect();
        for (id, login) in lives {
            let choisi = match self.multi_seul() {
                Some(seul) => seul == id,
                None => self.multi_audio.contains(&id),
            };
            if self.photo_a_choisir(ui, &login, choisi).clicked() {
                self.multi_choisir(id);
                if self.multi_seul().is_some() {
                    self.multi_solo = Some(id);
                }
            }
        }
    }

    /// Le live regardé seul : son volume à gauche, son nom à droite, comme sur les images.
    fn live_de_la_barre(&mut self, ui: &mut Ui, id: u64, largeur: f32) {
        self.son_d_un_live(ui, [BOUTON, VOLUME], id, true);
        let Some(s) = self.multi.iter().find(|s| s.id == id) else {
            return;
        };
        let (r, _) = ui.allocate_exact_size(vec2(largeur, BOUTON), Sense::hover());
        let encre = style::palette().texte;
        c::ligne(
            ui.painter(),
            r.left_center(),
            &s.login,
            Texte::Fort,
            encre,
            largeur,
        );
    }

    /// Couper ou rétablir tous les sons, et le volume général, dont chaque live prend sa part.
    fn son_de_la_barre(&mut self, ui: &mut Ui, volume: bool) {
        let muet = self.multi_son_coupe();
        let nom = if muet {
            tr("Réactiver le son")
        } else {
            tr("Couper tous les sons")
        };
        if c::bouton_du_son(ui, Role::Nu, muet, nom).clicked() {
            self.multi_toggle_all_sound();
        }
        if volume {
            self.curseur_du_general(ui, [VOLUME, BOUTON]);
        }
    }

    /// Volume général, dont chaque live prend sa part.
    pub(in crate::app::interface) fn curseur_du_general(&mut self, ui: &mut Ui, taille: [f32; 2]) {
        let muet = self.multi_son_coupe();
        let (general, max) = (self.settings.volume, self.settings.volume_max);
        let actuel = if muet { 0 } else { general };
        let nom = tr("Volume général");
        if let Some(v) = curseur_du_son(ui, taille, [actuel, general, max], nom) {
            self.multi_regler_general(v);
        }
    }

    /// Qualité, groupes, tout arrêter ; et la disposition quand elle ne tient pas dans la barre.
    fn menu_de_la_barre(&mut self, ctx: &egui::Context, b: &egui::Response, tient: &Tient) {
        let h = ctx.content_rect().height() - 2.0 * (DESSOUS + BOUTON + 2.0 * BORD);
        let actuelle = self.settings.multi_quality;
        let (voulue, ouvert) = menu_et_qualites(b, [LARGEUR_MENU, h], actuelle, |ui| {
            if !tient.disposition && self.multi.len() > 1 {
                for (t, focus) in [("Grille", false), ("Focus", true)] {
                    let actif = self.settings.multi_focus == focus;
                    if c::ligne_menu(ui, None, tr(t), Some(actif)).clicked() && !actif {
                        self.multi_disposition(focus);
                    }
                }
            }
            self.groupes_du_menu(ui, ctx);
            if c::ligne_menu(ui, None, tr("Tout arrêter"), None).clicked() {
                self.multi_stop_all();
                ui.close();
            }
        });
        if let Some(q) = voulue {
            self.changer_qualite_multi(ctx, q);
        }
        if !ouvert {
            Self::oublier_le_nom(ctx);
        }
    }
}

/// Curseur d'un volume : ce qu'il montre (zéro quand c'est muet), sa valeur, et son maximum. Rend la valeur voulue.
pub(super) fn curseur_du_son(
    ui: &mut Ui,
    [largeur, hauteur]: [f32; 2],
    [montre, volume, max]: [u8; 3],
    nom: &str,
) -> Option<u8> {
    let max = f32::from(max.max(1));
    let part = f32::from(montre) / max;
    let (r, voulu) = c::curseur(ui, largeur, hauteur, part, PAS_VOLUME, nom);
    c::aide(r, &format!("{nom} {volume} %"));
    voulu.map(|v| (v * max).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Jamais plus large que la place ; la disposition est là dès qu'elle tient.
    #[test]
    fn barre_dans_la_place() {
        for n in 1..=MULTI_MAX {
            for place in [300.0, 420.0, 500.0, 560.0, 700.0, 1176.0] {
                let (t, l) = ce_qui_tient(place, n, 160.0, None);
                assert!(l <= place, "{n} dans {place} : {t:?} {l}");
                assert!(t.disposition || place < 420.0, "{n} dans {place}");
                assert_eq!(t.ajouter, n < MULTI_MAX);
            }
            let (t, _) = ce_qui_tient(1176.0, n, 160.0, None);
            assert!(t.disposition && t.volume && t.lives, "tout tient");
        }
        assert!(!ce_qui_tient(1176.0, 1, 0.0, None).0.disposition);
        // Un live regardé seul : ses commandes passent avant les photos.
        for place in [560.0, 700.0, 1176.0] {
            let (t, l) = ce_qui_tient(place, 4, 0.0, Some([200.0, 60.0]));
            assert!(
                l <= place && (t.live() || place < 700.0),
                "{place} : {t:?} {l}"
            );
        }
    }
}
