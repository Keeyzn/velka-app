//! Langues de l'interface. Chaque texte est écrit **en français** dans le code et passe par `tr` :
//! - français : le texte d'origine ;
//! - anglais : la table `english()` ci-dessous ;
//! - autres langues : un fichier `src/lang/<code>.tsv` par langue (« texte français », tabulation, traduction),
//!   embarqué dans l'exécutable et lu à la première utilisation. Repli : anglais, puis français.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

/// `n` s'accorde au singulier : 1, et 0 en français.
pub fn un_seul(n: u64) -> bool {
    n == 1 || (n == 0 && current().code == "fr")
}

/// Police à charger depuis Windows pour les écritures chinoise, japonaise et coréenne (absentes d'Inter).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cjk {
    ChineseSimplified,
    ChineseTraditional,
    Japanese,
    Korean,
}

pub struct Language {
    /// Code de langue (BCP 47).
    pub code: &'static str,
    /// Nom dans la langue elle-même (affiché dans le carrousel).
    pub native: &'static str,
    /// Nom en français (texte secondaire du carrousel, traduit par `tr`).
    pub name: &'static str,
    /// Virgule comme séparateur décimal (sinon point).
    pub comma: bool,
    pub cjk: Option<Cjk>,
    /// Table compressée (deflate, voir `build.rs`).
    table: Option<&'static [u8]>,
}

impl Language {
    /// Table de traduction brute (« français<TAB>traduction » par ligne) ; `None` pour le français et l'anglais.
    #[cfg(test)]
    pub fn table_text(&self) -> Option<&'static str> {
        self.table.map(texte)
    }
}

const fn lang(
    code: &'static str,
    native: &'static str,
    name: &'static str,
    comma: bool,
    table: &'static [u8],
) -> Language {
    Language {
        code,
        native,
        name,
        comma,
        cjk: None,
        table: Some(table),
    }
}

const fn cjk(
    code: &'static str,
    native: &'static str,
    name: &'static str,
    cjk: Cjk,
    table: &'static [u8],
) -> Language {
    Language {
        code,
        native,
        name,
        comma: false,
        cjk: Some(cjk),
        table: Some(table),
    }
}

/// Langues proposées. L'indice est enregistré dans `settings.json` (`language`) : ne jamais réordonner,
/// seulement ajouter à la fin.
pub static LANGUAGES: [Language; 25] = [
    Language {
        code: "fr",
        native: "Français",
        name: "Français",
        comma: true,
        cjk: None,
        table: None,
    },
    Language {
        code: "en",
        native: "English",
        name: "Anglais",
        comma: false,
        cjk: None,
        table: None,
    },
    lang(
        "es",
        "Español",
        "Espagnol",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/es.tsv")),
    ),
    lang(
        "pt-BR",
        "Português",
        "Portugais",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/pt.tsv")),
    ),
    lang(
        "de",
        "Deutsch",
        "Allemand",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/de.tsv")),
    ),
    lang(
        "it",
        "Italiano",
        "Italien",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/it.tsv")),
    ),
    lang(
        "nl",
        "Nederlands",
        "Néerlandais",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/nl.tsv")),
    ),
    lang(
        "pl",
        "Polski",
        "Polonais",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/pl.tsv")),
    ),
    lang(
        "ru",
        "Русский",
        "Russe",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/ru.tsv")),
    ),
    lang(
        "uk",
        "Українська",
        "Ukrainien",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/uk.tsv")),
    ),
    lang(
        "tr",
        "Türkçe",
        "Turc",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/tr.tsv")),
    ),
    lang(
        "vi",
        "Tiếng Việt",
        "Vietnamien",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/vi.tsv")),
    ),
    lang(
        "id",
        "Bahasa Indonesia",
        "Indonésien",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/id.tsv")),
    ),
    cjk(
        "zh-CN",
        "简体中文",
        "Chinois simplifié",
        Cjk::ChineseSimplified,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/zh-CN.tsv")),
    ),
    cjk(
        "zh-TW",
        "繁體中文",
        "Chinois traditionnel",
        Cjk::ChineseTraditional,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/zh-TW.tsv")),
    ),
    cjk(
        "ja",
        "日本語",
        "Japonais",
        Cjk::Japanese,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/ja.tsv")),
    ),
    cjk(
        "ko",
        "한국어",
        "Coréen",
        Cjk::Korean,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/ko.tsv")),
    ),
    lang(
        "cs",
        "Čeština",
        "Tchèque",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/cs.tsv")),
    ),
    lang(
        "ro",
        "Română",
        "Roumain",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/ro.tsv")),
    ),
    lang(
        "hu",
        "Magyar",
        "Hongrois",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/hu.tsv")),
    ),
    lang(
        "sv",
        "Svenska",
        "Suédois",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/sv.tsv")),
    ),
    lang(
        "da",
        "Dansk",
        "Danois",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/da.tsv")),
    ),
    lang(
        "nb",
        "Norsk",
        "Norvégien",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/nb.tsv")),
    ),
    lang(
        "fi",
        "Suomi",
        "Finnois",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/fi.tsv")),
    ),
    lang(
        "el",
        "Ελληνικά",
        "Grec",
        true,
        include_bytes!(concat!(env!("OUT_DIR"), "/lang/el.tsv")),
    ),
];

/// Indice de la langue courante dans `LANGUAGES`.
static LANG: AtomicU8 = AtomicU8::new(0);

pub fn set(lang: u8) {
    LANG.store(lang.min(LANGUAGES.len() as u8 - 1), Ordering::Relaxed);
}

pub fn current() -> &'static Language {
    &LANGUAGES[LANG.load(Ordering::Relaxed) as usize]
}

/// Indice d'une langue d'après un code système (« es-ES », « pt-BR », « zh-Hant-TW »…), s'il est proposé.
pub fn index_for_locale(locale: &str) -> Option<u8> {
    let l = locale.to_ascii_lowercase().replace('_', "-");
    let primary = l.split('-').next().unwrap_or("");
    let code = match primary {
        "zh" if l.contains("hant")
            || l.ends_with("-tw")
            || l.ends_with("-hk")
            || l.ends_with("-mo") =>
        {
            "zh-TW"
        }
        "zh" => "zh-CN",
        "pt" => "pt-BR",
        "no" | "nn" | "nb" => "nb",
        p => p,
    };
    LANGUAGES
        .iter()
        .position(|x| x.code == code)
        .map(|i| i as u8)
}

/// Langue proposée pour une nouvelle installation : celle de Windows si elle existe, sinon l'anglais.
pub fn default_index() -> u8 {
    crate::procs::user_locale()
        .and_then(|l| index_for_locale(&l))
        .unwrap_or(1)
}

/// Textes qui nomment le système d'exploitation (pistes Mac et Linux) : clé française « Windows », « macOS » ou « Linux », traduites comme
/// les autres. Utilisées partout à la place du texte en dur (réglages, recherche, aide).
pub mod os {
    const MAC: bool = cfg!(target_os = "macos");
    const LINUX: bool = cfg!(target_os = "linux");
    /// Texte pour ce système : Windows, macOS ou Linux.
    const fn pick(windows: &'static str, mac: &'static str, linux: &'static str) -> &'static str {
        if MAC {
            mac
        } else if LINUX {
            linux
        } else {
            windows
        }
    }
    pub const STARTUP: &str = pick(
        "Démarrer avec Windows",
        "Démarrer avec macOS",
        "Démarrer avec Linux",
    );
    pub const STARTUP_HELP: &str = pick(
        "Lance Velka automatiquement quand vous ouvrez votre session Windows.",
        "Lance Velka automatiquement quand vous ouvrez votre session macOS.",
        "Lance Velka automatiquement quand vous ouvrez votre session Linux.",
    );
    pub const NOTIFY: &str = pick(
        "Notifications Windows",
        "Notifications macOS",
        "Notifications Linux",
    );
}

/// Virgule décimale dans la langue courante ?
pub fn uses_comma() -> bool {
    current().comma
}

/// Nombre à `digits` décimales avec le séparateur de la langue courante (virgule en français).
pub fn decimal(v: f64, digits: usize) -> String {
    let s = format!("{v:.digits$}");
    if uses_comma() {
        s.replace('.', ",")
    } else {
        s
    }
}

/// Séparateur des milliers de la langue courante.
pub fn separateur_des_milliers() -> char {
    match current().code {
        "de" | "es" | "it" | "nl" | "pt-BR" | "tr" | "id" | "vi" | "da" | "el" | "ro" => '.',
        _ if uses_comma() => '\u{a0}',
        _ => ',',
    }
}

/// Unités des nombres écrits en court, de la plus grande à la plus petite, avec leur nom dans cette langue. Un nom
/// trop long (« тыс. », « Tsd. ») couperait celui des chaînes dans le menu : la lettre K, comprise partout, le remplace.
pub fn unites_courtes(code: &str) -> &'static [(u64, &'static str)] {
    const M: u64 = 1_000_000;
    match code {
        "en" => &[(M, "M"), (1000, "K")],
        "es" => &[(M, "\u{a0}M"), (1000, "K")],
        "pt-BR" => &[(M, "\u{a0}mi"), (1000, "K")],
        "de" => &[(M, "\u{a0}Mio."), (1000, "K")],
        "it" => &[(M, "\u{a0}Mln"), (1000, "K")],
        "nl" => &[(M, "\u{a0}mln."), (1000, "K")],
        "pl" => &[(M, "\u{a0}mln"), (1000, "K")],
        "ru" => &[(M, "\u{a0}млн"), (1000, "К")],
        "uk" => &[(M, "\u{a0}млн"), (1000, "К")],
        "tr" => &[(M, "\u{a0}Mn"), (1000, "\u{a0}B")],
        "vi" => &[(M, "\u{a0}Tr"), (1000, "\u{a0}N")],
        "id" => &[(M, "\u{a0}jt"), (1000, "rb")],
        "zh-CN" | "ja" => &[(10_000, "万")],
        "zh-TW" => &[(10_000, "萬")],
        "ko" => &[(10_000, "만")],
        "cs" => &[(M, "\u{a0}mil."), (1000, "K")],
        "ro" => &[(M, "\u{a0}mil."), (1000, "\u{a0}K")],
        "hu" => &[(M, "\u{a0}M"), (1000, "\u{a0}E")],
        "sv" => &[(M, "\u{a0}mn"), (1000, "k")],
        "da" => &[(M, "\u{a0}mio."), (1000, "\u{a0}t")],
        "nb" => &[(M, "\u{a0}mill."), (1000, "k")],
        "fi" => &[(M, "\u{a0}milj."), (1000, "\u{a0}t.")],
        "el" => &[(M, "\u{a0}εκ."), (1000, "K")],
        _ => &[(M, "\u{a0}M"), (1000, "\u{a0}k")],
    }
}

