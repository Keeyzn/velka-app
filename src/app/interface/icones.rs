//! Icônes Lucide (licence ISC, voir `assets/icones/Lucide-LICENSE.txt`), dessinées au `Painter` sans moteur SVG :
//! les tracés officiels (repère 24 × 24) sont lus une fois, découpés en segments, puis tracés avec un trait
//! arrondi, le même à toutes les tailles (`style::TRAIT_ICONE`). Chacune est centrée d'après ce qu'elle dessine.
use super::style;
use eframe::egui::{self, pos2, Color32, Pos2, Rect, Stroke};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icone {
    Maison,
    Grille,
    Reglages,
    Recherche,
    Lecture,
    Pause,
    Volume,
    Chat,
    PleinEcran,
    BarreLaterale,
    TriDecroissant,
    TriCroissant,
    Actualiser,
    Retour,
    Arreter,
    Muet,
    QuitterPleinEcran,
    Pip,
    Epingle,
    EpingleBarree,
    Etoile,
    ChevronDroite,
    ChevronGauche,
    Compte,
    Curseurs,
    Palette,
    Cloche,
    Clavier,
    Accessibilite,
    Processeur,
    Info,
    Fermer,
    Deconnexion,
    Connexion,
    Coche,
    ChevronHaut,
    ChevronBas,
    FlecheBas,
    Corbeille,
    Dossier,
    Telechargement,
    Plume,
    Marche,
    Annuler,
    PanneauDroit,
    ReplierGauche,
    ReplierDroite,
    Agrandir,
    Reduire,
    TvLecture,
    Points,
    /// smile (choix d'emotes du chat).
    Sourire,
    /// compass (page « Parcourir »).
    Boussole,
    /// calendar (page « Planning »).
    Calendrier,
    /// heart (favori).
    Coeur,
    /// reply (répondre à un message).
    Repondre,
    /// copy.
    Copier,
    /// ban (ignorer un pseudo).
    Ignorer,
    /// camera (capture d'écran).
    Photo,
    /// plus.
    Plus,
    /// minus.
    Moins,
    /// history (page « VOD »).
    Historique,
    /// lock (réservé aux abonnés).
    Cadenas,
    /// clock (durée du live).
    Horloge,
}

pub const TOUTES: [Icone; 64] = [
    Icone::Horloge,
    Icone::Cadenas,
    Icone::Maison,
    Icone::Grille,
    Icone::Reglages,
    Icone::Recherche,
    Icone::Lecture,
    Icone::Pause,
    Icone::Volume,
    Icone::Chat,
    Icone::PleinEcran,
    Icone::BarreLaterale,
    Icone::TriDecroissant,
    Icone::TriCroissant,
    Icone::Actualiser,
    Icone::Retour,
    Icone::Arreter,
    Icone::Muet,
    Icone::QuitterPleinEcran,
    Icone::Pip,
    Icone::Epingle,
    Icone::EpingleBarree,
    Icone::Etoile,
    Icone::ChevronDroite,
    Icone::ChevronGauche,
    Icone::Compte,
    Icone::Curseurs,
    Icone::Palette,
    Icone::Cloche,
    Icone::Clavier,
    Icone::Accessibilite,
    Icone::Processeur,
    Icone::Info,
    Icone::Fermer,
    Icone::Deconnexion,
    Icone::Connexion,
    Icone::Coche,
    Icone::ChevronHaut,
    Icone::ChevronBas,
    Icone::FlecheBas,
    Icone::Corbeille,
    Icone::Dossier,
    Icone::Telechargement,
    Icone::Plume,
    Icone::Marche,
    Icone::Annuler,
    Icone::PanneauDroit,
    Icone::ReplierGauche,
    Icone::ReplierDroite,
    Icone::Agrandir,
    Icone::Reduire,
    Icone::TvLecture,
    Icone::Points,
    Icone::Sourire,
    Icone::Boussole,
    Icone::Calendrier,
    Icone::Coeur,
    Icone::Repondre,
    Icone::Copier,
    Icone::Ignorer,
    Icone::Photo,
    Icone::Plus,
    Icone::Moins,
    Icone::Historique,
];

