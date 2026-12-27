//! Images, dégradés, photos rondes et pastilles posées dessus.
use super::*;
use crate::app::interface::icones::{self, Icone};
use crate::app::interface::style::{self, Texte};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, Painter, Rect, TextureId};

pub const IMAGE_ENTIERE: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1.0, 1.0),
};
/// Format des aperçus de Twitch.
pub const SEIZE_NEUVIEMES: f32 = 16.0 / 9.0;

/// Partie d'une image 16:9 qui remplit `cible` sans la déformer ; `haut` (0 à 1) : ce qu'on garde quand on coupe en hauteur.
pub fn uv_couvrir(cible: egui::Vec2, haut: f32) -> Rect {
    let ratio = cible.x / cible.y.max(1.0);
    if ratio < SEIZE_NEUVIEMES {
        let l = ratio / SEIZE_NEUVIEMES;
        Rect::from_min_max(pos2((1.0 - l) / 2.0, 0.0), pos2((1.0 + l) / 2.0, 1.0))
    } else {
        let h = SEIZE_NEUVIEMES / ratio;
        let y = (1.0 - h) * haut;
        Rect::from_min_max(pos2(0.0, y), pos2(1.0, y + h))
    }
}

pub fn image(p: &Painter, rect: Rect, tex: TextureId, coins: CornerRadius, uv: Rect) {
    p.add(egui::epaint::RectShape::filled(rect, coins, style::BLANC).with_texture(tex, uv));
}

/// Dégradé doux d'un bord à l'autre, de `a` (en haut ou à gauche) à `b`.
pub fn degrade(p: &Painter, rect: Rect, a: Color32, b: Color32, horizontal: bool) {
    const PAS: u32 = 16;
    let mut m = egui::Mesh::default();
    for i in 0..=PAS {
        let k = i as f32 / PAS as f32;
        // Départ et arrivée en douceur : pas de trait visible là où le dégradé commence.
        let teinte = style::melange(a, b, k * k * (3.0 - 2.0 * k));
        let (u, v) = if horizontal {
            let x = egui::lerp(rect.x_range(), k);
            (pos2(x, rect.top()), pos2(x, rect.bottom()))
        } else {
            let y = egui::lerp(rect.y_range(), k);
            (pos2(rect.left(), y), pos2(rect.right(), y))
        };
        m.colored_vertex(u, teinte);
        m.colored_vertex(v, teinte);
        if i > 0 {
            let n = 2 * i;
            m.add_triangle(n - 2, n - 1, n);
            m.add_triangle(n - 1, n, n + 1);
        }
    }
    p.add(m);
}

/// Voile dans un coin du haut : plein sur `place`, puis il se fond dans l'image vers le bas et le côté, sans bord visible.
pub fn voile_de_coin(p: &Painter, place: Rect, couleur: Color32, a_gauche: bool) {
    const FONDU: egui::Vec2 = vec2(110.0, 56.0);
    const PAS: u32 = 12;
    let doux = |i: u32| {
        let k = 1.0 - i.saturating_sub(1) as f32 / (PAS - 1) as f32;
        k * k * (3.0 - 2.0 * k)
    };
    // Rang 0 : au bord de la fenêtre ; rang 1 : fin de `place` ; ensuite, le fondu.
    let loin = |i: u32, plein: f32, fondu: f32| match i {
        0 => 0.0,
        _ => plein + fondu * (i - 1) as f32 / (PAS - 1) as f32,
    };
    let mut m = egui::Mesh::default();
    for j in 0..=PAS {
        for i in 0..=PAS {
            let x = loin(i, place.width(), FONDU.x);
            let x = if a_gauche {
                place.left() + x
            } else {
                place.right() - x
            };
            let y = place.top() + loin(j, place.height(), FONDU.y);
            m.colored_vertex(pos2(x, y), couleur.gamma_multiply(doux(i) * doux(j)));
        }
    }
    let l = PAS + 1;
    for j in 0..PAS {
        for i in 0..PAS {
            let a = j * l + i;
            m.add_triangle(a, a + 1, a + l);
            m.add_triangle(a + 1, a + l + 1, a + l);
        }
    }
    p.add(m);
}

