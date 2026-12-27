//! Jetons de la nouvelle interface : couleurs, niveaux de texte, espaces, coins, durées. Un écran n'écrit jamais un
//! nombre ni une couleur de style : il prend un jeton d'ici, ou un composant de `composants`. Règles : `DESIGN.md`.
use crate::config::{Settings, THEME_SYSTEM};
use eframe::egui::{self, Color32, FontFamily, FontId};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Palette {
    /// Fond de la page.
    pub fond: Color32,
    /// Menu de gauche.
    pub cote: Color32,
    /// Page active du menu, élément survolé.
    pub actif: Color32,
    /// Pastilles et boutons au repos, champs, images pas encore arrivées.
    pub puce: Color32,
    pub texte: Color32,
    /// Texte secondaire : nom sous un titre, jeu, spectateurs.
    pub discret: Color32,
    /// Traits et contours.
    pub trait_: Color32,
    /// Bouton principal, choix actif.
    pub accent: Color32,
    pub sur_accent: Color32,
    /// Point « en direct », et rien d'autre.
    pub live: Color32,
    /// Fond du bouton Fermer de la fenêtre au survol, sous une croix blanche.
    pub fermer: Color32,
    /// Icône du son coupé ou à zéro.
    pub coupe: Color32,
}

const fn c(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

const NOIR: Palette = Palette {
    fond: c(0x121212),
    cote: c(0x1c1c1c),
    actif: c(0x333333),
    puce: c(0x262626),
    texte: c(0xf4f4f4),
    discret: c(0xb0b0b0),
    trait_: c(0x3a3a3a),
    accent: c(0xf4f4f4),
    sur_accent: c(0x111111),
    live: c(0xf0424d),
    fermer: c(0xc42b36),
    coupe: c(0xff656e),
};
const BLEU_NUIT: Palette = Palette {
    fond: c(0x0e1219),
    cote: c(0x171d27),
    actif: c(0x2b3444),
    puce: c(0x202837),
    texte: c(0xf1f4f9),
    discret: c(0xaab4c4),
    trait_: c(0x354053),
    accent: c(0xf1f4f9),
    sur_accent: c(0x0e1219),
    live: c(0xf0424d),
    fermer: c(0xc42b36),
    coupe: c(0xff656e),
};
const CLAIR: Palette = Palette {
    fond: c(0xffffff),
    cote: c(0xecebe9),
    actif: c(0xffffff),
    puce: c(0xdfddd9),
    texte: c(0x0b0b0b),
    discret: c(0x5f5d5a),
    trait_: c(0xdcdad6),
    accent: c(0x0b0b0b),
    sur_accent: c(0xffffff),
    live: c(0xe0323e),
    fermer: c(0xc42b36),
    coupe: c(0xc42b36),
};

/// Couleurs au choix (réglage `couleur`, 1 à 9, valeur enregistrée : ne pas réordonner) : en clair, en sombre.
pub const COULEURS: [(&str, Color32, Color32); crate::config::NB_COULEURS as usize] = [
    ("Orange", c(0xc2410c), c(0xfb923c)),
    ("Ambre", c(0xb45309), c(0xfbbf24)),
    ("Framboise", c(0xbe185d), c(0xf472b6)),
    ("Violet", c(0x7c3aed), c(0xa78bfa)),
    ("Indigo", c(0x4f46e5), c(0x818cf8)),
    ("Bleu", c(0x2563eb), c(0x60a5fa)),
    ("Cyan", c(0x0e7490), c(0x22d3ee)),
    ("Sarcelle", c(0x0f766e), c(0x2dd4bf)),
    ("Vert", c(0x15803d), c(0x4ade80)),
];

/// Palette d'un thème (0 noir, 1 bleu nuit, 2 clair), en contraste élevé ou non, avec une couleur (0 = neutre).
pub fn palette_de(theme: u8, contraste: bool, couleur: u8) -> Palette {
    let mut p = match theme {
        2 => CLAIR,
        1 => BLEU_NUIT,
        _ => NOIR,
    };
    if contraste {
        (p.discret, p.trait_) = if theme == 2 {
            (c(0x33312f), c(0x767472))
        } else {
            (c(0xdedede), c(0x8c8c8c))
        };
    }
    if let Some((_, clair, sombre)) = usize::from(couleur)
        .checked_sub(1)
        .and_then(|i| COULEURS.get(i))
    {
        p.accent = if theme == 2 { *clair } else { *sombre };
    }
    p
}

static THEME: AtomicU8 = AtomicU8::new(0);
static CONTRASTE: AtomicU8 = AtomicU8::new(0);
static COULEUR: AtomicU8 = AtomicU8::new(0);
static FOCUS_FORT: AtomicU8 = AtomicU8::new(0);
/// Animations sur « Réduit ».
static REDUIT: AtomicBool = AtomicBool::new(false);

pub fn palette() -> Palette {
    palette_de(
        THEME.load(Relaxed),
        contraste_eleve(),
        COULEUR.load(Relaxed),
    )
}

pub fn clair() -> bool {
    THEME.load(Relaxed) == 2
}

pub fn contraste_eleve() -> bool {
    CONTRASTE.load(Relaxed) == 1
}

pub fn focus_renforce() -> bool {
    FOCUS_FORT.load(Relaxed) == 1
}

/// Tant qu'elle vit, le thème est le noir : pour ce qui est posé sur la vidéo (chat en plein écran), quel que soit le
/// thème choisi.
pub struct Sombre(u8);

impl Sombre {
    pub fn entrer() -> Self {
        Self(THEME.swap(0, Relaxed))
    }
}

impl Drop for Sombre {
    fn drop(&mut self) {
        THEME.store(self.0, Relaxed);
    }
}

/// Prend les réglages d'apparence : à chaque image, sans effet tant que rien ne change.
pub fn suivre(ctx: &egui::Context, s: &Settings) {
    REDUIT.store(s.motion_level() == 1, Relaxed);
    let theme = match s.theme {
        THEME_SYSTEM if ctx.system_theme() == Some(egui::Theme::Light) => 2,
        THEME_SYSTEM => 0,
        t => t.min(2),
    };
    let contraste = u8::from(s.high_contrast_on(crate::procs::system_high_contrast()));
    let voulu = [theme, contraste, s.couleur, u8::from(s.focus_strong)];
    let cle = egui::Id::unique("style_applique");
    if ctx.data(|d| d.get_temp::<[u8; 4]>(cle)) == Some(voulu) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(cle, voulu));
    THEME.store(theme, Relaxed);
    CONTRASTE.store(contraste, Relaxed);
    COULEUR.store(s.couleur, Relaxed);
    FOCUS_FORT.store(voulu[3], Relaxed);
    let p = palette();
    let mut v = if theme == 2 {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    v.override_text_color = Some(p.texte);
    v.panel_fill = p.fond;
    v.extreme_bg_color = p.puce;
    v.selection.bg_fill = p.accent.gamma_multiply(0.35);
    v.selection.stroke = egui::Stroke::new(1.0, p.texte);
    // Infobulles : la surface, le trait et l'ombre des menus.
    v.window_fill = surface_flottante();
    v.window_stroke = egui::Stroke::new(TRAIT, p.trait_);
    v.menu_corner_radius = egui::CornerRadius::same(R_LIGNE);
    v.popup_shadow = ombre();
    // Barres de défilement : le gris du thème, un peu plus fort sous la souris. Rien ne grossit d'un état à l'autre.
    let w = &mut v.widgets;
    for (etat, encre) in [
        (&mut w.noninteractive, p.texte),
        (&mut w.inactive, p.discret),
        (&mut w.hovered, p.discret),
        (&mut w.active, p.discret),
        (&mut w.open, p.texte),
    ] {
        etat.fg_stroke.color = encre;
        etat.expansion = 0.0;
        etat.corner_radius = egui::CornerRadius::same(R_MINI);
    }
    ctx.set_visuals_of(egui::Theme::Dark, v.clone());
    ctx.set_visuals_of(egui::Theme::Light, v);
    ctx.all_styles_mut(|s| {
        s.interaction.selectable_labels = false;
        s.interaction.tooltip_delay = 0.35;
        s.spacing.scroll = egui::style::ScrollStyle {
            bar_width: DEFILEMENT,
            floating_width: DEFILEMENT,
            active_background_opacity: 0.0,
            interact_background_opacity: 0.0,
            ..egui::style::ScrollStyle::floating()
        };
        s.spacing.menu_margin = egui::Margin::symmetric(E12 as i8, E8 as i8);
        s.text_styles = [
            (egui::TextStyle::Heading, Texte::Section),
            (egui::TextStyle::Body, Texte::Corps),
            (egui::TextStyle::Button, Texte::Corps),
            (egui::TextStyle::Monospace, Texte::Corps),
            (egui::TextStyle::Small, Texte::Second),
        ]
        .map(|(t, n)| (t, n.police()))
        .into();
    });
}

/// Où va la barre de défilement de `r`, qui touche le bas d'un panneau aux coins `rayon` : elle s'arrête avant l'arrondi.
pub fn defilement_dans(r: egui::Rect, rayon: u8) -> egui::Rect {
    r.with_max_y((r.bottom() - f32::from(rayon)).max(r.top()))
}

/// Fond de ce qui flotte au-dessus de la page : menus, listes, infobulles, questions.
pub fn surface_flottante() -> Color32 {
    let p = palette();
    if clair() {
        p.fond
    } else {
        p.cote
    }
}

/// Ombre de ce qui flotte.
pub fn ombre() -> egui::Shadow {
    egui::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: voile(if clair() { 0.14 } else { 0.45 }),
    }
}