enum Element {
    Chemin(&'static str),
    Cercle(f32, f32, f32),
    /// x, y, largeur, hauteur, rayon des coins.
    Rect(f32, f32, f32, f32, f32),
}
use Element::{Cercle, Chemin, Rect as R};

/// Tracés recopiés de Lucide 1.84.0 (`icons/*.svg`).
fn elements(i: Icone) -> &'static [Element] {
    match i {
        Icone::Maison => &[
            Chemin("M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"),
            Chemin("M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"),
        ],
        Icone::Grille => &[
            R(3.0, 3.0, 7.0, 7.0, 1.0),
            R(14.0, 3.0, 7.0, 7.0, 1.0),
            R(14.0, 14.0, 7.0, 7.0, 1.0),
            R(3.0, 14.0, 7.0, 7.0, 1.0),
        ],
        Icone::Reglages => &[
            Chemin("M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915"),
            Cercle(12.0, 12.0, 3.0),
        ],
        Icone::Recherche => &[Chemin("m21 21-4.34-4.34"), Cercle(11.0, 11.0, 8.0)],
        Icone::Lecture => &[Chemin(
            "M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z",
        )],
        Icone::Pause => &[R(14.0, 3.0, 5.0, 18.0, 1.0), R(5.0, 3.0, 5.0, 18.0, 1.0)],
        Icone::Volume => &[
            Chemin("M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z"),
            Chemin("M16 9a5 5 0 0 1 0 6"),
            Chemin("M19.364 18.364a9 9 0 0 0 0-12.728"),
        ],
        Icone::Chat => &[Chemin(
            "M22 17a2 2 0 0 1-2 2H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 2 21.286V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2z",
        )],
        Icone::PleinEcran => &[
            Chemin("M8 3H5a2 2 0 0 0-2 2v3"),
            Chemin("M21 8V5a2 2 0 0 0-2-2h-3"),
            Chemin("M3 16v3a2 2 0 0 0 2 2h3"),
            Chemin("M16 21h3a2 2 0 0 0 2-2v-3"),
        ],
        Icone::BarreLaterale => &[R(3.0, 3.0, 18.0, 18.0, 2.0), Chemin("M9 3v18")],
        // maximize-2 et minimize-2.
        Icone::Agrandir => &[
            Chemin("M15 3h6v6"),
            Chemin("M21 3L14 10"),
            Chemin("M3 21L10 14"),
            Chemin("M9 21H3v-6"),
        ],
        // ellipsis.
        Icone::Points => &[Cercle(12.0, 12.0, 1.0), Cercle(19.0, 12.0, 1.0), Cercle(5.0, 12.0, 1.0)],
        Icone::Boussole => &[
            Cercle(12.0, 12.0, 10.0),
            Chemin("m16.24 7.76-1.804 5.411a2 2 0 0 1-1.265 1.265L7.76 16.24l1.804-5.411a2 2 0 0 1 1.265-1.265z"),
        ],
        // reply.
        Icone::Repondre => &[Chemin("M20 18v-2a4 4 0 0 0-4-4H4"), Chemin("m9 17-5-5 5-5")],
        // copy.
        Icone::Copier => &[
            Chemin("M10 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2V10a2 2 0 0 1 2-2z"),
            Chemin("M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"),
        ],
        // ban.
        Icone::Ignorer => &[
            Chemin("M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0-20z"),
            Chemin("m4.9 4.9 14.2 14.2"),
        ],
        // plus.
        Icone::Plus => &[Chemin("M5 12h14"), Chemin("M12 5v14")],
        // minus.
        Icone::Moins => &[Chemin("M5 12h14")],
        // clock.
        Icone::Horloge => &[Cercle(12.0, 12.0, 10.0), Chemin("M12 6v6l4 2")],
        // camera.
        Icone::Photo => &[
            Chemin("M14.500 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.500-3z"),
            Chemin("M12 10a3 3 0 1 0 0 6a3 3 0 1 0 0-6z"),
        ],
        // heart.
        Icone::Coeur => &[Chemin(
            "M2 9.5a5.5 5.5 0 0 1 9.591-3.676.56.56 0 0 0 .818 0A5.49 5.49 0 0 1 22 9.5c0 2.29-1.5 4-3 5.5l-5.492 5.313a2 2 0 0 1-3 .019L5 15c-1.5-1.5-3-3.2-3-5.5",
        )],
        // history.
        Icone::Historique => &[
            Chemin("M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"),
            Chemin("M3 3v5h5"),
            Chemin("M12 7v5l4 2"),
        ],
        // calendar.
        Icone::Calendrier => &[
            Chemin("M8 2v4"),
            Chemin("M16 2v4"),
            R(3.0, 4.0, 18.0, 18.0, 2.0),
            Chemin("M3 10h18"),
        ],
        Icone::Sourire => &[
            Cercle(12.0, 12.0, 10.0),
            Chemin("M8 14s1.5 2 4 2 4-2 4-2"),
            Chemin("M9 9h.01"),
            Chemin("M15 9h.01"),
        ],
        // tv-minimal-play.
        Icone::TvLecture => &[
            Chemin("M15.033 9.44a.647.647 0 0 1 0 1.12l-4.065 2.352a.645.645 0 0 1-.968-.56V7.648a.645.645 0 0 1 .967-.56z"),
            Chemin("M7 21h10"),
            R(2.0, 3.0, 20.0, 14.0, 2.0),
        ],
        Icone::Reduire => &[
            Chemin("M4 14h6v6"),
            Chemin("M20 10h-6V4"),
            Chemin("M14 10L21 3"),
            Chemin("M3 21L10 14"),
        ],
        Icone::PanneauDroit => &[R(3.0, 3.0, 18.0, 18.0, 2.0), Chemin("M15 3v18")],
        Icone::ReplierGauche => &[
            R(3.0, 3.0, 18.0, 18.0, 2.0),
            Chemin("M9 3v18"),
            Chemin("m16 15-3-3 3-3"),
        ],
        Icone::ReplierDroite => &[
            R(3.0, 3.0, 18.0, 18.0, 2.0),
            Chemin("M15 3v18"),
            Chemin("m8 9 3 3-3 3"),
        ],
        Icone::TriDecroissant => &[
            Chemin("m3 16 4 4 4-4"),
            Chemin("M7 20V4"),
            Chemin("M11 4h10"),
            Chemin("M11 8h7"),
            Chemin("M11 12h4"),
        ],
        Icone::TriCroissant => &[
            Chemin("m3 8 4-4 4 4"),
            Chemin("M7 4v16"),
            Chemin("M11 12h4"),
            Chemin("M11 16h7"),
            Chemin("M11 20h10"),
        ],
        Icone::Actualiser => &[
            Chemin("M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"),
            Chemin("M21 3v5h-5"),
            Chemin("M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"),
            Chemin("M8 16H3v5"),
        ],
        Icone::Retour => &[Chemin("m12 19-7-7 7-7"), Chemin("M19 12H5")],
        Icone::Arreter => &[R(5.0, 5.0, 14.0, 14.0, 2.0)],
        Icone::Muet => &[
            Chemin("M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z"),
            Chemin("m22 9-6 6"),
            Chemin("m16 9 6 6"),
        ],
        Icone::QuitterPleinEcran => &[
            Chemin("M8 3v3a2 2 0 0 1-2 2H3"),
            Chemin("M21 8h-3a2 2 0 0 1-2-2V3"),
            Chemin("M3 16h3a2 2 0 0 1 2 2v3"),
            Chemin("M16 21v-3a2 2 0 0 1 2-2h3"),
        ],
        Icone::Pip => &[
            Chemin("M21 9V6a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v10c0 1.1.9 2 2 2h4"),
            R(12.0, 13.0, 10.0, 7.0, 2.0),
        ],
        Icone::Epingle => &[
            Chemin("M12 17v5"),
            Chemin("M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"),
        ],
        Icone::EpingleBarree => &[
            Chemin("M12 17v5"),
            Chemin("M15 9.34V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H7.89"),
            Chemin("m2 2 20 20"),
            Chemin("M9 9v1.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h11"),
        ],
        Icone::Etoile => &[Chemin(
            "M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.123 2.123 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.123 2.123 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.122 2.122 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.122 2.122 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.122 2.122 0 0 0 1.597-1.16z",
        )],
        Icone::ChevronDroite => &[Chemin("m9 18 6-6-6-6")],
        Icone::ChevronGauche => &[Chemin("m15 18-6-6 6-6")],
        // user, sliders-horizontal, palette, bell, keyboard, person-standing, cpu, info, x, log-out, log-in.
        Icone::Compte => &[
            Chemin("M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2"),
            Cercle(12.0, 7.0, 4.0),
        ],
        Icone::Curseurs => &[
            Chemin("M10 5H3"),
            Chemin("M12 19H3"),
            Chemin("M14 3v4"),
            Chemin("M16 17v4"),
            Chemin("M21 12h-9"),
            Chemin("M21 19h-5"),
            Chemin("M21 5h-7"),
            Chemin("M8 10v4"),
            Chemin("M8 12H3"),
        ],
        Icone::Palette => &[
            Chemin("M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z"),
            Cercle(13.5, 6.5, 0.5),
            Cercle(17.5, 10.5, 0.5),
            Cercle(6.5, 12.5, 0.5),
            Cercle(8.5, 7.5, 0.5),
        ],
        Icone::Cadenas => &[
            Chemin("M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2"),
            Chemin("M7 11V7a5 5 0 0 1 10 0v4"),
        ],
        Icone::Cloche => &[
            Chemin("M10.268 21a2 2 0 0 0 3.464 0"),
            Chemin("M3.262 15.326A1 1 0 0 0 4 17h16a1 1 0 0 0 .74-1.673C19.41 13.956 18 12.499 18 8A6 6 0 0 0 6 8c0 4.499-1.411 5.956-2.738 7.326"),
        ],
        Icone::Clavier => &[
            Chemin("M10 8h.01"),
            Chemin("M12 12h.01"),
            Chemin("M14 8h.01"),
            Chemin("M16 12h.01"),
            Chemin("M18 8h.01"),
            Chemin("M6 8h.01"),
            Chemin("M7 16h10"),
            Chemin("M8 12h.01"),
            R(2.0, 4.0, 20.0, 16.0, 2.0),
        ],
        Icone::Accessibilite => &[
            Cercle(12.0, 5.0, 1.0),
            Chemin("m9 20 3-6 3 6"),
            Chemin("m6 8 6 2 6-2"),
            Chemin("M12 10v4"),
        ],
        Icone::Processeur => &[
            Chemin("M12 20v2"),
            Chemin("M12 2v2"),
            Chemin("M17 20v2"),
            Chemin("M17 2v2"),
            Chemin("M2 12h2"),
            Chemin("M2 17h2"),
            Chemin("M2 7h2"),
            Chemin("M20 12h2"),
            Chemin("M20 17h2"),
            Chemin("M20 7h2"),
            Chemin("M7 20v2"),
            Chemin("M7 2v2"),
            R(4.0, 4.0, 16.0, 16.0, 2.0),
            R(8.0, 8.0, 8.0, 8.0, 1.0),
        ],
        Icone::Info => &[
            Cercle(12.0, 12.0, 10.0),
            Chemin("M12 16v-4"),
            Chemin("M12 8h.01"),
        ],
        Icone::Fermer => &[Chemin("M18 6 6 18"), Chemin("m6 6 12 12")],
        Icone::Deconnexion => &[
            Chemin("m16 17 5-5-5-5"),
            Chemin("M21 12H9"),
            Chemin("M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"),
        ],
        Icone::Connexion => &[
            Chemin("m10 17 5-5-5-5"),
            Chemin("M15 12H3"),
            Chemin("M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4"),
        ],
        // check, chevron-up, chevron-down.
        Icone::Coche => &[Chemin("M20 6 9 17l-5-5")],
        Icone::ChevronHaut => &[Chemin("m18 15-6-6-6 6")],
        Icone::ChevronBas => &[Chemin("m6 9 6 6 6-6")],
        Icone::FlecheBas => &[Chemin("M12 5v14"), Chemin("m19 12-7 7-7-7")],
        // trash-2, folder, download, feather, power, undo-2.
        Icone::Corbeille => &[
            Chemin("M10 11v6"),
            Chemin("M14 11v6"),
            Chemin("M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"),
            Chemin("M3 6h18"),
            Chemin("M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"),
        ],
        Icone::Dossier => &[Chemin(
            "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z",
        )],
        Icone::Telechargement => &[
            Chemin("M12 15V3"),
            Chemin("M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"),
            Chemin("m7 10 5 5 5-5"),
        ],
        Icone::Plume => &[
            Chemin("M14.086 18.412A2 2 0 0 1 12.67 19H5v-7.672a2 2 0 0 1 .586-1.414L11.75 3.75a6 6 0 1 1 8.49 8.49z"),
            Chemin("M16 8 2 22"),
            Chemin("M17.488 15H9"),
        ],
        Icone::Marche => &[Chemin("M12 2v10"), Chemin("M18.4 6.6a9 9 0 1 1-12.77.04")],
        Icone::Annuler => &[
            Chemin("M9 14 4 9l5-5"),
            Chemin("M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5a5.5 5.5 0 0 1-5.5 5.5H11"),
        ],
    }
}

