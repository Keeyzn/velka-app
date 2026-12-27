//! Textes : mise en page à un niveau de la hiérarchie, coupe par « … », nombres.
use crate::app::interface::style::{self, Texte};
use eframe::egui::{self, vec2, Color32, Galley, Painter, Rect, Response, Ui};
use std::sync::Arc;

/// Texte mis en page à son niveau, sur `lignes` au plus, coupé par « … » au-delà de `largeur`.
pub fn mise_en_page(
    p: &Painter,
    texte: &str,
    niveau: Texte,
    couleur: Color32,
    largeur: f32,
    lignes: usize,
) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        texte,
        0.0,
        egui::TextFormat {
            font_id: niveau.police(),
            color: couleur,
            extra_letter_spacing: niveau.espacement(),
            line_height: Some(niveau.interligne()),
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: largeur.max(1.0),
        max_rows: lignes,
        break_anywhere: lignes == 1,
        overflow_character: Some('…'),
    };
    p.layout_job(job)
}

/// Le même, chaque ligne centrée : `Painter::galley` prend alors le milieu du haut, non le coin.
pub fn au_milieu(p: &Painter, g: &Galley) -> Arc<Galley> {
    let mut job = (*g.job).clone();
    job.halign = egui::Align::Center;
    p.layout_job(job)
}

/// Une ligne de texte, centrée en hauteur sur `gauche.y`. Rend sa place ; `true` si elle a été coupée.
pub fn ligne(
    p: &Painter,
    gauche: egui::Pos2,
    texte: &str,
    niveau: Texte,
    couleur: Color32,
    largeur: f32,
) -> (Rect, bool) {
    let g = mise_en_page(p, texte, niveau, couleur, largeur, 1);
    let r = Rect::from_min_size(gauche - vec2(0.0, g.size().y / 2.0), g.size());
    let coupe = g.elided;
    p.galley(r.min, g, couleur);
    (r, coupe)
}

/// Bloc d'un élément : nom ou titre en `Fort`, puis ce qui l'accompagne en `Second`, centrés ensemble sur `gauche.y`.
/// `true` si la première ligne a été coupée.
pub fn deux_lignes(
    p: &Painter,
    gauche: egui::Pos2,
    haut: &str,
    bas: [&str; 2],
    largeur: f32,
) -> bool {
    let encres = [Texte::Fort.couleur(), Texte::Second.couleur()];
    deux_lignes_en(p, gauche, haut, bas, largeur, encres)
}

/// `deux_lignes` dans d'autres couleurs : sur une image.
pub fn deux_lignes_en(
    p: &Painter,
    gauche: egui::Pos2,
    haut: &str,
    bas: [&str; 2],
    largeur: f32,
    encres: [Color32; 2],
) -> bool {
    let (h1, h2) = (Texte::Fort.interligne(), Texte::Second.interligne());
    let debut = gauche - vec2(0.0, (h1 + h2) / 2.0);
    let g = debut + vec2(0.0, h1 / 2.0);
    let (_, coupe) = ligne(p, g, haut, Texte::Fort, encres[0], largeur);
    let g = debut + vec2(0.0, h1 + h2 / 2.0);
    let garder = Garder::Premiere;
    cote_a_cote(p, g, bas, Texte::Second, encres[1], largeur, garder);
    coupe
}

/// Des deux informations de `cote_a_cote`, celle qui reste entière quand la place manque.
#[derive(Clone, Copy, PartialEq)]
pub enum Garder {
    /// Le nom d'une chaîne passe avant son jeu, qui se coupe, ou disparaît s'il n'en resterait presque rien.
    Premiere,
    /// Un nombre de spectateurs reste entier : il a droit à la moitié de la place.
    Seconde,
}

/// En dessous, la seconde information n'est plus lisible.
const SECONDE_MIN: f32 = 40.0;

/// Place de la première, quand les deux font `l_a` et `l_b` de large, et si la seconde est montrée.
fn partager([l_a, l_b]: [f32; 2], largeur: f32, garder: Garder) -> (f32, bool) {
    match garder {
        Garder::Seconde => (largeur - l_b.min(largeur / 2.0) - style::E16, true),
        Garder::Premiere if largeur - l_a - style::E16 >= l_b.min(SECONDE_MIN) => (l_a, true),
        Garder::Premiere => (largeur, false),
    }
}

/// Deux informations de même niveau sur une ligne (jeu et spectateurs, nom et jeu), séparées par un espace, sans virgule. La
/// seconde peut être vide. Rend la fin du texte.
pub fn cote_a_cote(
    p: &Painter,
    gauche: egui::Pos2,
    [a, b]: [&str; 2],
    niveau: Texte,
    couleur: Color32,
    largeur: f32,
    garder: Garder,
) -> f32 {
    let encres = [(niveau, couleur); 2];
    cote_a_cote_en(p, gauche, [a, b], encres, largeur, garder).0
}

