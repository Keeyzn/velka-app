//! Composants de base du style « Pilule » : boutons, pastilles, recherche, lignes de navigation, avatars, cartes.
//! Chaque composant cliquable a un nom pour le lecteur d'écran, un anneau de focus clavier et l'appui à 0,98.
use crate::ui::icones::{self, Icone};
use crate::ui::style::{self, Graisse};
use eframe::egui::{
    self, pos2, vec2, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, TextureId,
    Ui,
};

/// Échelle animée d'un élément appuyé (1 au repos, `APPUI` bouton enfoncé).
fn echelle(ui: &Ui, resp: &Response) -> f32 {
    let cible = if resp.is_pointer_button_down_on() {
        style::APPUI
    } else {
        1.0
    };
    style::anime(ui.ctx(), resp.id.with("appui"), cible, style::DUREE_COURTE)
}

fn reduit(rect: Rect, k: f32) -> Rect {
    Rect::from_center_size(rect.center(), rect.size() * k)
}

/// Anneau de focus clavier : 2 pt de la couleur du texte, à 2 pt du bord.
fn anneau_focus(ui: &Ui, resp: &Response, rect: Rect, rayon: u8) {
    if resp.has_focus() && crate::ui::theme::focus_visible() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(rayon.saturating_add(2)),
            Stroke::new(2.0, style::palette().texte),
            StrokeKind::Outside,
        );
    }
}

fn nommer(ui: &Ui, resp: &Response, genre: egui::Role, nom: &str) {
    let actif = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::labeled(genre, actif, nom));
}