/// Une ligne brisée du repère 24 × 24.
pub(crate) struct Ligne {
    pub(crate) points: Vec<Pos2>,
    pub(crate) fermee: bool,
}

/// Points par quart de tour sur les arcs et les courbes.
const PAS: usize = 8;

fn arc(lignes: &mut Vec<Pos2>, de: Pos2, rx: f32, ry: f32, grand: bool, sens: bool, vers: Pos2) {
    // Paramétrage par le centre (SVG 1.1, annexe F.6.5), sans rotation d'axe (aucune dans Lucide).
    if rx.abs() < 1e-6 || ry.abs() < 1e-6 || de == vers {
        lignes.push(vers);
        return;
    }
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    let (dx, dy) = ((de.x - vers.x) / 2.0, (de.y - vers.y) / 2.0);
    let l = (dx * dx) / (rx * rx) + (dy * dy) / (ry * ry);
    if l > 1.0 {
        rx *= l.sqrt();
        ry *= l.sqrt();
    }
    let num = (rx * rx * ry * ry - rx * rx * dy * dy - ry * ry * dx * dx).max(0.0);
    let den = rx * rx * dy * dy + ry * ry * dx * dx;
    let mut k = (num / den).sqrt();
    if grand == sens {
        k = -k;
    }
    let (cxp, cyp) = (k * rx * dy / ry, -k * ry * dx / rx);
    let (cx, cy) = (cxp + (de.x + vers.x) / 2.0, cyp + (de.y + vers.y) / 2.0);
    let angle = |ux: f32, uy: f32| uy.atan2(ux);
    let t1 = angle((dx - cxp) / rx, (dy - cyp) / ry);
    let mut dt = angle((-dx - cxp) / rx, (-dy - cyp) / ry) - t1;
    let tau = std::f32::consts::TAU;
    if sens && dt < 0.0 {
        dt += tau;
    } else if !sens && dt > 0.0 {
        dt -= tau;
    }
    let n = ((dt.abs() / (tau / 4.0)) * PAS as f32).ceil().max(1.0) as usize;
    for i in 1..n {
        let t = t1 + dt * i as f32 / n as f32;
        lignes.push(pos2(cx + rx * t.cos(), cy + ry * t.sin()));
    }
    lignes.push(vers);
}

