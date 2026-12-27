//! Réglages : un panneau de lignes. Une ligne a son nom, une précision, une explication derrière le « i », et sa commande à droite ;
//! une commande trop large pour la ligne passe dessous.
use super::*;
use crate::app::interface::icones::{self, Icone};
use crate::app::interface::style::{self, Texte};
use eframe::egui::{self, pos2, vec2, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui};

/// Une ligne, au moins ; au-dessus et au-dessous de son texte.
const H_LIGNE: f32 = style::H_LIGNE_HAUTE;
const MARGE_V: f32 = style::E10;
/// L'icône « i », et la place qu'elle prend après le nom.
const INFO: f32 = style::ICONE_PETITE;
const PLACE_INFO: f32 = INFO + style::E8;
const CURSEUR: f32 = 180.0;
const VALEUR: f32 = 52.0;
/// Au-delà, la valeur d'une liste est coupée.
const LISTE_MAX: f32 = 320.0;
/// Aperçu d'un thème : sa part du menu, ses barres et ses blocs.
const PART_MENU: f32 = 0.26;
const BARRE: f32 = 5.0;
/// Mise en évidence d'une ligne qu'on vient de demander (secondes).
const MONTREE: f64 = 1.8;
/// Anneau d'un choix (thème, couleur) : son écart avec lui.
const ECART_CHOISI: f32 = 3.0;

/// Fond d'une commande posée sur un panneau : elle s'en détache dans chaque thème.
pub(super) fn fond_de_commande() -> egui::Color32 {
    let p = style::palette();
    if style::clair() {
        p.fond
    } else {
        p.puce
    }
}

/// Panneau d'un groupe de réglages.
pub fn panneau(ui: &mut Ui, contenu: impl FnOnce(&mut Ui)) {
    let marge = egui::Margin::symmetric(style::E20 as i8, style::E4 as i8);
    egui::Frame::NONE
        .fill(style::palette().cote)
        .corner_radius(CornerRadius::same(style::R_LISTE))
        .inner_margin(marge)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            contenu(ui);
        });
}

/// Trait entre deux lignes d'un panneau.
pub fn separer(ui: &Ui) {
    let r = ui.available_rect_before_wrap();
    let trait_ = Stroke::new(style::TRAIT, style::palette().trait_);
    ui.painter().hline(r.x_range(), r.top(), trait_);
}

/// Ce que fait un clic n'importe où sur la ligne.
#[derive(Clone, Copy, PartialEq)]
pub enum Clic {
    Rien,
    /// Activé ou non.
    Bascule(bool),
    /// Une action, dite par le nom de la ligne : son icône est au bout.
    Action(Icone),
}

#[derive(Clone, Copy)]
pub struct Reglage<'a> {
    pub nom: &'a str,
    pub precision: &'a str,
    /// La précision se clique : elle mène ailleurs.
    pub lien: bool,
    pub aide: Option<&'a str>,
    pub clic: Clic,
    /// Largeur de la commande que dessine `contenu` ; 0 : aucune.
    pub commande: f32,
    /// Toujours sous le nom : un champ.
    pub dessous: bool,
    /// Hauteur de la commande.
    pub hauteur: f32,
    /// Heure à laquelle la ligne a été demandée : elle est mise en évidence un instant.
    pub montree: Option<f64>,
}

impl<'a> Reglage<'a> {
    pub fn new(nom: &'a str) -> Self {
        Self {
            nom,
            precision: "",
            lien: false,
            aide: None,
            clic: Clic::Rien,
            commande: 0.0,
            dessous: false,
            hauteur: style::H_BOUTON,
            montree: None,
        }
    }
}

/// Ce qui a été cliqué : la ligne (`Clic`), sa précision.
#[derive(Default)]
pub struct Clics {
    pub ligne: bool,
    pub lien: bool,
}