/// La chaîne, puis son jeu plus discret, sur une ligne. Rend la fin du texte ; `true` s'il a été coupé.
pub fn nom_et_jeu(p: &Painter, gauche: egui::Pos2, textes: [&str; 2], largeur: f32) -> (f32, bool) {
    let encres = [Texte::Fort, Texte::Second].map(|t| (t, t.couleur()));
    cote_a_cote_en(p, gauche, textes, encres, largeur, Garder::Premiere)
}

/// `nom_et_jeu`, avec une marque entre les deux (« Rediffusion »), dans une pastille : elle reste entière, le jeu se coupe avant elle.
pub fn nom_marque_et_jeu(
    p: &Painter,
    gauche: egui::Pos2,
    [nom, jeu]: [&str; 2],
    marque: Option<&str>,
    largeur: f32,
) -> (f32, bool) {
    let Some(marque) = marque else {
        return nom_et_jeu(p, gauche, [nom, jeu], largeur);
    };
    let pal = style::palette();
    let g = mise_en_page(p, marque, Texte::Second, pal.texte, f32::INFINITY, 1);
    let taille = vec2(
        g.size().x.ceil() + 2.0 * style::E8,
        Texte::Second.interligne(),
    );
    let l = largeur - taille.x - style::E8;
    let (r, coupe) = ligne(p, gauche, nom, Texte::Fort, pal.texte, l);
    let coin = egui::pos2(r.right() + style::E8, gauche.y - taille.y / 2.0);
    let pastille = Rect::from_min_size(coin, taille);
    p.rect_filled(pastille, style::R_PILULE, style::survol(1.0));
    if style::contraste_eleve() {
        let trait_ = egui::Stroke::new(style::TRAIT, pal.trait_);
        p.rect_stroke(pastille, style::R_PILULE, trait_, egui::StrokeKind::Inside);
    }
    p.galley(coin + vec2(style::E8, 0.0), g, pal.texte);
    let x = pastille.right() + style::E8;
    let place = gauche.x + largeur - x;
    if jeu.is_empty() || place < SECONDE_MIN {
        return (pastille.right(), coupe || !jeu.is_empty());
    }
    let ici = egui::pos2(x, gauche.y);
    let (r, coupe_jeu) = ligne(p, ici, jeu, Texte::Second, pal.discret, place);
    (r.right(), coupe || coupe_jeu)
}

/// `cote_a_cote`, chacune à son niveau et dans sa couleur.
fn cote_a_cote_en(
    p: &Painter,
    gauche: egui::Pos2,
    [a, b]: [&str; 2],
    [(na, ca), (nb, cb)]: [(Texte, Color32); 2],
    largeur: f32,
    garder: Garder,
) -> (f32, bool) {
    if a.is_empty() || b.is_empty() {
        let (seule, n, encre) = if a.is_empty() {
            (b, nb, cb)
        } else {
            (a, na, ca)
        };
        let (r, coupe) = ligne(p, gauche, seule, n, encre, largeur);
        return (r.right(), coupe);
    }
    let entiere = |t: &str, n| {
        let g = mise_en_page(p, t, n, ca, f32::INFINITY, 1);
        g.size().x.ceil()
    };
    let (l_a, montree) = partager([entiere(a, na), entiere(b, nb)], largeur, garder);
    let (r, coupe_a) = ligne(p, gauche, a, na, ca, l_a);
    if !montree {
        return (r.right(), true);
    }
    let x = r.width() + style::E16;
    let (r, coupe_b) = ligne(p, gauche + vec2(x, 0.0), b, nb, cb, largeur - x);
    (r.right(), coupe_a || coupe_b)
}

/// Les deux mêmes lignes, en attente : deux barres grises.
pub fn deux_lignes_attente(p: &Painter, gauche: egui::Pos2, largeur: f32, gris: Color32) {
    let ecart = Texte::Second.interligne() / 2.0;
    for (dy, part) in [(-ecart, 0.7), (ecart, 0.45)] {
        let r = Rect::from_min_size(
            gauche + vec2(0.0, dy - style::E8 / 2.0),
            vec2(largeur * part, style::E8),
        );
        p.rect_filled(r, style::R_PILULE, gris);
    }
}

/// Morceau de texte d'une phrase qui passe à la ligne, à sa taille (`echelle` : taille du texte du chat).
pub fn morceau(t: &str, niveau: Texte, echelle: f32, couleur: Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        t,
        0.0,
        egui::TextFormat {
            font_id: niveau.police_a(echelle),
            color: couleur,
            line_height: Some(niveau.interligne() * echelle),
            ..Default::default()
        },
    );
    job
}