fn cubique(lignes: &mut Vec<Pos2>, a: Pos2, b: Pos2, c: Pos2, d: Pos2) {
    for i in 1..=PAS {
        let t = i as f32 / PAS as f32;
        let u = 1.0 - t;
        let p = a.to_vec2() * u * u * u
            + b.to_vec2() * 3.0 * u * u * t
            + c.to_vec2() * 3.0 * u * t * t
            + d.to_vec2() * t * t * t;
        lignes.push(p.to_pos2());
    }
}

/// Lit des nombres SVG compacts (« .71.71 », « 1-2 », « 1e-3 ») et des drapeaux d'arc (« 0 », « 1 »).
struct Lecteur<'a> {
    s: &'a [u8],
    i: usize,
}

impl Lecteur<'_> {
    fn blancs(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b',' | b'\n' | b'\t' | b'\r')
        {
            self.i += 1;
        }
    }

    fn nombre_suit(&mut self) -> bool {
        self.blancs();
        self.i < self.s.len() && matches!(self.s[self.i], b'0'..=b'9' | b'.' | b'-' | b'+')
    }

    fn nombre(&mut self) -> Option<f32> {
        self.blancs();
        let debut = self.i;
        if self.i < self.s.len() && matches!(self.s[self.i], b'-' | b'+') {
            self.i += 1;
        }
        let mut point = false;
        while self.i < self.s.len() {
            match self.s[self.i] {
                b'0'..=b'9' => self.i += 1,
                b'.' if !point => {
                    point = true;
                    self.i += 1;
                }
                b'e' | b'E' => {
                    self.i += 1;
                    if self.i < self.s.len() && matches!(self.s[self.i], b'-' | b'+') {
                        self.i += 1;
                    }
                }
                _ => break,
            }
        }
        std::str::from_utf8(&self.s[debut..self.i])
            .ok()?
            .parse()
            .ok()
    }

    fn drapeau(&mut self) -> Option<bool> {
        self.blancs();
        let c = *self.s.get(self.i)?;
        self.i += 1;
        match c {
            b'0' => Some(false),
            b'1' => Some(true),
            _ => None,
        }
    }

    fn point(&mut self) -> Option<Pos2> {
        Some(pos2(self.nombre()?, self.nombre()?))
    }
}