/// Couleur `a` rapprochée de `b` de `t` (0 à 1).
fn melange(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Ligne de base de la première ligne d'un texte mis en page (depuis son haut).
pub fn ligne_de_base(g: &egui::Galley) -> f32 {
    g.rows
        .first()
        .and_then(|r| r.row.glyphs.first().map(|gl| r.pos.y + gl.pos.y))
        .unwrap_or(g.size().y * 0.8)
}

/// Texte sur une seule ligne, coupé avec « … » au-delà de `largeur`.
pub fn une_ligne(
    painter: &egui::Painter,
    texte: &str,
    police: egui::FontId,
    couleur: Color32,
    largeur: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(texte.to_owned(), police, couleur);
    job.wrap = egui::text::TextWrapping {
        max_width: largeur.max(1.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    painter.layout_job(job)
}

/// Texte sur deux lignes au plus, coupé entre les mots, avec « … » à la fin de la seconde.
fn deux_lignes(
    painter: &egui::Painter,
    texte: &str,
    police: egui::FontId,
    couleur: Color32,
    largeur: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job =
        egui::text::LayoutJob::simple(texte.to_owned(), police, couleur, largeur.max(1.0));
    job.wrap.max_rows = 2;
    job.wrap.overflow_character = Some('…');
    painter.layout_job(job)
}

/// Bouton principal : pilule noire, texte blanc.
pub fn bouton_principal(ui: &mut Ui, texte: &str) -> Response {
    let p = style::palette();
    let galley = ui.painter().layout_no_wrap(
        texte.to_owned(),
        style::police(style::T_TEXTE, Graisse::Moyen),
        p.sur_accent,
    );
    let taille = vec2(galley.size().x + style::espace(8), style::espace(9));
    let (rect, resp) = ui.allocate_exact_size(taille, Sense::click());
    nommer(ui, &resp, egui::Role::Button, texte);
    let r = reduit(rect, echelle(ui, &resp));
    let survol = style::anime(
        ui.ctx(),
        resp.id.with("survol"),
        resp.hovered() as u8 as f32,
        style::DUREE,
    );
    let fond = melange(p.accent, p.discret, 0.25 * survol);
    ui.painter()
        .rect_filled(r, CornerRadius::same(style::R_PILULE), fond);
    ui.painter()
        .galley(r.center() - galley.size() / 2.0, galley, p.sur_accent);
    anneau_focus(ui, &resp, rect, style::R_PILULE);
    resp
}

/// Largeur d'un `bouton_outil` avec son texte.
pub fn bouton_outil_largeur(ui: &Ui, texte: &str) -> f32 {
    let g = ui.painter().layout_no_wrap(
        texte.to_owned(),
        egui::FontId::proportional(14.0),
        Color32::WHITE,
    );
    style::espace(3) + 16.0 + style::espace(2) + g.size().x + style::espace(4)
}

/// Bouton d'une barre d'outils (Multistream) : pilule grise sans contour de 36 points, comme la liste de qualité ;
/// icône Lucide et texte, ou icône seule (`icone_seule`, nom en infobulle). `danger` : icône et texte rouges.
pub fn bouton_outil(
    ui: &mut Ui,
    icone: Icone,
    texte: &str,
    icone_seule: bool,
    danger: bool,
) -> Response {
    use crate::ui::theme as t;
    let h = style::espace(9);
    let largeur = if icone_seule {
        h
    } else {
        bouton_outil_largeur(ui, texte)
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(largeur, h), Sense::click());
    nommer(ui, &resp, egui::Role::Button, texte);
    let r = reduit(rect, echelle(ui, &resp));
    let k = t::hover_k(ui, resp.id, resp.hovered());
    ui.painter().rect_filled(
        r,
        CornerRadius::same(style::R_PILULE),
        t::SURFACE_1().lerp_to_gamma(t::SURFACE_3(), k),
    );
    let encre = if danger { t::NEGATIVE() } else { t::TEXT() };
    let centre_icone = if icone_seule {
        r.center()
    } else {
        pos2(r.left() + style::espace(3) + 8.0, r.center().y)
    };
    icones::dessiner(
        ui.painter(),
        Rect::from_center_size(centre_icone, vec2(16.0, 16.0)),
        icone,
        encre,
    );
    if !icone_seule {
        ui.painter().text(
            pos2(centre_icone.x + 8.0 + style::espace(2), r.center().y),
            egui::Align2::LEFT_CENTER,
            texte,
            egui::FontId::proportional(14.0),
            encre,
        );
    }
    anneau_focus(ui, &resp, rect, style::R_PILULE);
    if icone_seule {
        t::show_tip(resp, texte)
    } else {
        resp
    }
}

/// Bouton à bascule avec icône et texte (favori) : pilule cerclée au repos, pleine (accent) quand il est actif ;
/// passage animé de l'un à l'autre, survol et appui comme les autres boutons.
pub fn bouton_bascule(ui: &mut Ui, icone: Icone, texte: &str, actif: bool, aide: &str) -> Response {
    let p = style::palette();
    let police = style::police(style::T_TEXTE, Graisse::Moyen);
    let largeur_texte = ui
        .painter()
        .layout_no_wrap(texte.to_owned(), police.clone(), p.texte)
        .size()
        .x;
    let taille = vec2(
        16.0 + style::espace(2) + largeur_texte + style::espace(8),
        style::espace(9),
    );
    let (rect, resp) = ui.allocate_exact_size(taille, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, actif, aide));
    let r = reduit(rect, echelle(ui, &resp));
    let k = style::anime(
        ui.ctx(),
        resp.id.with("actif"),
        actif as u8 as f32,
        style::DUREE,
    );
    let survol = style::anime(
        ui.ctx(),
        resp.id.with("survol"),
        resp.hovered() as u8 as f32,
        style::DUREE,
    );
    let rayon = CornerRadius::same(style::R_PILULE);
    // Repos : fond de la page cerclé d'un trait (comme le champ du chat : bien visible sur une carte grise), gris au
    // survol ; actif : accent (éclairci au survol, comme le bouton principal).
    let repos = melange(p.fond, style::survol(true), survol);
    let plein = melange(p.accent, p.discret, 0.25 * survol);
    // Au repos, l'intérieur laisse passer la lueur du lecteur (`style::film`).
    let rempli = melange(repos, plein, k);
    ui.painter()
        .rect_filled(r, rayon, if k > 0.0 { rempli } else { style::film(rempli) });
    if k < 1.0 {
        ui.painter().rect_stroke(
            r,
            rayon,
            Stroke::new(1.0, p.trait_.gamma_multiply(1.0 - k)),
            StrokeKind::Inside,
        );
    }
    let encre = melange(p.texte, p.sur_accent, k);
    // Au clic, l'icône grossit puis revient (0,35 s) : le changement d'état se voit tout de suite.
    let pop_id = resp.id.with("pop");
    let maintenant = ui.input(|i| i.time);
    if resp.clicked() && crate::ui::theme::moves(ui.ctx()) {
        ui.ctx().data_mut(|d| d.insert_temp(pop_id, maintenant));
    }
    let pop = ui
        .ctx()
        .data(|d| d.get_temp::<f64>(pop_id))
        // Jamais cliqué : hors de l'animation (0.0 la ferait tourner sans fin, avec un redessin à chaque image).
        .map_or(f32::INFINITY, |t0| ((maintenant - t0) / 0.35) as f32);
    let grossi = if (0.0..1.0).contains(&pop) {
        ui.ctx().request_repaint();
        1.0 + 0.35 * (pop * std::f32::consts::PI).sin()
    } else {
        1.0
    };
    let zone_icone = Rect::from_center_size(
        pos2(r.left() + style::espace(4) + 8.0, r.center().y),
        vec2(16.0, 16.0) * grossi,
    );
    // Actif : icône pleine (étoile remplie) ; repos : contour seul.
    if k > 0.0 {
        icones::remplir(ui.painter(), zone_icone, icone, encre.gamma_multiply(k));
    }
    icones::dessiner(ui.painter(), zone_icone, icone, encre);
    ui.painter().text(
        pos2(zone_icone.right() + style::espace(2), r.center().y),
        egui::Align2::LEFT_CENTER,
        texte,
        police,
        encre,
    );
    anneau_focus(ui, &resp, rect, style::R_PILULE);
    resp.on_hover_text(aide)
}

/// Pastille (catégories) : noire quand elle est active, grise sinon.
pub fn pastille(ui: &mut Ui, texte: &str, active: bool) -> Response {
    pastille_avec(ui, texte, active, None)
}

/// Pastille d'une chaîne en direct : sa photo (20) avec le point rouge « en direct », à gauche du nom.
pub fn pastille_chaine(ui: &mut Ui, nom: &str, image: Option<TextureId>) -> Response {
    pastille_avec(ui, nom, false, Some(image))
}

fn pastille_avec(
    ui: &mut Ui,
    texte: &str,
    active: bool,
    photo: Option<Option<TextureId>>,
) -> Response {
    let p = style::palette();
    let couleur = if active { p.sur_accent } else { p.texte };
    let galley = ui.painter().layout_no_wrap(
        texte.to_owned(),
        style::police(style::T_TEXTE, Graisse::Moyen),
        couleur,
    );
    // Photo : 20 de diamètre, à 6 du bord gauche, puis 8 avant le nom : le nom commence à 34 au lieu de 14.
    let decalage = if photo.is_some() { 20.0 } else { 0.0 };
    let taille = vec2(
        galley.size().x + style::espace(7) + decalage,
        style::espace(8),
    );
    let (rect, resp) = ui.allocate_exact_size(taille, Sense::click());
    let actif = active;
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, actif, texte));
    let r = reduit(rect, echelle(ui, &resp));
    let fond = if active {
        p.accent
    } else if resp.hovered() {
        style::survol(true)
    } else {
        style::film(p.surface)
    };
    ui.painter()
        .rect_filled(r, CornerRadius::same(style::R_PILULE), fond);
    if let Some(image) = photo {
        let a = Rect::from_center_size(pos2(r.left() + 6.0 + 10.0, r.center().y), vec2(20.0, 20.0));
        avatar(
            ui.painter(),
            a,
            image,
            texte.chars().next().unwrap_or('?'),
            true,
            false,
        );
    }
    ui.painter().galley(
        r.center() + vec2(decalage / 2.0, 0.0) - galley.size() / 2.0,
        galley,
        couleur,
    );
    anneau_focus(ui, &resp, rect, style::R_PILULE);
    resp
}