/// Photo ronde d'une chaîne, ou son initiale tant qu'elle n'est pas là.
pub fn photo(p: &Painter, rect: Rect, tex: Option<TextureId>, nom: &str) {
    let pal = style::palette();
    let gris = style::melange(pal.puce, pal.texte, 0.12);
    if let Some(t) = tex {
        // Une photo peut être transparente : blanche, elle disparaîtrait sur une page claire.
        p.circle_filled(rect.center(), (rect.width() - style::TRAIT) / 2.0, gris);
        image(
            p,
            rect,
            t,
            CornerRadius::same(style::R_PILULE),
            IMAGE_ENTIERE,
        );
        return;
    }
    p.circle_filled(rect.center(), rect.width() / 2.0, gris);
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        nom.chars().next().unwrap_or('?').to_uppercase(),
        Texte::Fort.police(),
        pal.texte,
    );
}

/// Point « en direct » puis `t`, sur une pastille sombre calée en haut à droite de `image`.
pub fn pastille_live(p: &Painter, image: Rect, t: &str) {
    let g = mise_en_page(p, t, Texte::Second, style::BLANC, f32::INFINITY, 1);
    let taille = vec2(
        style::E10 + 2.0 * R_POINT + style::E8 + g.size().x + style::E10,
        style::E24,
    );
    let r = Rect::from_min_size(
        pos2(
            image.right() - style::E10 - taille.x,
            image.top() + style::E10,
        ),
        taille,
    );
    p.rect_filled(
        r,
        CornerRadius::same(style::R_PILULE),
        style::voile(style::VOILE_PASTILLE),
    );
    point_live(p, pos2(r.left() + style::E10 + R_POINT, r.center().y));
    p.galley(
        pos2(
            r.right() - style::E10 - g.size().x,
            r.center().y - g.size().y / 2.0,
        ),
        g,
        style::BLANC,
    );
}

/// Texte court sur une pastille sombre, dans un coin de `image` ; `icone` devant.
pub fn pastille(p: &Painter, image: Rect, coin: Align2, icone: Option<Icone>, t: &str) {
    let g = mise_en_page(p, t, Texte::Second, style::BLANC, image.width(), 1);
    let pris = icone.map_or(0.0, |_| PETITE_ICONE + style::E4);
    let taille = vec2(g.size().x + pris + 2.0 * style::E10, style::E24);
    let r = coin.align_size_within_rect(taille, image.shrink(style::E10));
    let fond = style::voile(style::VOILE_PASTILLE);
    p.rect_filled(r, CornerRadius::same(style::R_PILULE), fond);
    let x = r.left() + style::E10;
    if let Some(i) = icone {
        let place = Rect::from_center_size(
            pos2(x + PETITE_ICONE / 2.0, r.center().y),
            egui::Vec2::splat(PETITE_ICONE),
        );
        icones::dessiner(p, place, i, style::BLANC);
    }
    let y = r.center().y - g.size().y / 2.0;
    p.galley(pos2(x + pris, y), g, style::BLANC);
}

/// Avancement d'une vidéo commencée, en bas de son image.
pub fn avancement(p: &Painter, image: Rect, part: f32) {
    let mut r = image.shrink2(vec2(style::E10, style::E8));
    r.min.y = r.max.y - style::E4;
    p.rect_filled(r, style::R_PILULE, style::voile(style::VOILE_PASTILLE));
    r.set_width((r.width() * part.clamp(0.0, 1.0)).max(r.height()));
    p.rect_filled(r, style::R_PILULE, style::BLANC);
}

/// Icône dans une pastille.
const PETITE_ICONE: f32 = style::ICONE_PETITE;