// ---------- Texte ----------

/// Hiérarchie des textes : cinq niveaux, pas un de plus. Deux niveaux voisins se distinguent toujours par la taille, la
/// graisse ou la couleur.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Texte {
    /// Titre du live mis en avant : un seul par écran.
    Vedette,
    /// Titre d'une partie de la page.
    Section,
    /// Ce qu'on lit en premier dans un élément : titre d'une carte, nom d'une chaîne, page active, bouton.
    Fort,
    /// Texte courant : pages du menu, pastilles, phrases.
    Corps,
    /// Ce qui accompagne, dans la couleur `discret` : nom sous un titre, jeu, spectateurs.
    Second,
}

const INTER: &str = "inter";
const INTER_FORT: &str = "inter-600";

impl Texte {
    pub const fn taille(self) -> f32 {
        match self {
            Self::Vedette => 32.0,
            Self::Section => 20.0,
            Self::Fort | Self::Corps => 14.0,
            Self::Second => 13.0,
        }
    }

    pub const fn interligne(self) -> f32 {
        match self {
            Self::Vedette => 38.0,
            Self::Section => 28.0,
            Self::Fort | Self::Corps => 20.0,
            Self::Second => 18.0,
        }
    }

    /// La même, agrandie (taille du texte du chat).
    pub fn police_a(self, echelle: f32) -> FontId {
        let p = self.police();
        FontId::new(p.size * echelle, p.family)
    }

