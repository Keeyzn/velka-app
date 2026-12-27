//! Boutons : un rôle donne les couleurs, la hauteur et l'anneau de focus.
use super::*;
use crate::app::interface::icones::{self, Icone};
use crate::app::interface::style::{self, Texte};
use eframe::egui::{
    self, pos2, vec2, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui,
};

/// Rôle d'un bouton : donne ses couleurs.
#[derive(Clone, Copy, PartialEq)]
pub enum Role {
    /// L'action principale : une par groupe.
    Principal,
    /// Principal, seul au milieu d'un écran qui n'a que lui.
    Grand,
    /// Les autres actions.
    Discret,
    /// Principal posé sur une image.
    PrincipalImage,
    /// Autre action posée sur une image.
    Image,
    /// Posé sur une image déjà assombrie par un voile : sans fond au repos.
    ImageVoilee,
    /// Sans fond au repos : dans l'en-tête d'un panneau.
    Nu,
    /// Posé sur un panneau qui défile : la couleur du menu de gauche, détachée par un trait et une ombre.
    Flottant,
    /// Choix d'une rangée (filtre), choisi ou non.
    Choix(bool),
    /// Action ou valeur posée sur un panneau de réglages.
    Panneau,
    /// Choix d'une rangée posée sur un panneau de réglages.
    ChoixPanneau(bool),
}

impl Role {
    /// (fond, fond survolé, texte)
    fn couleurs(self) -> (Color32, Color32, Color32) {
        let p = style::palette();
        match self {
            Self::Principal | Self::Grand | Self::Choix(true) | Self::ChoixPanneau(true) => (
                p.accent,
                style::melange(p.accent, p.fond, 0.16),
                p.sur_accent,
            ),
            Self::Discret | Self::Choix(false) => {
                (p.puce, style::melange(p.puce, p.texte, 0.09), p.texte)
            }
            Self::Panneau | Self::ChoixPanneau(false) => {
                let fond = fond_de_commande();
                // En clair, une teinte légère se confondrait avec le panneau.
                let k = if style::clair() { 0.2 } else { 0.09 };
                (fond, style::melange(fond, p.texte, k), p.texte)
            }
            Self::Flottant => (p.cote, style::melange(p.cote, p.texte, 0.09), p.texte),
            Self::Nu => (style::survol(0.0), style::survol(1.0), p.texte),
            Self::PrincipalImage => {
                let (f, t) = style::accent_sur_image();
                (f, style::melange(f, style::voile(1.0), 0.12), t)
            }
            Self::Image => (
                style::fond_sur_image(false),
                style::fond_sur_image(true),
                style::BLANC,
            ),
            Self::ImageVoilee => (style::voile(0.0), style::fond_sur_image(true), style::BLANC),
        }
    }

    pub(super) fn fond(self) -> Color32 {
        self.couleurs().0
    }

    pub(super) fn encre(self) -> Color32 {
        self.couleurs().2
    }

    /// Encre de l'icône du son coupé.
    fn encre_coupee(self) -> Color32 {
        if self.sur_image() {
            style::coupe_sur_image()
        } else {
            style::palette().coupe
        }
    }

    fn sur_image(self) -> bool {
        matches!(self, Self::PrincipalImage | Self::Image | Self::ImageVoilee)
    }

    fn niveau(self) -> Texte {
        if matches!(self, Self::Choix(_) | Self::Panneau | Self::ChoixPanneau(_)) {
            Texte::Corps
        } else {
            Texte::Fort
        }
    }

    fn hauteur(self) -> f32 {
        if self == Self::Grand {
            style::H_GRAND
        } else if self.sur_image() {
            style::H_PRINCIPAL
        } else {
            style::H_BOUTON
        }
    }

    /// De chaque côté de son contenu.
    fn marge(self) -> f32 {
        if self == Self::Grand {
            style::E24
        } else if self.sur_image() {
            style::E20
        } else {
            style::E16
        }
    }
}

/// Milieu et rayon du rond d'un bouton carré, sur des pixels entiers : son icône prend le même milieu.
pub(super) fn rond(ui: &Ui, zone: Rect) -> (egui::Pos2, f32) {
    let ppp = ui.pixels_per_point();
    let cote = (zone.width() * ppp).round() / ppp;
    let coin = (zone.min.to_vec2() * ppp).round() / ppp;
    (coin.to_pos2() + egui::Vec2::splat(cote / 2.0), cote / 2.0)
}

/// Place de l'icône au milieu de ce rond.
fn icone_du_rond(ui: &Ui, zone: Rect, cote: f32) -> Rect {
    Rect::from_center_size(rond(ui, zone).0, egui::Vec2::splat(cote))
}

