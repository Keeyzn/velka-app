//! Carte d'un live.
use super::*;
use crate::app::interface::icones::{self, Icone};
use crate::app::interface::style::{self, Texte};
use eframe::egui::{
    self, pos2, vec2, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, TextureId, Ui,
};

/// Contenu d'une carte (choisie par l'utilisateur, « B1 ») : l'image et les spectateurs dessus à droite ; dessous, la photo,
/// le titre du live, puis le nom et le jeu.
pub struct Carte<'a> {
    pub apercu: Option<TextureId>,
    pub photo: Option<TextureId>,
    pub titre: &'a str,
    pub nom: &'a str,
    pub jeu: &'a str,
    pub spectateurs: u64,
    pub contour: Contour,
}

/// Quand la carte est entourée.
#[derive(Clone, Copy, PartialEq)]
pub enum Contour {
    SousLaSouris,
    /// Désignée, ou cochée.
    Toujours,
    /// Une autre est désignée.
    Jamais,
}

/// Au survol, l'image grossit très peu, dans son cadre.
const ZOOM_SURVOL: f32 = 0.03;

/// Aperçu en 16:9.
fn hauteur_image(l: f32) -> f32 {
    (l / super::images::SEIZE_NEUVIEMES).round()
}

/// Hauteur d'une carte de largeur `l`.
pub fn hauteur_carte(l: f32) -> f32 {
    hauteur_image(l) + style::E12 + Texte::Fort.interligne() + Texte::Second.interligne()
}

pub fn carte(ui: &mut Ui, l: f32, c: &Carte) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(l, hauteur_carte(l)), Sense::click_and_drag());
    let titre = if c.titre.trim().is_empty() {
        c.nom
    } else {
        c.titre.trim()
    };
    r.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            format!(
                "{}, {titre}, {}, {}",
                c.nom,
                c.jeu,
                super::spectateurs(c.spectateurs),
            ),
        )
    });
    suivre_au_clavier(&r);
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let p = ui.painter();
    let pal = style::palette();
    let img = Rect::from_min_size(rect.min, vec2(l, hauteur_image(l)));
    let coins = CornerRadius::same(style::R_IMAGE);
    let k = match c.contour {
        Contour::SousLaSouris => survol(ui, &r),
        Contour::Toujours => 1.0,
        Contour::Jamais => 0.0,
    };
    match c.apercu {
        Some(t) => {
            let uv = uv_couvrir(img.size(), 0.5);
            let uv = Rect::from_center_size(uv.center(), uv.size() / (1.0 + ZOOM_SURVOL * k));
            image(p, img, t, coins, uv);
        }
        None => {
            sans_image(p, img);
        }
    }
    if k > 0.0 {
        p.rect_stroke(
            img,
            coins,
            Stroke::new(style::TRAIT_FORT, pal.texte.gamma_multiply(k)),
            StrokeKind::Outside,
        );
    }
    pastille_live(p, img, &nombre(c.spectateurs));
    let (ph, texte) = pied(rect, img);
    photo(p, ph, c.photo, c.nom);
    let second = if titre == c.nom {
        [c.jeu, ""]
    } else {
        [c.nom, c.jeu]
    };
    let coupe = deux_lignes(p, texte, titre, second, rect.right() - texte.x);
    anneau(ui, &r, img, style::R_IMAGE, false);
    // Titre coupé : entier en infobulle.
    if coupe {
        aide(r, titre)
    } else {
        r
    }
}

/// Aperçu d'une vidéo, ou sa place tant qu'il n'est pas là.
pub fn apercu(p: &egui::Painter, r: Rect, image_: Option<TextureId>) {
    let coins = CornerRadius::same(style::R_IMAGE);
    match image_ {
        Some(t) => image(p, r, t, coins, uv_couvrir(r.size(), 0.5)),
        None => sans_image(p, r),
    }
}

fn sans_image(p: &egui::Painter, r: Rect) {
    let pal = style::palette();
    p.rect_filled(r, CornerRadius::same(style::R_IMAGE), pal.puce);
    let place = Rect::from_center_size(r.center(), egui::Vec2::splat(style::ICONE_ABSENTE));
    icones::dessiner(p, place, Icone::TvLecture, pal.discret);
}