/// Une ligne ; `contenu` dessine la commande, à droite ou dessous. À mettre dans un `push_id` propre à la ligne.
pub fn ligne_de_reglage(ui: &mut Ui, l: &Reglage, contenu: impl FnOnce(&mut Ui)) -> Clics {
    let pal = style::palette();
    let large = ui.available_width();
    let commande = match l.clic {
        Clic::Rien => l.commande,
        Clic::Bascule(_) => style::BASCULE.x,
        Clic::Action(_) => style::H_BOUTON,
    };
    let info = if l.aide.is_some() { PLACE_INFO } else { 0.0 };
    let l_nom = largeur_texte(ui, l.nom, Texte::Corps);
    let serre = l_nom + info + style::E20 + commande > large;
    let dessous = l.clic == Clic::Rien && (l.dessous || serre);
    let place = if dessous || commande == 0.0 {
        large
    } else {
        large - commande - style::E20
    };
    let p = ui.painter().clone();
    let nom = mise_en_page(&p, l.nom, Texte::Corps, pal.texte, place - info, usize::MAX);
    let precision = (!l.precision.is_empty()).then(|| {
        let g = Texte::Second;
        mise_en_page(&p, l.precision, g, pal.discret, place, usize::MAX)
    });
    let h_texte = nom.size().y + precision.as_ref().map_or(0.0, |g| g.size().y);
    let mut h = h_texte + 2.0 * MARGE_V;
    if dessous && commande > 0.0 {
        h += l.hauteur + MARGE_V;
    }
    let (r, texte) = ui.allocate_exact_size(vec2(large, h.max(H_LIGNE)), Sense::hover());
    // Le nom et la précision ne sont que peints : le lecteur d'écran les a ici.
    let dit = format!("{}. {}", l.nom, l.precision);
    nommer(
        ui,
        &texte,
        egui::Role::Label,
        dit.trim_end_matches([' ', '.']),
    );

    if let Some(debut) = l.montree {
        mettre_en_evidence(ui, r, debut);
    }
    let mut clics = Clics::default();
    // Avant le « i » et le lien, posés dessus.
    if l.clic != Clic::Rien {
        clics.ligne = toute_la_ligne(ui, r, l).clicked();
    }
    let haut = if dessous && commande > 0.0 {
        r.top() + MARGE_V
    } else {
        r.center().y - h_texte / 2.0
    };
    let fin_du_nom = nom.size();
    p.galley(pos2(r.left(), haut), nom, pal.texte);
    if let Some(t) = l.aide {
        let x = r.left() + fin_du_nom.x + style::E8 + INFO / 2.0;
        let y = haut + Texte::Corps.interligne() / 2.0;
        explication(ui, pos2(x, y), l.nom, t);
    }
    if let Some(g) = precision {
        let place = Rect::from_min_size(pos2(r.left(), haut + fin_du_nom.y), g.size());
        if l.lien {
            clics.lien = lien_ici(ui, place, l.precision, g);
        } else {
            p.galley(place.min, g, pal.discret);
        }
    }
    if l.clic == Clic::Rien && commande > 0.0 {
        let zone = if dessous {
            Rect::from_min_max(pos2(r.left(), haut + h_texte + MARGE_V), r.max)
                .with_max_y(haut + h_texte + MARGE_V + l.hauteur)
        } else {
            Rect::from_min_max(pos2(r.right() - commande, r.top()), r.max)
        };
        // De gauche à droite, même calée à droite : Tab suit l'ordre affiché. Sa largeur est exacte.
        rangee(ui, zone, false, contenu);
    }
    clics
}

fn mettre_en_evidence(ui: &Ui, r: Rect, debut: f64) {
    let age = ui.input(|i| i.time) - debut;
    let k = ((MONTREE - age) / MONTREE).clamp(0.0, 1.0) as f32;
    if k > 0.0 {
        let zone = r.expand2(vec2(style::E12, -style::E4));
        let fond = style::survol((2.0 * k).min(1.0));
        ui.painter().rect_filled(zone, style::R_LIGNE, fond);
        ui.ctx().request_repaint();
    }
}