/// Un vrai rond est dessiné en cercle : un rectangle arrondi en rond, à un zoom non entier, a deux points presque confondus en haut et en
/// bas, et epaint y laisse un trait clair en travers du fond.
pub(super) fn est_rond(rect: Rect) -> bool {
    (rect.width() - rect.height()).abs() < 0.01
}

/// Fond d'un bouton selon son rôle, et son anneau de focus. Rend la couleur de ce qui s'écrit dessus.
pub fn fond_bouton(ui: &Ui, r: &Response, rect: Rect, role: Role) -> Color32 {
    let (repos, dessus, encre) = role.couleurs();
    let k = if r.is_pointer_button_down_on() {
        1.0
    } else {
        survol(ui, r) * 0.8
    };
    let rayon = CornerRadius::same(style::R_PILULE);
    if role == Role::Flottant {
        ui.painter().add(style::ombre().as_shape(rect, rayon));
    }
    let fond = style::melange(repos, dessus, k);
    let (milieu, r_rond) = rond(ui, rect);
    if est_rond(rect) {
        ui.painter().circle_filled(milieu, r_rond, fond);
    } else {
        ui.painter().rect_filled(rect, rayon, fond);
    }
    let discret = matches!(
        role,
        Role::Discret | Role::Choix(false) | Role::Panneau | Role::ChoixPanneau(false)
    );
    if role == Role::Flottant || style::contraste_eleve() && discret {
        let trait_ = Stroke::new(style::TRAIT, style::palette().trait_);
        if est_rond(rect) {
            let dedans = r_rond - style::TRAIT / 2.0;
            ui.painter().circle_stroke(milieu, dedans, trait_);
        } else {
            ui.painter()
                .rect_stroke(rect, rayon, trait_, StrokeKind::Inside);
        }
    }
    anneau(ui, r, rect, style::R_PILULE, role.sur_image());
    encre
}

/// La pastille d'un choix, là où elle est (`rect`), dans la couleur du choix fait ; l'anneau de focus reste sur l'option (`r`). Rend la
/// couleur de ce qui s'écrit dessus.
pub(super) fn fond_choisi(ui: &Ui, r: &Response, rect: Rect, role: Role) -> Color32 {
    let (repos, dessus, encre) = role.couleurs();
    let k = if r.is_pointer_button_down_on() {
        1.0
    } else {
        survol(ui, r) * 0.8
    };
    let fond = style::melange(repos, dessus, k);
    ui.painter().rect_filled(rect, style::R_PILULE, fond);
    anneau(ui, r, r.rect, style::R_PILULE, false);
    encre
}

pub fn largeur_texte(ui: &Ui, t: &str, niveau: Texte) -> f32 {
    mise_en_page(ui.painter(), t, niveau, style::BLANC, f32::INFINITY, 1)
        .size()
        .x
}

/// Largeur qu'aura `bouton(Role::Choix, t)`.
pub fn largeur_choix(ui: &Ui, t: &str) -> f32 {
    largeur_texte(ui, t, Texte::Corps).ceil() + 2.0 * style::E16
}

/// Bouton avec texte, icône facultative devant.
pub fn bouton(ui: &mut Ui, role: Role, icone: Option<Icone>, t: &str) -> Response {
    bouton_de(ui, role, icone, false, t, None)
}

/// Largeur qu'aura `bouton`.
pub fn largeur_bouton(ui: &Ui, role: Role, icone: bool, t: &str) -> f32 {
    let marge = role.marge();
    let pris = if icone { style::ICONE + style::E8 } else { 0.0 };
    (largeur_texte(ui, t, role.niveau()).ceil() + 2.0 * marge + pris).max(role.hauteur())
}