/// Découpe un attribut `d` en lignes brisées. `None` si une commande est inconnue ou mal formée.
pub(crate) fn lire_chemin(d: &str) -> Option<Vec<Ligne>> {
    let mut l = Lecteur {
        s: d.as_bytes(),
        i: 0,
    };
    let mut lignes: Vec<Ligne> = Vec::new();
    let mut cour: Vec<Pos2> = Vec::new();
    let (mut p, mut depart) = (Pos2::ZERO, Pos2::ZERO);
    let mut dernier_ctrl: Option<Pos2> = None;
    let mut cmd = b'M';
    loop {
        l.blancs();
        if l.i >= l.s.len() {
            break;
        }
        if l.s[l.i].is_ascii_alphabetic() {
            cmd = l.s[l.i];
            l.i += 1;
        } else if !l.nombre_suit() {
            return None;
        }
        let rel = cmd.is_ascii_lowercase();
        let base = if rel { p.to_vec2() } else { egui::Vec2::ZERO };
        let mut ctrl = None;
        match cmd.to_ascii_uppercase() {
            b'M' => {
                if cour.len() > 1 {
                    lignes.push(Ligne {
                        points: std::mem::take(&mut cour),
                        fermee: false,
                    });
                }
                p = l.point()? + base;
                depart = p;
                cour = vec![p];
                // Les paires suivantes d'un « M » sont des « L ».
                cmd = if rel { b'l' } else { b'L' };
            }
            b'L' => {
                p = l.point()? + base;
                cour.push(p);
            }
            b'H' => {
                p.x = l.nombre()? + base.x;
                cour.push(p);
            }
            b'V' => {
                p.y = l.nombre()? + base.y;
                cour.push(p);
            }
            b'C' => {
                let (b, c, d) = (l.point()? + base, l.point()? + base, l.point()? + base);
                cubique(&mut cour, p, b, c, d);
                ctrl = Some(c);
                p = d;
            }
            b'S' => {
                let b = dernier_ctrl.map_or(p, |c| p + (p - c));
                let (c, d) = (l.point()? + base, l.point()? + base);
                cubique(&mut cour, p, b, c, d);
                ctrl = Some(c);
                p = d;
            }
            b'Q' => {
                let (c, d) = (l.point()? + base, l.point()? + base);
                let b1 = p + (c - p) * (2.0 / 3.0);
                let c1 = d + (c - d) * (2.0 / 3.0);
                cubique(&mut cour, p, b1, c1, d);
                p = d;
            }
            b'A' => {
                let (rx, ry, _rot) = (l.nombre()?, l.nombre()?, l.nombre()?);
                let (grand, sens) = (l.drapeau()?, l.drapeau()?);
                let vers = l.point()? + base;
                arc(&mut cour, p, rx, ry, grand, sens, vers);
                p = vers;
            }
            b'Z' => {
                if cour.len() > 1 {
                    lignes.push(Ligne {
                        points: std::mem::take(&mut cour),
                        fermee: true,
                    });
                }
                p = depart;
                cour = vec![p];
            }
            _ => return None,
        }
        dernier_ctrl = ctrl;
    }
    if cour.len() > 1 {
        lignes.push(Ligne {
            points: cour,
            fermee: false,
        });
    }
    Some(lignes)
}