/// Trait clair d'un message opaque : il se détache d'un fond aussi sombre que lui.
const CONTOUR_BULLE: f32 = 0.22;

/// Message bref posé sur une image, centré sur `centre`.
pub fn bulle(p: &Painter, centre: egui::Pos2, t: &str, largeur: f32) {
    bulle_sur(p, centre, t, largeur, style::E16, false);
}

/// La même, avec `droite` libre après le texte, pour un bouton. Elle reste assez longtemps pour qu'on y clique : opaque et cernée, ce
/// qu'elle couvre ne se lit pas au travers. Rend sa place.
pub fn bulle_large(p: &Painter, centre: egui::Pos2, t: &str, largeur: f32, droite: f32) -> Rect {
    bulle_sur(p, centre, t, largeur, droite, true)
}

fn bulle_sur(
    p: &Painter,
    centre: egui::Pos2,
    t: &str,
    largeur: f32,
    droite: f32,
    opaque: bool,
) -> Rect {
    let l = largeur - style::E16 - droite;
    let g = mise_en_page(p, t, Texte::Corps, style::BLANC, l, 1);
    let taille = vec2(style::E16 + g.size().x + droite, style::H_BOUTON);
    let r = Rect::from_center_size(centre, taille);
    let coins = CornerRadius::same(style::R_PILULE);
    if opaque {
        p.add(style::ombre().as_shape(r, coins));
        p.rect_filled(r, coins, style::FOND_IMAGE);
        let contour = egui::Stroke::new(style::TRAIT, style::BLANC.gamma_multiply(CONTOUR_BULLE));
        p.rect_stroke(r, coins, contour, egui::StrokeKind::Inside);
    } else {
        p.rect_filled(r, coins, style::verre());
    }
    let y = r.center().y - g.size().y / 2.0;
    p.galley(pos2(r.left() + style::E16, y), g, style::BLANC);
    r
}

/// Arrondit une image déjà dessinée (la vidéo) : `fond` recouvre ses quatre coins.
pub fn arrondir(p: &Painter, rect: Rect, rayon: u8, fond: Color32) {
    // Épaisseur qui atteint le coin du rectangle depuis l'arrondi, plus un point pour les pixels du bord.
    let e = f32::from(rayon) * (std::f32::consts::SQRT_2 - 1.0) + style::TRAIT;
    p.with_clip_rect(rect.expand(style::TRAIT).intersect(p.clip_rect()))
        .rect_stroke(
            rect,
            CornerRadius::same(rayon),
            egui::Stroke::new(e, fond),
            egui::StrokeKind::Outside,
        );
}

/// Lueur du live sur toute la surface `r` : la plus forte autour de `foyer` (la vidéo), plus douce au loin, jamais éteinte.
pub fn lueur(r: Rect, foyer: Rect, lueur: &style::Lueur) -> egui::Mesh {
    const COLONNES: u32 = 32;
    const RANGS: u32 = 18;
    /// Ce qu'il en reste au plus loin, et à quelle part de la hauteur c'est atteint.
    const LOIN: f32 = 0.45;
    const PORTEE: f32 = 0.5;
    let doux = |x: f32| x * x * (3.0 - 2.0 * x);
    let mut m = egui::Mesh::default();
    for j in 0..=RANGS {
        for i in 0..=COLONNES {
            let part = vec2(i as f32 / COLONNES as f32, j as f32 / RANGS as f32);
            let point = r.min + part * r.size();
            let d = foyer.distance_to_pos(point) / (r.height() * PORTEE).max(1.0);
            let k = 1.0 - (1.0 - LOIN) * doux(d.min(1.0));
            m.colored_vertex(point, lueur.fond(doux(part.x), k));
        }
    }
    let l = COLONNES + 1;
    for j in 0..RANGS {
        for i in 0..COLONNES {
            let a = j * l + i;
            m.add_triangle(a, a + 1, a + l);
            m.add_triangle(a + 1, a + l + 1, a + l);
        }
    }
    m
}