/// L'interrupteur ou l'icône d'action, au bout d'une ligne qui se clique en entier.
fn toute_la_ligne(ui: &Ui, r: Rect, l: &Reglage) -> Response {
    let id = ui.scope_id().with("ligne");
    let rep = ui.interact(r, id, Sense::click_and_drag());
    let bout = |taille: egui::Vec2| {
        let centre = pos2(r.right() - taille.x / 2.0, r.center().y);
        Rect::from_center_size(centre, taille)
    };
    match l.clic {
        Clic::Bascule(on) => {
            let actif = ui.is_enabled();
            rep.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, actif, on, l.nom));
            let piste = bout(style::BASCULE);
            peindre_bascule(ui, &rep, piste, on);
            anneau(ui, &rep, piste, style::R_PILULE, false);
        }
        Clic::Action(icone) => {
            nommer(ui, &rep, egui::Role::Button, l.nom);
            let rond = bout(egui::Vec2::splat(style::H_BOUTON));
            let encre = fond_bouton(ui, &rep, rond, Role::Panneau);
            let dedans = Rect::from_center_size(rond.center(), egui::Vec2::splat(style::ICONE));
            icones::dessiner(ui.painter(), dedans, icone, encre);
        }
        Clic::Rien => {}
    }
    suivre_au_clavier(&rep);
    rep
}

/// Le même interrupteur partout : au bout d'une ligne de réglage ou de menu.
pub(super) fn peindre_bascule(ui: &Ui, rep: &Response, piste: Rect, on: bool) {
    let pal = style::palette();
    let k = style::anime(ui.ctx(), rep.id.with("on"), on, style::duree_d_un_choix());
    let survole = survol(ui, rep);
    let p = ui.painter();
    let eteinte = style::melange(fond_de_commande(), pal.texte, 0.09 * survole);
    let allumee = style::melange(pal.accent, pal.fond, 0.16 * survole);
    p.rect_filled(piste, style::R_PILULE, style::melange(eteinte, allumee, k));
    let contour = style::melange(pal.discret, allumee, k);
    let trait_ = Stroke::new(style::TRAIT, contour);
    p.rect_stroke(piste, style::R_PILULE, trait_, StrokeKind::Inside);
    let rayon = piste.height() / 2.0;
    let x = egui::lerp(piste.x_range().shrink(rayon), k);
    let encre = style::melange(pal.texte, pal.sur_accent, k);
    p.circle_filled(pos2(x, piste.center().y), rayon - ECART_CHOISI, encre);
}

/// Le « i » : l'explication complète, au survol, au clavier ou d'un clic.
fn explication(ui: &Ui, centre: egui::Pos2, nom: &str, t: &str) {
    let zone = Rect::from_center_size(centre, egui::Vec2::splat(style::E24));
    let r = ui.interact(zone, ui.scope_id().with("info"), Sense::click_and_drag());
    let dit = format!("{nom} : {t}");
    nommer(ui, &r, egui::Role::Button, &dit);
    suivre_au_clavier(&r);
    let pal = style::palette();
    let encre = style::melange(pal.discret, pal.texte, survol(ui, &r));
    let dedans = Rect::from_center_size(centre, egui::Vec2::splat(INFO));
    icones::dessiner(ui.painter(), dedans, Icone::Info, encre);
    anneau(ui, &r, zone.shrink(2.0), style::R_PILULE, false);
    if r.clicked() {
        r.request_focus();
    }
    if r.has_focus() {
        r.show_tooltip_text(t);
    } else {
        r.on_hover_text(t);
    }
}

/// Texte souligné qui mène ailleurs.
fn lien_ici(ui: &Ui, r: Rect, t: &str, g: std::sync::Arc<egui::Galley>) -> bool {
    // Une cible de 24 au moins, plus haute que le texte.
    let zone = r.expand2(vec2(0.0, (style::E24 - r.height()).max(0.0) / 2.0));
    let rep = ui.interact(zone, ui.scope_id().with("lien"), Sense::click_and_drag());
    nommer(ui, &rep, egui::Role::Link, t);
    suivre_au_clavier(&rep);
    let pal = style::palette();
    let encre = style::melange(pal.discret, pal.texte, survol(ui, &rep));
    let p = ui.painter();
    // Chaque ligne est soulignée à sa largeur.
    for rang in &g.rows {
        let l = rang.rect().translate(r.min.to_vec2());
        p.hline(l.x_range(), l.bottom() - 1.0, (style::TRAIT, encre));
    }
    p.galley_with_override_text_color(r.min, g, encre);
    anneau(ui, &rep, r, style::R_LIGNE, false);
    rep.clicked()
}

