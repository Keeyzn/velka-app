//! Calculs de couleurs utiles au moteur et au chat : dégradé oklch (ambiance d'un live), contraste (WCAG 2.x), couleur
//! lisible d'un pseudo. Aucune couleur d'interface ici.
use eframe::egui::{self, Color32};

/// Couleur en oklch (L, C, h en radians).
fn vers_oklch(c: Color32) -> [f32; 3] {
    use egui::ecolor::linear_f32_from_gamma_u8 as lin;
    let (r, g, b) = (lin(c.r()), lin(c.g()), lin(c.b()));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let ll = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
    let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let bb = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    [ll, a.hypot(bb), bb.atan2(a)]
}

/// RVB linéaire (non borné) d'une couleur oklch.
fn oklch_lineaire([ll, c, h]: [f32; 3]) -> [f32; 3] {
    let (a, b) = (c * h.cos(), c * h.sin());
    let l = (ll + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (ll - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (ll - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_93 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

fn depuis_oklch([ll, c, h]: [f32; 3], alpha: u8) -> Color32 {
    use egui::ecolor::gamma_u8_from_linear_f32 as gam;
    // Hors du gamut sRVB : baisser la chroma (même teinte, même clarté) plutôt que borner chaque canal, qui fait
    // glisser la teinte (bande verdâtre entre bleu et jaune).
    let dedans = |c: f32| {
        oklch_lineaire([ll, c, h])
            .iter()
            .all(|v| (-1e-4..=1.0 + 1e-4).contains(v))
    };
    let c = if dedans(c) {
        c
    } else {
        let (mut bas, mut haut) = (0.0, c);
        for _ in 0..16 {
            let milieu = (bas + haut) / 2.0;
            if dedans(milieu) {
                bas = milieu;
            } else {
                haut = milieu;
            }
        }
        bas
    };
    let [r, g, b] = oklch_lineaire([ll, c, h]);
    Color32::from_rgba_unmultiplied(
        gam(r.clamp(0.0, 1.0)),
        gam(g.clamp(0.0, 1.0)),
        gam(b.clamp(0.0, 1.0)),
        alpha,
    )
}

/// Point à `t` (0 à 1) entre deux couleurs oklch : teinte par le plus court chemin, celle de l'autre si l'une est grise.
fn entre_oklch(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    const GRIS: f32 = 0.02;
    let (ha, hb) = match (a[1] < GRIS, b[1] < GRIS) {
        (true, false) => (b[2], b[2]),
        (false, true) => (a[2], a[2]),
        _ => (a[2], b[2]),
    };
    let tau = std::f32::consts::TAU;
    let d = (hb - ha + tau * 1.5).rem_euclid(tau) - tau / 2.0;
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        ha + d * t,
    ]
}

/// Dégradé : `img` agrandie à `taille` en calculant les couleurs intermédiaires en oklch (pas de gris au milieu).
pub fn degrade_oklch(img: &egui::ColorImage, taille: [usize; 2]) -> egui::ColorImage {
    let [sw, sh] = img.resolution();
    let src: Vec<[f32; 3]> = img.pixels().iter().map(|&c| vers_oklch(c)).collect();
    let alpha = |x: usize, y: usize| img.pixels()[y * sw + x].a();
    // Centre du pixel de sortie ramené sur l'image source : (indice bas, indice haut, part du haut).
    let pos = |i: usize, n: usize, sn: usize| {
        let s = ((i as f32 + 0.5) * sn as f32 / n as f32 - 0.5).clamp(0.0, (sn - 1) as f32);
        let a = s.floor() as usize;
        (a, (a + 1).min(sn - 1), s - a as f32)
    };
    let mut pixels = Vec::with_capacity(taille[0] * taille[1]);
    for y in 0..taille[1] {
        let (y0, y1, fy) = pos(y, taille[1], sh);
        for x in 0..taille[0] {
            let (x0, x1, fx) = pos(x, taille[0], sw);
            let haut = entre_oklch(src[y0 * sw + x0], src[y0 * sw + x1], fx);
            let bas = entre_oklch(src[y1 * sw + x0], src[y1 * sw + x1], fx);
            pixels.push(depuis_oklch(entre_oklch(haut, bas, fy), alpha(x0, y0)));
        }
    }
    egui::ColorImage::new(taille, pixels)
}

fn channel_calcul(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// `channel_calcul`, lu dans une table de 256 valeurs calculée une fois : la couleur lisible des pseudos est refaite
/// pour chaque message du chat à chaque image (test `table_de_luminance_exacte`).
fn channel(c: u8) -> f32 {
    static TABLE: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(|i| channel_calcul(i as u8)))[usize::from(c)]
}

fn luminance(c: Color32) -> f32 {
    0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
}

/// Rapport de contraste entre deux couleurs opaques (1 à 21).
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Rapproche `c` du blanc (fond sombre) ou du noir (fond clair) jusqu'au contraste `ratio` sur `bg` (pseudos du chat).
pub fn readable_on(c: Color32, bg: Color32, ratio: f32) -> Color32 {
    if contrast(c, bg) >= ratio {
        return c;
    }
    let target = if luminance(bg) < 0.18 {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    let mix = |k: f32| {
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k).round() as u8;
        Color32::from_rgb(
            m(c.r(), target.r()),
            m(c.g(), target.g()),
            m(c.b(), target.b()),
        )
    };
    (1..=20)
        .map(|i| mix(i as f32 * 0.05))
        .find(|m| contrast(*m, bg) >= ratio)
        .unwrap_or(target)
}

/// Couleur choisie sur Twitch.
pub fn depuis_twitch((r, g, b): (u8, u8, u8)) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Couleur d'un pseudo sans couleur Twitch : stable, dérivée du pseudo.
pub fn couleur_du_pseudo(name: &str) -> Color32 {
    const PALETTE: [(u8, u8, u8); 8] = [
        (255, 99, 71),
        (30, 144, 255),
        (50, 205, 50),
        (218, 112, 214),
        (255, 165, 0),
        (0, 206, 209),
        (154, 205, 50),
        (255, 105, 180),
    ];
    let h = name
        .bytes()
        .fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
    let (r, g, b) = PALETTE[h % PALETTE.len()];
    Color32::from_rgb(r, g, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pseudo_lisible() {
        let (sombre, clair) = (
            Color32::from_rgb(20, 20, 22),
            Color32::from_rgb(250, 250, 250),
        );
        let bleu = Color32::from_rgb(0, 0, 255);
        assert!(contrast(readable_on(bleu, sombre, 4.5), sombre) >= 4.5);
        let jaune = Color32::from_rgb(255, 255, 0);
        assert!(contrast(readable_on(jaune, clair, 4.5), clair) >= 4.5);
        let deja_lisible = Color32::from_rgb(50, 205, 50);
        assert_eq!(readable_on(deja_lisible, sombre, 4.5), deja_lisible);
        assert!(contrast(readable_on(bleu, sombre, 6.2), sombre) >= 6.2);
        assert!(contrast(readable_on(jaune, clair, 6.2), clair) >= 6.2);
    }

    /// La table donne exactement, au bit près, le calcul d'origine pour chacune des 256 valeurs.
    #[test]
    fn table_de_luminance_exacte() {
        for c in 0..=255u8 {
            assert_eq!(channel(c).to_bits(), channel_calcul(c).to_bits(), "{c}");
        }
    }
}