    pub fn police(self) -> FontId {
        let famille = match self {
            Self::Vedette | Self::Section | Self::Fort => INTER_FORT,
            Self::Corps | Self::Second => INTER,
        };
        FontId::new(self.taille(), FontFamily::Name(famille.into()))
    }

    /// Les grands titres sont resserrés, sinon leurs lettres semblent flotter.
    pub const fn espacement(self) -> f32 {
        match self {
            Self::Vedette => -0.8,
            Self::Section => -0.35,
            _ => 0.0,
        }
    }

    pub fn couleur(self) -> Color32 {
        match self {
            Self::Second => palette().discret,
            _ => palette().texte,
        }
    }
}

/// Polices de l'interface, en tête de chaque famille ; le reste (système, émojis) suit (`polices::installer`).
pub fn ajouter_polices(f: &mut egui::FontDefinitions) {
    for (nom, octets) in [
        (
            INTER,
            &include_bytes!("../../../assets/fonts/Inter-Regular.otf")[..],
        ),
        (
            INTER_FORT,
            &include_bytes!("../../../assets/fonts/Inter-SemiBold.otf")[..],
        ),
    ] {
        f.font_data.insert(
            nom.into(),
            std::sync::Arc::new(egui::FontData::from_static(octets)),
        );
    }
    let repli = f
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    // Le semi-gras est allégé (lettres des langues de l'interface) : le normal derrière lui pour le reste.
    let avec = |debut: &[&str]| -> Vec<String> {
        debut
            .iter()
            .map(|s| (*s).to_owned())
            .chain(repli.iter().cloned())
            .collect()
    };
    let (normal, fort) = (avec(&[INTER]), avec(&[INTER_FORT, INTER]));
    f.families
        .insert(FontFamily::Name(INTER.into()), normal.clone());
    f.families.insert(FontFamily::Name(INTER_FORT.into()), fort);
    f.families.insert(FontFamily::Proportional, normal);
}

// ---------- Mesures ----------

/// Espaces, sur une grille de 4. Entre deux groupes, toujours plus qu'à l'intérieur d'un groupe.
pub const E4: f32 = 4.0;
pub const E8: f32 = 8.0;
pub const E12: f32 = 12.0;
pub const E16: f32 = 16.0;
pub const E20: f32 = 20.0;
pub const E24: f32 = 24.0;
/// Entre une icône ou une photo et son texte.
pub const E10: f32 = 10.0;
/// Entre deux lignes d'une liste ou d'un menu : le fond de l'une ne touche jamais celui de sa voisine.
pub const ENTRE_LIGNES: f32 = 4.0;
/// Marge de la page, à gauche et à droite.
pub const MARGE: f32 = 28.0;

/// Coins : image en tout petit (jaquette d'une ligne, aperçu d'un thème), image d'une carte, ligne d'une liste, liste flottante, page posée sur l'image.
pub const R_MINI: u8 = 4;
pub const R_IMAGE: u8 = 14;
pub const R_LIGNE: u8 = 12;
pub const R_LISTE: u8 = 18;
pub const R_PAGE: u8 = 26;
/// Boutons et pastilles : toujours en pilule (egui ramène à la demi-hauteur).
pub const R_PILULE: u8 = 255;

