//! Socle visuel de la refonte : couleurs, formes, tailles, polices et mouvement du style « Pilule ».
//! Les écrans refaits n'utilisent que ces jetons (jamais de couleur ou de taille en dur).
use eframe::egui::{self, Color32, FontFamily, FontId};
use std::sync::Arc;

/// Couleurs d'un thème.
#[derive(Clone, Copy)]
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
pub fn palette() -> Palette {
    palette_de(
        PALETTE.load(std::sync::atomic::Ordering::Relaxed),
        CONTRASTE.load(std::sync::atomic::Ordering::Relaxed),
    )
}

/// Palette `n` (0 = clair, 1 = noir, 2 = bleu nuit), contraste élevé ou non, dans la couleur choisie. Toutes calculées
/// une fois (lues des milliers de fois par image).
pub fn palette_de(n: u8, fort: bool) -> Palette {
    static P: std::sync::OnceLock<Vec<[Palette; 6]>> = std::sync::OnceLock::new();
    let toutes = P.get_or_init(|| {
        (0..=COULEURS.len())
            .map(|c| {
                let couleur = c
                    .checked_sub(1)
                    .and_then(|i| COULEURS.get(i))
                    .map(|&(_, clair, sombre)| (clair, sombre));
                // Contraste élevé : la couleur sans teinte des surfaces (traits et texte discret gardent leur contraste).
                let t = |p: Palette, fort: bool| teinter_avec(p, couleur, if fort { 0 } else { 2 });
                [
                    t(CLAIR, false),
                    t(SOMBRE_NOIR, false),
                    t(SOMBRE_BLEU, false),
                    t(CLAIR_CONTRASTE, true),
                    t(SOMBRE_NOIR_CONTRASTE, true),
                    t(SOMBRE_BLEU_CONTRASTE, true),
                ]
            })
            .collect()
    });
    let c = usize::from(COULEUR.load(std::sync::atomic::Ordering::Relaxed)).min(COULEURS.len());
    toutes[c][usize::from(n.min(2)) + if fort { 3 } else { 0 }]
}

/// Couleurs proposées (réglage « Couleur ») : (nom, accent du thème Clair avec texte blanc dessus, accent des thèmes
/// sombres avec le texte du fond dessus). Le réglage vaut 0 pour « Neutre », puis 1 à 9 dans cet ordre (ne pas
/// réordonner : la valeur est enregistrée). Contrastes vérifiés par `couleurs_lisibles`.
pub const COULEURS: [(&str, Color32, Color32); 9] = [
    (
        "Orange",
        Color32::from_rgb(0xc2, 0x41, 0x0c),
        Color32::from_rgb(0xfb, 0x92, 0x3c),
    ),
    (
        "Ambre",
        Color32::from_rgb(0xb4, 0x53, 0x09),
        Color32::from_rgb(0xfb, 0xbf, 0x24),
    ),
    (
        "Framboise",
        Color32::from_rgb(0xbe, 0x18, 0x5d),
        Color32::from_rgb(0xf4, 0x72, 0xb6),
    ),
    (
        "Violet",
        Color32::from_rgb(0x7c, 0x3a, 0xed),
        Color32::from_rgb(0xa7, 0x8b, 0xfa),
    ),
    (
        "Indigo",
        Color32::from_rgb(0x4f, 0x46, 0xe5),
        Color32::from_rgb(0x81, 0x8c, 0xf8),
    ),
    (
        "Bleu",
        Color32::from_rgb(0x25, 0x63, 0xeb),
        Color32::from_rgb(0x60, 0xa5, 0xfa),
    ),
    (
        "Cyan",
        Color32::from_rgb(0x0e, 0x74, 0x90),
        Color32::from_rgb(0x22, 0xd3, 0xee),
    ),
    (
        "Sarcelle",
        Color32::from_rgb(0x0f, 0x76, 0x6e),
        Color32::from_rgb(0x2d, 0xd4, 0xbf),
    ),
    (
        "Vert",
        Color32::from_rgb(0x15, 0x80, 0x3d),
        Color32::from_rgb(0x4a, 0xde, 0x80),
    ),
];

/// Couleur par défaut, la première du choix : Neutre. Nouvelle installation comme ancien fichier de réglages (l'ancien
/// accent `palette` / `accent_custom` est ignoré).
pub const COULEUR_DEFAUT: u8 = 0;