/// Heures et minutes dans un modèle déjà traduit (« {h} h {m} min »). Les minutes ont deux chiffres, sauf en chinois, en
/// japonais et en coréen, où cela ne se fait pas.
pub fn heures_et_minutes(modele: &str, h: u64, m: u64) -> String {
    let m = if current().cjk.is_some() {
        m.to_string()
    } else {
        format!("{m:02}")
    };
    modele.replace("{h}", &h.to_string()).replace("{m}", &m)
}

fn parse_table(data: &'static str) -> HashMap<&'static str, &'static str> {
    data.lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(_, t)| !t.is_empty())
        .collect()
}

/// Table d'une langue (lue une seule fois).
fn table(index: usize) -> Option<&'static HashMap<&'static str, &'static str>> {
    static TABLES: OnceLock<Vec<OnceLock<HashMap<&'static str, &'static str>>>> = OnceLock::new();
    let tables = TABLES.get_or_init(|| LANGUAGES.iter().map(|_| OnceLock::new()).collect());
    let data = LANGUAGES.get(index)?.table?;
    Some(tables.get(index)?.get_or_init(|| parse_table(texte(data))))
}

/// Table d'une langue décompressée, gardée jusqu'à la fin du programme (une fois par langue, voir `table`).
fn texte(z: &'static [u8]) -> &'static str {
    let brut = miniz_oxide::inflate::decompress_to_vec(z).unwrap_or_default();
    Box::leak(String::from_utf8(brut).unwrap_or_default().into_boxed_str())
}

/// Traduit un texte de l'interface dans la langue courante.
pub fn tr(fr: &'static str) -> &'static str {
    match LANG.load(Ordering::Relaxed) as usize {
        0 => fr,
        1 => english(fr).unwrap_or(fr),
        i => table(i)
            .and_then(|t| t.get(fr).copied())
            .or_else(|| english(fr))
            .unwrap_or(fr),
    }
}

pub(crate) fn english(fr: &str) -> Option<&'static str> {
    Some(match fr {
        // Accessibilité
        // Fenêtre (barre de titre intégrée)
        "Réduire" => "Minimize",
        "Agrandir" => "Maximize",
        "Restaurer" => "Restore",
        "Fermer" => "Close",
        // Overlay des Réglages et noms des langues
        "Échap" => "Esc",
        "Français" => "French",
        "Anglais" => "English",
        "Espagnol" => "Spanish",
        "Portugais" => "Portuguese",
        "Allemand" => "German",
        "Italien" => "Italian",
        "Néerlandais" => "Dutch",
        "Polonais" => "Polish",
        "Russe" => "Russian",
        "Ukrainien" => "Ukrainian",
        "Turc" => "Turkish",
        "Vietnamien" => "Vietnamese",
        "Indonésien" => "Indonesian",
        "Chinois simplifié" => "Simplified Chinese",
        "Chinois traditionnel" => "Traditional Chinese",
        "Japonais" => "Japanese",
        "Coréen" => "Korean",
        "Tchèque" => "Czech",
        "Roumain" => "Romanian",
        "Hongrois" => "Hungarian",
        "Suédois" => "Swedish",
        "Danois" => "Danish",
        "Norvégien" => "Norwegian",
        "Finnois" => "Finnish",
        "Grec" => "Greek",
        // Connexion
        "Annuler" => "Cancel",
        "Échec de la connexion." => "Sign-in failed.",
        "Connexion annulée" => "Sign-in cancelled",
        // Accueil
        "spectateurs" => "viewers",
        "Hors ligne" => "Offline",
        "Cette chaîne n'existe pas." => "This channel doesn't exist.",
        "Accueil" => "Home",
        "En direct" => "Live",
        "Tous" => "All",
        // Multistream
        "Multistream" => "Multistream",
        "Regardez jusqu'à 4 lives en même temps." => "Watch up to 4 streams at once.",
        "Ajouter une chaîne" => "Add a channel",
        "Tout arrêter" => "Stop all",
        "Revenir au Multistream" => "Back to Multistream",
        "Son coupé" => "Sound off",
        "Grille" => "Grid",
        "Focus" => "Focus",
        "Cette chaîne est déjà affichée." => "This channel is already shown.",
        "4 lives au maximum." => "4 streams at most.",
        "Ajoutez une chaîne pour commencer." => "Add a channel to start.",
        "Retirer ce live" => "Remove this stream",
        "Écouter ce live" => "Listen to this stream",
        "Couper tous les sons" => "Mute all",
        "Cumuler le son des lives en Multistream" => "Combine stream sound in Multistream",
        "Un clic sur un live ajoute son son au lieu de le remplacer" => "Clicking a stream adds its sound instead of replacing it",
        "Sur la page Multistream, un clic sur un live fait entendre son son en plus de ceux déjà écoutés, jusqu'aux quatre lives. Le bouton du son de chaque live le coupe." => "On the Multistream page, clicking a stream plays its sound in addition to those already playing, up to all four streams. Each stream's sound button mutes it.",
        "chaînes" => "channels",
        "Vérification…" => "Checking…",
        "Regarder" => "Watch",
        "spectateur" => "viewer",
        "Aucun favori en direct pour le moment." => "No favorites live right now.",
        "Récents" => "Recent",
        "Retirer de l'historique" => "Remove from history",
        // Barre latérale
        "Rechercher" => "Search",
        "Réglages" => "Settings",
        "Aucun favori pour le moment. Cherchez une chaîne puis choisissez « Ajouter aux favoris »." => "No favorites yet. Search for a channel, then choose Add to favorites.",
        // Lecteur
        "Quitter le PiP" => "Exit PiP",
        "Pause" => "Pause",
        "Fenêtre flottante (PiP)" => "Floating window (PiP)",
        "Reprise dans un instant…" => "Resuming in a moment…",
        "Retour" => "Back",
        "Arrêter" => "Stop",
        "Quitter le plein écran" => "Exit fullscreen",
        "Plein écran" => "Fullscreen",
        "Lecture" => "Play",
        "Réactiver le son" => "Unmute",
        "Couper le son" => "Mute",
        "Chat" => "Chat",
        "Changement de qualité…" => "Switching quality…",
        "Actualisation en cours" => "Refreshing…",
        "Qualité" => "Quality",
        "Désactivée" => "Off",
        "Chaîne ouverte au démarrage" => "Channel opened at startup",
        "Démarrage et fenêtre" => "Startup and window",
        "Son live s'ouvre au lancement si elle est en direct. Sinon, l'accueil s'affiche normalement." => "Its stream opens at launch if the channel is live. Otherwise, the home page appears as usual.",
        "Nom de la chaîne" => "Channel name",
        "Au lancement, si cette chaîne est en direct, son live s'ouvre directement dans le lecteur. Hors ligne ou introuvable, l'accueil s'affiche normalement." => "At launch, if this channel is live, its stream opens straight in the player. If it is offline or not found, the home page appears as usual.",
        "Taille et place d'origine" => "Original size and position",
        "Connexion en cours" => "Connecting",
        "Chargement de la VOD en cours" => "Loading VOD",
        "Chargement du clip en cours" => "Loading clip",
        "Audio du live uniquement" => "Stream audio only",
        "Retirer des favoris" => "Remove from favorites",
        "Favori" => "Favorite",
        "Le live démarre sans le son ; vous le réactivez quand vous voulez." => "The stream starts without sound; turn it back on whenever you like.",
        "Agrandit ou réduit le texte des messages du chat." => "Makes the chat message text larger or smaller.",
        "Affiche l'heure devant chaque message du chat." => "Shows the time before each chat message.",
        "Place le chat à gauche de la vidéo au lieu de la droite." => "Puts the chat on the left of the video instead of the right.",
        "Ultra légère et optimisée, parfaite pour jouer en même temps." => "Ultra-light and optimized, perfect for playing at the same time.",
        "Revoir le didacticiel" => "Replay the tutorial",
        "Passer" => "Skip",
        "Suivant" => "Next",
        "C'est parti" => "Let's go",
        "Chat avec émotes" => "Chat with emotes",
        "Mini-lecteur et PiP" => "Mini player and PiP",
        "Choisissez votre style" => "Choose your style",
        "Réglez la lecture" => "Set up playback",
        "Restez informé" => "Stay informed",
        "Tout se règle aussi plus tard dans les Réglages." => "You can change everything later in Settings.",
        "Couleur" => "Color",
        "Thème et couleur de l'application." => "App theme and color.",
        "Neutre" => "Neutral",
        "Orange" => "Orange",
        "Ambre" => "Amber",
        "Framboise" => "Raspberry",
        "Violet" => "Violet",
        "Indigo" => "Indigo",
        "Bleu" => "Blue",
        "Cyan" => "Cyan",
        "Sarcelle" => "Teal",
        "Vert" => "Green",
        "Les réglages les plus utiles, en un coup d'œil." => "The most useful settings at a glance.",
        "Ne ratez plus vos streamers préférés." => "Never miss your favorite streamers again.",
        "Redémarrer l'application" => "Restart the app",
        "Réessayer" => "Retry",
        "VOD" => "VODs",
        "Abonnés" => "Subscribers",
        "Ajoutez des favoris ou connectez votre compte Twitch pour voir les rediffusions de vos chaînes." => "Add favorites or connect your Twitch account to see your channels' past broadcasts.",
        "Aujourd'hui" => "Today",
        "Cette chaîne n'a aucune rediffusion." => "This channel has no past broadcasts.",
        "Hier" => "Yesterday",
        "Il y a {n} jours" => "{n} days ago",
        "Impossible de charger les rediffusions." => "Couldn't load past broadcasts.",
        "Vidéos" => "Videos",
        "Clips" => "Clips",
        "Impossible de charger les clips." => "Couldn't load clips.",
        "Cette vidéo est réservée aux abonnés." => "This video is for subscribers only.",
        "Cette vidéo n'est plus disponible." => "This video is no longer available.",
        "Cette vidéo n'a pas pu être lue." => "This video could not be played.",
        "depuis" => "for",
        // Réglages
        "Lecture vidéo" => "Playback",
        "Qualité par défaut" => "Default quality",
        "Faible latence" => "Low latency",
        "Désactiver pour un flux plus stable" => "Turn off for a more stable stream",
        "Ouverture rapide des lives" => "Fast stream opening",
        "Jusqu'à 1,5 s de gagné au clic, pour 40 à 90 Mo de mémoire en plus." => "Up to 1.5 s faster after a click, for 40 to 90 MB more memory.",
        "Codecs avancés (jusqu'à 1440p)" => "Advanced codecs (up to 1440p)",
        "H.265 et AV1, sur les chaînes qui les diffusent. Au prochain live." => "H.265 and AV1, on channels that stream with them. From the next stream.",
        "Réduire la barre latérale" => "Collapse sidebar",
        "Agrandir la barre latérale" => "Expand sidebar",
        "Chat à gauche de la vidéo" => "Chat on the left of the video",
        "Toujours au premier plan" => "Always on top",
        "Fenêtre PiP au format de la vidéo" => "PiP window matches the video shape",
        "En mini-fenêtre PiP, la fenêtre prend le format du live pour supprimer les bandes noires." => "In the PiP mini window, the window takes the stream's aspect ratio to remove black bars.",
        "Chat en surimpression en plein écran" => "Chat overlay in fullscreen",
        "Apparence" => "Appearance",
        "Général" => "General",
        "Thème" => "Theme",
        "Langue" => "Language",
        "Filtrer les langues" => "Filter languages",
        "Aucune langue trouvée." => "No language found.",
        "Aucune chaîne trouvée." => "No channel found.",
        "Sombre" => "Slate",
        "Dark" => "Dark",
        "Clair" => "Light",
        "Compte Twitch" => "Twitch account",
        "Connecté en tant que" => "Signed in as",
        "Vous pouvez écrire dans le chat." => "You can write in chat.",
        "chaînes suivies sur Twitch chargées." => "followed Twitch channels loaded.",
        "Pour charger vos chaînes suivies, déconnectez-vous puis reconnectez-vous." => {
            "To load your followed channels, sign out and sign back in."
        }
        "Impossible de charger vos chaînes suivies pour le moment." => "Unable to load your followed channels right now.",
        "Chargement de vos chaînes suivies…" => "Loading your followed channels…",
        "Reconnectez-vous dans Réglages pour afficher vos chaînes suivies sur Twitch." => {
            "Sign in again in Settings to show your followed Twitch channels."
        }
        "Chaînes dans la barre latérale" => "Channels in the sidebar",
        "Chaînes sur l'accueil" => "Channels on Home",
        "Qualité utilisée à l'ouverture d'un live. « Source » est la qualité maximale de la chaîne ; « Audio » ne joue que le son." => "Quality used when a stream opens. \"Source\" is the channel's maximum quality; \"Audio\" plays sound only.",
        "Réduit le retard entre le streamer et vous. Désactivez-le si la vidéo saccade ou se coupe." => "Reduces the delay behind the streamer. Turn it off if the video stutters or cuts out.",
        "Garde la fenêtre devant toutes les autres applications." => "Keeps the window in front of all other apps.",
        "Affiche le chat par-dessus la vidéo quand vous êtes en plein écran." => "Shows the chat over the video in fullscreen.",
        "Faire rouler la molette au-dessus de la vidéo monte ou baisse le volume." => "Scrolling the wheel over the video raises or lowers the volume.",
        "Un clic sur la vidéo met en pause ou relance la lecture." => "A click on the video pauses or resumes playback.",
        "Garde un niveau sonore régulier (normalisation du son) : relève les passages faibles et atténue les passages forts, d'une chaîne à l'autre et au sein d'un même live." => "Keeps the sound level steady (audio normalization): raises quiet parts and softens loud ones, from one channel to another and within a single stream.",
        "Vitesse de la molette dans les listes et dans le chat. À 1,0 ×, un cran de molette fait défiler 3 lignes de 75 px, de façon fluide." => "Mouse wheel speed in lists and in the chat. At 1.0 ×, one wheel notch scrolls 3 lines of 75 px, smoothly.",
        "À chaque lancement, l'application démarre avec le volume choisi ci-dessous, au lieu du dernier volume réglé." => "At every launch, the app starts with the volume chosen below instead of the last volume set.",
        "100 % = volume normal. 130 % permet d'amplifier une chaîne trop silencieuse, mais le son peut saturer." => "100% = normal volume. 130% can boost a channel that is too quiet, but the sound may distort.",
        "Temps sans bouger la souris avant que les boutons posés sur la vidéo disparaissent." => "Time without moving the mouse before the buttons over the video disappear.",
        "Quand vous quittez la page d'un live avec « Retour », il continue dans une petite fenêtre en bas à droite. Désactivé : il s'arrête." => "When you leave a stream's page with \"Back\", it keeps playing in a small window at the bottom right. Off: it stops.",
        "Fréquence à laquelle l'accueil vérifie quelles chaînes sont en direct. Plus c'est rapide, plus cela utilise internet. « Manuelle » : seulement avec le bouton Actualiser." => "How often Home checks which channels are live. The faster, the more internet it uses. \"Manual\": only with the Refresh button.",
        "Télécharge une image du direct pour chaque carte. Désactivez pour économiser des données." => "Downloads an image of the stream for each card. Turn off to save data.",
        "Les chaînes que vous suivez sur votre compte Twitch (il faut être connecté dans la carte « Compte Twitch »)." => "The channels you follow on your Twitch account (you must be signed in in the \"Twitch account\" card).",
        "Nombre maximum de chaînes Twitch en direct listées dans la barre de gauche (ce n'est pas un délai)." => "Maximum number of live Twitch channels listed in the left bar (not a delay).",
        "Nombre maximum de chaînes Twitch en direct affichées sur la page d'accueil (ce n'est pas un délai)." => "Maximum number of live Twitch channels shown on the Home page (not a delay).",
        "Garde le jeu sélectionné dans la barre « Jeux en direct » au prochain lancement." => "Keeps the game selected in the \"Live games\" bar at the next launch.",
        "Ouvrir : le live s'affiche en grand. PiP : il s'ouvre directement dans une petite fenêtre flottante." => "Open: the stream shows full size. PiP: it opens directly in a small floating window.",
        "Les messages qui contiennent un de ces mots (séparés par des virgules) sont surlignés en jaune dans le chat." => "Messages containing one of these words (comma-separated) are highlighted in yellow in the chat.",
        "Quand une chaîne est hors ligne ou que son live se termine, propose d'autres lives : vos chaînes suivies du même jeu d'abord." => "When a channel is offline or its stream ends, suggests other streams: your followed channels in the same game first.",
        "Nombre de chaînes proposées quand un live est hors ligne ou terminé." => "Number of channels suggested when a stream is offline or has ended.",
        "Les boutons latéraux de la souris changent de page, comme dans un navigateur. Alt + flèche gauche ou droite fait pareil." => "The mouse side buttons change page, like in a browser. Alt + left or right arrow does the same.",
        "Le pointeur devient une main au-dessus des boutons et des cartes." => "The pointer becomes a hand over buttons and cards.",
        "Complet : fondus, glissements, cascades et compteurs animés. Réduit : fondus et changements de couleur seulement, sans déplacement. Désactivé : aucune animation (utile sur un ordinateur lent). Le réglage d'animations de Windows n'est pas pris en compte." => "Full: fades, slides, cascades and animated counters. Reduced: only fades and color changes, no movement. Off: no animation (useful on a slow computer). The Windows animation setting is ignored.",
        "Complet" => "Full",
        "Réduit" => "Reduced",
        "Lance Velka automatiquement quand vous ouvrez votre session Windows." => "Starts Velka automatically when you sign in to Windows.",
        "Lance Velka automatiquement quand vous ouvrez votre session macOS." => "Starts Velka automatically when you sign in to macOS.",
        "Lance Velka automatiquement quand vous ouvrez votre session Linux." => "Starts Velka automatically when you sign in to Linux.",
        "Photos de profil et émotes déjà téléchargées. Les vider libère de la place ; elles se retéléchargent au besoin." => "Profile pictures and emotes already downloaded. Clearing them frees space; they are downloaded again when needed.",
        "Notifications Windows" => "Windows notifications",
        "Notifications macOS" => "macOS notifications",
        "Notifications Linux" => "Linux notifications",
        "Envoyer une notification de test" => "Send a test notification",
        "est en direct" => "is live",
        "Notification de test : tout fonctionne." => "Test notification: everything works.",
        "Démarrer en muet" => "Start muted",
        "Volume fixe au lancement" => "Fixed volume at launch",
        "Sinon : le dernier volume utilisé" => "Otherwise: the last volume used",
        "Volume au lancement" => "Launch volume",
        "Volume maximum" => "Maximum volume",
        "Masquage des contrôles" => "Hide controls after",
        "Jamais" => "Never",
        // Lecteur : capture, infos techniques, minuteur de veille
        "Capture d'écran" => "Screenshot",
        "Infos techniques" => "Technical info",
        "Capture enregistrée :" => "Screenshot saved:",
        "Capture impossible." => "Screenshot failed.",
        "Minuteur de veille" => "Sleep timer",
        "Désactivé" => "Off",
        "À jour" => "Up to date",
        "Chemin personnalisé" => "Custom path",
        "Version inconnue" => "Unknown version",
        "Installée :" => "Installed:",
        "Disponible :" => "Available:",
        "Impossible de vérifier les mises à jour :" => "Couldn't check for updates:",
        "Échec de la mise à jour, version précédente conservée :" => "Update failed, previous version kept:",
        "Mises à jour" => "Updates",
        "À propos" => "About",
        "Version de l'application" => "App version",
        "État et version de Streamlink et de libmpv, mise à jour, et chemins personnalisés (facultatifs) vers streamlink.exe et libmpv-2.dll." => {
            "Status and version of Streamlink and libmpv, update, and optional custom paths to streamlink.exe and libmpv-2.dll."
        }
        "Ouvre le dossier du journal, copie le diagnostic (version, Windows, carte graphique, composants) ou le rapport de plantage local pour le support. Rien n'est envoyé automatiquement." => {
            "Opens the log folder, copies the diagnostics (version, Windows, graphics card, components) or the local crash report for support. Nothing is sent automatically."
        }
        "Accessibilité" => "Accessibility",
        "Taille de l'interface" => "Interface size",
        "Mise à l'échelle" => "Scaling",
        "Contraste élevé" => "High contrast",
        "Automatique" => "Automatic",
        "Activé" => "On",
        "Focus clavier renforcé" => "Enhanced keyboard focus",
        "Arrêt du live dans" => "Stream stops in",
        "logiciel" => "software",
        "Résolution" => "Resolution",
        "Images par seconde" => "Frames per second",
        "Débit vidéo" => "Video bitrate",
        "Débit audio" => "Audio bitrate",
        "Images perdues" => "Dropped frames",
        "Images perdues au décodage" => "Frames dropped by the decoder",
        "Mémoire tampon" => "Buffer",
        "Format vidéo" => "Video format",
        "Décodage" => "Decoding",
        "Arrête le live automatiquement après la durée choisie, à partir du moment où vous changez ce réglage. Une minute avant, un compte à rebours s'affiche sur la vidéo. Le minuteur continue d'un live à l'autre, et revient sur Désactivé à chaque lancement de l'application." => "Stops the stream automatically after the chosen duration, counted from the moment you change this setting. A minute before, a countdown appears over the video. The timer keeps running from one stream to the next, and goes back to Off every time the app starts.",
        // Chat : emotes externes, animées, badges
        "Émotes 7TV, BTTV et FFZ" => "7TV, BTTV and FFZ emotes",
        "Émotes animées" => "Animated emotes",
        "Badges du chat" => "Chat badges",
        "Affiche les émotes des extensions 7TV, BetterTTV et FrankerFaceZ (globales et propres à la chaîne). Elles sont chargées à l'ouverture du live." => "Shows emotes from the 7TV, BetterTTV and FrankerFaceZ extensions (global and channel-specific). They are loaded when the stream opens.",
        "Anime les émotes qui le sont (Twitch et extensions). Utilise un peu plus le processeur quand le chat en affiche." => "Animates emotes that are animated (Twitch and extensions). Uses a little more CPU while the chat shows them.",
        "Affiche les badges (abonné, modérateur, VIP…) devant les pseudos." => "Shows badges (subscriber, moderator, VIP…) before user names.",
        // Image : netteté, agrandissement
        "Netteté de l'image" => "Picture sharpness",
        "Agrandissement de haute qualité" => "High-quality upscaling",
        "Légère" => "Light",
        "Moyenne" => "Medium",
        "Forte" => "Strong",
        "Image plus fine en 480p et 720p" => "Finer picture at 480p and 720p",
        "Renforce les contours de l'image (calculé par la carte graphique). Utile sur un flux flou ; trop fort, l'image paraît granuleuse." => "Sharpens the edges of the picture (done by the graphics card). Useful on a blurry stream; too strong, the picture looks grainy.",
        "Utilise un filtre d'agrandissement plus fin quand la vidéo est plus petite que la fenêtre (480p, 720p). Demande davantage à la carte graphique." => "Uses a finer upscaling filter when the video is smaller than the window (480p, 720p). Asks more of the graphics card.",
        // Réglages : onglets et cartes
        "Compte" => "Account",
        "Qualité et flux" => "Quality and stream",
        "Audio" => "Audio",
        "Lecteur et comportement" => "Player and behavior",
        "Affichage et lisibilité" => "Display and readability",
        "Filtrage et alertes" => "Filtering and alerts",
        "Notifications" => "Notifications",
        "Avancé et Système" => "Advanced and System",
        "Stockage et configuration" => "Storage and configuration",
        "Émotes et badges" => "Emotes and badges",
        "1,5 s" => "1.5 s",
        "2,5 s" => "2.5 s",
        "5 s" => "5 s",
        "10 s" => "10 s",
        "Mo" => "MB",
        "Ko" => "KB",
        "Rechercher un réglage" => "Search settings",
        "Résultats de la recherche" => "Search results",
        "Aucun réglage trouvé." => "No setting found.",
        "Mini-lecteur" => "Mini player",
        "Garder le live dans un coin quand on quitte la page" => "Keep the stream in a corner when leaving the page",
        "Accueil et barre latérale" => "Home and sidebar",
        "Actualisation" => "Refresh rate",
        "Manuelle" => "Manual",
        "Actualiser" => "Refresh",
        "Aperçus des lives" => "Stream previews",
        "Images du direct sur les cartes" => "Images of the stream on the cards",
        "Chaînes suivies sur Twitch" => "Followed Twitch channels",
        "Dans la barre latérale, sur l'accueil et dans les recommandations" => "In the sidebar, on Home and in recommendations",
        "Se souvenir du jeu choisi" => "Remember the chosen game",
        "Clic sur une carte" => "Click on a card",
        "Ouvrir" => "Open",
        "Taille du texte" => "Text size",
        "Masquer les bots" => "Hide bots",
        "Horodatage des messages" => "Message timestamps",
        "Mots surlignés" => "Highlighted words",
        "mot, pseudo… (séparés par des virgules)" => "word, name… (comma-separated)",
        "Recommandations" => "Recommendations",
        "Recommandations de chaînes" => "Channel recommendations",
        "Proposer des chaînes quand un live est hors ligne ou terminé" => "Suggest channels when a stream is offline or has ended",
        "Nombre de recommandations" => "Number of recommendations",
        "Captures d'écran" => "Screenshots",
        "Dossier d'enregistrement" => "Save folder",
        "Parcourir…" => "Browse…",
        "Ouvrir le dossier" => "Open folder",
        "Dossier où la touche S enregistre les captures d'écran. Par défaut : le dossier « Velka » de vos Images. Le dossier choisi doit accepter l'écriture ; s'il disparaît (disque débranché, dossier supprimé), l'application revient au dossier par défaut. Le changement s'applique à la prochaine capture." => "Folder where the S key saves screenshots. Default: the “Velka” folder in your Pictures. The chosen folder must be writable; if it disappears (drive unplugged, folder deleted), the app goes back to the default folder. The change applies to the next screenshot.",
        "Le dossier des captures n'est plus disponible : retour au dossier par défaut." => "The screenshot folder is no longer available: back to the default folder.",
        "Ce dossier n'accepte pas l'écriture : choisissez-en un autre." => "This folder is not writable: choose another one.",
        "Périphérique de sortie" => "Output device",
        "Périphérique par défaut du système" => "System default device",
        "Choisit le casque ou les enceintes pour le son des lives, sans changer le son de Windows. « Périphérique par défaut du système » suit le choix de Windows. Le changement s'applique tout de suite. Si le périphérique choisi disparaît (casque débranché), l'application revient au choix par défaut." => "Picks the headphones or speakers for stream sound, without changing Windows sound. “System default device” follows the Windows choice. The change applies immediately. If the chosen device disappears (headphones unplugged), the app goes back to the default choice.",
        "Le périphérique audio choisi n'est plus disponible : retour au périphérique par défaut." => "The chosen audio device is no longer available: back to the default device.",
        "Décodage vidéo matériel (GPU)" => "Hardware video decoding (GPU)",
        "Utile si la vidéo saccade ou si le processeur chauffe. « Automatique » : réglage d'origine de l'application. « Activé » : la carte graphique décode la vidéo, avec retour automatique au décodage normal si elle n'y arrive pas. « Désactivé » : décodage normal par le processeur. Le changement s'applique tout de suite : le live en cours est relancé." => "Helps if the video stutters or the processor runs hot. “Automatic”: the app's original setting. “On”: the graphics card decodes the video, with automatic fallback to normal decoding if it fails. “Off”: normal decoding by the processor. The change applies immediately: the current stream is restarted.",
        "Mouvement et lisibilité" => "Motion and readability",
        "Navigation et souris" => "Navigation and mouse",
        "Vérification des mises à jour" => "Update check",
        "Nouvelle version disponible :" => "New version available:",
        "Mettre à jour" => "Update",
        "Téléchargement de la mise à jour…" => "Downloading the update…",
        "Mise à jour impossible :" => "Update failed:",
        "Boutons Précédent / Suivant de la souris" => "Mouse Back / Forward buttons",
        "Main sur les éléments cliquables" => "Hand cursor on clickable items",
        "Animations" => "Animations",
        "Raccourcis clavier" => "Keyboard shortcuts",
        "Appuyez sur une touche…" => "Press a key…",
        "Rétablir les raccourcis" => "Reset shortcuts",
        "Aucun" => "None",
        "Perso" => "Custom",
        "Durée personnalisée" => "Custom duration",
        "Ajuster uniquement la taille du texte du chat" => "Adjust only the chat text size",
        "Ajuster la taille globale de l'interface" => "Adjust the overall interface size",
        "Options du lecteur" => "Player options",
        "Ouvrir le dossier de configuration" => "Open the settings folder",
        "Historique des chaînes" => "Channel history",
        "Effacer l'historique" => "Clear history",
        "Historique effacé." => "History cleared.",
        "Connectez-vous à Twitch pour activer" => "Sign in to Twitch to enable",
        "Rechercher des mises à jour" => "Check for updates",
        "Vous utilisez la dernière version." => "You are using the latest version.",
        "Mise à jour {version} disponible" => "Update {version} available",
        "Impossible de se connecter. Vérifiez votre connexion internet." => "Could not connect. Check your internet connection.",
        "La recherche de mise à jour a échoué." => "The update check failed.",
        "Réduire dans la zone de notification à la fermeture" => "Minimize to the notification area on close",
        "L'application reste active en fond pour les notifications" => "The app keeps running in the background for notifications",
        "La croix de fermeture cache la fenêtre dans la zone de notification (près de l'horloge) au lieu de quitter ; le live en cours est arrêté. Clic gauche sur l'icône : rouvrir. Clic droit : Ouvrir ou Quitter. Pour être prévenu quand un favori passe en direct, activez aussi « Notifications Windows »." => "The close button hides the window in the notification area (next to the clock) instead of quitting; the current stream is stopped. Left-click the icon to reopen it, right-click for Open or Quit. To be told when a favorite goes live, also turn on \"Windows notifications\".",
        "Ouvrir Velka" => "Open Velka",
        "Quitter" => "Quit",
        "Velka reste actif dans la zone de notification. Clic droit sur l'icône pour quitter." => "Velka is still running in the notification area. Right-click the icon to quit.",
        "Effacer un raccourci" => "Clear shortcut",
        "Raccourcis non modifiables" => "Fixed shortcuts",
        "Quitter le plein écran, le PiP ou le live" => "Leave fullscreen, PiP or the stream",
        "Rechercher une chaîne" => "Search for a channel",
        "Zoom de l'interface" => "Interface zoom",
        "Page précédente / suivante" => "Previous / next page",
        "Pause / lecture" => "Pause / play",
        "Volume +" => "Volume +",
        "Volume -" => "Volume -",
        "Afficher / masquer le chat" => "Show / hide chat",
        "Image dans l'image" => "Picture in picture",
        "Système" => "System",
        "Démarrer avec Windows" => "Start with Windows",
        "Démarrer avec macOS" => "Start with macOS",
        "Démarrer avec Linux" => "Start with Linux",
        "Ouvre l'application à l'ouverture de session" => "Opens the app when you sign in",
        "Cache des images" => "Image cache",
        "Vider" => "Clear",
        "Espace" => "Space",
        "Flèche haut" => "Up arrow",
        "Flèche bas" => "Down arrow",
        "Flèche gauche" => "Left arrow",
        "Flèche droite" => "Right arrow",
        "Entrée" => "Enter",
        "Aucun live pour ce jeu en ce moment." => "No streams for this game right now.",
        "Chaînes recommandées" => "Recommended channels",
        "Replier le chat" => "Collapse chat",
        "Changer le côté du chat" => "Move chat to the other side",
        "Afficher le chat" => "Show chat",
        "Suivre le son" => "Follow sound",
        "Plus d'actions" => "More actions",
        "Ajouter aux favoris" => "Add to favorites",
        "Revenez plus tard, ou regardez une autre chaîne en direct." => "Come back later, or watch another live channel.",
        "Répondre" => "Reply",
        "Réponse à" => "Replying to",
        "Annuler la réponse" => "Cancel reply",
        "Ajouté aux favoris" => "Added to favorites",
        "Se déconnecter" => "Sign out",
        "Se connecter" => "Sign in",
        "Une page Twitch s'est ouverte. Vérifiez ce code, puis cliquez sur « Autoriser » :" => {
            "A Twitch page has opened. Check this code, then click “Authorize”:"
        }
        "En attente de votre accord sur Twitch…" => "Waiting for your approval on Twitch…",
        "Rouvrir la page Twitch" => "Reopen the Twitch page",
        "Connexion à Twitch…" => "Connecting to Twitch…",
        "Connectez-vous pour écrire dans le chat." => "Sign in to write in chat.",
        "Se connecter avec Twitch" => "Sign in with Twitch",
        "La connexion Twitch n'est pas disponible dans cette version." => "Twitch sign-in is not available in this version.",
        "Connexion refusée sur Twitch." => "Sign-in refused on Twitch.",
        "Le code a expiré, recommencez." => "The code expired, please try again.",
        "Twitch a refusé la connexion." => "Twitch refused the sign-in.",
        "Impossible de joindre Twitch. Vérifiez votre connexion." => "Can't reach Twitch. Check your connection.",
        "Twitch a refusé la demande de connexion." => "Twitch refused the sign-in request.",
        "Composants externes" => "External components",
        "Non installé" => "Not installed",
        "Prêt" => "Ready",
        "Installer" => "Install",
        "Utilisée en ce moment : redémarrez l'application pour la mettre à jour." => {
            "In use right now: restart the app to update it."
        }
        "Chemins personnalisés (facultatif)" => "Custom paths (optional)",
        "Journaux et diagnostic" => "Logs and diagnostics",
        "Volume" => "Volume",
        "Molette de la souris sur la vidéo = volume" => "Mouse wheel on the video = volume",
        "Clic sur la vidéo = pause" => "Click on the video = pause",
        "Volume stable" => "Stable volume",
        "Limite les écarts de volume entre les chaînes" => "Limits volume differences between channels",
        "Vitesse de défilement" => "Scroll speed",
        "Résultats" => "Results",
        "Zone de réinitialisation" => "Reset zone",
        "Réinitialiser" => "Reset",
        "Désinstaller" => "Uninstall",
        "Oui, réinitialiser" => "Yes, reset",
        "Oui, désinstaller" => "Yes, uninstall",
        "Réinitialiser remet les réglages, les favoris et l'historique à zéro. Les outils restent installés." => {
            "Reset clears your settings, favorites and history. The tools stay installed."
        }
        "Désinstaller supprime les outils, les réglages, l'historique et le cache, puis ferme l'application." => {
            "Uninstall deletes the tools, settings, history and cache, then closes the app."
        }
        "Tout remettre à zéro ? Réglages, favoris et historique seront perdus." => {
            "Reset everything? Settings, favorites and history will be lost."
        }
        "Tout supprimer ? Outils, réglages, historique et cache seront effacés définitivement." => {
            "Delete everything? Tools, settings, history and cache will be permanently erased."
        }
        "Ouvrir le dossier du journal" => "Open the log folder",
        "Rapport de la dernière fermeture inattendue, sans donnée personnelle. Rien n'est envoyé automatiquement." => "Report from the last unexpected shutdown, with no personal data. Nothing is sent automatically.",
        "Copier le rapport de plantage" => "Copy the crash report",
        "Rapport copié." => "Report copied.",
        "Copier le diagnostic" => "Copy diagnostics",
        "Diagnostic copié." => "Diagnostics copied.",
        "Adresse copiée." => "Address copied.",
        "Velka n'a pas pu ouvrir sa fenêtre : la carte graphique ou son pilote ne prend pas en charge OpenGL 3.0. Mettez à jour le pilote de la carte graphique, puis relancez Velka. Sur un bureau à distance ou une machine virtuelle, l'affichage peut ne pas être pris en charge." => "Velka could not open its window: the graphics card or its driver does not support OpenGL 3.0. Update the graphics card driver, then restart Velka. On a remote desktop or a virtual machine, display may not be supported.",
        "La carte graphique n'annonce pas OpenGL 3.0 : la vidéo peut rester noire. Mettez à jour le pilote de la carte graphique. Sur un bureau à distance ou une machine virtuelle, l'affichage peut ne pas être pris en charge." => "The graphics card does not report OpenGL 3.0: video may stay black. Update the graphics card driver. On a remote desktop or a virtual machine, display may not be supported.",
        // Chat
        "Connexion au chat…" => "Connecting to chat…",
        "Reconnexion du chat" => "Reconnecting chat",
        "Envoyer un message" => "Send a message",
        "Chat réservé aux followers" => "Followers-only chat",
        "Revenir en bas" => "Back to bottom",
        "En attente de messages…" => "Waiting for messages…",
        "Affiche d'abord les lives qui ont le plus de spectateurs." => "Shows the streams with the most viewers first.",
        "Affiche d'abord les lives qui ont le moins de spectateurs." => "Shows the streams with the fewest viewers first.",
        "Confirmer la déconnexion" => "Confirm sign out",
        "Ce jeton n'a pas le droit d'écrire dans le chat (chat:edit)." => {
            "This token isn't allowed to write in chat (chat:edit)."
        }
        "Réponse de Twitch inattendue pour ce jeton." => "Unexpected response from Twitch for this token.",
        "Jeton refusé par Twitch (expiré ou invalide)." => "Token rejected by Twitch (expired or invalid).",
        "Connexion refusée avec ce jeton." => "Connection refused with this token.",
        // Premier lancement
        "Bienvenue dans Velka" => "Welcome to Velka",
        "Ils sont installés dans votre dossier utilisateur, sans droits administrateur." => {
            "They are installed in your user folder, without administrator rights."
        }
        "Tout installer" => "Install all",
        "Installation en cours…" => "Installing…",
        // Flux et erreurs
        "La chaîne est hors ligne." => "The channel is offline.",
        "Pas de connexion à Twitch. Vérifiez votre réseau." => "Can't reach Twitch. Check your network.",
        "Pas de connexion Internet." => "No Internet connection.",
        "La connexion Internet s'est coupée." => "The Internet connection was lost.",
        "Licences des composants" => "Component licenses",
        "Le lecteur vidéo utilise libmpv (mpv) et FFmpeg, sous licence LGPL version 2.1 ou ultérieure. Vous pouvez remplacer libmpv par votre propre version dans {section}." => "The video player uses libmpv (mpv) and FFmpeg, licensed under the LGPL version 2.1 or later. You can replace libmpv with your own build in {section}.",
        "Code source et compilation" => "Source code and build scripts",
        "Le flux met trop de temps à démarrer." => "The stream is taking too long to start.",
        "Le flux s'est interrompu :" => "The stream was interrupted:",
        "arrêt inattendu" => "unexpected stop",
        "Impossible de lancer Streamlink :" => "Couldn't start Streamlink:",
        "Préparation…" => "Preparing…",
        "libmpv est introuvable. Réinstallez les outils depuis les réglages." => {
            "libmpv not found. Reinstall the tools from Settings."
        }
        "Le rendu OpenGL n'est pas disponible." => "OpenGL rendering is not available.",
        "Streamlink est introuvable. Réinstallez les outils depuis les réglages." => {
            "Streamlink not found. Reinstall the tools from Settings."
        }
        // Outils
        "Impossible de joindre GitHub :" => "Couldn't reach GitHub:",
        "Réponse GitHub illisible :" => "Unreadable GitHub response:",
        "Versions des composants non validées par l'éditeur." => "Component versions not approved by the publisher.",
        "Archive validée introuvable sur GitHub." => "Approved archive not found on GitHub.",
        "Adresse de téléchargement inattendue." => "Unexpected download address.",
        "Empreinte du fichier téléchargé incorrecte." => "Downloaded file checksum doesn't match.",
        "Téléchargement impossible :" => "Download failed:",
        "Écriture impossible :" => "Write failed:",
        // Erreurs de mise à jour de l'application et du lecteur
        "Téléchargement refusé par le serveur." => "Download refused by the server.",
        "Fichier reçu invalide (taille ou empreinte différente)." => "Received file is invalid (size or checksum doesn't match).",
        "Serveur injoignable :" => "Server unreachable:",
        "Remplacement impossible :" => "Replacement failed:",
        "Relance impossible :" => "Restart failed:",
        "Impossible de charger libmpv :" => "Couldn't load libmpv:",
        "Fonction libmpv manquante :" => "Missing libmpv function:",
        "Le lecteur n'a pas pu démarrer." => "The player couldn't start.",
        "Initialisation du lecteur impossible :" => "Player initialization failed:",
        "Rendu vidéo impossible :" => "Video rendering failed:",
        "Option du lecteur refusée :" => "Player option refused:",
        "Propriété du lecteur refusée :" => "Player property refused:",
        "Commande du lecteur refusée :" => "Player command refused:",
        "Téléchargement interrompu :" => "Download interrupted:",
        "Le fichier téléchargé est vide." => "The downloaded file is empty.",
        "Recherche de la dernière version…" => "Looking for the latest version…",
        "Dossier inaccessible :" => "Folder not accessible:",
        "Téléchargement…" => "Downloading…",
        "Extraction…" => "Extracting…",
        "Extraction impossible :" => "Extraction failed:",
        "Archive invalide :" => "Invalid archive:",
        "streamlink.exe introuvable dans l'archive." => "streamlink.exe not found in the archive.",
        "Structure d'archive inattendue." => "Unexpected archive layout.",
        "libmpv-2.dll introuvable dans l'archive." => "libmpv-2.dll not found in the archive.",
        "Installation impossible :" => "Installation failed:",
        "Fichier installé introuvable ou vide." => "Installed file missing or empty.",
        "Installé" => "Installed",
        // Projet libre (À propos, accueil, enregistrement des jetons)
        "Lecteur Twitch léger avec multistream, chat et notifications." => "Lightweight Twitch player with multistream, chat and notifications.",
        "Quelques composants sont nécessaires pour lire les lives Twitch." => "A few components are needed to play Twitch streams.",
        "Logiciel libre sous licence GPL-3.0 ou ultérieure." => "Free software licensed under GPL-3.0 or later.",
        "Application non affiliée à Twitch." => "Not affiliated with Twitch.",
        "Code source sur GitHub" => "Source code on GitHub",
        "Soutenir le projet" => "Support the project",
        "Signaler un bug" => "Report a bug",
        "La connexion Twitch n'a pas pu être enregistrée de façon sécurisée (trousseau du système indisponible) : elle sera perdue à la fermeture de Velka." => "Your Twitch sign-in could not be saved securely (system keychain unavailable): it will be lost when Velka closes.",
        // Rappel de soutien
        "Velka est gratuit et le restera. Si l'application vous plaît, un petit don aide à la faire vivre." => "Velka is free and will stay free. If you like the app, a small donation helps keep it going.",
        "Plus tard" => "Later",
        "Lueur du lecteur" => "Player glow",
        "Aucune" => "None",
        "Statique" => "Static",
        "Vidéo" => "Video",
        // Multistream « Remplir la fenêtre »
        "Message non envoyé : mode lent, vous pourrez écrire dans {n} s." => "Message not sent: slow mode, you can write again in {n} s.",
        "Message non envoyé : mode lent, attendez avant d'écrire à nouveau." => "Message not sent: slow mode, wait before writing again.",
        "Message non envoyé : identique à votre message précédent." => "Message not sent: identical to your previous message.",
        "Message non envoyé : ce chat refuse les messages déjà écrits par quelqu'un." => "Message not sent: this chat refuses messages someone has already written.",
        "Message non envoyé : chat réservé aux abonnés." => "Message not sent: subscribers-only chat.",
        "Message non envoyé : chat réservé aux emotes." => "Message not sent: emote-only chat.",
        "Message non envoyé : chat réservé aux followers." => "Message not sent: followers-only chat.",
        "Message non envoyé : vous êtes exclu temporairement de ce chat." => "Message not sent: you are timed out from this chat.",
        "Message non envoyé : vous êtes banni de ce chat." => "Message not sent: you are banned from this chat.",
        "Message non envoyé : trop de messages, patientez un peu." => "Message not sent: too many messages, wait a moment.",
        "Message non envoyé : ce chat demande un compte vérifié (téléphone ou e-mail)." => "Message not sent: this chat requires a verified account (phone or email).",
        "Message non envoyé : retenu par la modération automatique." => "Message not sent: held by automatic moderation.",
        "Message non envoyé : refusé par Twitch." => "Message not sent: refused by Twitch.",
        "Message épinglé" => "Pinned message",
        "Épinglé par {nom}" => "Pinned by {nom}",
        "Afficher le message épinglé" => "Show the pinned message",
        "Replier le message épinglé" => "Collapse the pinned message",
        "Lire le message épinglé en entier" => "Read the full pinned message",
        "Message supprimé par la modération" => "Message deleted by moderation",
        "Mode lent : un message toutes les {n} s" => "Slow mode: one message every {n} s",
        "Chat réservé aux emotes" => "Emote-only chat",
        "Chat réservé aux abonnés" => "Subscribers-only chat",
        "Abonnements et raids dans le chat" => "Subs and raids in chat",
        "Affiche dans le chat les abonnements, les abonnements offerts, les raids et les annonces des modérateurs." => "Shows subscriptions, gifted subs, raids and moderator announcements in chat.",
        "Ouvrir ce lien ?" => "Open this link?",
        "Ce lien mène hors de Twitch, vers :" => "This link leads outside Twitch, to:",
        "Populaires en ce moment" => "Popular right now",
        "Installer ({taille})" => "Install ({taille})",
        "Détails" => "Details",
        "Se connecter pour écrire" => "Sign in to chat",
        "Dernières VOD" => "Latest VODs",
        "Pseudos ignorés" => "Ignored users",
        "pseudo, pseudo… (séparés par des virgules)" => "user, user… (comma separated)",
        "Les messages de ces comptes ne s'affichent plus dans le chat de Velka. Ils ne sont pas bloqués sur Twitch." => "Messages from these accounts no longer appear in Velka's chat. They are not blocked on Twitch.",
        "Ouvrir sa chaîne" => "Open their channel",
        "Copier le pseudo" => "Copy username",
        "Ignorer ce pseudo" => "Ignore this user",
        "Emotes" => "Emotes",
        "Vitesse" => "Speed",
        "Vitesse des VOD" => "VOD speed",
        "Vitesse de lecture des VOD et des clips, gardée d'une vidéo à l'autre. Le live est toujours lu à vitesse normale." => "Playback speed of VODs and clips, kept from one video to the next. Live streams always play at normal speed.",
        "Tout" => "All",
        "24 h" => "24 h",
        "7 jours" => "7 days",
        "30 jours" => "30 days",
        "Temps fort" => "Highlight",
        "Vidéo importée" => "Upload",
        "Afficher plus" => "Show more",
        "Aucun clip sur cette chaîne pour cette période." => "No clips on this channel for this period.",
        "Chat rejoué" => "Chat replay",
        "Parcourir" => "Browse",
        "Catégories" => "Categories",
        "Ma langue" => "My language",
        "Toutes les langues" => "All languages",
        "Impossible de charger les lives de cette catégorie." => "Couldn't load the streams in this category.",
        "Aucun live dans cette catégorie pour cette langue." => "No streams in this category for this language.",
        "Impossible de charger les catégories." => "Couldn't load the categories.",
        "Me prévenir quand elle passe en direct" => "Notify me when they go live",
        "Vos chaînes en direct" => "Your live channels",
        "Choisissez jusqu'à {n} lives." => "Choose up to {n} streams.",
        "Ajouter ({n})" => "Add ({n})",
        "Annonce" => "Announcement",
        "son activé" => "sound on",
        "Planning" => "Schedule",
        "Ajoutez des favoris ou connectez votre compte Twitch pour voir le planning de vos chaînes." => "Add favorites or connect your Twitch account to see your channels' schedule.",
        "Impossible de charger le planning." => "Couldn't load the schedule.",
        "Aucun live prévu cette semaine par vos chaînes." => "None of your channels has a stream scheduled this week.",
        "Demain" => "Tomorrow",
        "Lundi" => "Monday",
        "Mardi" => "Tuesday",
        "Mercredi" => "Wednesday",
        "Jeudi" => "Thursday",
        "Vendredi" => "Friday",
        "Samedi" => "Saturday",
        "Dimanche" => "Sunday",
        "Groupes" => "Groups",
        "Retirer le groupe" => "Remove group",
        "Nom du groupe" => "Group name",
        "Enregistrer" => "Save",
        "Enregistrer ce groupe" => "Save this group",
        "Groupe {n}" => "Group {n}",
        "{de} part en raid chez {vers} avec {n} spectateurs." => "{de} is raiding {vers} with {n} viewers.",
        "Raid vers {nom}" => "Raid to {nom}",
        "Suivre le raid" => "Join the raid",
        "Vérifie au démarrage, puis toutes les 6 heures, si une nouvelle version est disponible. Velka ne s'installe jamais sans votre clic ; Streamlink, qui ouvre les lives, se met à jour tout seul." => "Checks for a new version at startup, then every 6 hours. Velka is never installed without your click; Streamlink, which opens the streams, updates itself.",
        "Rediffusion" => "Past broadcast",
        "Clip" => "Clip",
        "La plus regardée" => "Most watched",
        "Voir les lives" => "See streams",
        "Les plus regardées ensuite" => "Next most watched",
        "Toutes les catégories" => "All categories",
        "Autres lives" => "Other streams",
        "Toutes" => "All",
        "Précédent" => "Previous",
        "Ajouter au Multistream" => "Add to Multistream",
        "Connexion perdue. Reprise…" => "Connection lost. Reconnecting…",
        "Son rétabli" => "Sound on",
        "Tapez le nom d'une chaîne." => "Type a channel name.",
        "Recherche…" => "Searching…",
        "{nom} retiré des favoris" => "{nom} removed from favorites",
        "{nom} retiré" => "{nom} removed",
        "{nom} arrêté" => "{nom} stopped",
        "Nouvel essai…" => "Trying again…",
        "Volume général" => "Overall volume",
        "Volume de ce live" => "This stream's volume",
        "Prochain live dans {durée}" => "Next stream in {durée}",
        "Prochain live" => "Next stream",
        "{n} lives" => "{n} streams",
        "{n} live" => "{n} stream",
        "Me prévenir" => "Notify me",
        "Notification activée" => "Notification on",
        "janvier" => "January",
        "février" => "February",
        "mars" => "March",
        "avril" => "April",
        "mai" => "May",
        "juin" => "June",
        "juillet" => "July",
        "août" => "August",
        "septembre" => "September",
        "octobre" => "October",
        "novembre" => "November",
        "décembre" => "December",
        "Lun." => "Mon",
        "Mar." => "Tue",
        "Mer." => "Wed",
        "Jeu." => "Thu",
        "Ven." => "Fri",
        "Sam." => "Sat",
        "Dim." => "Sun",
        "{jour} {mois}" => "{mois} {jour}",
        "{semaine} {jour} {mois}" => "{semaine}, {mois} {jour}",
        "{semaine} {jour}" => "{semaine} {jour}",
        "{de} part en raid chez {vers} avec {n} spectateur." => "{de} is raiding {vers} with {n} viewer.",
        "Cette semaine" => "This week",
        "Avant" => "Earlier",
        "Les plus vus" => "Most viewed",
        "Il reste {durée}" => "{durée} left",
        "Reprendre" => "Resume",
        "Revenir" => "Go back",
        "En lecture" => "Now playing",
        "Réservée aux abonnés de la chaîne" => "For channel subscribers only",
        "Entrée pour voir ses vidéos" => "Press Enter to see their videos",
        "Vos réglages n'ont pas pu être lus : vos changements ne seront pas enregistrés. Fermez Velka, puis rouvrez-le." => "Your settings could not be read, so your changes will not be saved. Close Velka, then open it again.",
        "Prévient quand un favori, ou une chaîne dont la cloche est activée, passe en direct" => "Notifies you when a favorite, or a channel with its bell turned on, goes live",
        "Velka doit rester ouvert, il peut être réduit. Les chaînes sont vérifiées toutes les minutes, même pendant un live : cela utilise un peu plus d'internet et de mémoire." => "Velka must stay open, but it can be minimized. Channels are checked every minute, even while you watch a stream: this uses a bit more internet and memory.",
        "Essayez un autre mot, comme « son » ou « chat »." => "Try another word, such as “volume” or “chat”.",
        "À l'essai" => "On trial",
        "Effacer la recherche" => "Clear search",
        "Fichier introuvable." => "File not found.",
        "La version de Velka est utilisée à la place." => "Velka's own version is used instead.",
        "Cette touche sert déjà à se déplacer dans Velka." => "This key is already used to move around Velka.",
        "{h} h {m} min" => "{h} h {m} min",
        "{m} min" => "{m} min",
        "{h} h" => "{h} h",
        "{h} h {m}" => "{h} h {m}",
        "{n} s" => "{n} s",
        "Connexion impossible" => "Can't connect",
        "Vérifiez votre connexion. Ce qui est déjà installé est gardé." => "Check your connection. What's already installed is kept.",
        "Installation impossible" => "Installation failed",
        "C'est prêt" => "All set",
        "Velka s'ouvre." => "Velka is opening.",
        "Accès aux lives" => "Stream access",
        "Lecteur vidéo" => "Video player",
        "À installer" => "To install",
        "Un composant n'est plus disponible au téléchargement. Installez la dernière version de Velka." => "A component is no longer available to download. Install the latest version of Velka.",
        "Le lecteur ne répond pas. Le son de l'ordinateur est peut-être bloqué : redémarrez l'ordinateur, puis réessayez." => "The player is not responding. Your computer's sound may be stuck: restart the computer, then try again.",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traduction_et_repli() {
        // On teste la table directement : la langue courante est partagée entre les tests.
        assert_eq!(english("Accueil"), Some("Home"));
        assert_eq!(english("Texte sans traduction"), None);
        assert_eq!(LANGUAGES[0].code, "fr");
        assert_eq!(LANGUAGES[1].code, "en");
    }

    /// Textes passés à `tr` qui n'ont volontairement pas de traduction (identiques en anglais).
    const SANS_TRADUCTION: &[&str] = &[];

    /// Lit une chaîne Rust littérale qui commence juste après le guillemet ouvrant.
    fn literal(s: &str) -> Option<String> {
        let mut out = String::new();
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    '\n' => {
                        // Continuation de ligne : les espaces du début de la ligne suivante sont ignorés.
                        let rest = chars.as_str().trim_start();
                        chars = rest.chars();
                    }
                    other => out.push(other),
                },
                c => out.push(c),
            }
        }
        None
    }

    /// Tous les `tr("…")` littéraux d'un fichier source.
    fn tr_calls(src: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut rest = src;
        while let Some(i) = rest.find("tr(") {
            let before = rest[..i].chars().next_back();
            let after = &rest[i + 3..];
            rest = after;
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            if let Some(body) = after.trim_start().strip_prefix('"') {
                if let Some(text) = literal(body) {
                    found.push(text);
                }
            }
        }
        found
    }

    fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                rust_files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    #[test]
    fn extraction_des_textes() {
        let src = "a(tr(\"Un\")); attr(\"Non\"); crate::i18n::tr(\n  \"Deux \\\"x\\\"\");";
        assert_eq!(
            tr_calls(src),
            vec!["Un".to_string(), "Deux \"x\"".to_string()]
        );
    }

    /// Clés françaises de la table anglaise (lues dans ce fichier source).
    fn english_keys() -> Vec<String> {
        let src = include_str!("i18n.rs");
        let body = src
            .split("pub(crate) fn english")
            .nth(1)
            .unwrap()
            .split("_ => return None")
            .next()
            .unwrap();
        body.lines()
            // Entrées sur une ligne (`"fr" => "en",`) et entrées dont l'anglais est sur la ligne suivante (`"fr" => {`).
            .filter(|l| l.contains("\" => \"") || l.trim_end().ends_with("\" => {"))
            .filter_map(|l| literal(l.trim_start().strip_prefix('"')?))
            .collect()
    }

    /// Chaque fichier de langue traduit tous les textes de la table anglaise, sans clé inconnue ni traduction vide.
    #[test]
    fn chaque_langue_est_complete() {
        let keys = english_keys();
        assert!(keys.len() > 300, "{} clés", keys.len());
        let mut errors = Vec::new();
        for (i, l) in LANGUAGES.iter().enumerate().skip(2) {
            let t = table(i).unwrap();
            for k in &keys {
                if !t.contains_key(k.as_str()) {
                    errors.push(format!("{} : manque « {k} »", l.code));
                }
            }
            for k in t.keys() {
                if english(k).is_none() {
                    errors.push(format!("{} : clé inconnue « {k} »", l.code));
                }
            }
            let lines = l
                .table_text()
                .unwrap()
                .lines()
                .filter(|x| !x.is_empty())
                .count();
            if lines != t.len() {
                errors.push(format!(
                    "{} : {} lignes pour {} traductions (doublon ou ligne vide)",
                    l.code,
                    lines,
                    t.len()
                ));
            }
        }
        assert!(
            errors.is_empty(),
            "{} problème(s) :
{}",
            errors.len(),
            errors.iter().take(40).cloned().collect::<Vec<_>>().join(
                "
"
            )
        );
    }

    /// Une traduction garde les mêmes mots à remplacer (« {n} », « {durée} ») que le texte français.
    #[test]
    fn mots_a_remplacer_gardes() {
        let marques = |s: &str| {
            let mut v: Vec<String> = s
                .split('{')
                .skip(1)
                .filter_map(|x| x.split('}').next().map(str::to_owned))
                .collect();
            v.sort();
            v
        };
        for (i, l) in LANGUAGES.iter().enumerate().skip(2) {
            for (fr, t) in table(i).unwrap() {
                assert_eq!(marques(fr), marques(t), "{} : {fr}", l.code);
            }
        }
        for fr in english_keys() {
            assert_eq!(marques(&fr), marques(english(&fr).unwrap()), "en : {fr}");
        }
    }

    #[test]
    fn langue_du_systeme() {
        assert_eq!(index_for_locale("es-ES"), Some(2));
        assert_eq!(index_for_locale("pt-PT"), Some(3));
        assert_eq!(index_for_locale("zh-Hant-TW"), Some(14));
        assert_eq!(index_for_locale("zh-CN"), Some(13));
        assert_eq!(index_for_locale("nn-NO"), Some(22));
        assert_eq!(index_for_locale("ar-SA"), None);
        assert_eq!(LANGUAGES.iter().filter(|l| l.cjk.is_some()).count(), 4);
    }

    #[test]
    fn chaque_texte_a_sa_traduction() {
        let mut files = Vec::new();
        rust_files(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        let mut missing = Vec::new();
        for f in files.iter().filter(|f| !f.ends_with("i18n.rs")) {
            let src = std::fs::read_to_string(f).unwrap();
            for text in tr_calls(&src) {
                if english(&text).is_none() && !SANS_TRADUCTION.contains(&text.as_str()) {
                    missing.push(format!("{} : {text}", f.display()));
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(
            missing.is_empty(),
            "Textes sans traduction anglaise ({}) :\n{}",
            missing.len(),
            missing.join("\n")
        );
    }
}