/// Champ de recherche : pilule blanche, loupe à gauche. Prend toute la largeur disponible.
pub fn champ_recherche(
    ui: &mut Ui,
    texte: &mut String,
    indication: &str,
    id: egui::Id,
) -> Response {
    let p = style::palette();
    let h = style::espace(9);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let icone = Rect::from_center_size(
        pos2(rect.left() + style::espace(3) + 8.0, rect.center().y),
        vec2(16.0, 16.0),
    );
    let zone = Rect::from_min_max(
        pos2(icone.right() + style::espace(2), rect.top()),
        pos2(rect.right() - style::espace(4), rect.bottom()),
    );
    // Fond réservé avant le champ (peint dessous), rempli après : sa bordure dépend du focus.
    let fond = ui.painter().add(egui::Shape::Noop);
    let resp = ui.put(
        zone,
        egui::TextEdit::singleline(texte)
            .id(id)
            .frame(egui::Frame::NONE)
            .font(style::police(style::T_TEXTE, Graisse::Normal))
            .text_color(p.texte)
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(zone.width()),
    );
    // Nom pour le lecteur d'écran : l'indication est dessinée à la main (plus bas), egui ne la connaît pas.
    ui.ctx()
        .accesskit_node_builder(resp.id, |n| n.set_label(indication));
    let bord = if resp.has_focus() {
        Stroke::new(1.5, p.texte)
    } else {
        Stroke::new(1.0, p.trait_)
    };
    ui.painter().set(
        fond,
        egui::epaint::RectShape::new(
            rect,
            CornerRadius::same(style::R_PILULE),
            style::film(p.fond),
            bord,
            StrokeKind::Inside,
        ),
    );
    icones::dessiner(ui.painter(), icone, Icone::Recherche, p.discret);
    // Indication dessinée ici : celle d'egui est pâlie et passerait sous 4,5:1.
    if texte.is_empty() {
        ui.painter().text(
            pos2(zone.left() + 2.0, zone.center().y),
            egui::Align2::LEFT_CENTER,
            indication,
            style::police(style::T_TEXTE, Graisse::Normal),
            p.discret,
        );
    }
    resp
}

/// Ligne de la barre latérale : icône, libellé, compteur éventuel. Pilule noire quand elle est active.
pub fn ligne_nav(
    ui: &mut Ui,
    icone: Icone,
    texte: &str,
    active: bool,
    compteur: Option<usize>,
) -> Response {
    let p = style::palette();
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), style::espace(9)), Sense::click());
    let actif = active;
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, actif, texte));
    let r = reduit(rect, echelle(ui, &resp));
    let (fond, encre) = if active {
        (Some(p.accent), p.sur_accent)
    } else if resp.hovered() {
        (Some(style::survol(true)), p.texte)
    } else {
        (None, p.texte)
    };
    if let Some(f) = fond {
        ui.painter()
            .rect_filled(r, CornerRadius::same(style::R_PILULE), f);
    }
    let x = r.left() + style::espace(3);
    let zone_icone = Rect::from_center_size(pos2(x + 10.0, r.center().y), vec2(20.0, 20.0));
    icones::dessiner(ui.painter(), zone_icone, icone, encre);
    // Compteur au bord droit, puis libellé coupé par « … » avant lui (barre étroite : il se posait sur le libellé).
    let fin = r.right() - style::espace(4);
    let fin_texte = compteur.map_or(fin, |n| {
        let couleur = if active { p.sur_accent } else { p.discret };
        let g =
            ui.painter()
                .layout_no_wrap(n.to_string(), style::chiffres(style::T_PETIT), couleur);
        let x = fin - g.size().x;
        ui.painter()
            .galley(pos2(x, r.center().y - g.size().y / 2.0), g, couleur);
        x - style::espace(2)
    });
    let x = zone_icone.right() + style::espace(3);
    let g = une_ligne(
        ui.painter(),
        texte,
        style::police(style::T_TEXTE, Graisse::Moyen),
        encre,
        fin_texte - x,
    );
    ui.painter()
        .galley(pos2(x, r.center().y - g.size().y / 2.0), g, encre);
    anneau_focus(ui, &resp, rect, style::R_PILULE);
    resp
}

/// Bouton rond avec une icône ; fond gris au survol. `sur_surface` : posé sur une surface grise.
pub fn bouton_icone(ui: &mut Ui, icone: Icone, infobulle: &str, sur_surface: bool) -> Response {
    bouton_icone_bascule(ui, icone, icone, false, infobulle, sur_surface)
}

/// Comme `bouton_icone`, avec deux icônes : `b` si `sur_b`, sinon `a`. Au changement, l'une s'efface en glissant
/// vers le haut pendant que l'autre arrive par le bas (fondu seul si les déplacements sont réduits).
pub fn bouton_icone_bascule(
    ui: &mut Ui,
    a: Icone,
    b: Icone,
    sur_b: bool,
    infobulle: &str,
    sur_surface: bool,
) -> Response {
    let p = style::palette();
    let (rect, resp) =
        ui.allocate_exact_size(vec2(style::espace(8), style::espace(8)), Sense::click());
    nommer(ui, &resp, egui::Role::Button, infobulle);
    let r = reduit(rect, echelle(ui, &resp));
    if resp.hovered() {
        ui.painter()
            .circle_filled(r.center(), r.width() / 2.0, style::survol(sur_surface));
    }
    let k = if a == b {
        0.0
    } else {
        let cible = if sur_b { 1.0 } else { 0.0 };
        style::anime(ui.ctx(), resp.id.with("bascule"), cible, style::DUREE)
    };
    let glisse = if crate::ui::theme::moves(ui.ctx()) {
        6.0
    } else {
        0.0
    };
    let zone = Rect::from_center_size(r.center(), vec2(20.0, 20.0));
    // Icône `a` en haut quand elle part (k monte), `b` arrive d'en bas ; l'inverse au retour.
    let peindre = |i: Icone, dy: f32, opacite: f32| {
        if opacite > 0.01 {
            let painter = ui.painter().with_clip_rect(r);
            icones::dessiner(
                &painter,
                zone.translate(vec2(0.0, dy)),
                i,
                p.texte.gamma_multiply(opacite),
            );
        }
    };
    peindre(a, -glisse * k, 1.0 - k);
    peindre(b, glisse * (1.0 - k), k);
    anneau_focus(ui, &resp, rect, style::R_PILULE);
    resp.on_hover_text(infobulle)
}

/// Comme `bouton_icone`, posé sur une surface grise, avec un état actif (pilule d'accent) : barre d'icônes étroite.
pub fn bouton_icone_actif(ui: &mut Ui, icone: Icone, infobulle: &str, active: bool) -> Response {
    let p = style::palette();
    let (rect, resp) =
        ui.allocate_exact_size(vec2(style::espace(9), style::espace(9)), Sense::click());
    let actif = active;
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, actif, infobulle));
    let r = reduit(rect, echelle(ui, &resp));
    let (fond, encre) = if active {
        (Some(p.accent), p.sur_accent)
    } else if resp.hovered() {
        (Some(style::survol(true)), p.texte)
    } else {
        (None, p.texte)
    };
    if let Some(f) = fond {
        ui.painter().circle_filled(r.center(), r.width() / 2.0, f);
    }
    icones::dessiner(
        ui.painter(),
        Rect::from_center_size(r.center(), vec2(20.0, 20.0)),
        icone,
        encre,
    );
    anneau_focus(ui, &resp, rect, style::R_PILULE);
    resp.on_hover_text(infobulle)
}