fn cercle(cx: f32, cy: f32, r: f32) -> Ligne {
    let n = 4 * PAS;
    let points = (0..n)
        .map(|i| {
            let t = std::f32::consts::TAU * i as f32 / n as f32;
            pos2(cx + r * t.cos(), cy + r * t.sin())
        })
        .collect();
    Ligne {
        points,
        fermee: true,
    }
}

fn rect_arrondi(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Ligne> {
    let d = format!(
        "M{} {}H{}A{r} {r} 0 0 1 {} {}V{}A{r} {r} 0 0 1 {} {}H{}A{r} {r} 0 0 1 {} {}V{}A{r} {r} 0 0 1 {} {}Z",
        x + r, y, x + w - r, x + w, y + r, y + h - r, x + w - r, y + h, x + r, x, y + h - r, y + r, x + r, y
    );
    lire_chemin(&d)?.into_iter().next()
}

fn bornes(lignes: &[Ligne]) -> Rect {
    let mut r = Rect::NOTHING;
    for p in lignes.iter().flat_map(|l| &l.points) {
        r.extend_with(*p);
    }
    r
}

/// Ce qui est dessiné est au milieu du repère. Seul décalage voulu : le triangle de lecture, qui paraîtrait trop à gauche.
fn centrer(i: Icone, lignes: &mut [Ligne]) {
    if i == Icone::Lecture {
        return;
    }
    let ecart = pos2(12.0, 12.0) - bornes(lignes).center();
    for p in lignes.iter_mut().flat_map(|l| &mut l.points) {
        *p += ecart;
    }
}

/// Vide à gauche du dessin, dans une icône de côté `cote`.
pub fn vide_a_gauche(i: Icone, cote: f32) -> f32 {
    bornes(lignes(i)).left() * cote / 24.0 - style::TRAIT_ICONE / 2.0
}

/// Lignes d'une icône, lues une seule fois.
pub(crate) fn lignes(i: Icone) -> &'static [Ligne] {
    static CACHE: OnceLock<Vec<Vec<Ligne>>> = OnceLock::new();
    let tout = CACHE.get_or_init(|| {
        TOUTES
            .iter()
            .map(|i| {
                let mut v = Vec::new();
                for e in elements(*i) {
                    match e {
                        Chemin(d) => v.extend(lire_chemin(d).unwrap_or_default()),
                        Cercle(x, y, r) => v.push(cercle(*x, *y, *r)),
                        R(x, y, w, h, r) => v.extend(rect_arrondi(*x, *y, *w, *h, *r)),
                    }
                }
                centrer(*i, &mut v);
                v
            })
            .collect()
    });
    let n = TOUTES.iter().position(|x| *x == i).unwrap_or(0);
    &tout[n]
}