/// Rayon du point « en direct ».
pub const R_POINT: f32 = 3.5;

pub fn point_live(p: &Painter, centre: egui::Pos2) {
    p.circle_filled(centre, R_POINT, style::palette().live);
}

/// Voile derrière un texte posé sur une image : entier sous `texte`, il s'efface autour, sans dépasser de `image`.
pub fn voile_de_texte(p: &Painter, image: Rect, texte: Rect, couleur: Color32) {
    const FONDU: egui::Vec2 = vec2(380.0, 190.0);
    const PAS: u32 = 16;
    // Jusqu'au bord de l'image à gauche et en bas ; fondu à droite et en haut.
    let doux = |k: f32| k * k * (3.0 - 2.0 * k);
    let xs = |i: u32| match i {
        0 => (image.left(), 1.0),
        i => {
            let k = (i - 1) as f32 / PAS as f32;
            (texte.right() + k * FONDU.x, doux(1.0 - k))
        }
    };
    let ys = |j: u32| match j {
        0 => (image.bottom(), 1.0),
        j => {
            let k = (j - 1) as f32 / PAS as f32;
            (texte.top() - k * FONDU.y, doux(1.0 - k))
        }
    };
    let n = PAS + 2;
    let mut m = egui::Mesh::default();
    for j in 0..n {
        for i in 0..n {
            let ((x, kx), (y, ky)) = (xs(i), ys(j));
            m.colored_vertex(pos2(x, y), couleur.gamma_multiply(kx * ky));
            if i + 1 < n && j + 1 < n {
                let a = j * n + i;
                m.add_triangle(a, a + 1, a + n);
                m.add_triangle(a + 1, a + n + 1, a + n);
            }
        }
    }
    p.with_clip_rect(image.intersect(p.clip_rect())).add(m);
}

/// Ce qui défile s'efface dans le fond, en haut et en bas de `vue`, au lieu d'être coupé net. `cache` : ce qui dépasse de chaque côté.
pub fn fondre_les_bords(p: &Painter, vue: Rect, [haut, bas]: [bool; 2], fond: Color32) {
    let rien = fond.gamma_multiply(0.0);
    let bande = vec2(vue.width(), style::E16);
    if haut {
        degrade(p, Rect::from_min_size(vue.min, bande), fond, rien, false);
    }
    if bas {
        let r = Rect::from_min_max(vue.max - bande, vue.max);
        degrade(p, r, rien, fond, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Texte secondaire du prochain live, sur les couleurs d'une photo blanche.
    #[test]
    fn texte_sur_des_couleurs_lisible() {
        let fond = style::BLANC.blend(style::voile(style::VOILE_COULEURS));
        let texte = fond.blend(style::BLANC_DISCRET);
        assert!(crate::couleurs::contrast(texte, fond) >= 4.5);
    }

    /// Traits blancs des boutons de la fenêtre, sur une image blanche sous le voile.
    #[test]
    fn boutons_de_la_fenetre_lisibles() {
        let fond = style::BLANC.blend(style::voile(style::VOILE_BOUTONS));
        assert!(crate::couleurs::contrast(style::BLANC, fond) >= 3.0);
    }

    #[test]
    fn image_jamais_deformee() {
        for cible in [vec2(984.0, 388.0), vec2(300.0, 169.0), vec2(200.0, 400.0)] {
            for haut in [0.0, 0.42, 1.0] {
                let uv = uv_couvrir(cible, haut);
                assert!(uv.min.x >= 0.0 && uv.min.y >= 0.0 && uv.max.x <= 1.0 && uv.max.y <= 1.0);
                let ratio = uv.width() * 16.0 / (uv.height() * 9.0);
                assert!((ratio - cible.x / cible.y).abs() < 0.01, "{cible:?}");
            }
        }
    }
}