/// Valeur choisie dans une liste : la liste s'ouvre avec `menu_de`.
pub fn bouton_de_liste(ui: &mut Ui, nom: &str, valeur: &str) -> Response {
    let l = largeur_de_liste(ui, valeur);
    let (r, rep) = ui.allocate_exact_size(vec2(l, style::H_BOUTON), Sense::click_and_drag());
    nommer(ui, &rep, egui::Role::ComboBox, &format!("{nom} : {valeur}"));
    suivre_au_clavier(&rep);
    let encre = fond_bouton(ui, &rep, r, Role::Panneau);
    let p = ui.painter();
    let x = r.right() - style::E12 - style::ICONE / 2.0;
    let fleche = Rect::from_center_size(pos2(x, r.center().y), egui::Vec2::splat(style::ICONE));
    icones::dessiner(p, fleche, Icone::ChevronBas, encre);
    let g = pos2(r.left() + style::E16, r.center().y);
    let place = fleche.left() - style::E8 - g.x + style::TRAIT;
    let (_, coupe) = ligne(p, g, valeur, Texte::Corps, encre, place);
    if coupe {
        aide(rep, valeur)
    } else {
        rep
    }
}

/// La section ouverte, quand la fenêtre est trop étroite pour leur colonne : un clic ouvre leur liste.
pub fn bouton_de_section(ui: &mut Ui, icone: Icone, nom: &str) -> Response {
    let fleche = style::E8 + style::ICONE;
    let l = largeur_bouton(ui, Role::Discret, true, nom) + fleche;
    let l = l.min(ui.available_width());
    let (r, rep) = ui.allocate_exact_size(vec2(l, style::H_BOUTON), Sense::click_and_drag());
    nommer(ui, &rep, egui::Role::ComboBox, nom);
    let encre = fond_bouton(ui, &rep, r, Role::Discret);
    let p = ui.painter();
    let place = |x: f32| {
        let coin = pos2(x, r.center().y - style::ICONE / 2.0);
        Rect::from_min_size(coin, egui::Vec2::splat(style::ICONE))
    };
    let gauche = place(r.left() + style::E16);
    icones::dessiner(p, gauche, icone, encre);
    let droite = place(r.right() - style::E12 - style::ICONE);
    icones::dessiner(p, droite, Icone::ChevronBas, encre);
    let g = pos2(gauche.right() + style::E8, r.center().y);
    let l = droite.left() - style::E4 - g.x;
    ligne(p, g, nom, Texte::Fort, encre, l);
    rep
}

pub fn largeur_de_liste(ui: &Ui, valeur: &str) -> f32 {
    let l = largeur_texte(ui, valeur, Texte::Corps).ceil();
    (l + style::E16 + style::E8 + style::ICONE + style::E12).min(LISTE_MAX)
}

pub const fn largeur_du_curseur() -> f32 {
    CURSEUR + style::E12 + VALEUR
}

/// Curseur entre `min` et `max`, par pas de `pas`, et sa valeur écrite. Rend la nouvelle valeur.
pub fn curseur_de_reglage(
    ui: &mut Ui,
    nom: &str,
    valeur: f32,
    [min, max, pas]: [f32; 3],
    ecrite: &str,
) -> Option<f32> {
    let taille = vec2(largeur_du_curseur(), style::H_BOUTON);
    let (r, _) = ui.allocate_exact_size(taille, Sense::hover());
    let encre = style::palette().texte;
    let mut voulue = None;
    let zone = r.with_max_x(r.left() + CURSEUR);
    ui.scope_builder(egui::UiBuilder::new().max_rect(zone), |ui| {
        let part = (valeur - min) / (max - min);
        let dims = [CURSEUR, style::H_BOUTON];
        let nom = format!("{nom} : {ecrite}");
        let (rep, v) = curseur_en(ui, dims, part, pas / (max - min), &nom, encre);
        suivre_au_clavier(&rep);
        let ronde = |v: f32| min + ((v * (max - min)) / pas).round() * pas;
        voulue = v.map(ronde).filter(|v| (v - valeur).abs() > pas / 2.0);
    });
    let g = mise_en_page(ui.painter(), ecrite, Texte::Corps, encre, VALEUR, 1);
    let coin = pos2(r.right() - g.size().x, r.center().y - g.size().y / 2.0);
    ui.painter().galley(coin, g, encre);
    voulue
}