/// Vignettes Twitch : 16:9.
pub const RATIO_VIGNETTE: f32 = 16.0 / 9.0;

/// Coordonnées de texture qui remplissent une zone de taille `cible` avec une image de proportions
/// `ratio_source` (largeur / hauteur), sans la déformer : le surplus est coupé de part et d'autre.
pub fn uv_couvrir(cible: egui::Vec2, ratio_source: f32) -> Rect {
    let ratio = cible.x / cible.y.max(1.0);
    if ratio < ratio_source {
        let l = ratio / ratio_source;
        Rect::from_min_max(pos2((1.0 - l) / 2.0, 0.0), pos2((1.0 + l) / 2.0, 1.0))
    } else {
        let h = ratio_source / ratio;
        Rect::from_min_max(pos2(0.0, (1.0 - h) / 2.0), pos2(1.0, (1.0 + h) / 2.0))
    }
}

/// Image arrondie qui remplit `rect` sans déformation.
pub fn image_arrondie(
    painter: &egui::Painter,
    rect: Rect,
    image: TextureId,
    ratio_source: f32,
    rayon: u8,
) {
    painter.add(
        egui::epaint::RectShape::filled(rect, CornerRadius::same(rayon), Color32::WHITE)
            .with_texture(image, uv_couvrir(rect.size(), ratio_source)),
    );
}

/// Léger zoom des aperçus : un live qui n'est pas tout à fait en 16:9 ne laisse aucun rebord dans le cadre.
pub const ZOOM_APERCU: f32 = 1.08;

/// Coordonnées de texture d'un aperçu de live dans une zone `cible` : couvre la zone, puis zoome de `ZOOM_APERCU`.
pub fn uv_apercu(cible: egui::Vec2) -> Rect {
    let uv = uv_couvrir(cible, RATIO_VIGNETTE);
    Rect::from_center_size(uv.center(), uv.size() / ZOOM_APERCU)
}

/// Aperçu de live arrondi : remplit `rect` (taille du cadre inchangée), légèrement zoomé.
pub fn apercu(painter: &egui::Painter, rect: Rect, image: TextureId, rayon: u8) {
    painter.add(
        egui::epaint::RectShape::filled(rect, CornerRadius::same(rayon), Color32::WHITE)
            .with_texture(image, uv_apercu(rect.size())),
    );
}

/// Avatar rond, point « en direct » en bas à droite, anneau noir sur le live en cours.
pub fn avatar(
    painter: &egui::Painter,
    rect: Rect,
    image: Option<TextureId>,
    initiale: char,
    live: bool,
    en_cours: bool,
) {
    let p = style::palette();
    let rayon = rect.width().min(rect.height()) / 2.0;
    let c = rect.center();
    match image {
        Some(t) => image_arrondie(
            painter,
            Rect::from_center_size(c, vec2(rayon, rayon) * 2.0),
            t,
            1.0,
            style::R_PILULE,
        ),
        None => {
            painter.circle_filled(c, rayon, p.trait_);
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                initiale.to_uppercase().to_string(),
                style::police((rayon * 0.9).max(10.0), Graisse::DemiGras),
                p.texte,
            );
        }
    }
    if en_cours {
        painter.circle_stroke(c, rayon + 3.0, Stroke::new(2.0, p.texte));
    }
    if live {
        let point = c + vec2(rayon, rayon) * std::f32::consts::FRAC_1_SQRT_2;
        painter.circle_filled(point, 5.5, p.fond);
        painter.circle_filled(point, 4.0, p.live);
    }
}

/// Hauteur du texte sous l'image d'une carte : nom (16), titre du live (12), puis « jeu ● spectateurs » (12).
const TEXTE_CARTE: f32 = 64.0;

/// Zones d'une carte de `largeur` : l'image au format de la vidéo (16:9), puis le texte **sous** l'image (jamais
/// dessus).
pub fn zones_carte(largeur: f32) -> (Rect, Rect) {
    let image = Rect::from_min_size(pos2(0.0, 0.0), vec2(largeur, largeur * 9.0 / 16.0));
    let texte = Rect::from_min_size(
        pos2(0.0, image.bottom() + style::espace(2)),
        vec2(largeur, TEXTE_CARTE),
    );
    (image, texte)
}

/// Ligne « jeu ● spectateurs » (12 ; chiffres en Space Grotesk), posée à partir de `x`, en couleur `encre`
/// (d'habitude `palette().discret`). Renvoie l'abscisse de la fin de la ligne.
pub fn ligne_jeu(
    painter: &egui::Painter,
    gauche: egui::Pos2,
    max_x: f32,
    jeu: &str,
    spectateurs: Option<u64>,
    encre: Color32,
) -> f32 {
    let p = style::palette();
    let mut x = gauche.x;
    if !jeu.is_empty() {
        let g = une_ligne(
            painter,
            jeu,
            style::police(style::T_PETIT, Graisse::Normal),
            encre,
            (max_x - x - 60.0).max(20.0),
        );
        let largeur = g.size().x;
        painter.galley(pos2(x, gauche.y - g.size().y / 2.0), g, encre);
        x += largeur + style::espace(2);
    }
    if let Some(n) = spectateurs {
        painter.circle_filled(pos2(x + 3.0, gauche.y), 3.0, p.live);
        let r = painter.text(
            pos2(x + 3.0 + style::espace(2), gauche.y),
            egui::Align2::LEFT_CENTER,
            crate::login::format_viewers(n),
            style::chiffres(style::T_PETIT),
            encre,
        );
        x = r.right();
    }
    x
}

/// Bouton rond posé sur la vidéo : icône blanche, voile blanc au survol. Toujours clair, quel que soit le thème.
/// Position (secondes) visée sur une barre de progression : abscisse `x` ramenée entre le début et la fin de la piste.
pub fn position_sur_piste(x: f32, gauche: f32, droite: f32, duree: f64) -> f64 {
    let largeur = (droite - gauche).max(1.0);
    (((x - gauche) / largeur).clamp(0.0, 1.0) as f64) * duree.max(0.0)
}

