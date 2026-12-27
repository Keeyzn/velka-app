//! Menu de gauche : lignes des pages et des chaînes, entières ou réduites à leur icône, et logo.
use super::*;
use crate::app::interface::icones::{self, Icone};
use crate::app::interface::style::{self, Texte};
use crate::i18n::tr;
use eframe::egui::{self, pos2, vec2, Rect, Response, Sense, TextureId, Ui, Vec2};

const H_CHAINE: f32 = style::H_LIGNE;
/// Menu des filtres qui ne tiennent pas dans leur rangée.
const LARGEUR_MENU: f32 = 260.0;
const FILTRES_VISIBLES: f32 = 8.0;

/// Filtres d'une rangée, chacun choisi ou non ; ceux qui ne tiennent pas sont dans un menu au bout, celui qui est choisi en dernier.
/// `droite` : place gardée au bout de la rangée. Rend celui qu'on clique.
pub fn filtres(ui: &mut Ui, noms: &[(&str, bool)], droite: f32) -> Option<usize> {
    let place = ui.max_rect().right() - droite - ui.cursor().left();
    let largeurs: Vec<f32> = noms.iter().map(|(t, _)| largeur_choix(ui, t)).collect();
    let montres = qui_tiennent(&largeurs, noms.iter().position(|n| n.1), place);
    let mut clic = options(ui, noms, &montres, Role::Choix);
    if montres.len() == noms.len() {
        return clic;
    }
    // Pas de place même pour celui qui est choisi : le bouton du menu le dit.
    let cache = noms
        .iter()
        .position(|n| n.1)
        .is_some_and(|i| !montres.contains(&i));
    let role = Role::Choix(cache);
    let b = bouton_rond(ui, role, Icone::Points, false, tr("Afficher plus"));
    menu_de(
        &b,
        LARGEUR_MENU,
        false,
        egui::RectAlign::BOTTOM_START,
        |ui| {
            egui::ScrollArea::vertical()
                .max_height(FILTRES_VISIBLES * (style::H_BOUTON + style::ENTRE_LIGNES))
                .show(ui, |ui| {
                    for (i, (t, actif)) in noms.iter().enumerate() {
                        if !montres.contains(&i) && ligne_menu(ui, None, t, Some(*actif)).clicked()
                        {
                            clic = Some(i);
                            ui.close();
                        }
                    }
                });
        },
    );
    clic
}

/// Chaîne d'un menu : sa photo, son nom, et une coche. `designee` : au clavier ou sous la souris.
pub fn chaine_de_menu(
    ui: &Ui,
    r: Rect,
    nom: &str,
    photo_: Option<TextureId>,
    [designee, cochee]: [bool; 2],
) -> Response {
    let id = ui.scope_id().with(("chaîne", nom));
    let rep = ui.interact(r, id, Sense::CLICK | Sense::DRAG);
    rep.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, cochee, nom));
    let etat = if designee {
        Ligne::Choisie
    } else {
        Ligne::Repos
    };
    fond_ligne(ui, &rep, r, etat);
    let p = ui.painter();
    let y = r.center().y;
    let rond = Rect::from_center_size(
        pos2(r.left() + style::E8 + style::PHOTO / 2.0, y),
        Vec2::splat(style::PHOTO),
    );
    photo(p, rond, photo_, nom);
    let encre = style::palette().texte;
    let coche = Rect::from_center_size(
        pos2(r.right() - style::E12 - style::ICONE / 2.0, y),
        Vec2::splat(style::ICONE),
    );
    if cochee {
        icones::dessiner(p, coche, Icone::Coche, encre);
    }
    let x = rond.right() + style::E10;
    ligne(
        p,
        pos2(x, y),
        nom,
        Texte::Corps,
        encre,
        coche.left() - style::E8 - x,
    );
    rep
}

/// Les filtres montrés, dans leur ordre : tous, ou les premiers et `actif`, avec la place du menu.
fn qui_tiennent(largeurs: &[f32], actif: Option<usize>, place: f32) -> Vec<usize> {
    let pas = |l: f32| l + style::E8;
    let tout: f32 = largeurs.iter().copied().map(pas).sum();
    if tout - style::E8 <= place {
        return (0..largeurs.len()).collect();
    }
    let pris = |n: usize| {
        let premiers: f32 = largeurs[..n].iter().copied().map(pas).sum();
        let cache = actif.filter(|a| *a >= n);
        premiers + cache.map_or(0.0, |a| pas(largeurs[a])) + style::H_BOUTON
    };
    let Some(n) = (0..largeurs.len()).rev().find(|n| pris(*n) <= place) else {
        return Vec::new();
    };
    (0..n).chain(actif.filter(|a| *a >= n)).collect()
}

