//! Socle visuel de la refonte : couleurs, formes, tailles, polices et mouvement du style « Pilule ».
//! Les écrans refaits n'utilisent que ces jetons (jamais de couleur ou de taille en dur).
use eframe::egui::{self, Color32, FontFamily, FontId};
use std::sync::Arc;

/// Couleurs d'un thème.
pub struct Palette {
    /// Fond de la fenêtre et des pages.
    pub fond: Color32,
    /// Surfaces : barre latérale, bandeau vedette, chat, pastilles au repos.
    pub surface: Color32,
    pub texte: Color32,
    /// Texte secondaire (jeu, spectateurs, indications).
    pub discret: Color32,
    /// Traits fins et survol sur une surface.
    pub trait_: Color32,
    /// Boutons principaux, élément actif.
    pub accent: Color32,
    /// Texte posé sur l'accent.
    pub sur_accent: Color32,
    /// Point « en direct », et rien d'autre.
    pub live: Color32,
}

pub const CLAIR: Palette = Palette {
    fond: Color32::from_rgb(0xff, 0xff, 0xff),
    surface: Color32::from_rgb(0xf3, 0xf3, 0xf3),
    texte: Color32::from_rgb(0x00, 0x00, 0x00),
    discret: Color32::from_rgb(0x6b, 0x6b, 0x6b),
    trait_: Color32::from_rgb(0xe8, 0xe8, 0xe8),
    accent: Color32::from_rgb(0x00, 0x00, 0x00),
    sur_accent: Color32::from_rgb(0xff, 0xff, 0xff),
    live: Color32::from_rgb(0xe5, 0x48, 0x4d),
};

/// Maquette du thème « Dark » (noir) : accent blanc, texte noir dessus.
pub const SOMBRE_NOIR: Palette = Palette {
    fond: Color32::from_rgb(0x0a, 0x0a, 0x0a),
    surface: Color32::from_rgb(0x1a, 0x1a, 0x1a),
    texte: Color32::from_rgb(0xff, 0xff, 0xff),
    discret: Color32::from_rgb(0xa1, 0xa1, 0xa1),
    trait_: Color32::from_rgb(0x2a, 0x2a, 0x2a),
    accent: Color32::from_rgb(0xff, 0xff, 0xff),
    sur_accent: Color32::from_rgb(0x00, 0x00, 0x00),
    live: Color32::from_rgb(0xe5, 0x48, 0x4d),
};

/// Maquette du thème « Sombre » (bleu nuit peu saturé).
pub const SOMBRE_BLEU: Palette = Palette {
    fond: Color32::from_rgb(0x0e, 0x11, 0x17),
    surface: Color32::from_rgb(0x1a, 0x1f, 0x29),
    texte: Color32::from_rgb(0xf2, 0xf4, 0xf8),
    discret: Color32::from_rgb(0x9a, 0xa3, 0xb2),
    trait_: Color32::from_rgb(0x2a, 0x31, 0x3e),
    accent: Color32::from_rgb(0xf2, 0xf4, 0xf8),
    sur_accent: Color32::from_rgb(0x0e, 0x11, 0x17),
    live: Color32::from_rgb(0xe5, 0x48, 0x4d),
};

/// Contraste élevé : mêmes fonds, texte discret et traits bien plus marqués (texte discret à 7:1 au moins).
pub const CLAIR_CONTRASTE: Palette = Palette {
    discret: Color32::from_rgb(0x3a, 0x3a, 0x3a),
    trait_: Color32::from_rgb(0x8a, 0x8a, 0x8a),
    ..CLAIR
};
pub const SOMBRE_NOIR_CONTRASTE: Palette = Palette {
    discret: Color32::from_rgb(0xd0, 0xd0, 0xd0),
    trait_: Color32::from_rgb(0x6a, 0x6a, 0x6a),
    ..SOMBRE_NOIR
};
pub const SOMBRE_BLEU_CONTRASTE: Palette = Palette {
    discret: Color32::from_rgb(0xd4, 0xd9, 0xe2),
    trait_: Color32::from_rgb(0x5b, 0x64, 0x75),
    ..SOMBRE_BLEU
};

/// Palette affichée (0 = clair, 1 = noir, 2 = bleu nuit).
static PALETTE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static CONTRASTE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Choisit la palette (réglage « Thème », voir `theme::apply`).
pub fn choisir_palette(n: u8) {
    PALETTE.store(n, std::sync::atomic::Ordering::Relaxed);
}