/// Barre de progression d'une VOD, posée sur la vidéo : piste fine blanche, poignée au survol et pendant le glissement,
/// temps sous le pointeur en bulle (`format`). Renvoie la position visée au clic ou au relâchement du glissement, et
/// 10 s plus tôt ou plus tard aux flèches gauche / droite quand elle a le focus clavier.
pub fn barre_progression(
    ui: &mut Ui,
    largeur: f32,
    pos: f64,
    duree: f64,
    format: impl Fn(f64) -> String,
) -> Option<f64> {
    let (rect, resp) = ui.allocate_exact_size(vec2(largeur, 20.0), Sense::click_and_drag());
    let nom = crate::i18n::tr("Position dans la vidéo");
    resp.widget_info(|| {
        let mut i = egui::WidgetInfo::labeled(egui::Role::Slider, true, nom);
        i.value = Some(pos);
        i
    });
    let (g, d) = (rect.left(), rect.right());
    let pointeur = resp.hover_pos().or(resp.interact_pointer_pos());
    let visee = pointeur.map(|p| position_sur_piste(p.x, g, d, duree));
    let actif = resp.dragged() || resp.hovered();
    let montre = if resp.dragged() {
        visee.unwrap_or(pos)
    } else {
        pos
    };
    let k = if duree > 0.0 {
        (montre / duree).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let epaisseur = if actif { 6.0 } else { 4.0 };
    let piste = Rect::from_center_size(rect.center(), vec2(largeur, epaisseur));
    let rayon = CornerRadius::same(style::R_PILULE);
    let p = ui.painter();
    p.rect_filled(piste, rayon, Color32::from_white_alpha(80));
    let lu = Rect::from_min_max(piste.min, pos2(g + largeur * k, piste.bottom()));
    p.rect_filled(lu, rayon, Color32::WHITE);
    if actif || resp.has_focus() {
        p.circle_filled(pos2(lu.right(), piste.center().y), 7.0, Color32::WHITE);
    }
    if let (true, Some(v), Some(pt)) = (actif, visee, pointeur) {
        let texte = format(v);
        let gal = p.layout_no_wrap(texte, style::chiffres(style::T_PETIT), Color32::WHITE);
        let taille = gal.size() + vec2(style::espace(4), style::espace(1));
        let x = (pt.x - taille.x / 2.0).clamp(g, (d - taille.x).max(g));
        let bulle = Rect::from_min_size(pos2(x, rect.top() - taille.y - style::espace(1)), taille);
        p.rect_filled(bulle, rayon, Color32::from_black_alpha(200));
        p.galley(bulle.center() - gal.size() / 2.0, gal, Color32::WHITE);
    }
    anneau_focus(ui, &resp, rect, style::R_PILULE);
    if resp.clicked() || resp.drag_stopped() {
        return visee;
    }
    if resp.has_focus() {
        let (gauche, droite) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft) && !i.modifiers.alt,
                i.key_pressed(egui::Key::ArrowRight) && !i.modifiers.alt,
            )
        });
        if gauche {
            return Some((pos - 10.0).max(0.0));
        }
        if droite {
            return Some((pos + 10.0).min(duree.max(0.0)));
        }
    }
    None
}

pub fn bouton_video(ui: &mut Ui, icone: Icone, infobulle: &str) -> Response {
    let (rect, resp) =
        ui.allocate_exact_size(vec2(style::espace(9), style::espace(9)), Sense::click());
    nommer(ui, &resp, egui::Role::Button, infobulle);
    let r = reduit(rect, echelle(ui, &resp));
    let survol = style::anime(
        ui.ctx(),
        resp.id.with("survol"),
        resp.hovered() as u8 as f32,
        style::DUREE_COURTE,
    );
    if survol > 0.01 {
        ui.painter().circle_filled(
            r.center(),
            r.width() / 2.0,
            Color32::from_white_alpha((40.0 * survol) as u8),
        );
    }
    // Ombre portée légère sous l'icône : elle reste lisible même sur une image très claire.
    let zone = Rect::from_center_size(r.center(), vec2(20.0, 20.0));
    icones::dessiner(
        ui.painter(),
        zone.translate(vec2(0.0, 1.0)),
        icone,
        Color32::from_black_alpha(110),
    );
    icones::dessiner(ui.painter(), zone, icone, Color32::WHITE);
    if resp.has_focus() && crate::ui::theme::focus_visible() {
        ui.painter().circle_stroke(
            r.center(),
            r.width() / 2.0 + 2.0,
            Stroke::new(2.0, Color32::WHITE),
        );
    }
    resp.on_hover_text(infobulle)
}

/// Dégradé noir vertical posé sur la vidéo sous les commandes : opacité `haut` en haut de `zone`, `bas` en bas (0 à
/// 255), avec une courbe douce (smoothstep) : l'ombre reste dense près du bord, là où sont les commandes, et s'efface
/// sans marque vers l'image.
pub fn degrade_video(painter: &egui::Painter, zone: Rect, haut: u8, bas: u8) {
    if haut == 0 && bas == 0 {
        return;
    }
    const BANDES: u32 = 8;
    let mut mesh = egui::epaint::Mesh::default();
    for i in 0..=BANDES {
        let t = i as f32 / BANDES as f32;
        let k = t * t * (3.0 - 2.0 * t);
        let a = f32::from(haut) + (f32::from(bas) - f32::from(haut)) * k;
        let c = Color32::from_black_alpha(a.round() as u8);
        let y = zone.top() + zone.height() * t;
        mesh.colored_vertex(pos2(zone.left(), y), c);
        mesh.colored_vertex(pos2(zone.right(), y), c);
        if i > 0 {
            let b = i * 2;
            mesh.add_triangle(b - 2, b - 1, b + 1);
            mesh.add_triangle(b - 2, b + 1, b);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Position (0 à 1) d'une valeur sur un curseur : `valeur / max`, bornée.
pub fn fraction(valeur: u8, max: u8) -> f32 {
    (valeur as f32 / max.max(1) as f32).clamp(0.0, 1.0)
}

/// Curseur de volume fin : piste, partie remplie et poignée de couleur `encre`. Clic, glisser, flèches gauche et
/// droite (5 %). Renvoie `true` si la valeur change.
pub fn curseur_volume(ui: &mut Ui, valeur: &mut u8, max: u8, largeur: f32, encre: Color32) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(vec2(largeur, style::espace(6)), Sense::click_and_drag());
    let (x0, x1) = (rect.left() + 6.0, rect.right() - 6.0);
    let mut nouvelle = *valeur;
    if let Some(pt) = resp
        .interact_pointer_pos()
        .filter(|_| resp.is_pointer_button_down_on())
    {
        let f = ((pt.x - x0) / (x1 - x0).max(1.0)).clamp(0.0, 1.0);
        nouvelle = (f * max as f32).round() as u8;
    }
    if resp.has_focus() {
        let (g, d) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
            )
        });
        if g {
            nouvelle = nouvelle.saturating_sub(5);
        }
        if d {
            nouvelle = nouvelle.saturating_add(5).min(max);
        }
    }
    let change = nouvelle != *valeur;
    *valeur = nouvelle;
    let v = *valeur;
    resp.widget_info(|| egui::WidgetInfo::slider(true, v as f64, "Volume"));
    let y = rect.center().y;
    let x = x0 + (x1 - x0) * fraction(v, max);
    let piste = Rect::from_min_max(pos2(x0, y - 2.0), pos2(x1, y + 2.0));
    let rayon = if resp.hovered() || resp.dragged() {
        7.0
    } else {
        6.0
    };
    // Ombre légère sous la piste et la poignée : le curseur reste lisible sur une image claire.
    let ombre = Color32::from_black_alpha(70);
    ui.painter().rect_filled(
        piste.expand(1.0).translate(vec2(0.0, 1.0)),
        CornerRadius::same(3),
        ombre,
    );
    ui.painter()
        .circle_filled(pos2(x, y + 1.0), rayon + 1.0, ombre);
    ui.painter()
        .rect_filled(piste, CornerRadius::same(2), encre.gamma_multiply(0.45));
    ui.painter().rect_filled(
        Rect::from_min_max(piste.min, pos2(x, piste.bottom())),
        CornerRadius::same(2),
        encre,
    );
    ui.painter().circle_filled(pos2(x, y), rayon, encre);
    if resp.has_focus() && crate::ui::theme::focus_visible() {
        ui.painter()
            .circle_stroke(pos2(x, y), rayon + 3.0, Stroke::new(2.0, encre));
    }
    change
}