/// Champ de recherche : sa loupe, et une croix pour l'effacer. `fond` : sa couleur sur ce qui le porte.
pub fn champ_de_recherche(
    ui: &mut Ui,
    r: Rect,
    id: egui::Id,
    texte: &mut String,
    nom: &str,
    fond: egui::Color32,
) -> Response {
    let pal = style::palette();
    let p = ui.painter().clone();
    p.rect_filled(r, style::R_LIGNE, fond);
    let y = r.center().y;
    let loupe = Rect::from_center_size(
        pos2(r.left() + r.height() / 2.0, y),
        egui::Vec2::splat(style::ICONE),
    );
    icones::dessiner(&p, loupe, Icone::Recherche, pal.texte);
    let mut dedans = r;
    dedans.min.x = loupe.right() + style::E10;
    dedans.max.x -= if texte.is_empty() {
        style::E12
    } else {
        style::H_BOUTON
    };
    if texte.is_empty() {
        let g = dedans.left_center();
        let (_, coupe) = ligne(&p, g, nom, Texte::Corps, pal.discret, dedans.width());
        if coupe {
            ui.interact(r, id.with("aide"), Sense::hover())
                .on_hover_text(nom);
        }
    }
    let rep = saisie_nue(ui, dedans, id, texte, nom);
    if rep.has_focus() {
        let trait_ = Stroke::new(style::TRAIT_FORT, pal.texte);
        p.rect_stroke(r, style::R_LIGNE, trait_, StrokeKind::Inside);
    } else if style::contraste_eleve() {
        let trait_ = Stroke::new(style::TRAIT, pal.trait_);
        p.rect_stroke(r, style::R_LIGNE, trait_, StrokeKind::Inside);
    }
    if !texte.is_empty() {
        let centre = pos2(r.right() - r.height() / 2.0, y);
        let t = crate::i18n::tr("Effacer la recherche");
        let b = croix(ui, centre, id.with("croix"), t);
        if aide(b, t).clicked() {
            texte.clear();
            rep.request_focus();
        }
    }
    rep
}

/// Une langue ou un périphérique dans une liste : son nom, un second nom en gris, une coche.
pub fn ligne_a_cocher(ui: &mut Ui, t: &str, second: &str, on: bool) -> Response {
    let rep = ligne_menu(ui, None, t, Some(on));
    if !second.is_empty() {
        let r = rep.rect;
        let x = r.left() + style::E12 + largeur_texte(ui, t, Texte::Corps) + style::E12;
        let place = r.right() - style::ICONE - 2.0 * style::E12 - x;
        let gris = style::palette().discret;
        let g = pos2(x, r.center().y);
        ligne(ui.painter(), g, second, Texte::Second, gris, place);
    }
    // Coupé : entier en infobulle.
    let place = rep.rect.width() - style::ICONE - 3.0 * style::E12;
    if largeur_texte(ui, t, Texte::Corps) > place {
        aide(rep, t)
    } else {
        rep
    }
}

/// Anneau autour de ce qui est choisi, et celui du clavier plus loin.
fn anneau_choisi(ui: &Ui, rep: &Response, r: Rect, rayon: u8, choisi: bool) {
    let mut dehors = r;
    if choisi {
        dehors = r.expand(ECART_CHOISI);
        let trait_ = Stroke::new(style::TRAIT_FORT, style::palette().texte);
        let coins = CornerRadius::same(rayon.saturating_add(ECART_CHOISI as u8));
        let p = ui.painter();
        p.rect_stroke(dehors, coins, trait_, StrokeKind::Outside);
        dehors = dehors.expand(style::TRAIT_FORT);
    }
    anneau(ui, rep, dehors, rayon.saturating_add(4), false);
}