/// Bouton de largeur imposée (son contenu est centré), ou à sa largeur. `plein` : icône remplie.
pub fn bouton_de(
    ui: &mut Ui,
    role: Role,
    icone: Option<Icone>,
    plein: bool,
    t: &str,
    largeur: Option<f32>,
) -> Response {
    let niveau = role.niveau();
    let naturelle = largeur_bouton(ui, role, icone.is_some(), t);
    let l = largeur.unwrap_or(naturelle).min(ui.max_rect().width());
    let (rect, r) = ui.allocate_exact_size(vec2(l, role.hauteur()), Sense::click_and_drag());
    match role {
        // Le lecteur d'écran dit aussi lequel est choisi.
        Role::Choix(on) => {
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, t))
        }
        _ => nommer(ui, &r, egui::Role::Button, t),
    }
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let encre = fond_bouton(ui, &r, rect, role);
    let marge = role.marge();
    let mut x = rect.left() + marge + ((l - naturelle) / 2.0).max(0.0);
    if let Some(i) = icone {
        // Autant de vide à gauche du dessin qu'à droite du texte, qui en a un point.
        x -= (icones::vide_a_gauche(i, style::ICONE) - style::TRAIT) / 2.0;
        let zone = Rect::from_min_size(
            pos2(x, rect.center().y - style::ICONE / 2.0),
            egui::Vec2::splat(style::ICONE),
        );
        if plein || i == Icone::Lecture {
            icones::remplir(ui.painter(), zone, i, encre);
        }
        icones::dessiner(ui.painter(), zone, i, encre);
        x += style::ICONE + style::E8;
    }
    let (_, coupe) = ligne(
        ui.painter(),
        pos2(x, rect.center().y),
        t,
        niveau,
        encre,
        rect.right() - marge - x + style::TRAIT,
    );
    if coupe {
        aide(r, t)
    } else {
        r
    }
}

/// Hauteur de `bouton_de_details`.
pub const H_DETAILS: f32 = 28.0;

/// « Détails » : du texte gris et une flèche, sans fond au repos, qui ouvre et referme ce qui est dessous.
pub fn bouton_de_details(ui: &mut Ui, t: &str, ouvert: bool) -> Response {
    let l = largeur_texte(ui, t, Texte::Second).ceil() + style::E4 + style::ICONE_PETITE;
    let taille = vec2(l + 2.0 * style::E12, H_DETAILS);
    let (rect, r) = ui.allocate_exact_size(taille, Sense::click_and_drag());
    let actif = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, actif, ouvert, t));
    let fort = fond_bouton(ui, &r, rect, Role::Nu);
    let encre = style::melange(style::palette().discret, fort, survol(ui, &r));
    let gauche = pos2(rect.left() + style::E12, rect.center().y);
    ligne(ui.painter(), gauche, t, Texte::Second, encre, l);
    let milieu = pos2(
        rect.right() - style::E12 - style::ICONE_PETITE / 2.0,
        gauche.y,
    );
    let zone = Rect::from_center_size(milieu, egui::Vec2::splat(style::ICONE_PETITE));
    let icone = if ouvert {
        Icone::ChevronHaut
    } else {
        Icone::ChevronBas
    };
    icones::dessiner(ui.painter(), zone, icone, encre);
    r
}

/// Rangée de boutons dans `r`, centrés en hauteur ; `a_droite` : calés à droite, du dernier au premier. Rend la place prise.
pub fn rangee(ui: &mut Ui, r: Rect, a_droite: bool, contenu: impl FnOnce(&mut Ui)) -> Rect {
    let sens = if a_droite {
        egui::Layout::right_to_left(egui::Align::Center)
    } else {
        egui::Layout::left_to_right(egui::Align::Center)
    };
    let dans = egui::UiBuilder::new()
        .id_salt(a_droite)
        .max_rect(r)
        .layout(sens);
    ui.scope_builder(dans, |ui| {
        ui.spacing_mut().item_spacing = vec2(style::E8, 0.0);
        contenu(ui);
    })
    .response
    .rect
}

/// Bouton posé à une place précise, par-dessus autre chose.
pub fn bouton_ici(ui: &Ui, r: Rect, id: egui::Id, role: Role, t: &str) -> Response {
    let rep = ui.interact(r, id, Sense::click_and_drag());
    nommer(ui, &rep, egui::Role::Button, t);
    let encre = fond_bouton(ui, &rep, r, role);
    let l = r.width() - 2.0 * style::E16 + style::TRAIT;
    let g = mise_en_page(ui.painter(), t, role.niveau(), encre, l, 1);
    ui.painter().galley(r.center() - g.size() / 2.0, g, encre);
    rep
}

/// Le bouton du chat, le même partout : plein quand le chat est ouvert. C'est le seul qui l'ouvre et le ferme. `sur_image` : parmi les
/// commandes d'une vidéo.
pub fn bouton_du_chat(ui: &mut Ui, ouvert: bool, sur_image: bool) -> Response {
    use crate::i18n::tr;
    let role = match (sur_image, ouvert) {
        (true, true) => Role::PrincipalImage,
        (true, false) => Role::Image,
        (false, _) => Role::Choix(ouvert),
    };
    let nom = if ouvert {
        tr("Replier le chat")
    } else {
        tr("Afficher le chat")
    };
    bouton_rond(ui, role, Icone::Chat, false, nom)
}