/// Coche d'une carte qu'on choisit parmi d'autres, en haut à gauche de son image. `r` : ce qu'a rendu `carte`.
pub fn case(ui: &Ui, r: &Response, cochee: bool, nom: &str) {
    let actif = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, actif, cochee, nom));
    let coin = r.rect.min + egui::Vec2::splat(style::E10);
    let rond = Rect::from_min_size(coin, egui::Vec2::splat(style::E24));
    let p = ui.painter();
    let rayon = style::E24 / 2.0;
    if cochee {
        let (fond, encre) = style::accent_sur_image();
        p.circle_filled(rond.center(), rayon, fond);
        icones::dessiner(p, rond.shrink(style::E4), Icone::Coche, encre);
    } else {
        let voile = style::voile(style::VOILE_PASTILLE);
        let trait_ = Stroke::new(style::TRAIT_FORT, style::BLANC);
        p.circle_filled(rond.center(), rayon, voile);
        p.circle_stroke(rond.center(), rayon - style::TRAIT, trait_);
    }
}

/// Même place qu'une carte, en attendant les lives.
pub fn carte_attente(ui: &mut Ui, l: f32, a: &Avance) {
    let (rect, _) = ui.allocate_exact_size(vec2(l, hauteur_carte(l)), Sense::hover());
    let img = Rect::from_min_size(rect.min, vec2(l, hauteur_image(l)));
    let (ph, texte) = pied(rect, img);
    formes(ui.painter(), rect, a, style::palette().puce, |p, gris| {
        p.rect_filled(img, CornerRadius::same(style::R_IMAGE), gris);
        p.circle_filled(ph.center(), ph.width() / 2.0, gris);
        deux_lignes_attente(p, texte, rect.right() - texte.x, gris);
    });
}

/// Sous l'image : la photo, et le début du texte (centré en hauteur sur elle).
fn pied(rect: Rect, img: Rect) -> (Rect, egui::Pos2) {
    let y = (img.bottom() + style::E12 + rect.bottom()) / 2.0;
    let ph = Rect::from_center_size(
        pos2(rect.left() + style::PHOTO_CARTE / 2.0, y),
        egui::Vec2::splat(style::PHOTO_CARTE),
    );
    (ph, pos2(ph.right() + style::E12, y))
}

/// Entre deux cartes, et entre deux rangées (plus grand : le texte d'une carte reste à son image).
const ECART: f32 = 22.0;
const ECART_RANGEES: f32 = style::E24;
/// Largeur visée d'une carte : trois colonnes dans la fenêtre par défaut.
const CARTE_MIN: f32 = 190.0;
const CARTE_MAX: f32 = 320.0;
/// Colonnes et largeur d'une carte dans `dispo` : trois en général, plus dans une grande fenêtre.
pub fn colonnes(dispo: f32) -> (usize, f32) {
    let max = ((dispo + ECART) / (CARTE_MIN + ECART)).floor().max(1.0);
    let n = ((dispo + ECART) / (CARTE_MAX + ECART))
        .ceil()
        .clamp(1.0, max);
    let n = if max >= 3.0 { n.max(3.0) } else { n };
    (n as usize, ((dispo - ECART * (n - 1.0)) / n).floor())
}

/// Jaquette d'une catégorie, en 3:4.
pub fn hauteur_jaquette(l: f32) -> f32 {
    (l * 4.0 / 3.0).round()
}

/// La même, avec le nom et les spectateurs dessous.
pub fn hauteur_de_jaquette_avec_texte(l: f32) -> f32 {
    hauteur_jaquette(l) + style::E12 + Texte::Fort.interligne() + Texte::Second.interligne()
}

/// L'image entière d'une jaquette, ou un fond gris. `k` : avancement du survol.
pub fn image_de_jaquette(p: &egui::Painter, r: Rect, image_: Option<TextureId>, k: f32) {
    let coins = CornerRadius::same(style::R_IMAGE);
    let pal = style::palette();
    match image_ {
        Some(t) => {
            let uv = Rect::from_center_size(
                IMAGE_ENTIERE.center(),
                IMAGE_ENTIERE.size() / (1.0 + ZOOM_SURVOL * k),
            );
            image(p, r, t, coins, uv);
        }
        None => {
            p.rect_filled(r, coins, pal.puce);
            let zone = Rect::from_center_size(r.center(), egui::Vec2::splat(style::ICONE_ABSENTE));
            icones::dessiner(p, zone, Icone::TvLecture, pal.discret);
        }
    }
}

/// Jaquette dans une ligne de liste.
pub fn petite_jaquette(p: &egui::Painter, r: Rect, image_: Option<TextureId>) {
    let coins = CornerRadius::same(style::R_MINI);
    match image_ {
        Some(t) => image(p, r, t, coins, IMAGE_ENTIERE),
        None => {
            p.rect_filled(r, coins, style::palette().puce);
        }
    }
}