/// Hauteur d'un aperçu de thème de cette largeur, son nom compris.
pub fn hauteur_d_apercu(largeur: f32) -> f32 {
    image_d_apercu(largeur) + style::E8 + Texte::Corps.interligne()
}

fn image_d_apercu(largeur: f32) -> f32 {
    (largeur / 1.6).round()
}

/// Un thème en petit : le menu, une grande image et deux cartes, dans ses couleurs. `theme` : 0 à 2, au-delà celui du système.
pub fn apercu_de_theme(ui: &Ui, r: Rect, nom: &str, theme: u8, choisi: bool) -> Response {
    let rep = ui.interact(
        r,
        ui.scope_id().with(("theme", theme)),
        Sense::click_and_drag(),
    );
    rep.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, choisi, nom));
    suivre_au_clavier(&rep);
    let image = r.with_max_y(r.top() + image_d_apercu(r.width()));
    let systeme = theme > 2;
    let pal = style::palette_de(if systeme { 0 } else { theme }, false, 0);
    let p = ui.painter();
    let coins = CornerRadius::same(style::R_LIGNE);
    p.rect_filled(image, coins, pal.fond);
    let menu = image.with_max_x(image.left() + image.width() * PART_MENU);
    let clair = style::palette_de(2, false, 0);
    let blocs = if systeme {
        // Moitié sombre, moitié clair, en biais.
        p.add(biais(image, clair.fond));
        style::melange(pal.trait_, clair.trait_, 0.5)
    } else {
        pal.trait_
    };
    let gauche = CornerRadius {
        ne: 0,
        se: 0,
        ..coins
    };
    p.rect_filled(menu, gauche, pal.cote);
    let marge = image.height() * 0.13;
    for (i, encre) in [pal.texte, pal.trait_, pal.trait_].into_iter().enumerate() {
        let y = menu.top() + marge + i as f32 * 2.0 * BARRE;
        let barre = Rect::from_min_size(
            pos2(menu.left() + menu.width() * 0.2, y),
            vec2(menu.width() * 0.6, BARRE),
        );
        p.rect_filled(barre, style::R_PILULE, encre);
    }
    let page = Rect::from_min_max(menu.right_top(), image.max).shrink(marge.min(style::E10));
    let grande = page.with_max_y(page.top() + page.height() * 0.52);
    p.rect_filled(grande, style::R_MINI, blocs);
    let l = (page.width() - style::E4) / 2.0;
    for x in [page.left(), page.right() - l] {
        let haut = pos2(x, grande.bottom() + style::E4);
        let carte = Rect::from_min_max(haut, pos2(x + l, page.bottom() - style::E4));
        p.rect_filled(carte, style::R_MINI, blocs);
    }
    let trait_ = Stroke::new(style::TRAIT, style::palette().trait_);
    p.rect_stroke(image, coins, trait_, StrokeKind::Inside);
    if !choisi {
        let voile = style::survol(survol(ui, &rep));
        p.rect_filled(image, coins, voile);
    }
    anneau_choisi(ui, &rep, image, style::R_LIGNE, choisi);
    let niveau = Texte::Corps;
    let g = mise_en_page(p, nom, niveau, niveau.couleur(), r.width(), 1);
    let coupe = g.elided;
    let coin = pos2(r.center().x - g.size().x / 2.0, image.bottom() + style::E8);
    p.galley(coin, g, niveau.couleur());
    if coupe {
        aide(rep, nom)
    } else {
        rep
    }
}