/// Nom de la couleur `n` du réglage (« Neutre » pour 0), en français (traduit à l'affichage).
pub fn nom_couleur(n: u8) -> &'static str {
    usize::from(n)
        .checked_sub(1)
        .and_then(|i| COULEURS.get(i))
        .map_or("Neutre", |c| c.0)
}

/// Pastille de la couleur `n` dans le thème courant (celle des boutons ; « Neutre » : noir en Clair, blanc en sombre).
pub fn pastille_couleur(n: u8) -> Color32 {
    let p = palette();
    let fonce = p.fond.r() < 128;
    usize::from(n)
        .checked_sub(1)
        .and_then(|i| COULEURS.get(i))
        .map_or(
            if fonce {
                Color32::WHITE
            } else {
                Color32::BLACK
            },
            |&(_, clair, sombre)| {
                if fonce {
                    sombre
                } else {
                    clair
                }
            },
        )
}

/// Couleur affichée (réglage « Couleur », voir `theme::apply`).
static COULEUR: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(COULEUR_DEFAUT);

/// Choisit la couleur de l'interface (0 = neutre, 1 à 9 = `COULEURS`) ; à appeler avant `theme::apply`.
pub fn choisir_couleur(n: u8) {
    COULEUR.store(n, std::sync::atomic::Ordering::Relaxed);
}