/// Côté de la photo de chaîne d'une carte, posée à gauche du texte, avec le point « en direct » de la barre latérale.
const AVATAR_CARTE: f32 = 28.0;

/// Carte de live : image 16:9 arrondie, puis photo de la chaîne et, à sa droite, nom, titre et « jeu ● spectateurs ».
/// Anneau fin au survol.
#[allow(clippy::too_many_arguments)]
pub fn carte(
    ui: &mut Ui,
    largeur: f32,
    image: Option<TextureId>,
    avatar_chaine: Option<TextureId>,
    nom: &str,
    titre: &str,
    jeu: &str,
    spectateurs: Option<u64>,
) -> Response {
    let p = style::palette();
    let (zi, zt) = zones_carte(largeur);
    let (rect, resp) = ui.allocate_exact_size(vec2(largeur, zt.bottom()), Sense::click());
    nommer(ui, &resp, egui::Role::Button, nom);
    let k = echelle(ui, &resp);
    let img = reduit(zi.translate(rect.min.to_vec2()), k);
    match image {
        Some(t) => apercu(ui.painter(), img, t, style::R_CARTE),
        None => {
            ui.painter()
                .rect_filled(img, CornerRadius::same(style::R_CARTE), p.surface);
        }
    }
    let survol = style::anime(
        ui.ctx(),
        resp.id.with("survol"),
        resp.hovered() as u8 as f32,
        style::DUREE,
    );
    if survol > 0.01 {
        ui.painter().rect_stroke(
            img.expand(3.0),
            CornerRadius::same(style::R_CARTE + 3),
            Stroke::new(1.5, style::anneau_survol().gamma_multiply(survol)),
            StrokeKind::Outside,
        );
    }
    let zt = zt.translate(rect.min.to_vec2());
    avatar(
        ui.painter(),
        Rect::from_min_size(zt.left_top(), vec2(AVATAR_CARTE, AVATAR_CARTE)),
        avatar_chaine,
        nom.chars().next().unwrap_or('?'),
        // Point rouge seulement pour un live (spectateurs connus), pas pour une VOD ou un clip.
        spectateurs.is_some(),
        false,
    );
    let t = Rect::from_min_max(
        pos2(zt.left() + AVATAR_CARTE + style::espace(3), zt.top()),
        zt.right_bottom(),
    );
    // VOD et clip (ni jeu ni spectateurs) : le titre de la vidéo, à la place du nom, prend deux lignes, dans la place
    // laissée par la ligne du jeu.
    let ecrire = if jeu.is_empty() && spectateurs.is_none() {
        deux_lignes
    } else {
        une_ligne
    };
    let nom_g = ecrire(
        ui.painter(),
        nom,
        style::police(16.0, Graisse::DemiGras),
        p.texte,
        t.width(),
    );
    let h_nom = nom_g.size().y;
    ui.painter().galley(t.left_top(), nom_g, p.texte);
    // Titre du live sous le nom (une ligne, coupé avec « … »).
    let titre_g = une_ligne(
        ui.painter(),
        titre,
        style::police(style::T_PETIT, Graisse::Normal),
        p.texte,
        t.width(),
    );
    let y_titre = t.top() + h_nom + style::espace(1);
    let h_titre = titre_g.size().y;
    ui.painter()
        .galley(pos2(t.left(), y_titre), titre_g, p.texte);
    ligne_jeu(
        ui.painter(),
        pos2(t.left(), y_titre + h_titre + style::espace(1) + 8.0),
        t.right(),
        jeu,
        spectateurs,
        p.discret,
    );
    anneau_focus(ui, &resp, img, style::R_CARTE);
    resp
}

/// Bouton de fenêtre (Réduire, Agrandir, Restaurer, Fermer) : trait fin, fond gris au survol.
#[derive(Clone, Copy, PartialEq)]
enum BoutonFenetre {
    Reduire,
    Agrandir,
    Restaurer,
    Fermer,
}

fn bouton_fenetre(ui: &Ui, rect: Rect, id: egui::Id, genre: BoutonFenetre, nom: &str) -> Response {
    let p = style::palette();
    let resp = ui.interact(rect, id, Sense::click());
    nommer(ui, &resp, egui::Role::Button, nom);
    if resp.hovered() || resp.is_pointer_button_down_on() {
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, style::survol(false));
    }
    let c = rect.center();
    let t = Stroke::new(1.0, p.texte);
    let pt = ui.painter();
    match genre {
        BoutonFenetre::Reduire => {
            pt.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], t);
        }
        BoutonFenetre::Agrandir => {
            pt.rect_stroke(
                Rect::from_center_size(c, vec2(10.0, 10.0)),
                CornerRadius::same(2),
                t,
                StrokeKind::Middle,
            );
        }
        BoutonFenetre::Restaurer => {
            pt.rect_stroke(
                Rect::from_center_size(c + vec2(-1.0, 1.0), vec2(8.0, 8.0)),
                CornerRadius::same(2),
                t,
                StrokeKind::Middle,
            );
            pt.line_segment([c + vec2(-3.0, -5.0), c + vec2(3.0, -5.0)], t);
            pt.line_segment([c + vec2(5.0, -3.0), c + vec2(5.0, 3.0)], t);
            pt.line_segment([c + vec2(3.0, -5.0), c + vec2(5.0, -3.0)], t);
        }
        BoutonFenetre::Fermer => {
            pt.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], t);
            pt.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], t);
        }
    }
    anneau_focus(ui, &resp, rect, 0);
    resp.on_hover_text(nom)
}