/// Hauteur de tout ce qui se clique dans une rangée ; la rangée du bouton principal est plus haute.
pub const H_BOUTON: f32 = 36.0;
pub const H_PRINCIPAL: f32 = 40.0;
/// Le bouton seul au milieu d'un écran qui n'a que lui.
pub const H_GRAND: f32 = 44.0;
/// Les deux tailles d'icône : seule ou devant un texte ; dans une pastille, au bout d'une ligne, à côté d'un nom.
pub const ICONE: f32 = 18.0;
pub const ICONE_PETITE: f32 = 16.0;
/// Dessin à la place d'une image absente.
pub const ICONE_ABSENTE: f32 = 24.0;
/// Le trait de toutes les icônes, quelle que soit leur taille.
pub const TRAIT_ICONE: f32 = 1.3;
/// Interrupteur, le même dans un menu et dans les Réglages.
pub const BASCULE: egui::Vec2 = egui::vec2(42.0, 24.0);
/// Ligne d'une chaîne ou titre d'un groupe collé en haut ; ligne à deux textes, ou tête d'une fenêtre.
pub const H_LIGNE: f32 = 44.0;
pub const H_LIGNE_HAUTE: f32 = 60.0;
/// Photos rondes : dans une petite ligne, dans le menu, sous l'image d'une carte.
pub const PHOTO_MINI: f32 = 24.0;
pub const PHOTO: f32 = 28.0;
pub const PHOTO_CARTE: f32 = 36.0;
/// Contour d'un élément, trait marqué (survol, focus), focus renforcé.
pub const TRAIT: f32 = 1.0;
pub const TRAIT_FORT: f32 = 2.0;
pub const TRAIT_RENFORCE: f32 = 3.0;
/// Coins d'une barre de menu et de ses lignes : la marge est la différence des deux.
pub const MARGE_LISTE: i8 = (R_LISTE - R_LIGNE) as i8;

/// Barre de défilement : la même largeur au repos et sous la souris, qui l'attrape partout.
pub const DEFILEMENT: f32 = 8.0;

/// Mouvement : quatre durées (secondes) et une seule courbe (`courbe`), pour toute l'appli. Rien ne bouge au clavier ni en boucle.
/// Ce qui répond à la souris : survol, interrupteur, hauteur qui suit son contenu.
pub const SURVOL: f32 = 0.12;
/// Ce qui apparaît : fenêtre, menu, commandes, message.
pub const OUVERTURE: f32 = 0.2;
/// Ce qui s'en va : plus vite que ce qui arrive.
pub const FERMETURE: f32 = 0.13;
/// Ce qui change de place : lives, mini-lecteur, défilement d'un bouton.
pub const GLISSEMENT: f32 = 0.22;

/// À la fin de sa durée, un mouvement a fait 1 − e⁻⁵ du chemin (99,3 %).
const RALENTI: f32 = 5.0;
/// Le temps qu'un glissement prend pour s'arrêter tout à fait, en durées.
const DERNIERS: f32 = 1.5;
/// Après une image lente, un mouvement ne saute pas : temps compté au plus (secondes).
const PAS_MAX: f32 = 0.05;

/// La courbe de tous les mouvements : elle part vite, puis ralentit. `t` : part du temps écoulé ; rend la part du chemin.
pub fn courbe(t: f32) -> f32 {
    (1.0 - (-RALENTI * t.clamp(0.0, 1.0)).exp()) / (1.0 - (-RALENTI).exp())
}

/// Part du chemin restant à faire à cette image, pour un mouvement de `secs` : la même courbe, d'où que l'on parte.
pub fn pas(ctx: &egui::Context, secs: f32) -> f32 {
    let secs = duree(ctx, secs);
    if secs <= 0.0 {
        return 1.0;
    }
    let dt = ctx.input(|i| i.stable_dt).min(PAS_MAX);
    1.0 - (-dt * RALENTI / secs).exp()
}

/// Va de sa valeur d'avant à `vers`, en `secs`. Changer de but en route ne fait pas de saut. La première fois : tout de suite. `fin` : à
/// moins de cet écart, on y est.
fn aller_vers(ctx: &egui::Context, id: egui::Id, vers: f32, secs: f32, fin: f32) -> f32 {
    let passe = ctx.cumulative_pass_nr();
    let cle = id.with("mouvement");
    let avant: Option<(f32, u64)> = ctx.data(|d| d.get_temp(cle));
    let v = match avant {
        // Déjà avancé à cette image.
        Some((v, p)) if p == passe => return v,
        Some((v, _)) if v == vers => return v,
        Some((v, _)) => v + (vers - v) * pas(ctx, secs),
        None => vers,
    };
    let v = if (vers - v).abs() < fin { vers } else { v };
    ctx.data_mut(|d| d.insert_temp(cle, (v, passe)));
    if v != vers {
        ctx.request_repaint();
    }
    v
}