/// Lueur du lecteur affichée à cette image, de 0 (aucune) à 255 (fondu d'apparition fini ; voir
/// `app::VelkaApp::lueur`) : les surfaces laissent passer un peu de lumière.
static LUEUR: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Opacité des surfaces posées sur la lueur, thèmes sombres puis Clair (le reste de la lumière passe au travers ; en
/// Clair, des surfaces presque blanches en cachent davantage, d'où une opacité plus basse).
pub const FILM: [f32; 2] = [0.78, 0.55];

/// Force de la lueur à cette image (0 à 1).
pub fn choisir_lueur(k: f32) {
    LUEUR.store(
        (k.clamp(0.0, 1.0) * 255.0).round() as u8,
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// Lueur affichée à cette image : les surfaces sont translucides, leur couleur réelle dépend de la vidéo.
pub fn lueur_affichee() -> bool {
    LUEUR.load(std::sync::atomic::Ordering::Relaxed) != 0
}

/// Remplissage d'une surface (barre latérale, chat, carte, intérieur d'un bouton ou d'un champ) : un peu transparent
/// quand la lueur est affichée, pour qu'elle passe derrière comme un film ; inchangé sinon. Texte, icônes et photos
/// restent opaques par-dessus.
pub fn film(c: Color32) -> Color32 {
    match LUEUR.load(std::sync::atomic::Ordering::Relaxed) {
        0 => c,
        n => {
            let film = FILM[usize::from(palette().fond.r() >= 128)];
            c.gamma_multiply(1.0 - (1.0 - film) * f32::from(n) / 255.0)
        }
    }
}

fn melanger(a: Color32, b: Color32, k: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * k).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// `couleur` remplace l'accent ; `teinte` (0 à 2) glisse un peu de cette couleur dans les surfaces et les traits (et,
/// au niveau 2, dans le fond et le texte discret, ramené ensuite à 4,5:1 au moins).
fn teinter_avec(p: Palette, couleur: Option<(Color32, Color32)>, teinte: u8) -> Palette {
    let Some((clair, sombre)) = couleur else {
        return p;
    };
    let fonce = p.fond.r() < 128;
    let mut q = if fonce {
        Palette {
            accent: sombre,
            sur_accent: p.fond,
            ..p
        }
    } else {
        Palette {
            accent: clair,
            sur_accent: Color32::WHITE,
            ..p
        }
    };
    if teinte == 0 {
        return q;
    }
    let k = if teinte >= 2 { 0.14 } else { 0.07 };
    q.surface = melanger(p.surface, q.accent, k);
    q.trait_ = melanger(p.trait_, q.accent, k * 1.4);
    if teinte >= 2 {
        q.fond = melanger(p.fond, q.accent, 0.03);
        q.discret = melanger(p.discret, q.accent, 0.2);
    }
    // Texte discret toujours lisible sur le fond et les surfaces teintés : rapproché du texte si besoin.
    let mut i = 0;
    while i < 20
        && (crate::ui::theme::contrast(q.discret, q.surface) < 4.5
            || crate::ui::theme::contrast(q.discret, q.fond) < 4.5)
    {
        q.discret = melanger(q.discret, q.texte, 0.1);
        i += 1;
    }
    // Point « en direct » : au moins 3:1 sur la surface teintée (rouge un peu plus soutenu si besoin).
    let mut i = 0;
    while i < 20 && crate::ui::theme::contrast(q.live, q.surface) < 3.0 {
        q.live = melanger(q.live, q.texte, 0.05);
        i += 1;
    }
    q
}

/// Vrai quand une couleur est choisie : le logo et les anneaux de survol prennent alors la couleur.
fn colore() -> bool {
    COULEUR.load(std::sync::atomic::Ordering::Relaxed) != 0
}

/// Couleur du logo : la couleur choisie, le texte en « Neutre ».
pub fn marque() -> Color32 {
    let p = palette();
    if colore() {
        p.accent
    } else {
        p.texte
    }
}

/// Anneau de survol des cartes et de l'aperçu vedette.
pub fn anneau_survol() -> Color32 {
    let p = palette();
    if colore() {
        p.accent
    } else {
        p.discret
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
/// (polices du système pour le chinois, le japonais et le coréen), les polices par défaut d'egui et enfin `symboles`
/// (polices de symboles du système, `ui::fonts`).
pub fn installer_polices(
    ctx: &egui::Context,
    extra: Vec<(String, egui::FontData)>,
    symboles: Vec<(String, egui::FontData)>,
) {
    ctx.set_fonts(definitions(
        LANGUES_INTER.contains(&crate::i18n::current().code),
        extra,
        symboles,
    ));
}

fn definitions(
    inter_d_abord: bool,
    extra: Vec<(String, egui::FontData)>,
    symboles: Vec<(String, egui::FontData)>,
) -> egui::FontDefinitions {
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
    // Polices par défaut d'egui (symboles, émojis), puis polices de symboles du système, en tout dernier recours.
    let mut defaut = f
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (nom, data) in symboles {
        f.font_data.insert(nom.clone(), Arc::new(data));
        if let Some(mono) = f.families.get_mut(&FontFamily::Monospace) {
            mono.push(nom.clone());
        }
        defaut.push(nom);
    }
    let liste = |geist: &str, inter: &[&str]| -> Vec<String> {
        let inter = inter.iter().map(|s| (*s).to_owned());
        let mut v: Vec<String> = if inter_d_abord {
            inter.chain([geist.to_owned()]).collect()
        } else {
            [geist.to_owned()].into_iter().chain(inter).collect()
        };
        v.extend(repli.iter().cloned());
        v.extend(defaut.iter().cloned());
        v
    };
    let normal = liste("Geist400", &["Inter"]);
    let moyen = liste("Geist500", &["Inter"]);
    // Inter SemiBold est allégé (langues de l'interface) : Inter Regular derrière lui pour le reste (♪, ⅓, marques…).
    let demi = liste("Geist600", &["InterSemiBold", "Inter"]);
    let gras = liste("Geist700", &["InterSemiBold", "Inter"]);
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

    /// Chaque couleur d'accent, à chaque niveau de teinte, garde les contrastes des thèmes.
    #[test]
    fn couleurs_lisibles() {
        for &(nom, clair, sombre) in &COULEURS {
            for teinte in 0..=2 {
                for p in [CLAIR, SOMBRE_NOIR, SOMBRE_BLEU] {
                    let q = teinter_avec(p, Some((clair, sombre)), teinte);
                    contrastes(&q);
                    assert!(
                        contrast(q.accent, q.fond) >= 4.5 && contrast(q.accent, q.surface) >= 3.0,
                        "{nom}, teinte {teinte}"
                    );
                }
            }
        }
    }

    /// Chaque nom de couleur proposé dans les Réglages a sa traduction.
    #[test]
    fn noms_des_couleurs_traduits() {
        for n in 0..=COULEURS.len() as u8 {
            assert!(
                crate::i18n::english(nom_couleur(n)).is_some(),
                "{}",
                nom_couleur(n)
            );
        }
        assert_eq!(nom_couleur(COULEUR_DEFAUT), "Neutre");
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
        let f = definitions(false, Vec::new(), Vec::new());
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
        // Gras : Inter SemiBold (allégé) puis Inter Regular, qui couvre tout ce qu'il a perdu.
        assert_eq!(
            f.families[&FontFamily::Name("geist-700".into())][..3],
            ["Geist700", "InterSemiBold", "Inter"]
        );
        assert_eq!(f.families[&FontFamily::Proportional][0], "Geist400");
        assert_eq!(
            definitions(true, Vec::new(), Vec::new()).families[&FontFamily::Proportional][0],
            "Inter"
        );
    }
}