/// Remplit les formes fermées de `icone` (cœur plein du favori, lecture, pause), dans le même repère que `dessiner`. Éventail de
/// triangles depuis le centre de chaque forme : juste pour une forme étoilée autour de son centre.
pub fn remplir(painter: &egui::Painter, rect: Rect, icone: Icone, couleur: Color32) {
    let cote = rect.width().min(rect.height());
    let k = cote / 24.0;
    let origine = rect.center() - egui::vec2(cote, cote) / 2.0;
    let mut mesh = egui::Mesh::default();
    for ligne in lignes(icone)
        .iter()
        .filter(|l| l.fermee || l.points.len() > 2)
    {
        let pts: Vec<Pos2> = ligne
            .points
            .iter()
            .map(|p| origine + p.to_vec2() * k)
            .collect();
        let somme = pts.iter().fold(egui::Vec2::ZERO, |a, p| a + p.to_vec2());
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex((somme / pts.len() as f32).to_pos2(), couleur);
        for p in &pts {
            mesh.colored_vertex(*p, couleur);
        }
        let n = pts.len() as u32;
        for i in 0..n {
            mesh.add_triangle(base, base + 1 + i, base + 1 + (i + 1) % n);
        }
    }
    painter.add(mesh);
}

/// Dessine `icone` centrée dans `rect` (carré de côté min(largeur, hauteur)).
pub fn dessiner(painter: &egui::Painter, rect: Rect, icone: Icone, couleur: Color32) {
    dessiner_tournee(painter, rect, icone, couleur, 0.0);
}