/// De 0 (non) à 1 (oui), en `secs`.
pub fn anime(ctx: &egui::Context, id: egui::Id, oui: bool, secs: f32) -> f32 {
    aller_vers(ctx, id, f32::from(u8::from(oui)), secs, 0.005)
}

/// `anime` part de là à l'image suivante : tout de suite à sa place, sans mouvement.
pub fn poser(ctx: &egui::Context, id: egui::Id, oui: bool) {
    let v = f32::from(u8::from(oui));
    let avant = ctx.cumulative_pass_nr().wrapping_sub(1);
    ctx.data_mut(|d| d.insert_temp(id.with("mouvement"), (v, avant)));
}

/// Comme `anime`, pour ce qui s'ouvre et se ferme.
pub fn ouvre(ctx: &egui::Context, id: egui::Id, ouvert: bool) -> f32 {
    anime(ctx, id, ouvert, if ouvert { OUVERTURE } else { FERMETURE })
}

/// Une taille, en points, qui suit `vers`.
pub fn suit(ctx: &egui::Context, id: egui::Id, vers: f32) -> f32 {
    aller_vers(ctx, id, vers, SURVOL, 0.5)
}

/// Une place qui glisse vers `vers` quand `quoi` change ; en route, elle repart d'où elle est. Une autre mesure de la même chose (fenêtre,
/// langue), un changement qu'on n'a pas vu, ou des mouvements réduits : tout de suite.
pub fn glisse(ctx: &egui::Context, id: egui::Id, quoi: egui::Id, vers: egui::Rect) -> egui::Rect {
    #[derive(Clone, Copy)]
    struct Etat {
        quoi: egui::Id,
        depuis: egui::Rect,
        k: f32,
        ici: egui::Rect,
        passe: u64,
    }
    let passe = ctx.cumulative_pass_nr();
    let cle = id.with("glisse");
    let avant: Option<Etat> = ctx.data(|d| d.get_temp(cle));
    let arrivee = Etat {
        quoi,
        depuis: vers,
        k: 1.0,
        ici: vers,
        passe,
    };
    let mut e = avant
        .filter(|e| passe.saturating_sub(e.passe) <= 2)
        .unwrap_or(arrivee);
    if e.quoi != quoi {
        (e.quoi, e.depuis, e.k) = (quoi, e.ici, 0.0);
    }
    if e.k < 1.0 && (e.passe != passe || e.k == 0.0) {
        e.k += (1.0 - e.k) * pas(ctx, duree_d_un_choix());
        if (1.0 - e.k) < 0.005 {
            e.k = 1.0;
        } else {
            ctx.request_repaint();
        }
    }
    e.ici = if e.k < 1.0 {
        e.depuis.lerp_towards(&vers, e.k)
    } else {
        vers
    };
    e.passe = passe;
    ctx.data_mut(|d| d.insert_temp(cle, e));
    e.ici
}

/// Pastille d'un choix, bouton d'un interrupteur : ils glissent ; mouvements réduits, ils sont à leur place tout de suite.
pub fn duree_d_un_choix() -> f32 {
    if REDUIT.load(Relaxed) {
        0.0
    } else {
        GLISSEMENT
    }
}

fn id_derniers() -> egui::Id {
    egui::Id::unique("derniers_mouvements")
}

/// On coupe les animations : ceux que ce geste a lancés vont au bout, puis plus rien ne bouge.
pub fn finir_les_mouvements(ctx: &egui::Context) {
    let fin = ctx.input(|i| i.time) + f64::from(DERNIERS * GLISSEMENT);
    ctx.data_mut(|d| d.insert_temp(id_derniers(), fin));
}

/// `secs`, ou zéro quand les animations sont coupées.
pub fn duree(ctx: &egui::Context, secs: f32) -> f32 {
    let fin: Option<f64> = ctx.data(|d| d.get_temp(id_derniers()));
    let derniers = || fin.is_some_and(|f| ctx.input(|i| i.time) < f);
    if ctx.global_style().animation_time > 0.0 || derniers() {
        secs
    } else {
        0.0
    }
}

// ---------- Sur une image ----------

pub const BLANC: Color32 = Color32::WHITE;
/// Derrière une image pas encore arrivée ou absente, et autour de la vidéo.
pub const FOND_IMAGE: Color32 = c(0x1a1a1a);
/// Texte secondaire sur une image assombrie.
pub const BLANC_DISCRET: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 226);