/// Change la palette et renvoie l'ancienne (surcouches sur la vidéo : `theme::DarkScope`).
pub fn echanger_palette(n: u8) -> u8 {
    PALETTE.swap(n, std::sync::atomic::Ordering::Relaxed)
}

/// Contraste élevé (réglage d'accessibilité, voir `theme::set_high_contrast`).
pub fn choisir_contraste(on: bool) {
    CONTRASTE.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Thème courant.
pub fn palette() -> &'static Palette {
    let fort = CONTRASTE.load(std::sync::atomic::Ordering::Relaxed);
    match (PALETTE.load(std::sync::atomic::Ordering::Relaxed), fort) {
        (1, false) => &SOMBRE_NOIR,
        (2, false) => &SOMBRE_BLEU,
        (1, true) => &SOMBRE_NOIR_CONTRASTE,
        (2, true) => &SOMBRE_BLEU_CONTRASTE,
        (_, true) => &CLAIR_CONTRASTE,
        _ => &CLAIR,
    }
}

/// Fond gris léger au survol : la surface sur le fond blanc, un cran plus foncé sur une surface grise.
pub fn survol(sur_surface: bool) -> Color32 {
    let p = palette();
    if sur_surface {
        p.trait_
    } else {
        p.surface
    }
}

/// Cartes et images.
pub const R_CARTE: u8 = 16;
/// Boutons, recherche, pastilles, lignes de la barre latérale (egui ramène le rayon à la demi-hauteur).
pub const R_PILULE: u8 = 255;
/// Image imbriquée dans le bandeau vedette.
pub const R_IMAGE_VEDETTE: u8 = 8;

pub const T_PETIT: f32 = 12.0;
pub const T_TEXTE: f32 = 14.0;
pub const T_TITRE: f32 = 20.0;
pub const T_GRAND: f32 = 28.0;

