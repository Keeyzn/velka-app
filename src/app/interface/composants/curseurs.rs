//! Curseurs : volume, et avancement d'une rediffusion.
use super::*;
use crate::app::interface::style;
use eframe::egui::{self, pos2, vec2, Rect, Response, Sense, Ui};

const PISTE: f32 = 4.0;
const POIGNEE: f32 = 6.0;
/// Force de la partie pas encore atteinte.
const RESTE: f32 = 0.34;

/// Curseur de `largeur`, à la hauteur d'un bouton. `part` : de 0 à 1. Rend la part voulue si l'utilisateur l'a changée (clic,
/// glisser, flèches quand il a le focus, par pas de `pas`).
pub fn curseur(
    ui: &mut Ui,
    largeur: f32,
    hauteur: f32,
    part: f32,
    pas: f32,
    nom: &str,
) -> (Response, Option<f32>) {
    curseur_en(ui, [largeur, hauteur], part, pas, nom, style::BLANC)
}

/// Le même dans une autre couleur : dans un menu, celle du texte.
pub fn curseur_en(
    ui: &mut Ui,
    [largeur, hauteur]: [f32; 2],
    part: f32,
    pas: f32,
    nom: &str,
    encre: egui::Color32,
) -> (Response, Option<f32>) {
    let (r, rep) = ui.allocate_exact_size(vec2(largeur, hauteur), Sense::click_and_drag());
    let part = part.clamp(0.0, 1.0);
    rep.widget_info(|| egui::WidgetInfo::slider(true, f64::from((part * 100.0).round()), nom));
    let course = r.shrink2(vec2(POIGNEE, 0.0));
    let mut voulu = None;
    if rep.is_pointer_button_down_on() || rep.clicked() {
        if let Some(p) = rep.interact_pointer_pos() {
            voulu = Some(((p.x - course.left()) / course.width().max(1.0)).clamp(0.0, 1.0));
        }
    }
    if rep.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                rep.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            );
        });
        let touche = |k| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
        if touche(egui::Key::ArrowRight) {
            voulu = Some((part + pas).min(1.0));
        }
        if touche(egui::Key::ArrowLeft) {
            voulu = Some((part - pas).max(0.0));
        }
    }
    let part = voulu.unwrap_or(part);
    let p = ui.painter();
    let piste = Rect::from_center_size(course.center(), vec2(course.width(), PISTE));
    let x = egui::lerp(course.x_range(), part);
    p.rect_filled(piste, style::R_PILULE, encre.gamma_multiply(RESTE));
    let atteint = Rect::from_min_max(piste.min, pos2(x, piste.bottom()));
    p.rect_filled(atteint, style::R_PILULE, encre);
    p.circle_filled(pos2(x, course.center().y), POIGNEE, encre);
    let sur_image = encre == style::BLANC;
    anneau(ui, &rep, r, style::R_LIGNE, sur_image);
    (rep, voulu)
}