/// L'icône tournée de `angle` radians autour de son centre.
pub fn dessiner_tournee(
    painter: &egui::Painter,
    rect: Rect,
    icone: Icone,
    couleur: Color32,
    angle: f32,
) {
    let tour = egui::emath::Rot2::from_angle(angle);
    let milieu = egui::vec2(12.0, 12.0);
    let cote = rect.width().min(rect.height());
    let k = cote / 24.0;
    let origine = rect.center() - egui::vec2(cote, cote) / 2.0;
    debug_assert!(
        [style::ICONE, style::ICONE_PETITE, style::ICONE_ABSENTE]
            .iter()
            .any(|t| (t - cote).abs() < 0.01),
        "{icone:?} : taille {cote}"
    );
    let epaisseur = style::TRAIT_ICONE;
    let trait_ = Stroke::new(epaisseur, couleur);
    for ligne in lignes(icone) {
        let pts: Vec<Pos2> = ligne
            .points
            .iter()
            .map(|p| origine + (milieu + tour * (p.to_vec2() - milieu)) * k)
            .collect();
        if ligne.fermee {
            painter.add(egui::Shape::closed_line(pts.clone(), trait_));
        } else {
            painter.add(egui::Shape::line(pts.clone(), trait_));
        }
        // Extrémités et angles arrondis : un disque de la largeur du trait aux bouts et aux cassures.
        let n = pts.len();
        for (j, q) in pts.iter().enumerate() {
            let bout = !ligne.fermee && (j == 0 || j + 1 == n);
            let angle = {
                let a = if j == 0 {
                    if ligne.fermee {
                        pts[n - 1]
                    } else {
                        *q
                    }
                } else {
                    pts[j - 1]
                };
                let b = if j + 1 == n {
                    if ligne.fermee {
                        pts[0]
                    } else {
                        *q
                    }
                } else {
                    pts[j + 1]
                };
                let (u, v) = (*q - a, b - *q);
                u.length() > 1e-3 && v.length() > 1e-3 && u.normalized().dot(v.normalized()) < 0.9
            };
            if bout || angle {
                painter.circle_filled(*q, epaisseur / 2.0, couleur);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_icone_se_lit() {
        for i in TOUTES {
            for e in elements(i) {
                if let Chemin(d) = e {
                    assert!(lire_chemin(d).is_some(), "{i:?} : tracé illisible");
                }
            }
            let l = lignes(i);
            assert!(!l.is_empty(), "{i:?} vide");
            for ligne in l {
                assert!(ligne.points.len() > 1);
                for p in &ligne.points {
                    assert!(
                        (-0.01..=24.01).contains(&p.x) && (-0.01..=24.01).contains(&p.y),
                        "{i:?} : {p:?} hors du repère"
                    );
                }
            }
        }
    }

    #[test]
    fn chaque_icone_est_centree() {
        for i in TOUTES.into_iter().filter(|i| *i != Icone::Lecture) {
            let ecart = bornes(lignes(i)).center() - pos2(12.0, 12.0);
            assert!(ecart.length() < 0.01, "{i:?} : {ecart:?}");
        }
    }

    #[test]
    fn arc_sur_le_cercle() {
        // Quart de cercle de rayon 5 centré en (10, 10), de (15, 10) à (10, 15) dans le sens horaire de l'écran.
        let l = lire_chemin("M15 10A5 5 0 0 1 10 15").unwrap_or_default();
        let pts = &l[0].points;
        assert_eq!(pts.first(), Some(&pos2(15.0, 10.0)));
        assert_eq!(pts.last(), Some(&pos2(10.0, 15.0)));
        for p in pts {
            assert!(
                ((*p - pos2(10.0, 10.0)).length() - 5.0).abs() < 0.01,
                "{p:?} hors du cercle"
            );
            assert!(p.x >= 9.99 && p.y >= 9.99, "{p:?} : mauvais côté");
        }
    }

    #[test]
    fn nombres_compacts() {
        // « .71.71 » = deux nombres ; « 1-1 » = 1 puis -1.
        let l = lire_chemin("M2 2l.71.71l1-1").unwrap_or_default();
        let pts = &l[0].points;
        assert!((pts[1].x - 2.71).abs() < 1e-4 && (pts[1].y - 2.71).abs() < 1e-4);
        assert!((pts[2].x - 3.71).abs() < 1e-4 && (pts[2].y - 1.71).abs() < 1e-4);
    }
}