/// Hauteur d'une chaîne ; réduite à sa photo, elle est aussi carrée que les pages au-dessus.
/// `k` : 0 dans le menu réduit, 1 dans le menu ouvert, entre les deux pendant qu'il glisse.
pub fn hauteur_chaine(k: f32) -> f32 {
    egui::lerp(style::H_BOUTON..=H_CHAINE, k)
}

/// Page du menu, ouverte ou non.
pub fn ligne_nav(ui: &mut Ui, icone: Icone, nom: &str, actif: bool, reduit: bool) -> Response {
    let h = style::H_BOUTON;
    let (r, rep) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click_and_drag());
    rep.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, actif, nom));
    let etat = if actif { Ligne::Active } else { Ligne::Repos };
    fond_ligne(ui, &rep, r, etat);
    let i = Rect::from_center_size(
        pos2(r.left() + h / 2.0, r.center().y),
        Vec2::splat(style::ICONE),
    );
    let encre = style::palette().texte;
    icones::dessiner(ui.painter(), i, icone, encre);
    if reduit {
        return aide_a_cote(rep, nom);
    }
    let x = i.right() + style::E10;
    let place = r.right() - style::E8 - x;
    let g = pos2(x, r.center().y);
    // Ouverte, elle garde sa graisse : plus gras, le nom changerait de largeur. Son fond la désigne.
    let (_, coupe) = ligne(ui.painter(), g, nom, Texte::Corps, encre, place);
    if coupe {
        aide_a_cote(rep, nom)
    } else {
        rep
    }
}

/// Fond de la recherche au repos, en part de `style::survol` ; elle se renforce sous la souris.
const RECHERCHE_REPOS: f32 = 0.7;

/// La recherche, en haut du menu : un champ qui ouvre la fenêtre de recherche. Réduite, sa loupe.
pub fn ligne_recherche(ui: &mut Ui, ouverte: bool, reduit: bool) -> Response {
    use crate::i18n::tr;
    let nom = tr("Rechercher une chaîne");
    if reduit {
        let rep = ligne_nav(ui, Icone::Recherche, nom, ouverte, true);
        // Le même écart qu'ouvert : les pages ne bougent pas quand le menu glisse.
        ui.add_space(style::E8 - style::ENTRE_LIGNES);
        return rep;
    }
    let h = style::H_BOUTON;
    let (r, rep) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click_and_drag());
    nommer(ui, &rep, egui::Role::Button, nom);
    let k = if ouverte { 1.0 } else { survol(ui, &rep) };
    let pal = style::palette();
    let p = ui.painter();
    p.rect_filled(
        r,
        style::R_LIGNE,
        style::survol(RECHERCHE_REPOS + SURVOLEE * k),
    );
    if style::contraste_eleve() {
        let trait_ = egui::Stroke::new(style::TRAIT, pal.trait_);
        p.rect_stroke(r, style::R_LIGNE, trait_, egui::StrokeKind::Inside);
    }
    let y = r.center().y;
    let i = Rect::from_center_size(pos2(r.left() + h / 2.0, y), Vec2::splat(style::ICONE));
    icones::dessiner(p, i, Icone::Recherche, pal.texte);
    let x = i.right() + style::E10;
    let place = r.right() - style::E8 - x;
    ligne(
        p,
        pos2(x, y),
        tr("Rechercher"),
        Texte::Corps,
        pal.texte,
        place,
    );
    anneau(ui, &rep, r, style::R_LIGNE, false);
    ui.add_space(style::E8 - style::ENTRE_LIGNES);
    rep
}

/// Chaîne en direct du menu.
pub struct Chaine<'a> {
    pub photo: Option<TextureId>,
    pub nom: &'a str,
    pub jeu: &'a str,
    pub spectateurs: u64,
    /// Regardée en ce moment.
    pub en_cours: bool,
}