/// « En direct depuis 3 h 20 min », ou « En direct » si le début n'est pas connu.
pub fn en_direct_depuis(statut: Option<&crate::twitch::LiveStatus>) -> String {
    use crate::i18n::tr;
    match statut {
        Some(crate::twitch::LiveStatus::Live {
            started_at: Some(t),
            ..
        }) => {
            let d = crate::auth::now_secs().saturating_sub(*t);
            let d = crate::twitch::format_duration(d);
            format!("{} {} {d}", tr("En direct"), tr("depuis"))
        }
        _ => tr("En direct").to_owned(),
    }
}

/// Texte dans le flux de la page.
pub fn texte(ui: &mut Ui, niveau: Texte, t: &str) -> Response {
    let g = mise_en_page(
        ui.painter(),
        t,
        niveau,
        niveau.couleur(),
        ui.available_width(),
        usize::MAX,
    );
    ui.add(egui::Label::new(g))
}

/// Le grand titre d'un écran, déjà mis en page, annoncé comme un titre.
pub fn titre_d_ecran(ui: &mut Ui, g: Arc<Galley>) {
    let t = g.text().to_owned();
    let r = ui.add(egui::Label::new(g));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Heading, true, &t));
}

/// Une ligne de détails : un nom et sa précision à gauche, son état à droite. Annoncée en une fois.
pub fn ligne_de_details(ui: &mut Ui, taille: egui::Vec2, textes: [&str; 2], etat: &str) {
    let (r, rep) = ui.allocate_exact_size(taille, egui::Sense::hover());
    let dit = format!("{} : {etat}", textes.join(" "));
    rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &dit));
    let (p, encre) = (ui.painter(), Texte::Second.couleur());
    let g = mise_en_page(p, etat, Texte::Second, encre, r.width() / 2.0, 1);
    let x = r.right() - g.size().x;
    let l = x - r.left() - style::E16;
    p.galley(egui::pos2(x, r.center().y - g.size().y / 2.0), g, encre);
    nom_et_jeu(p, r.left_center(), textes, l);
}

/// Titre d'une partie de la page, à la hauteur des boutons de sa ligne ; `nombre`, plus discret, à côté.
pub fn titre_de_partie(ui: &mut Ui, titre: &str, nombre: &str) {
    let pal = style::palette();
    let p = ui.painter().clone();
    let l = ui.available_width();
    let gn = mise_en_page(&p, nombre, Texte::Section, pal.discret, l, 1);
    let ecart = if nombre.is_empty() { 0.0 } else { style::E8 };
    let pris = ecart + gn.size().x;
    let g = mise_en_page(&p, titre, Texte::Section, pal.texte, l - pris, 1);
    let taille = vec2(g.size().x + pris, style::H_BOUTON);
    let (r, rep) = ui.allocate_exact_size(taille, egui::Sense::hover());
    let dit = format!("{titre} {nombre}");
    rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Heading, true, dit.trim_end()));
    let y = r.center().y - g.size().y / 2.0;
    p.galley(egui::pos2(r.right() - gn.size().x, y), gn, pal.discret);
    p.galley(egui::pos2(r.left(), y), g, pal.texte);
}

/// « 18 432 spectateurs », « 1 spectateur ».
pub fn spectateurs(n: u64) -> String {
    use crate::i18n::{tr, un_seul};
    let mot = if un_seul(n) {
        tr("spectateur")
    } else {
        tr("spectateurs")
    };
    format!("{} {mot}", nombre(n))
}

/// Nombre complet, avec le séparateur de la langue : « 18 432 », « 18,432 » ou « 18.432 ».
pub fn nombre(n: u64) -> String {
    let chiffres = n.to_string();
    let sep = crate::i18n::separateur_des_milliers();
    let mut out = String::new();
    for (i, c) in chiffres.chars().enumerate() {
        if i > 0 && (chiffres.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le nom d'une chaîne est entier tant qu'il tient, le jeu se coupe d'abord ; un nombre de spectateurs reste entier.
    #[test]
    fn le_nom_avant_le_jeu() {
        let (nom, jeu) = (120.0, 200.0);
        assert_eq!(partager([nom, jeu], 400.0, Garder::Premiere), (120.0, true));
        assert_eq!(partager([nom, jeu], 200.0, Garder::Premiere), (120.0, true));
        assert_eq!(
            partager([nom, jeu], 150.0, Garder::Premiere),
            (150.0, false)
        );
        assert_eq!(partager([300.0, 80.0], 200.0, Garder::Seconde).0, 104.0);
    }

    #[test]
    fn nombres_groupes_par_trois() {
        let n = |x| nombre(x).replace(['\u{a0}', ',', '.'], " ");
        assert_eq!(
            [n(0), n(512), n(9_871), n(1_234_567)],
            ["0", "512", "9 871", "1 234 567"]
        );
    }
}