/// Hauteur de la barre de titre.
pub const H_BARRE_TITRE: f32 = 36.0;

/// Barre de titre de la fenêtre sans bordure : zone de déplacement (double-clic = agrandir ou restaurer) et
/// boutons Réduire, Agrandir / Restaurer, Fermer à droite. `noms` : Réduire, Agrandir, Restaurer, Fermer.
pub fn barre_de_titre(ui: &mut Ui, ctx: &egui::Context, sel: &str, noms: [&str; 4]) {
    let rect = ui.max_rect();
    if crate::ui::theme::NATIVE_FRAME {
        crate::ui::theme::window_drag_zone(ui, ctx, rect, sel);
        return;
    }
    let largeur = 46.0;
    let gauche = rect.right() - 3.0 * largeur;
    crate::ui::theme::window_drag_zone(
        ui,
        ctx,
        Rect::from_min_max(rect.min, pos2(gauche, rect.bottom())),
        sel,
    );
    let agrandie = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let [reduire, agrandir, restaurer, fermer] = noms;
    let boutons = [
        (BoutonFenetre::Reduire, reduire),
        if agrandie {
            (BoutonFenetre::Restaurer, restaurer)
        } else {
            (BoutonFenetre::Agrandir, agrandir)
        },
        (BoutonFenetre::Fermer, fermer),
    ];
    for (i, (genre, nom)) in boutons.into_iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(gauche + i as f32 * largeur, rect.top()),
            vec2(largeur, H_BARRE_TITRE),
        );
        if bouton_fenetre(ui, r, egui::Id::unique(("fenetre", sel, i)), genre, nom).clicked() {
            match genre {
                BoutonFenetre::Reduire => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true))
                }
                BoutonFenetre::Agrandir | BoutonFenetre::Restaurer => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!agrandie))
                }
                BoutonFenetre::Fermer => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
    }
}

/// Titre de section discret (« En direct ») : 12, discret.
pub fn titre_section(ui: &mut Ui, texte: &str) {
    ui.add_space(style::espace(2));
    ui.label(
        egui::RichText::new(texte)
            .font(style::police(style::T_PETIT, Graisse::Moyen))
            .color(style::palette().discret),
    );
    ui.add_space(style::espace(1));
}

/// Ligne d'une chaîne dans la barre : avatar (point rouge si `live`), nom (`taille_nom`/500) et jeu (12, discret).
/// Survol : pilule grise. `sense` permet une seule ligne arrêt de Tab (les flèches passent aux autres).
#[allow(clippy::too_many_arguments)]
pub fn ligne_chaine(
    ui: &mut Ui,
    image: Option<TextureId>,
    nom: &str,
    jeu: &str,
    live: bool,
    en_cours: bool,
    sense: Sense,
    taille_nom: f32,
) -> Response {
    let p = style::palette();
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), style::espace(11)), sense);
    nommer(ui, &resp, egui::Role::Button, nom);
    let r = reduit(rect, echelle(ui, &resp));
    if resp.hovered() || en_cours {
        ui.painter()
            .rect_filled(r, CornerRadius::same(style::R_PILULE), style::survol(true));
    }
    let a = Rect::from_center_size(
        pos2(r.left() + style::espace(2) + 14.0, r.center().y),
        vec2(28.0, 28.0),
    );
    avatar(
        ui.painter(),
        a,
        image,
        nom.chars().next().unwrap_or('?'),
        live,
        false,
    );
    let x = a.right() + style::espace(3);
    let largeur = (r.right() - style::espace(3) - x).max(10.0);
    // Ligne survolée ou en cours (fond gris) : le jeu garde 4,5:1 (le discret y tombait à 3,25:1 en contraste élevé).
    // Visé 4,6 : rendu, le fond peut sortir un niveau plus sombre (4,49:1 relevé en Clair contraste élevé).
    let secondaire = if resp.hovered() || en_cours {
        crate::ui::theme::readable_on_ratio(p.discret, style::survol(true), 4.6)
    } else {
        p.discret
    };
    let nom_g = une_ligne(
        ui.painter(),
        nom,
        style::police(taille_nom, Graisse::Moyen),
        p.texte,
        largeur,
    );
    let jeu_g = une_ligne(
        ui.painter(),
        jeu,
        style::police(style::T_PETIT, Graisse::Normal),
        secondaire,
        largeur,
    );
    // Sans jeu, le nom seul est centré (la ligne vide garde sinon sa hauteur).
    let h_jeu = if jeu.is_empty() { 0.0 } else { jeu_g.size().y };
    let haut = r.center().y - (nom_g.size().y + h_jeu) / 2.0;
    let h_nom = nom_g.size().y;
    ui.painter()
        .with_clip_rect(r)
        .galley(pos2(x, haut), nom_g, p.texte);
    ui.painter()
        .with_clip_rect(r)
        .galley(pos2(x, haut + h_nom), jeu_g, secondaire);
    anneau_focus(ui, &resp, rect, style::R_PILULE);
    resp
}

