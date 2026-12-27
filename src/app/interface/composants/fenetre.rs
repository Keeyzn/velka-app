//! Boutons de la fenêtre : traits fins, fond au survol.
use super::*;
use crate::app::interface::style;
use eframe::egui::{self, vec2, Color32, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Hash)]
pub enum BoutonFenetre {
    Reduire,
    Agrandir,
    Restaurer,
    Fermer,
}

/// Demi-côté du dessin, et décalage des deux carrés de « Restaurer ».
const D: f32 = 5.0;
const D_RESTAURER: f32 = 1.0;

pub fn bouton_fenetre(
    ui: &Ui,
    r: Rect,
    genre: BoutonFenetre,
    nom: &str,
    encre: Color32,
) -> Response {
    let b = ui.interact(
        r,
        // Sous une fenêtre posée au centre, ceux de la page sont dessinés aussi.
        egui::Id::unique(("fenetre", genre, ui.layer_id())),
        Sense::click_and_drag(),
    );
    nommer(ui, &b, egui::Role::Button, nom);
    let p = ui.painter();
    let k = survol(ui, &b);
    let mut encre = encre;
    if genre == BoutonFenetre::Fermer {
        p.rect_filled(r, 0.0, style::palette().fermer.gamma_multiply(k));
        encre = style::melange(encre, style::BLANC, k);
    } else {
        p.rect_filled(r, 0.0, encre.gamma_multiply(0.16 * k));
    }
    let (o, t) = (r.center(), Stroke::new(style::TRAIT, encre));
    let coin = |x: f32, y: f32| o + vec2(x, y);
    match genre {
        BoutonFenetre::Reduire => {
            p.line_segment([coin(-D, 0.0), coin(D, 0.0)], t);
        }
        BoutonFenetre::Agrandir => {
            let carre = Rect::from_center_size(o, Vec2::splat(2.0 * D));
            p.rect_stroke(carre, D_RESTAURER, t, StrokeKind::Middle);
        }
        BoutonFenetre::Restaurer => {
            let e = D_RESTAURER;
            let carre = Rect::from_min_max(coin(-D, -D + 2.0 * e), coin(D - 2.0 * e, D));
            p.rect_stroke(carre, e, t, StrokeKind::Middle);
            let derriere = vec![coin(-D + 2.0 * e, -D), coin(D, -D), coin(D, D - 2.0 * e)];
            p.line(derriere, t);
        }
        BoutonFenetre::Fermer => {
            p.line_segment([coin(-D, -D), coin(D, D)], t);
            p.line_segment([coin(-D, D), coin(D, -D)], t);
        }
    }
    anneau(ui, &b, r.shrink(style::E4), style::R_LIGNE, false);
    aide(b, nom)
}