/// L'icône du son, la même partout, et sa couleur : la croix, en rouge, quand il est coupé ou à zéro. Elle montre l'état, jamais ce que
/// fera le clic.
fn icone_du_son(role: Role, coupe: bool) -> (Icone, Option<Color32>) {
    if coupe {
        (Icone::Muet, Some(role.encre_coupee()))
    } else {
        (Icone::Volume, None)
    }
}

/// Le bouton du son.
pub fn bouton_du_son(ui: &mut Ui, role: Role, coupe: bool, nom: &str) -> Response {
    let (icone, encre) = icone_du_son(role, coupe);
    bouton_rond_en(ui, role, icone, false, nom, encre)
}

/// Le même, posé à une place précise.
pub fn bouton_du_son_ici(
    ui: &Ui,
    zone: Rect,
    id: egui::Id,
    role: Role,
    coupe: bool,
    nom: &str,
) -> Response {
    let (icone, encre) = icone_du_son(role, coupe);
    let r = ui.interact(zone, id, Sense::click_and_drag());
    nommer(ui, &r, egui::Role::Button, nom);
    let encre = encre.unwrap_or(fond_bouton(ui, &r, zone, role));
    let dedans = icone_du_rond(ui, zone, style::ICONE);
    icones::dessiner(ui.painter(), dedans, icone, encre);
    aide(r, nom)
}

/// Le bouton du son dans une colonne d'icônes : son infobulle est à côté.
pub fn son_a_cote(ui: &Ui, zone: Rect, id: egui::Id, coupe: bool, nom: &str) -> Response {
    let (icone, encre) = icone_du_son(Role::Nu, coupe);
    rond_a_cote_en(ui, zone, id, false, icone, nom, encre)
}

/// Le bouton du son coupé tel qu'il est au repos, sans rien à cliquer : dans le bas d'une image.
pub fn son_coupe_au_repos(p: &egui::Painter, centre: egui::Pos2) {
    let role = Role::Image;
    p.circle_filled(centre, role.hauteur() / 2.0, role.fond());
    let zone = Rect::from_center_size(centre, egui::Vec2::splat(style::ICONE));
    icones::dessiner(p, zone, Icone::Muet, role.encre_coupee());
}

/// « Actualiser » : l'icône tourne tant que `en_cours`.
pub fn bouton_actualiser(ui: &mut Ui, en_cours: bool) -> Response {
    let cote = egui::Vec2::splat(style::H_BOUTON);
    let (rect, r) = ui.allocate_exact_size(cote, Sense::click_and_drag());
    let nom = crate::i18n::tr("Actualiser");
    nommer(ui, &r, egui::Role::Button, nom);
    let encre = fond_bouton(ui, &r, rect, Role::Discret);
    let zone = icone_du_rond(ui, rect, style::ICONE);
    let angle = if en_cours && style::duree(ui.ctx(), style::OUVERTURE) > 0.0 {
        ui.ctx().request_repaint();
        (ui.input(|i| i.time) % f64::from(TOUR)) as f32 / TOUR * std::f32::consts::TAU
    } else {
        0.0
    };
    icones::dessiner_tournee(ui.painter(), zone, Icone::Actualiser, encre, angle);
    aide(r, nom)
}

/// Un tour de l'icône « Actualiser » (secondes).
const TOUR: f32 = 0.8;

/// Bouton rond posé à une place précise, par-dessus autre chose.
pub fn bouton_rond_ici(
    ui: &Ui,
    zone: Rect,
    id: egui::Id,
    role: Role,
    icone: Icone,
    nom: &str,
) -> Response {
    let r = ui.interact(zone, id, Sense::click_and_drag());
    nommer(ui, &r, egui::Role::Button, nom);
    let encre = fond_bouton(ui, &r, zone, role);
    let dedans = icone_du_rond(ui, zone, style::ICONE);
    icones::dessiner(ui.painter(), dedans, icone, encre);
    aide(r, nom)
}

/// Bouton d'une colonne d'icônes : son infobulle est à côté. `plein` : icône remplie.
pub fn rond_a_cote(
    ui: &Ui,
    zone: Rect,
    id: egui::Id,
    plein: bool,
    icone: Icone,
    nom: &str,
) -> Response {
    rond_a_cote_en(ui, zone, id, plein, icone, nom, None)
}