/// Photo, nom, jeu, et spectateurs à droite. `arret_de_tab` : une seule ligne de la liste s'atteint par Tab.
/// `k` : comme `hauteur_chaine`.
pub fn ligne_chaine(ui: &mut Ui, c: &Chaine, k: f32, arret_de_tab: bool) -> Response {
    let sens = if arret_de_tab {
        Sense::click_and_drag()
    } else {
        Sense::CLICK
    };
    let taille = vec2(ui.available_width(), hauteur_chaine(k));
    let (r, rep) = ui.allocate_exact_size(taille, sens);
    rep.widget_info(|| {
        let nom = format!("{}, {}, {}", c.nom, c.jeu, spectateurs(c.spectateurs));
        egui::WidgetInfo::labeled(egui::Role::Button, true, nom)
    });
    if !ui.is_rect_visible(r) {
        return rep;
    }
    fond_ligne(ui, &rep, r, Ligne::Repos);
    let p = ui.painter();
    let a = place_photo(r, k);
    photo(p, a, c.photo, c.nom);
    if c.en_cours {
        let trait_ = egui::Stroke::new(style::TRAIT_FORT, style::palette().texte);
        p.circle_stroke(a.center(), a.width() / 2.0 + style::TRAIT_RENFORCE, trait_);
    }
    if k == 0.0 {
        return aide_a_cote(rep, format!("{}\n{}", c.nom, c.jeu).trim_end());
    }
    let gris = Texte::Second.couleur();
    let vus = crate::login::format_viewers(c.spectateurs);
    let vus = mise_en_page(p, &vus, Texte::Second, gris, f32::INFINITY, 1);
    let droite = r.right() - style::E10 - vus.size().x;
    let x = a.right() + style::E10;
    let coupe = deux_lignes(
        p,
        pos2(x, r.center().y),
        c.nom,
        [c.jeu, ""],
        droite - style::E8 - x,
    );
    p.galley(pos2(droite, r.center().y - vus.size().y / 2.0), vus, gris);
    if coupe {
        aide(rep, c.nom)
    } else {
        rep
    }
}

/// Même place qu'une chaîne, en attendant la liste.
pub fn ligne_chaine_attente(ui: &mut Ui, k: f32, avance: &Avance) {
    let taille = vec2(ui.available_width(), hauteur_chaine(k));
    let (r, _) = ui.allocate_exact_size(taille, Sense::hover());
    let a = place_photo(r, k);
    formes(ui.painter(), r, avance, style::survol(1.0), |p, gris| {
        p.circle_filled(a.center(), a.width() / 2.0, gris);
        if k > 0.0 {
            let g = pos2(a.right() + style::E10, r.center().y);
            deux_lignes_attente(p, g, r.right() - g.x, gris);
        }
    });
}

fn place_photo(r: Rect, k: f32) -> Rect {
    // Réduite, la ligne est un carré : au milieu.
    let x = r.left() + egui::lerp(style::H_BOUTON / 2.0..=style::E8 + style::PHOTO / 2.0, k);
    Rect::from_center_size(pos2(x, r.center().y), Vec2::splat(style::PHOTO))
}

/// Coins de l'image du logo, en part de sa largeur.
const COINS_DU_LOGO: f32 = 0.234;

/// Le logo en grand, seul au milieu d'un écran : un trait le détache d'une page sombre.
pub fn logo_en_grand(ui: &Ui, r: Rect) {
    logo(ui, r);
    if !style::clair() {
        let trait_ = egui::Stroke::new(style::TRAIT, style::palette().trait_);
        let coins = r.width() * COINS_DU_LOGO;
        let dehors = egui::StrokeKind::Outside;
        ui.painter().rect_stroke(r, coins, trait_, dehors);
    }
}

/// Logo de l'appli, chargé une fois.
pub fn logo(ui: &Ui, r: Rect) {
    let ctx = ui.ctx();
    let cle = egui::Id::unique("logo_velka");
    let deja = ctx.data(|d| d.get_temp::<egui::TextureHandle>(cle));
    let texture = deja.or_else(|| {
        let i = crate::icone::window_icon()?;
        let taille = [i.width as usize, i.height as usize];
        let img = egui::ColorImage::from_rgba_unmultiplied(taille, &i.rgba);
        let options =
            egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
        let t = ctx.load_texture("logo_velka", img, options);
        ctx.data_mut(|d| d.insert_temp(cle, t.clone()));
        Some(t)
    });
    if let Some(t) = texture {
        image(ui.painter(), r, t.id(), Default::default(), IMAGE_ENTIERE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_filtre_choisi_reste_visible() {
        let l = [80.0; 6];
        assert_eq!(qui_tiennent(&l, Some(0), 1000.0), [0, 1, 2, 3, 4, 5]);
        assert_eq!(qui_tiennent(&l, Some(5), 520.0), [0, 1, 2, 3, 4, 5]);
        assert_eq!(qui_tiennent(&l, Some(0), 519.0), [0, 1, 2, 3, 4]);
        assert_eq!(qui_tiennent(&l, Some(0), 310.0), [0, 1, 2]);
        assert_eq!(qui_tiennent(&l, Some(4), 310.0), [0, 1, 4]);
        assert_eq!(qui_tiennent(&l, None, 40.0), [0usize; 0]);
        assert_eq!(qui_tiennent(&l, Some(1), 100.0), [0usize; 0]);
    }
}
