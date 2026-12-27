//! États communs : survol, anneau de focus, nom pour le lecteur d'écran, infobulle.
use crate::app::interface::style;
use eframe::egui::{self, CornerRadius, Rect, Response, Stroke, StrokeKind, Ui};

/// Avancement du survol (0 à 1). Au clavier et animations coupées : tout de suite.
pub fn survol(ui: &Ui, r: &Response) -> f32 {
    // Ce qui a ouvert un menu reste allumé tant que le menu est là.
    let menu = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(r));
    let dessus = (r.hovered() || menu) && ui.is_enabled();
    style::anime(ui.ctx(), r.id.with("survol"), dessus, style::SURVOL)
}

/// À appeler à chaque image pendant qu'on déplace quelque chose : la flèche normale reste. Rend de combien c'est soulevé (0 à 1).
pub fn souleve(ctx: &egui::Context, id: egui::Id, porte: bool) -> f32 {
    if porte {
        crate::app::logique::nav::garder_la_fleche(ctx);
    }
    style::ouvre(ctx, id.with("souleve"), porte)
}

static FOCUS_VISIBLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// À chaque image : le focus se montre après une touche de navigation, se cache après un clic.
pub fn suivre_focus(ctx: &egui::Context) {
    use egui::Key;
    let (clavier, souris) = ctx.input(|i| {
        let k = |k: Key| i.key_pressed(k);
        (
            k(Key::Tab)
                || k(Key::ArrowUp)
                || k(Key::ArrowDown)
                || k(Key::ArrowLeft)
                || k(Key::ArrowRight),
            i.pointer.any_pressed(),
        )
    });
    if clavier || souris {
        FOCUS_VISIBLE.store(clavier && !souris, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Épaisseur de l'anneau de focus, selon « Focus clavier renforcé ».
pub(super) fn trait_de_focus() -> f32 {
    if style::focus_renforce() {
        style::TRAIT_RENFORCE
    } else {
        style::TRAIT_FORT
    }
}

pub(super) fn focus_montre(r: &Response) -> bool {
    r.has_focus()
        && (FOCUS_VISIBLE.load(std::sync::atomic::Ordering::Relaxed) || style::focus_renforce())
}

/// Anneau de focus : couleur du texte, détaché du bord ; plus épais avec « Focus clavier renforcé ». `sur_image` : blanc
/// cerné de noir, lisible sur tout.
pub fn anneau(ui: &Ui, r: &Response, rect: Rect, rayon: u8, sur_image: bool) {
    if !focus_montre(r) {
        return;
    }
    let e = trait_de_focus();
    let coins = CornerRadius::same(rayon.saturating_add(2));
    let p = ui.painter();
    // Un trait hors du bouton, à `ecart` de son bord.
    let tour = |ecart: f32, trait_: Stroke| {
        if rayon == style::R_PILULE && super::est_rond(rect) {
            let (milieu, r_rond) = super::rond(ui, rect);
            p.circle_stroke(milieu, r_rond + ecart + trait_.width / 2.0, trait_);
        } else {
            p.rect_stroke(rect.expand(ecart), coins, trait_, StrokeKind::Outside);
        }
    };
    let couleur = if sur_image {
        let noir = style::voile(style::VOILE_PASTILLE);
        tour(2.0 + e, Stroke::new(style::TRAIT, noir));
        style::BLANC
    } else {
        style::palette().texte
    };
    tour(2.0, Stroke::new(e, couleur));
}

pub(super) fn nommer(ui: &Ui, r: &Response, role: egui::Role, nom: &str) {
    let actif = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::labeled(role, actif, nom));
}

/// On se déplace au clavier : le focus est montré.
pub fn au_clavier(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.focused().is_some())
        && FOCUS_VISIBLE.load(std::sync::atomic::Ordering::Relaxed)
}

/// La dernière action s'est faite au clavier, même si rien n'a le focus : egui le retire dès l'appui sur Échap.
pub fn mode_clavier() -> bool {
    FOCUS_VISIBLE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Atteint au clavier hors de la vue, un élément y revient.
pub(super) fn suivre_au_clavier(r: &Response) {
    if r.gained_focus() && FOCUS_VISIBLE.load(std::sync::atomic::Ordering::Relaxed) {
        r.scroll_to_me(None);
    }
}

/// Infobulle à droite : dans une colonne d'icônes, dessous ou dessus, elle cacherait la voisine.
pub fn aide_a_cote(r: Response, texte: &str) -> Response {
    let mut bulle = if focus_montre(&r) {
        egui::Tooltip::always_open(r.ctx.clone(), r.layer_id, r.id, &r)
    } else {
        egui::Tooltip::for_enabled(&r)
    };
    bulle.popup = bulle.popup.align(egui::RectAlign::RIGHT).gap(style::E12);
    bulle.show(|ui| texte_d_aide(ui, texte));
    r
}

/// Infobulle, au survol et au focus clavier.
pub fn aide(r: Response, texte: &str) -> Response {
    if focus_montre(&r) {
        r.show_tooltip_ui(|ui| texte_d_aide(ui, texte));
    }
    r.on_hover_ui(|ui| texte_d_aide(ui, texte))
}

/// egui garde la largeur du texte d'avant : « Pause » devenu « Lecture » serait coupé en deux lignes.
fn texte_d_aide(ui: &mut Ui, texte: &str) {
    ui.set_max_width(ui.spacing().tooltip_width);
    ui.add(egui::Label::new(texte));
}