/// Le même, dans une autre encre.
fn rond_a_cote_en(
    ui: &Ui,
    zone: Rect,
    id: egui::Id,
    plein: bool,
    icone: Icone,
    nom: &str,
    encre: Option<Color32>,
) -> Response {
    let r = ui.interact(zone, id, Sense::click_and_drag());
    nommer(ui, &r, egui::Role::Button, nom);
    let encre = encre.unwrap_or(fond_bouton(ui, &r, zone, Role::Nu));
    let dedans = icone_du_rond(ui, zone, style::ICONE);
    if plein {
        icones::remplir(ui.painter(), dedans, icone, encre);
    }
    icones::dessiner(ui.painter(), dedans, icone, encre);
    aide_a_cote(r, nom)
}

/// Petite croix au bout d'une ligne, pour la retirer : le même rond sous la souris que les autres boutons à icône.
pub fn croix(ui: &Ui, centre: egui::Pos2, id: egui::Id, nom: &str) -> Response {
    let zone = Rect::from_center_size(centre, egui::Vec2::splat(style::E24));
    let r = ui.interact(zone, id, Sense::click_and_drag());
    nommer(ui, &r, egui::Role::Button, nom);
    let fort = fond_bouton(ui, &r, zone, Role::Nu);
    let encre = style::melange(style::palette().discret, fort, survol(ui, &r));
    let dedans = icone_du_rond(ui, zone, style::ICONE_PETITE);
    icones::dessiner(ui.painter(), dedans, Icone::Fermer, encre);
    r
}

/// Bouton rond à icône : `nom` en infobulle et pour le lecteur d'écran. `plein` : icône remplie (favori).
pub fn bouton_rond(ui: &mut Ui, role: Role, icone: Icone, plein: bool, nom: &str) -> Response {
    bouton_rond_en(ui, role, icone, plein, nom, None)
}

/// Le même, dans une autre encre.
fn bouton_rond_en(
    ui: &mut Ui,
    role: Role,
    icone: Icone,
    plein: bool,
    nom: &str,
    encre: Option<Color32>,
) -> Response {
    let (rect, r) =
        ui.allocate_exact_size(egui::Vec2::splat(role.hauteur()), Sense::click_and_drag());
    nommer(ui, &r, egui::Role::Button, nom);
    let encre = encre.unwrap_or(fond_bouton(ui, &r, rect, role));
    let zone = icone_du_rond(ui, rect, style::ICONE);
    if plein {
        icones::remplir(ui.painter(), zone, icone, encre);
    }
    icones::dessiner(ui.painter(), zone, icone, encre);
    aide(r, nom)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, Shape};

    /// Tout bouton rond est un vrai cercle, sur des pixels entiers, son icône exactement au milieu, quels que soient sa place, l'échelle de
    /// Windows et le zoom.
    #[test]
    fn icone_au_milieu_du_rond() {
        for ppp in [1.0, 1.1, 1.25, 1.375, 1.5, 1.65, 2.0] {
            for n in 0..12 {
                let coin = pos2(20.0 + n as f32 * 41.37, 30.0 + n as f32 * 7.13);
                for cote in [style::E24, 28.0, style::H_BOUTON, style::H_PRINCIPAL] {
                    let zone = Rect::from_min_size(coin, egui::Vec2::splat(cote));
                    let ctx = egui::Context::default();
                    ctx.set_pixels_per_point(ppp);
                    crate::polices::ensure(&ctx, false);
                    let mut formes = Vec::new();
                    for _ in 0..2 {
                        let mut sortie = ctx.run_ui(Default::default(), |ui| {
                            let id = egui::Id::unique("rond");
                            bouton_rond_ici(ui, zone, id, Role::Discret, Icone::Fermer, "x");
                        });
                        sortie.textures_delta.clear();
                        formes = sortie.shapes;
                    }
                    let mut disque = None;
                    let mut croix = Rect::NOTHING;
                    for f in &formes {
                        match &f.shape {
                            Shape::Circle(c) if c.radius > cote / 3.0 => disque = Some(*c),
                            Shape::LineSegment { points, .. } => {
                                points.iter().for_each(|p| croix.extend_with(*p));
                            }
                            Shape::Path(t) => t.points.iter().for_each(|p| croix.extend_with(*p)),
                            Shape::Rect(r) => assert!(!est_rond(r.rect), "rond en rectangle"),
                            _ => {}
                        }
                    }
                    let d = disque.expect("un cercle");
                    assert!((croix.center() - d.center).length() < 0.01, "{ppp} {cote}");
                    let bord = (d.center - egui::Vec2::splat(d.radius)) * ppp;
                    assert!(
                        (bord - bord.round()).length() < 0.01,
                        "{ppp} {cote} : {bord:?}"
                    );
                    assert!((d.center - zone.center()).length() * ppp < 1.1);
                }
            }
        }
    }
}
