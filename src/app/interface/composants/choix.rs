//! Choix unique parmi plusieurs options visibles : une pastille va de l'ancien choix au nouveau. Le même mouvement partout.
use super::*;
use crate::app::interface::style::{self, Texte};
use eframe::egui::{self, vec2, Galley, Rect, Response, Sense, Ui, Vec2};
use std::sync::Arc;

/// Une option dessinée, sans la pastille.
struct Dessinee {
    rep: Response,
    texte: Arc<Galley>,
    /// Son fond, à part : inutile sous la pastille arrivée, dont il dépasserait au bord.
    fond: egui::layers::ShapeIdx,
}

/// Ce que `pastille` doit savoir de la rangée.
struct Rangee<'a> {
    cle: egui::Id,
    noms: &'a [(&'a str, bool)],
    role: fn(bool) -> Role,
}

/// Une option à sa place : le fond et le texte d'une option qui n'est pas choisie.
fn option(ui: &Ui, rep: Response, t: &str, actif: bool, role: fn(bool) -> Role) -> Dessinee {
    rep.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), actif, t));
    let fond = ui.painter().add(egui::Shape::Noop);
    let encre = if actif {
        role(false).encre()
    } else {
        fond_bouton(ui, &rep, rep.rect, role(false))
    };
    suivre_au_clavier(&rep);
    let place = rep.rect.width() - 2.0 * style::E16 + style::TRAIT;
    let texte = mise_en_page(ui.painter(), t, Texte::Corps, encre, place, 1);
    ui.painter()
        .galley(ou_ecrire(rep.rect, &texte), texte.clone(), encre);
    Dessinee { rep, texte, fond }
}

fn ou_ecrire(r: Rect, texte: &Galley) -> egui::Pos2 {
    r.center() - texte.size() / 2.0
}

/// La pastille, par-dessus les options, et leur texte dans son encre là où elle passe.
fn pastille(ui: &Ui, rangee: &Rangee, options: &[Dessinee], rangs: &[usize]) {
    let (Some(premiere), Some(i)) = (
        options.first(),
        rangs.iter().position(|i| rangee.noms[*i].1),
    ) else {
        return;
    };
    let choisie = &options[i];
    // Relative à la rangée : une page qui défile ne la fait pas glisser.
    let origine = premiere.rep.rect.min.to_vec2();
    let cible = choisie.rep.rect;
    let nom = egui::Id::unique(rangee.noms[rangs[i]].0);
    let r = style::glisse(ui.ctx(), rangee.cle, nom, cible.translate(-origine)).translate(origine);
    let p = ui.painter();
    if r != cible {
        let fond = (rangee.role)(false).fond();
        p.set(
            choisie.fond,
            egui::epaint::RectShape::filled(cible, style::R_PILULE, fond),
        );
    }
    let encre = fond_choisi(ui, &choisie.rep, r, (rangee.role)(true));
    let dessous = p.with_clip_rect(r.intersect(p.clip_rect()));
    for o in options.iter().filter(|o| o.rep.rect.intersects(r)) {
        let ou = ou_ecrire(o.rep.rect, &o.texte);
        dessous.galley_with_override_text_color(ou, o.texte.clone(), encre);
    }
}

/// Des options l'une après l'autre, dans le sens de `ui` (elles passent à la ligne s'il le fait). `rangs` : celles à montrer, dans l'ordre.
/// Rend le rang de celle qu'on clique, même déjà choisie.
pub(super) fn options(
    ui: &mut Ui,
    noms: &[(&str, bool)],
    rangs: &[usize],
    role: fn(bool) -> Role,
) -> Option<usize> {
    let cle = ui.scope_id().with("pastille");
    let mut clic = None;
    let dessinees: Vec<Dessinee> = rangs
        .iter()
        .map(|&i| {
            let (t, actif) = noms[i];
            let l = largeur_choix(ui, t).min(ui.max_rect().width());
            let (_, rep) =
                ui.allocate_exact_size(vec2(l, style::H_BOUTON), Sense::click_and_drag());
            if rep.clicked() {
                clic = Some(i);
            }
            option(ui, rep, t, actif, role)
        })
        .collect();
    pastille(ui, &Rangee { cle, noms, role }, &dessinees, rangs);
    // Trop long pour la place : entier en infobulle.
    for (o, i) in dessinees.into_iter().zip(rangs) {
        if o.texte.elided {
            aide(o.rep, noms[*i].0);
        }
    }
    clic
}

/// Boutons côte à côte, un seul choisi : rend celui qu'on clique, s'il change.
pub fn choix(ui: &mut Ui, noms: &[&str], choisi: usize) -> Option<usize> {
    let noms: Vec<(&str, bool)> = noms
        .iter()
        .enumerate()
        .map(|(i, t)| (*t, i == choisi))
        .collect();
    let rangs: Vec<usize> = (0..noms.len()).collect();
    options(ui, &noms, &rangs, Role::Choix).filter(|i| *i != choisi)
}

/// Choix unique, dans une seule pilule : rend celui qu'on clique, s'il change.
pub fn segments(ui: &mut Ui, noms: &[&str], choisi: usize) -> Option<usize> {
    segments_en(ui, noms, choisi, Role::Choix)
}

/// Les mêmes, dans un autre rôle : sur un panneau de réglages.
pub fn segments_en(
    ui: &mut Ui,
    noms: &[&str],
    choisi: usize,
    role: fn(bool) -> Role,
) -> Option<usize> {
    let mut clic = None;
    let (tout, _) = ui.allocate_exact_size(
        vec2(largeur_segments(ui, noms), style::H_BOUTON),
        Sense::hover(),
    );
    let fond = role(false).fond();
    ui.painter().rect_filled(tout, style::R_PILULE, fond);
    let mut x = tout.left();
    let paires: Vec<(&str, bool)> = noms
        .iter()
        .enumerate()
        .map(|(i, t)| (*t, i == choisi))
        .collect();
    let mut dessinees = Vec::with_capacity(noms.len());
    for (i, (t, actif)) in paires.iter().enumerate() {
        let taille = Vec2::new(largeur_choix(ui, t), tout.height());
        let r = Rect::from_min_size(egui::pos2(x, tout.top()), taille);
        x = r.right();
        let id = ui.scope_id().with(("segment", noms[0], i));
        let rep = ui.interact(r, id, Sense::click_and_drag());
        if rep.clicked() && !actif {
            clic = Some(i);
        }
        dessinees.push(option(ui, rep, t, *actif, role));
    }
    let cle = ui.scope_id().with(("pastille", noms[0]));
    let rangs: Vec<usize> = (0..noms.len()).collect();
    let rangee = Rangee {
        cle,
        noms: &paires,
        role,
    };
    pastille(ui, &rangee, &dessinees, &rangs);
    clic
}

pub fn largeur_segments(ui: &Ui, noms: &[&str]) -> f32 {
    noms.iter().map(|t| largeur_choix(ui, t)).sum()
}