/// Catégorie : sa jaquette, son nom, ses spectateurs.
pub fn jaquette(
    ui: &mut Ui,
    l: f32,
    image: Option<TextureId>,
    nom: &str,
    spectateurs: u64,
) -> Response {
    let taille = vec2(l, hauteur_de_jaquette_avec_texte(l));
    let (rect, r) = ui.allocate_exact_size(taille, Sense::click_and_drag());
    let nb = super::spectateurs(spectateurs);
    nommer(ui, &r, egui::Role::Button, &format!("{nom} {nb}"));
    suivre_au_clavier(&r);
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let p = ui.painter();
    let img = Rect::from_min_size(rect.min, vec2(l, hauteur_jaquette(l)));
    let k = survol(ui, &r);
    image_de_jaquette(p, img, image, k);
    if k > 0.0 {
        let trait_ = Stroke::new(style::TRAIT_FORT, style::palette().texte.gamma_multiply(k));
        p.rect_stroke(img, style::R_IMAGE, trait_, StrokeKind::Outside);
    }
    let g = pos2(
        rect.left(),
        (img.bottom() + style::E12 + rect.bottom()) / 2.0,
    );
    let coupe = deux_lignes(p, g, nom, [&nb, ""], l);
    anneau(ui, &r, img, style::R_IMAGE, false);
    if coupe {
        aide(r, nom)
    } else {
        r
    }
}

/// Même place qu'une jaquette, en attendant.
pub fn jaquette_attente(ui: &mut Ui, l: f32, a: &Avance) {
    let taille = vec2(l, hauteur_de_jaquette_avec_texte(l));
    let (rect, _) = ui.allocate_exact_size(taille, Sense::hover());
    let img = Rect::from_min_size(rect.min, vec2(l, hauteur_jaquette(l)));
    let g = pos2(
        rect.left(),
        (img.bottom() + style::E12 + rect.bottom()) / 2.0,
    );
    formes(ui.painter(), rect, a, style::palette().puce, |p, gris| {
        p.rect_filled(img, style::R_IMAGE, gris);
        deux_lignes_attente(p, g, l, gris);
    });
}

/// Entre deux jaquettes, plus étroites que les cartes ; et leur largeur, au moins.
const ECART_JAQUETTES: f32 = 18.0;
const JAQUETTE_MIN: f32 = 140.0;

/// Colonnes de jaquettes dans `dispo` : leur nombre, leur largeur, et l'espace entre deux.
pub fn colonnes_de_jaquettes(dispo: f32) -> (usize, f32, f32) {
    let e = ECART_JAQUETTES;
    let n = ((dispo + e) / (JAQUETTE_MIN + e)).floor().max(1.0);
    let l = ((dispo - e * (n - 1.0)) / n).floor();
    (n as usize, l, ecart(dispo, n as usize, l))
}

/// `n` jaquettes en rangées de même largeur.
pub fn grille_de_jaquettes(ui: &mut Ui, n: usize, jaquette: impl FnMut(&mut Ui, f32, usize)) {
    let (par_ligne, l, _) = colonnes_de_jaquettes(ui.available_width());
    rangees(ui, n, (par_ligne, l), jaquette);
}

/// Espace entre `n` colonnes de largeur `l`. Ce que l'arrondi des largeurs laisse y va : la dernière touche la marge, comme les boutons
/// au-dessus.
fn ecart(dispo: f32, n: usize, l: f32) -> f32 {
    if n > 1 {
        (dispo - l * n as f32) / (n - 1) as f32
    } else {
        ECART
    }
}

/// `n` cartes en rangées de même largeur.
pub fn grille(ui: &mut Ui, n: usize, carte: impl FnMut(&mut Ui, f32, usize)) {
    let mesures = colonnes(ui.available_width());
    rangees(ui, n, mesures, carte);
}

fn rangees(
    ui: &mut Ui,
    n: usize,
    (par_ligne, l): (usize, f32),
    mut carte: impl FnMut(&mut Ui, f32, usize),
) {
    let ecart = ecart(ui.available_width(), par_ligne, l);
    for debut in (0..n).step_by(par_ligne) {
        if debut > 0 {
            ui.add_space(ECART_RANGEES);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = ecart;
            for i in debut..(debut + par_ligne).min(n) {
                ui.push_id(i, |ui| carte(ui, l, i));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les cartes remplissent la ligne sans dépasser, trois au moins dès que la place le permet.
    #[test]
    fn cartes_dans_la_largeur() {
        for dispo in [160.0, 420.0, 643.0, 928.0, 1300.0, 2400.0] {
            let (n, l) = colonnes(dispo);
            assert!(l * n as f32 + ECART * (n as f32 - 1.0) <= dispo + 0.5);
            assert!(l >= CARTE_MIN - 1.0 || n == 1, "{dispo} : {n} de {l}");
        }
        assert_eq!(colonnes(928.0).0, 3);
        assert_eq!(colonnes(643.0).0, 3);
    }
}