/// La moitié droite de `r`, coupée en biais, avec ses deux coins ronds.
fn biais(r: Rect, fond: egui::Color32) -> egui::Shape {
    let rayon = f32::from(style::R_LIGNE);
    let mut points = vec![
        pos2(egui::lerp(r.x_range(), 0.5), r.bottom()),
        pos2(egui::lerp(r.x_range(), 0.7), r.top()),
    ];
    const PAS: u8 = 6;
    for (centre, debut) in [
        (pos2(r.right() - rayon, r.top() + rayon), -90.0_f32),
        (pos2(r.right() - rayon, r.bottom() - rayon), 0.0),
    ] {
        points.extend((0..=PAS).map(|i| {
            let a = (debut + 90.0 * f32::from(i) / f32::from(PAS)).to_radians();
            centre + rayon * vec2(a.cos(), a.sin())
        }));
    }
    egui::Shape::convex_polygon(points, fond, Stroke::NONE)
}

/// Une couleur au choix. Son nom est en infobulle.
pub fn pastille_de_couleur(ui: &mut Ui, cote: f32, nom: &str, n: u8, choisi: bool) -> Response {
    let (r, rep) = ui.allocate_exact_size(egui::Vec2::splat(cote), Sense::click_and_drag());
    rep.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, choisi, nom));
    suivre_au_clavier(&rep);
    let theme = if style::clair() { 2 } else { 0 };
    let couleur = style::palette_de(theme, false, n).accent;
    let k = if choisi { 0.0 } else { survol(ui, &rep) };
    let rayon = cote / 2.0 + k;
    ui.painter().circle_filled(r.center(), rayon, couleur);
    anneau_choisi(ui, &rep, r, style::R_PILULE, choisi);
    aide(rep, nom)
}

/// Titre d'un groupe de réglages. `lien` : il mène à sa section. Rend vrai si on le clique.
pub fn titre_de_reglages(ui: &mut Ui, t: &str, lien: bool) -> bool {
    let encre = style::palette().texte;
    let l = ui.available_width();
    let g = mise_en_page(ui.painter(), t, Texte::Fort, encre, l - style::ICONE, 1);
    let mut taille = g.size();
    if !lien {
        let (r, rep) = ui.allocate_exact_size(taille, Sense::hover());
        rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Heading, true, t));
        ui.painter().galley(r.min, g, encre);
        return false;
    }
    taille.x += style::E4 + style::ICONE;
    let (r, _) = ui.allocate_exact_size(taille, Sense::hover());
    let fond = r.expand2(vec2(style::E8, style::E4 / 2.0));
    let id = ui.scope_id().with(("section", t));
    let rep = ui.interact(fond, id, Sense::click_and_drag());
    nommer(ui, &rep, egui::Role::Link, t);
    suivre_au_clavier(&rep);
    let k = survol(ui, &rep);
    let p = ui.painter();
    p.rect_filled(fond, style::R_PILULE, style::survol(k));
    p.galley(r.min, g, encre);
    let centre = pos2(r.right() - style::ICONE / 2.0, r.center().y);
    let place = Rect::from_center_size(centre, egui::Vec2::splat(style::ICONE));
    icones::dessiner(p, place, Icone::ChevronDroite, Texte::Second.couleur());
    anneau(ui, &rep, fond, style::R_PILULE, false);
    rep.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La sortie audio par défaut, affichée chez presque tout le monde, tient dans son bouton dans chaque langue.
    #[test]
    fn sortie_par_defaut_jamais_coupee() {
        let ctx = egui::Context::default();
        let mut f = egui::FontDefinitions::default();
        style::ajouter_polices(&mut f);
        ctx.set_fonts(f);
        let cle = "Périphérique par défaut du système";
        let mut sortie = ctx.run_ui(Default::default(), |ui| {
            for l in crate::i18n::LANGUAGES.iter().filter(|l| l.cjk.is_none()) {
                let lignes = l.table_text().unwrap_or_default().lines();
                let t = lignes
                    .filter_map(|x| x.split_once('\t'))
                    .find(|x| x.0 == cle);
                let t = t.map_or(cle, |x| x.1);
                assert!(largeur_de_liste(ui, t) < LISTE_MAX, "{} : {t}", l.code);
            }
        });
        sortie.textures_delta.clear();
    }
}