/// Choix de la couleur de l'interface : une pastille ronde par couleur (« Neutre » d'abord), coche et anneau sur la
/// couleur choisie, nom en infobulle et pour le lecteur d'écran. Renvoie `true` si le choix change.
pub fn choix_couleur(ui: &mut Ui, valeur: &mut u8) -> bool {
    let p = style::palette();
    let mut change = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(style::espace(1), style::espace(1));
        for n in 0..=style::COULEURS.len() as u8 {
            let nom = crate::i18n::tr(style::nom_couleur(n));
            let (rect, resp) =
                ui.allocate_exact_size(vec2(style::espace(9), style::espace(9)), Sense::click());
            let choisie = *valeur == n;
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), choisie, nom)
            });
            let c = rect.center();
            let teinte = style::pastille_couleur(n);
            if resp.hovered() && !choisie {
                ui.painter().circle_filled(c, 17.0, style::survol(true));
            }
            let r = 12.0 * echelle(ui, &resp);
            ui.painter().circle_filled(c, r, teinte);
            // « Neutre » est noir ou blanc comme le fond qui l'entoure : un trait fin le détache.
            ui.painter().circle_stroke(c, r, Stroke::new(1.0, p.trait_));
            if choisie {
                ui.painter()
                    .circle_stroke(c, 16.0, Stroke::new(2.0, p.texte));
                let encre = if crate::ui::theme::contrast(Color32::WHITE, teinte)
                    >= crate::ui::theme::contrast(Color32::BLACK, teinte)
                {
                    Color32::WHITE
                } else {
                    Color32::BLACK
                };
                icones::dessiner(
                    ui.painter(),
                    Rect::from_center_size(c, vec2(14.0, 14.0)),
                    Icone::Coche,
                    encre,
                );
            }
            anneau_focus(ui, &resp, rect, style::R_PILULE);
            if resp.on_hover_text(nom).clicked() && !choisie {
                *valeur = n;
                change = true;
            }
        }
    });
    change
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_sur_la_barre_de_progression() {
        assert_eq!(position_sur_piste(150.0, 100.0, 300.0, 3600.0), 900.0);
        assert_eq!(position_sur_piste(50.0, 100.0, 300.0, 3600.0), 0.0);
        assert_eq!(position_sur_piste(900.0, 100.0, 300.0, 3600.0), 3600.0);
        assert_eq!(position_sur_piste(150.0, 100.0, 100.0, 60.0), 60.0);
    }

    #[test]
    fn fraction_du_curseur_bornee() {
        assert_eq!(fraction(50, 100), 0.5);
        assert_eq!(fraction(200, 100), 1.0);
        assert_eq!(fraction(10, 0), 1.0);
        assert_eq!(fraction(0, 150), 0.0);
    }

    #[test]
    fn carte_infos_sous_l_image() {
        let (image, texte) = zones_carte(320.0);
        assert_eq!(image.size(), vec2(320.0, 180.0));
        assert!(
            texte.top() >= image.bottom(),
            "le texte (spectateurs compris) ne touche jamais l'image"
        );
        assert_eq!(texte.width(), 320.0);
    }

    #[test]
    fn vignette_coupee_sans_deformation() {
        // Vignette 16:9 dans une carte 4:3 : on garde toute la hauteur et les 3/4 du milieu de la largeur.
        let uv = uv_couvrir(vec2(312.0, 234.0), RATIO_VIGNETTE);
        assert!((uv.min.x - 0.125).abs() < 1e-4 && (uv.max.x - 0.875).abs() < 1e-4);
        assert_eq!((uv.min.y, uv.max.y), (0.0, 1.0));
        // Zone plus large que l'image : on coupe en haut et en bas.
        // Aperçu : même centre, zoomé de ZOOM_APERCU, et toujours dans l'image.
        let (a, b) = (
            uv_couvrir(vec2(312.0, 234.0), RATIO_VIGNETTE),
            uv_apercu(vec2(312.0, 234.0)),
        );
        assert!((a.center() - b.center()).length() < 1e-5);
        assert!((a.width() / b.width() - ZOOM_APERCU).abs() < 1e-4);
        assert!(a.contains_rect(b));
        let uv = uv_couvrir(vec2(320.0, 90.0), RATIO_VIGNETTE);
        assert_eq!((uv.min.x, uv.max.x), (0.0, 1.0));
        assert!(uv.min.y > 0.0 && (uv.min.y + uv.max.y - 1.0).abs() < 1e-4);
    }

    #[test]
    fn bascule_jamais_cliquee_sans_redessin_continu() {
        // Audit du 17/12 : le bouton « Favori » redemandait une image à chaque image (lecteur en pause à 75 i/s).
        let ctx = egui::Context::default();
        crate::ui::theme::install_fonts(&ctx);
        let mut delai = std::time::Duration::ZERO;
        for seconde in 0..3 {
            let entree = egui::RawInput {
                time: Some(f64::from(seconde)),
                ..Default::default()
            };
            let mut sortie = ctx.run_ui(entree, |ui| {
                bouton_bascule(ui, Icone::Etoile, "Favori", false, "Aide");
            });
            // Pas de carte graphique : les textures des polices ne sont envoyées nulle part.
            sortie.textures_delta.clear();
            delai = sortie.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        }
        assert!(!delai.is_zero(), "redessin demandé sans clic : {delai:?}");
    }

    #[test]
    fn jeu_lisible_sur_la_ligne_survolee() {
        use crate::ui::style::*;
        use crate::ui::theme::{contrast, readable_on_ratio};
        for p in [
            &CLAIR,
            &SOMBRE_NOIR,
            &SOMBRE_BLEU,
            &CLAIR_CONTRASTE,
            &SOMBRE_NOIR_CONTRASTE,
            &SOMBRE_BLEU_CONTRASTE,
        ] {
            let jeu = readable_on_ratio(p.discret, p.trait_, 4.6);
            // Fond rendu un niveau plus sombre ou plus clair : toujours 4,5:1.
            for d in [-1i16, 1] {
                let c = |v: u8| (i16::from(v) + d).clamp(0, 255) as u8;
                let fond = Color32::from_rgb(c(p.trait_.r()), c(p.trait_.g()), c(p.trait_.b()));
                assert!(contrast(jeu, fond) >= 4.5, "{:?} sur {fond:?}", jeu);
            }
        }
    }

    #[test]
    fn champ_recherche_nomme_pour_le_lecteur_d_ecran() {
        // Audit du 17/12 : NVDA et Narrateur annonçaient « modification » sans nom.
        let ctx = egui::Context::default();
        crate::ui::theme::install_fonts(&ctx);
        ctx.enable_accesskit();
        let mut texte = String::new();
        let mut sortie = ctx.run_ui(egui::RawInput::default(), |ui| {
            champ_recherche(ui, &mut texte, "Rechercher", egui::Id::unique("essai"));
        });
        sortie.textures_delta.clear();
        let arbre = sortie
            .platform_output
            .accesskit_update
            .expect("arbre AccessKit");
        let (_, champ) = arbre
            .nodes
            .iter()
            .find(|(_, n)| n.role() == egui::accesskit::Role::TextInput)
            .expect("champ de saisie dans l'arbre");
        assert_eq!(champ.label(), Some("Rechercher"));
    }
}