/// Grille de 4 points.
pub const fn espace(n: u8) -> f32 {
    4.0 * n as f32
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Graisse {
    Normal,
    Moyen,
    DemiGras,
    Gras,
}

fn famille(g: Graisse) -> FontFamily {
    FontFamily::Name(
        match g {
            Graisse::Normal => "geist-400",
            Graisse::Moyen => "geist-500",
            Graisse::DemiGras => "geist-600",
            Graisse::Gras => "geist-700",
        }
        .into(),
    )
}

pub fn police(taille: f32, g: Graisse) -> FontId {
    FontId::new(taille, famille(g))
}

/// Chiffres (spectateurs, qualité, compteurs) : Space Grotesk 500.
pub fn chiffres(taille: f32) -> FontId {
    FontId::new(taille, FontFamily::Name("chiffres".into()))
}

/// Langues dont l'écriture n'est pas entièrement couverte par Geist : Inter passe en tête pour toute la langue
/// (jamais deux polices dans un même mot). Le test `chaque_langue_a_ses_glyphes` garde cette liste juste.
pub const LANGUES_INTER: &[&str] = &["el"];

fn statique(octets: &'static [u8]) -> Arc<egui::FontData> {
    Arc::new(egui::FontData::from_static(octets))
}

/// Installe les polices : Geist (4 graisses), Space Grotesk pour les chiffres, Inter en repli, puis `extra`
/// (polices de Windows pour le chinois, le japonais et le coréen) et les polices par défaut d'egui.
pub fn installer_polices(ctx: &egui::Context, extra: Vec<(String, egui::FontData)>) {
    ctx.set_fonts(definitions(
        LANGUES_INTER.contains(&crate::i18n::current().code),
        extra,
    ));
}

fn definitions(inter_d_abord: bool, extra: Vec<(String, egui::FontData)>) -> egui::FontDefinitions {
    let mut f = egui::FontDefinitions::default();
    let donnees: [(&str, &'static [u8]); 7] = [
        (
            "Geist400",
            include_bytes!("../../assets/fonts/Geist-Regular.ttf"),
        ),
        (
            "Geist500",
            include_bytes!("../../assets/fonts/Geist-Medium.ttf"),
        ),
        (
            "Geist600",
            include_bytes!("../../assets/fonts/Geist-SemiBold.ttf"),
        ),
        (
            "Geist700",
            include_bytes!("../../assets/fonts/Geist-Bold.ttf"),
        ),
        (
            "SpaceGrotesk500",
            include_bytes!("../../assets/fonts/SpaceGrotesk-Medium.otf"),
        ),
        (
            "Inter",
            include_bytes!("../../assets/fonts/Inter-Regular.otf"),
        ),
        (
            "InterSemiBold",
            include_bytes!("../../assets/fonts/Inter-SemiBold.otf"),
        ),
    ];
    for (nom, octets) in donnees {
        f.font_data.insert(nom.to_owned(), statique(octets));
    }
    let mut repli: Vec<String> = Vec::new();
    for (nom, data) in extra {
        f.font_data.insert(nom.clone(), Arc::new(data));
        repli.push(nom.clone());
        if let Some(mono) = f.families.get_mut(&FontFamily::Monospace) {
            mono.push(nom);
        }
    }
    // Polices par défaut d'egui (symboles, émojis) en tout dernier recours.
    let defaut = f
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let liste = |geist: &str, inter: &str| -> Vec<String> {
        let mut v = if inter_d_abord {
            vec![inter.to_owned(), geist.to_owned()]
        } else {
            vec![geist.to_owned(), inter.to_owned()]
        };
        v.extend(repli.iter().cloned());
        v.extend(defaut.iter().cloned());
        v
    };
    let normal = liste("Geist400", "Inter");
    let moyen = liste("Geist500", "Inter");
    let demi = liste("Geist600", "InterSemiBold");
    let gras = liste("Geist700", "InterSemiBold");
    let mut chiffres = vec!["SpaceGrotesk500".to_owned()];
    chiffres.extend(moyen.iter().cloned());
    f.families.insert(FontFamily::Proportional, normal.clone());
    for (nom, v) in [
        ("geist-400", normal),
        ("geist-500", moyen),
        ("geist-600", demi),
        ("geist-700", gras),
        ("chiffres", chiffres),
    ] {
        f.families.insert(FontFamily::Name(nom.into()), v);
    }
    f
}

pub const DUREE_COURTE: u32 = 120;
pub const DUREE: u32 = 200;
/// Échelle d'un élément appuyé.
pub const APPUI: f32 = 0.98;

/// Courbe `cubic-bezier(.22, 1, .36, 1)` : sortie douce. `t` et le résultat vont de 0 à 1.
pub fn courbe(t: f32) -> f32 {
    const X1: f32 = 0.22;
    const Y1: f32 = 1.0;
    const X2: f32 = 0.36;
    const Y2: f32 = 1.0;
    let t = t.clamp(0.0, 1.0);
    let bez = |a: f32, b: f32, s: f32| {
        3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s.powi(3)
    };
    // x(s) est croissante : on cherche s tel que x(s) = t par dichotomie.
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(X1, X2, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez(Y1, Y2, (lo + hi) / 2.0)
}

#[derive(Clone, Copy)]
struct Course {
    depart: f32,
    cible: f32,
    debut: f64,
}

/// Valeur qui glisse vers `cible` en `ms` millisecondes, sur la courbe `courbe`. Sans animation (réglage coupé),
/// la valeur saute directement à la cible.
pub fn anime(ctx: &egui::Context, id: egui::Id, cible: f32, ms: u32) -> f32 {
    let duree = crate::ui::theme::anim_secs(ctx, ms as f32 / 1000.0) as f64;
    let maintenant = ctx.input(|i| i.time);
    let mut c = ctx.data(|d| d.get_temp::<Course>(id)).unwrap_or(Course {
        depart: cible,
        cible,
        debut: maintenant,
    });
    let avance = |c: &Course| {
        if duree <= 0.0 {
            1.0
        } else {
            ((maintenant - c.debut) / duree).clamp(0.0, 1.0) as f32
        }
    };
    let actuelle = |c: &Course| c.depart + (c.cible - c.depart) * courbe(avance(c));
    if (c.cible - cible).abs() > f32::EPSILON {
        c = Course {
            depart: actuelle(&c),
            cible,
            debut: maintenant,
        };
    }
    ctx.data_mut(|d| d.insert_temp(id, c));
    if avance(&c) < 1.0 {
        ctx.request_repaint();
    }
    actuelle(&c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::contrast;

    #[test]
    fn contrastes_du_theme_clair() {
        for p in [&CLAIR, &SOMBRE_NOIR, &SOMBRE_BLEU] {
            contrastes(p);
        }
        for p in [
            &CLAIR_CONTRASTE,
            &SOMBRE_NOIR_CONTRASTE,
            &SOMBRE_BLEU_CONTRASTE,
        ] {
            contrastes(p);
            assert!(contrast(p.discret, p.fond) >= 7.0);
            assert!(contrast(p.discret, p.surface) >= 7.0);
            assert!(contrast(p.trait_, p.fond) >= 3.0);
        }
    }

    fn contrastes(p: &Palette) {
        assert!(contrast(p.texte, p.fond) >= 7.0);
        assert!(contrast(p.discret, p.fond) >= 4.5);
        assert!(contrast(p.discret, p.surface) >= 4.5);
        assert!(contrast(p.texte, p.surface) >= 7.0);
        assert!(contrast(p.sur_accent, p.accent) >= 4.5);
        // Le point « en direct » est un repère graphique, pas du texte : 3:1 suffit.
        assert!(contrast(p.live, p.fond) >= 3.0);
        assert!(contrast(p.live, p.surface) >= 3.0);
    }

    #[test]
    fn courbe_depart_arrivee_et_croissante() {
        assert!(courbe(0.0).abs() < 1e-3);
        assert!((courbe(1.0) - 1.0).abs() < 1e-3);
        let mut avant = 0.0;
        for i in 1..=100 {
            let v = courbe(i as f32 / 100.0);
            assert!(v + 1e-4 >= avant, "pas croissante en {i}");
            avant = v;
        }
        // Sortie douce : déjà bien avancée à mi-parcours.
        assert!(courbe(0.5) > 0.8);
    }

    /// Chaque langue (hors chinois, japonais, coréen) trouve tous ses caractères dans sa première police :
    /// Geist, ou Inter pour les langues de `LANGUES_INTER`.
    #[test]
    fn chaque_langue_a_ses_glyphes() {
        let mut defs = egui::FontDefinitions::empty();
        for (nom, octets) in [
            (
                "g",
                &include_bytes!("../../assets/fonts/Geist-Regular.ttf")[..],
            ),
            (
                "i",
                &include_bytes!("../../assets/fonts/Inter-Regular.otf")[..],
            ),
        ] {
            defs.font_data.insert(nom.into(), statique(octets));
            defs.families
                .insert(FontFamily::Name(nom.into()), vec![nom.into()]);
        }
        defs.families
            .insert(FontFamily::Proportional, vec!["g".into()]);
        defs.families
            .insert(FontFamily::Monospace, vec!["g".into()]);
        let ctx = egui::Context::default();
        ctx.set_fonts(defs);
        ctx.run_pass(Default::default(), |_| {})
            .textures_delta
            .clear();
        // Le français est la langue des clés : n'importe quelle table en contient tout le texte (colonne de gauche).
        let francais = crate::i18n::LANGUAGES
            .iter()
            .find_map(|l| l.table_text())
            .unwrap_or_default();
        for l in crate::i18n::LANGUAGES.iter().filter(|l| l.cjk.is_none()) {
            let texte = format!("{}{}", l.native, l.table_text().unwrap_or(francais));
            let lettres: String = texte
                .chars()
                .filter(|c| c.is_alphabetic())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            let inter = LANGUES_INTER.contains(&l.code);
            let famille = FontFamily::Name(if inter { "i" } else { "g" }.into());
            let manquants: String = ctx.fonts_mut(|f| {
                lettres
                    .chars()
                    .filter(|c| !f.has_glyph(&FontId::new(14.0, famille.clone()), *c))
                    .collect()
            });
            assert!(
                manquants.is_empty(),
                "{} : lettres absentes « {manquants} »",
                l.code
            );
            // Une langue n'est dans LANGUES_INTER que si Geist lui manque vraiment.
            if inter {
                let geist_complet = ctx.fonts_mut(|f| {
                    f.has_glyphs(&FontId::new(14.0, FontFamily::Name("g".into())), &lettres)
                });
                assert!(
                    !geist_complet,
                    "{} : Geist suffit, la retirer de LANGUES_INTER",
                    l.code
                );
            }
        }
    }

    #[test]
    fn familles_installees() {
        let f = definitions(false, Vec::new());
        for nom in [
            "geist-400",
            "geist-500",
            "geist-600",
            "geist-700",
            "chiffres",
        ] {
            let v = &f.families[&FontFamily::Name(nom.into())];
            assert!(
                v.iter().any(|x| x.starts_with("Inter")),
                "{nom} sans repli Inter"
            );
        }
        assert_eq!(
            f.families[&FontFamily::Name("chiffres".into())][0],
            "SpaceGrotesk500"
        );
        assert_eq!(f.families[&FontFamily::Proportional][0], "Geist400");
        assert_eq!(
            definitions(true, Vec::new()).families[&FontFamily::Proportional][0],
            "Inter"
        );
    }
}