/// Verre sombre posé sur la vidéo : chat et informations en plein écran. Assez opaque pour que tout s'y lise, même sur
/// une image blanche.
pub fn verre() -> Color32 {
    NOIR.fond.gamma_multiply(0.86)
}

/// La couleur la plus claire que prend `verre` : sur une image blanche.
pub fn verre_au_pire() -> Color32 {
    BLANC.blend(verre())
}

/// Force des voiles posés sur une image : pied et tête de l'image, texte à gauche, pastille, fenêtre
/// entière bloquée.
pub const VOILE_BORD: f32 = 0.55;
/// Sous les boutons de la fenêtre : le plus léger qui laisse leurs traits à 3:1 sur une image blanche.
pub const VOILE_BOUTONS: f32 = 0.45;
pub const VOILE_TEXTE: f32 = 0.78;
/// Sur des couleurs floues, sans détail : le texte secondaire s'y lit même si elles sont blanches.
pub const VOILE_COULEURS: f32 = 0.62;
pub const VOILE_PASTILLE: f32 = 0.76;
pub const VOILE_FENETRE: f32 = 0.88;
/// Sur la page, sous la recherche ou une question.
pub const VOILE_PAGE: f32 = 0.6;

/// Voile noir : dégradés sous un texte, pastilles sur une image.
pub fn voile(alpha: f32) -> Color32 {
    Color32::from_black_alpha((alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// Fond d'un bouton ou d'un champ posé sur une image, au repos ou survolé : gris foncé, visible même sur une image noire,
/// et assez opaque pour un texte blanc sur une image blanche.
pub fn fond_sur_image(survole: bool) -> Color32 {
    if survole {
        c(0x4a4a4a)
    } else {
        c(0x2c2c2c).gamma_multiply(0.78)
    }
}

/// Icône du son coupé, posée sur une image : le rouge des thèmes sombres.
pub fn coupe_sur_image() -> Color32 {
    NOIR.coupe
}

/// Bouton principal posé sur une image : (fond, texte). Blanc, ou la couleur choisie dans sa version sombre.
pub fn accent_sur_image() -> (Color32, Color32) {
    let p = palette_de(0, false, COULEUR.load(Relaxed));
    let fond = if p.accent == NOIR.accent {
        BLANC
    } else {
        p.accent
    };
    (fond, NOIR.sur_accent)
}

/// Teinte légère d'un élément survolé ou choisi, lisible sur toute surface du thème ; `k` : avancement du survol.
pub fn survol(k: f32) -> Color32 {
    palette().texte.gamma_multiply(0.09 * k)
}

/// En clair, la teinte est plus légère : le texte gris doit s'y lire.
const fn force_retire(clair: bool) -> f32 {
    if clair {
        0.1
    } else {
        0.24
    }
}

// ---------- Lueur du lecteur ----------

/// Couleurs du live en fond du lecteur, à la force la plus grande qui laisse tous les textes lisibles.
#[derive(Clone, Copy)]
pub struct Lueur {
    pub couleurs: [Color32; 2],
    pub forces: [f32; 2],
}

/// Force au plus, en sombre et en clair.
const LUEUR_SOMBRE: f32 = 0.46;
const LUEUR_CLAIR: f32 = 0.34;
/// Contrastes gardés sur la page teintée : texte gris et texte.
const LUEUR_DISCRET: f32 = 4.6;
const LUEUR_TEXTE: f32 = 7.0;
/// Les panneaux laissent passer un peu de la lueur.
const FILM: f32 = 0.62;

impl Lueur {
    pub fn new(couleurs: [Color32; 2]) -> Self {
        let p = palette();
        let max = if clair() { LUEUR_CLAIR } else { LUEUR_SOMBRE };
        Self {
            couleurs,
            forces: couleurs.map(|c| force_lisible(&p, c, max)),
        }
    }

    /// Fond de la page à la part `t` de la largeur (0 à 1), à l'intensité `k`.
    pub fn fond(&self, t: f32, k: f32) -> Color32 {
        let c = melange(self.couleurs[0], self.couleurs[1], t);
        let force = egui::lerp(self.forces[0]..=self.forces[1], t);
        melange(palette().fond, c, force * k)
    }

    /// Un panneau (`surface`) posé dessus : sa couleur, et ce qu'elle donne au pire, pour y choisir des couleurs lisibles.
    pub fn panneau(&self, surface: Color32) -> (Color32, Color32) {
        let film = surface.gamma_multiply(FILM);
        let texte = palette().texte;
        let vu = [self.fond(0.0, 1.0), self.fond(1.0, 1.0)].map(|f| f.blend(film));
        let contraste = |c: Color32| crate::couleurs::contrast(texte, c);
        let pire = if contraste(vu[0]) < contraste(vu[1]) {
            vu[0]
        } else {
            vu[1]
        };
        (film, pire)
    }
}

/// La plus grande force, jusqu'à `max`, à laquelle les textes de la page restent lisibles sur `couleur`.
fn force_lisible(p: &Palette, couleur: Color32, max: f32) -> f32 {
    use crate::couleurs::contrast;
    const PAS: u8 = 24;
    (0..=PAS)
        .rev()
        .map(|i| max * f32::from(i) / f32::from(PAS))
        .find(|k| {
            let fond = melange(p.fond, couleur, *k);
            contrast(p.discret, fond) >= LUEUR_DISCRET && contrast(p.texte, fond) >= LUEUR_TEXTE
        })
        .unwrap_or(0.0)
}

/// Fond d'un message retiré par la modération : `fond` teinté de rouge, le texte s'y lit toujours.
pub fn retire(fond: Color32) -> Color32 {
    melange(fond, palette().fermer, force_retire(clair()))
}

/// `a` rapprochée de `b` de `k` (0 à 1).
pub fn melange(a: Color32, b: Color32, k: f32) -> Color32 {
    a.lerp_to_gamma(b, k.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::couleurs::contrast;

    /// Un mouvement joué à `rythme` images par seconde : `but(t)` toutes les images, valeurs rendues.
    fn joue(rythme: u16, anime_: bool, secs: f64, but: impl Fn(f64) -> bool) -> Vec<f32> {
        let ctx = egui::Context::default();
        ctx.global_style_mut(|s| s.animation_time = if anime_ { OUVERTURE } else { 0.0 });
        let dt = 1.0 / f64::from(rythme);
        let mut v = Vec::new();
        for n in 0..=(secs / dt).round() as u32 {
            let t = f64::from(n) * dt;
            let entree = egui::RawInput {
                time: Some(t),
                predicted_dt: dt as f32,
                ..Default::default()
            };
            let mut sortie = ctx.run_ui(entree, |ui| {
                let (id, oui) = (egui::Id::unique("essai"), but(t));
                v.push(anime(ui.ctx(), id, oui, OUVERTURE));
            });
            sortie.textures_delta.clear();
        }
        v
    }

    /// Même mouvement à 60 et à 360 images par seconde ; il arrive, sans saut, même si on change d'avis en route.
    #[test]
    fn un_mouvement_partout_pareil() {
        let ouvert = |t: f64| t > 0.05;
        let (lent, vite) = (joue(60, true, 0.6, ouvert), joue(360, true, 0.6, ouvert));
        for i in 0..lent.len() {
            assert!((lent[i] - vite[i * 6]).abs() < 0.12, "image {i}");
        }
        assert_eq!((lent.last(), vite.last()), (Some(&1.0), Some(&1.0)));
        let avis = joue(360, true, 0.8, |t| t > 0.05 && t < 0.1);
        let saut = avis.windows(2).map(|p| (p[1] - p[0]).abs());
        assert!(saut.fold(0.0, f32::max) < 0.08);
        assert!(avis.iter().any(|v| *v > 0.5) && avis.last() == Some(&0.0));
        // Animations coupées : tout de suite.
        assert!(joue(60, false, 0.2, ouvert)
            .iter()
            .all(|v| *v == 0.0 || *v == 1.0));
        assert!(courbe(0.0) == 0.0 && (courbe(1.0) - 1.0).abs() < 1e-6 && courbe(0.3) > 0.7);
    }

    /// Texte et texte discret lisibles sur chaque surface, bouton principal et point « en direct » visibles, dans chaque
    /// thème, contraste et couleur.
    #[test]
    fn contrastes() {
        for t in 0..3u8 {
            for hc in [false, true] {
                for n in 0..=COULEURS.len() as u8 {
                    let (p, nom) = (
                        palette_de(t, hc, n),
                        format!("thème {t}, contraste {hc}, couleur {n}"),
                    );
                    for (s, fond) in [
                        ("fond", p.fond),
                        ("cote", p.cote),
                        ("actif", p.actif),
                        ("puce", p.puce),
                    ] {
                        assert!(contrast(p.texte, fond) >= 7.0, "{nom} : texte sur {s}");
                        assert!(contrast(p.discret, fond) >= 4.5, "{nom} : discret sur {s}");
                        // Au repos et sous la souris.
                        for f in [fond, fond.blend(p.texte.gamma_multiply(0.09))] {
                            assert!(contrast(p.coupe, f) >= 3.0, "{nom} : son coupé sur {s}");
                        }
                    }
                    assert!(
                        contrast(p.sur_accent, p.accent) >= 4.5,
                        "{nom} : bouton principal"
                    );
                    assert!(contrast(p.accent, p.fond) >= 3.0, "{nom} : accent");
                    assert!(contrast(p.live, p.fond) >= 3.0, "{nom} : en direct");
                    if hc {
                        assert!(contrast(p.discret, p.puce) >= 7.0, "{nom} : discret");
                        assert!(contrast(p.trait_, p.fond) >= 3.0, "{nom} : traits");
                    }
                }
            }
        }
    }

    /// Lueur : quelles que soient les couleurs du live, textes lisibles sur la page et sur les panneaux, dans chaque thème.
    #[test]
    fn lueur_lisible() {
        let avant = THEME.load(Relaxed);
        for theme in 0..3 {
            THEME.store(theme, Relaxed);
            let p = palette_de(theme, false, 0);
            let vives: Vec<Color32> = (0..12)
                .map(|i| egui::ecolor::HsvaGamma {
                    h: i as f32 / 12.0,
                    s: 0.6,
                    v: 0.95,
                    a: 1.0,
                })
                .map(Color32::from)
                .chain([Color32::WHITE, Color32::BLACK])
                .collect();
            for a in &vives {
                for b in &vives {
                    let l = Lueur::new([*a, *b]);
                    for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
                        let fond = l.fond(t, 1.0);
                        let panneau = fond.blend(l.panneau(p.cote).0);
                        for f in [fond, panneau] {
                            assert!(contrast(p.discret, f) >= 4.4, "{theme} {a:?} {b:?} {f:?}");
                            assert!(contrast(p.texte, f) >= 6.8, "{theme} {a:?} {b:?} {f:?}");
                        }
                    }
                }
            }
        }
        THEME.store(avant, Relaxed);
    }

    /// Message retiré : lisible sur son fond rouge, dans le chat et sur la vidéo.
    #[test]
    fn message_retire_lisible() {
        for t in 0..3 {
            for hc in [false, true] {
                let p = palette_de(t, hc, 0);
                for fond in [p.cote, verre_au_pire()] {
                    if t == 2 && fond != p.cote {
                        continue;
                    }
                    let f = melange(fond, p.fermer, force_retire(t == 2));
                    assert!(contrast(p.texte, f) >= 7.0, "thème {t} : {f:?}");
                    assert!(contrast(p.discret, f) >= 4.5, "thème {t} : {f:?}");
                }
            }
        }
    }

    /// Texte blanc sur un bouton posé sur une image toute blanche.
    #[test]
    fn boutons_sur_image_lisibles() {
        for survole in [false, true] {
            let fond = Color32::WHITE.blend(fond_sur_image(survole));
            assert!(contrast(BLANC, fond) >= 4.5, "{survole} : {fond:?}");
            // L'icône du son coupé, en bas de l'image, que son voile assombrit déjà.
            let voilee = Color32::WHITE.blend(voile(VOILE_BORD));
            let fond = voilee.blend(fond_sur_image(survole));
            let k = contrast(coupe_sur_image(), fond);
            assert!(k >= 3.0, "son coupé, {survole} : {k}");
        }
    }

    /// Hiérarchie : les tailles descendent, deux niveaux voisins se distinguent, les titres se détachent nettement.
    #[test]
    fn hierarchie_des_textes() {
        use Texte::{Corps, Fort, Second, Section, Vedette};
        for w in [Vedette, Section, Fort, Corps, Second].windows(2) {
            assert!(w[0].taille() >= w[1].taille());
            assert!(w[0].police() != w[1].police(), "{:?} et {:?}", w[0], w[1]);
        }
        assert!(Vedette.taille() / Section.taille() >= 1.4);
        assert!(Section.taille() / Fort.taille() >= 1.4);
    }

    /// Chaque langue (hors chinois, japonais, coréen) a toutes ses lettres dans les deux graisses.
    #[test]
    fn lettres_de_chaque_langue() {
        let ctx = egui::Context::default();
        let mut f = egui::FontDefinitions::empty();
        f.families.insert(FontFamily::Proportional, Vec::new());
        ajouter_polices(&mut f);
        f.families.insert(FontFamily::Monospace, vec![INTER.into()]);
        f.families
            .insert(FontFamily::Name(INTER_FORT.into()), vec![INTER_FORT.into()]);
        ctx.set_fonts(f);
        ctx.run_pass(Default::default(), |_| {})
            .textures_delta
            .clear();
        for l in crate::i18n::LANGUAGES.iter().filter(|l| l.cjk.is_none()) {
            let texte = format!("{}{}", l.native, l.table_text().unwrap_or_default());
            for n in [Texte::Corps, Texte::Fort] {
                let manque: std::collections::BTreeSet<char> = ctx.fonts_mut(|f| {
                    texte
                        .chars()
                        .filter(|c| c.is_alphabetic() && !f.has_glyph(&n.police(), *c))
                        .collect()
                });
                assert!(manque.is_empty(), "{} {n:?} : {manque:?}", l.code);
            }
        }
    }
}
