//! Groupes du multistream : des lives gardés sous un nom, relancés en un clic.
use crate::app::interface::composants::{self as c, Role};
use crate::app::interface::style::{self, Texte};
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{pos2, vec2, Rect, Sense, Ui, Vec2};

/// Photos d'un groupe : elles se recouvrent d'autant.
const PHOTO: f32 = style::PHOTO_MINI;
const PAS_PHOTO: f32 = PHOTO - style::E8;

/// Ce qu'on demande à un groupe.
#[derive(Clone, Copy)]
pub(super) enum Demande {
    Lancer(usize),
    Retirer(usize),
}

impl VelkaApp {
    pub(super) fn servir_le_groupe(&mut self, ctx: &egui::Context, d: Option<Demande>) {
        match d {
            Some(Demande::Lancer(i)) => self.lancer_groupe(ctx, i),
            Some(Demande::Retirer(i)) => self.retirer_groupe(i),
            None => {}
        }
    }

    /// Un groupe : ses photos, son nom, et la croix pour l'oublier. `fond` : posé sur la page, il a sa surface.
    pub(super) fn ligne_du_groupe(
        &mut self,
        ui: &mut Ui,
        l: f32,
        i: usize,
        fond: bool,
    ) -> Option<Demande> {
        let g = self.settings.multi_groupes.get(i)?.clone();
        let pal = style::palette();
        let (r, rep) = ui.allocate_exact_size(vec2(l, style::H_PRINCIPAL), Sense::click_and_drag());
        let affiche = self.groupe_affiche(&g);
        let chaines = g.chaines.join("\n");
        rep.widget_info(|| {
            let nom = format!("{} {}", g.nom, g.chaines.join(" "));
            egui::WidgetInfo::selected(egui::Role::Button, true, affiche, nom)
        });
        let etat = if affiche {
            c::Ligne::Active
        } else {
            c::Ligne::Repos
        };
        if fond {
            ui.painter().rect_filled(r, style::R_LIGNE, pal.puce);
        }
        let pose = c::fond_ligne(ui, &rep, r, etat);
        let p = ui.painter();
        // Chaque photo se détache de celle qu'elle recouvre, par la couleur exacte de ce qui est dessous.
        let bord = if fond {
            pal.puce
        } else {
            style::surface_flottante()
        }
        .blend(pose);
        let mut x = r.left() + style::E12;
        for login in &g.chaines {
            let photo =
                Rect::from_min_size(pos2(x, r.center().y - PHOTO / 2.0), Vec2::splat(PHOTO));
            p.circle_filled(photo.center(), PHOTO / 2.0 + style::TRAIT_FORT, bord);
            c::photo(p, photo, self.avatars.get(login), login);
            x += PAS_PHOTO;
        }
        x += PHOTO - PAS_PHOTO + style::E10;
        let z = Rect::from_center_size(
            pos2(r.right() - style::E20, r.center().y),
            Vec2::splat(style::E24),
        );
        let fin = z.left() - style::E8;
        c::ligne(
            p,
            pos2(x, r.center().y),
            &g.nom,
            Texte::Fort,
            pal.texte,
            fin - x,
        );
        let nom = tr("Retirer le groupe");
        let lu = format!("{nom} {}", g.nom);
        let croix = c::croix(ui, z.center(), rep.id.with("croix"), &lu);
        if c::aide(croix, nom).clicked() {
            return Some(Demande::Retirer(i));
        }
        c::aide(rep, &chaines)
            .clicked()
            .then_some(Demande::Lancer(i))
    }

    /// Partie « Groupes » du menu : les relancer, et garder les lives affichés.
    pub(super) fn groupes_du_menu(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let a_garder = self.groupe_enregistrable();
        let n = self.settings.multi_groupes.len();
        if n == 0 && !a_garder {
            return;
        }
        c::titre_de_groupe(ui, tr("Groupes"));
        let mut demande = None;
        for i in 0..n {
            let l = ui.available_width();
            demande = demande.or(self.ligne_du_groupe(ui, l, i, false));
        }
        if matches!(demande, Some(Demande::Lancer(_))) {
            ui.close();
        }
        self.servir_le_groupe(ctx, demande);
        if a_garder {
            self.nommer_un_groupe(ui);
        }
    }

    /// « Enregistrer ce groupe », puis son nom à la même place.
    fn nommer_un_groupe(&mut self, ui: &mut Ui) {
        let id = egui::Id::unique("nom_du_groupe");
        let nom: Option<String> = ui.data(|d| d.get_temp(id));
        let Some(mut nom) = nom else {
            let t = tr("Enregistrer ce groupe");
            if c::ligne_menu(ui, None, t, None).clicked() {
                ui.data_mut(|d| d.insert_temp(id, String::new()));
                ui.memory_mut(|m| m.request_focus(id));
            }
            return;
        };
        let (r, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), style::H_BOUTON + style::E12),
            Sense::hover(),
        );
        let r = r.shrink2(vec2(style::E8, style::E12 / 2.0));
        let garder = tr("Enregistrer");
        let l = c::largeur_bouton(ui, Role::Principal, false, garder);
        let mut champ = r;
        champ.max.x -= l + style::E8;
        let rep = c::champ(ui, champ, id, &mut nom, tr("Nom du groupe"));
        let entree = rep.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let mut clic = false;
        c::rangee(ui, r, true, |ui| {
            clic = c::bouton(ui, Role::Principal, None, garder).clicked();
        });
        if entree || clic {
            self.enregistrer_groupe(&nom);
            ui.data_mut(|d| d.remove::<String>(id));
        } else {
            ui.data_mut(|d| d.insert_temp(id, nom));
        }
    }

    /// Menu refermé : le nom commencé est oublié.
    pub(super) fn oublier_le_nom(ctx: &egui::Context) {
        ctx.data_mut(|d| d.remove::<String>(egui::Id::unique("nom_du_groupe")));
    }
}
