//! Réglages : sections, index de recherche (tolérant aux accents et classé), et petits utilitaires sans dessin
//! (durées, tailles, nom des touches, cache).
use crate::app::*;

/// Valeur de `sleep_timer` qui désigne la durée personnalisée (`sleep_custom_min`).
pub(in crate::app) const SLEEP_CUSTOM: u8 = 5;

/// Libellés du minuteur de veille, dans l'ordre des valeurs de `sleep_timer` (page Réglages et menu du lecteur).
pub(in crate::app) fn sleep_labels() -> [String; 6] {
    let tr = crate::i18n::tr;
    [
        tr("Désactivé").to_owned(),
        format_minutes(15),
        format_minutes(30),
        format_minutes(60),
        format_minutes(120),
        tr("Perso").to_owned(),
    ]
}

/// Durée en minutes écrite en minutes sous une heure, puis en heures (« 45 min », « 1 h 30 », « 2 h »).
pub(in crate::app) fn format_minutes(m: u32) -> String {
    use crate::i18n::{heures_et_minutes, tr};
    let (h, reste) = (u64::from(m / 60), u64::from(m % 60));
    if h == 0 {
        tr("{m} min").replace("{m}", &m.to_string())
    } else if reste == 0 {
        tr("{h} h").replace("{h}", &h.to_string())
    } else {
        heures_et_minutes(tr("{h} h {m}"), h, reste)
    }
}

/// Sections des Réglages (libellés français, traduits à l'affichage), dans l'ordre du menu : le numéro d'une section est
/// sa place dans cette liste. « Se déconnecter » est épinglé sous le menu. Dix sections, deux
/// niveaux au plus (une section, puis un groupe replié : la liste des langues dans « Général », les chemins
/// personnalisés dans « Avancé et Système »).
pub(in crate::app) const SETTINGS_TABS: [&str; 10] = [
    "Général",
    "Compte",
    "Apparence",
    "Lecture vidéo",
    "Chat",
    "Notifications",
    "Raccourcis clavier",
    "Accessibilité",
    "Avancé et Système",
    "À propos",
];

/// Section « Compte » (compte Twitch).
pub(in crate::app) const TAB_ACCOUNT: u8 = 1;

/// Section « Général » (langue, démarrage et fenêtre, accueil et barre latérale, recommandations).
pub(in crate::app) const TAB_GENERAL: u8 = 0;

/// Section « Apparence » (thème, couleur, mise à l'échelle).
pub(in crate::app) const TAB_APPEARANCE: u8 = 2;

/// Section « Lecture vidéo » (qualité et flux, audio, lecteur et comportement).
pub(in crate::app) const TAB_PLAYBACK: u8 = 3;

/// Section « Chat » (affichage, filtrage et alertes, émotes et badges).
pub(in crate::app) const TAB_CHAT: u8 = 4;

/// Section « Notifications » (notifications Windows et notification de test).
pub(in crate::app) const TAB_NOTIFICATIONS: u8 = 5;

/// Section « Raccourcis clavier » (liste modifiable, « Rétablir les raccourcis », encart des raccourcis fixes).
pub(in crate::app) const TAB_SHORTCUTS: u8 = 6;

/// Section « Accessibilité » (mouvement et lisibilité, navigation et souris).
pub(in crate::app) const TAB_ACCESSIBILITY: u8 = 7;

/// Section « Avancé et Système » (stockage et configuration, composants externes, journaux, zone de réinitialisation).
pub(in crate::app) const TAB_SYSTEM: u8 = 8;

/// Section « À propos » (version, mises à jour, aide), dernière du menu.
pub(in crate::app) const TAB_ABOUT: u8 = 9;

/// Index de la recherche des Réglages : libellé français (tel qu'affiché par la ligne) et onglet.
pub(in crate::app) const SEARCH_INDEX: &[(&str, u8)] = &[
    ("Qualité par défaut", TAB_PLAYBACK),
    ("Faible latence", TAB_PLAYBACK),
    ("Ouverture rapide des lives", TAB_PLAYBACK),
    ("Codecs avancés (jusqu'à 1440p)", TAB_PLAYBACK),
    ("Netteté de l'image", TAB_PLAYBACK),
    ("Agrandissement de haute qualité", TAB_PLAYBACK),
    ("Décodage vidéo matériel (GPU)", TAB_PLAYBACK),
    ("Vitesse des VOD", TAB_PLAYBACK),
    ("Volume stable", TAB_PLAYBACK),
    ("Dossier d'enregistrement", TAB_PLAYBACK),
    ("Périphérique de sortie", TAB_PLAYBACK),
    ("Démarrer en muet", TAB_PLAYBACK),
    ("Cumuler le son des lives en Multistream", TAB_PLAYBACK),
    ("Volume fixe au lancement", TAB_PLAYBACK),
    ("Volume au lancement", TAB_PLAYBACK),
    ("Volume maximum", TAB_PLAYBACK),
    ("Toujours au premier plan", TAB_PLAYBACK),
    ("Fenêtre PiP au format de la vidéo", TAB_PLAYBACK),
    ("Masquage des contrôles", TAB_PLAYBACK),
    ("Molette de la souris sur la vidéo = volume", TAB_PLAYBACK),
    ("Clic sur la vidéo = pause", TAB_PLAYBACK),
    ("Lueur du lecteur", TAB_PLAYBACK),
    ("Minuteur de veille", TAB_PLAYBACK),
    ("Durée personnalisée", TAB_PLAYBACK),
    ("Mini-lecteur", TAB_PLAYBACK),
    ("Taille du texte", TAB_CHAT),
    ("Masquer les bots", TAB_CHAT),
    ("Horodatage des messages", TAB_CHAT),
    ("Chat à gauche de la vidéo", TAB_CHAT),
    ("Chat en surimpression en plein écran", TAB_CHAT),
    ("Mots surlignés", TAB_CHAT),
    ("Pseudos ignorés", TAB_CHAT),
    ("Émotes 7TV, BTTV et FFZ", TAB_CHAT),
    ("Émotes animées", TAB_CHAT),
    ("Badges du chat", TAB_CHAT),
    ("Abonnements et raids dans le chat", TAB_CHAT),
    ("Actualisation", TAB_GENERAL),
    ("Aperçus des lives", TAB_GENERAL),
    ("Chaînes suivies sur Twitch", TAB_GENERAL),
    ("Chaînes dans la barre latérale", TAB_GENERAL),
    ("Chaînes sur l'accueil", TAB_GENERAL),
    ("Se souvenir du jeu choisi", TAB_GENERAL),
    ("Clic sur une carte", TAB_GENERAL),
    ("Historique des chaînes", TAB_GENERAL),
    ("Effacer l'historique", TAB_GENERAL),
    ("Recommandations de chaînes", TAB_GENERAL),
    ("Nombre de recommandations", TAB_GENERAL),
    ("Thème", TAB_APPEARANCE),
    ("Couleur", TAB_APPEARANCE),
    ("Taille de l'interface", TAB_APPEARANCE),
    ("Contraste élevé", TAB_ACCESSIBILITY),
    ("Focus clavier renforcé", TAB_ACCESSIBILITY),
    ("Langue", TAB_GENERAL),
    (
        "Boutons Précédent / Suivant de la souris",
        TAB_ACCESSIBILITY,
    ),
    ("Main sur les éléments cliquables", TAB_ACCESSIBILITY),
    ("Animations", TAB_ACCESSIBILITY),
    ("Vitesse de défilement", TAB_ACCESSIBILITY),
    ("Raccourcis clavier", TAB_SHORTCUTS),
    ("Pause / lecture", TAB_SHORTCUTS),
    ("Couper le son", TAB_SHORTCUTS),
    ("Volume +", TAB_SHORTCUTS),
    ("Volume -", TAB_SHORTCUTS),
    ("Plein écran", TAB_SHORTCUTS),
    ("Afficher / masquer le chat", TAB_SHORTCUTS),
    ("Image dans l'image", TAB_SHORTCUTS),
    ("Capture d'écran", TAB_SHORTCUTS),
    ("Infos techniques", TAB_SHORTCUTS),
    ("Quitter le plein écran, le PiP ou le live", TAB_SHORTCUTS),
    ("Rechercher une chaîne", TAB_SHORTCUTS),
    ("Zoom de l'interface", TAB_SHORTCUTS),
    ("Page précédente / suivante", TAB_SHORTCUTS),
    ("Effacer un raccourci", TAB_SHORTCUTS),
    ("Rétablir les raccourcis", TAB_SHORTCUTS),
    ("Compte Twitch", TAB_ACCOUNT),
    (crate::i18n::os::STARTUP, TAB_GENERAL),
    (
        "Réduire dans la zone de notification à la fermeture",
        TAB_GENERAL,
    ),
    ("Chaîne ouverte au démarrage", TAB_GENERAL),
    ("Version de l'application", TAB_ABOUT),
    ("Vérification des mises à jour", TAB_ABOUT),
    ("Rechercher des mises à jour", TAB_ABOUT),
    (crate::i18n::os::NOTIFY, TAB_NOTIFICATIONS),
    ("Envoyer une notification de test", TAB_NOTIFICATIONS),
    ("Cache des images", TAB_SYSTEM),
    ("Redémarrer l'application", TAB_SYSTEM),
    ("Composants externes", TAB_SYSTEM),
    ("Chemins personnalisés (facultatif)", TAB_SYSTEM),
    ("Journaux et diagnostic", TAB_SYSTEM),
    ("Ouvrir le dossier du journal", TAB_SYSTEM),
    ("Ouvrir le dossier de configuration", TAB_SYSTEM),
    ("Copier le diagnostic", TAB_SYSTEM),
    ("Copier le rapport de plantage", TAB_SYSTEM),
    ("Zone de réinitialisation", TAB_SYSTEM),
    ("Réinitialiser", TAB_SYSTEM),
    ("Désinstaller", TAB_SYSTEM),
    ("Revoir le didacticiel", TAB_ABOUT),
    ("Licences des composants", TAB_ABOUT),
    ("Soutenir le projet", TAB_ABOUT),
    ("Signaler un bug", TAB_ABOUT),
    ("Code source sur GitHub", TAB_ABOUT),
    ("Code source et compilation", TAB_ABOUT),
];

/// Phrase courte sous le nom d'un réglage, quand elle ne dépend de rien. Vide : aucune.
pub(in crate::app) fn phrase_de(label: &str) -> &'static str {
    match label {
        crate::i18n::os::STARTUP => {
            "Ouvre l'application à l'ouverture de session"
        }
        "Réduire dans la zone de notification à la fermeture" => {
            "L'application reste active en fond pour les notifications"
        }
        "Chaîne ouverte au démarrage" => {
            "Son live s'ouvre au lancement si elle est en direct. Sinon, l'accueil s'affiche normalement."
        }
        "Aperçus des lives" => {
            "Images du direct sur les cartes"
        }
        "Chaînes suivies sur Twitch" => {
            "Dans la barre latérale, sur l'accueil et dans les recommandations"
        }
        "Recommandations de chaînes" => {
            "Proposer des chaînes quand un live est hors ligne ou terminé"
        }
        "Taille de l'interface" => {
            "Ajuster uniquement la taille du texte du chat"
        }
        "Taille du texte" => {
            "Ajuster la taille globale de l'interface"
        }
        "Faible latence" => {
            "Désactiver pour un flux plus stable"
        }
        "Ouverture rapide des lives" => {
            "Jusqu'à 1,5 s de gagné au clic, pour 40 à 90 Mo de mémoire en plus."
        }
        "Codecs avancés (jusqu'à 1440p)" => {
            "H.265 et AV1, sur les chaînes qui les diffusent. Au prochain live."
        }
        "Agrandissement de haute qualité" => {
            "Image plus fine en 480p et 720p"
        }
        "Volume stable" => {
            "Limite les écarts de volume entre les chaînes"
        }
        "Cumuler le son des lives en Multistream" => {
            "Un clic sur un live ajoute son son au lieu de le remplacer"
        }
        "Volume fixe au lancement" => {
            "Sinon : le dernier volume utilisé"
        }
        "Mini-lecteur" => {
            "Garder le live dans un coin quand on quitte la page"
        }
        crate::i18n::os::NOTIFY => {
            "Prévient quand un favori, ou une chaîne dont la cloche est activée, passe en direct"
        }
        "Copier le rapport de plantage" => {
            "Rapport de la dernière fermeture inattendue, sans donnée personnelle. Rien n'est envoyé automatiquement."
        }
        "Réinitialiser" => {
            "Réinitialiser remet les réglages, les favoris et l'historique à zéro. Les outils restent installés."
        }
        "Désinstaller" => {
            "Désinstaller supprime les outils, les réglages, l'historique et le cache, puis ferme l'application."
        }
        _ => "",
    }
}

/// Autres textes, déjà traduits, par lesquels on cherche un réglage.
fn mots_de(label: &str) -> &'static [&'static str] {
    match label {
        "Compte Twitch" => &[
            "Se connecter avec Twitch",
            "Se déconnecter",
            "Connexion à Twitch…",
        ],
        _ => &[],
    }
}

/// Noms des thèmes dans la langue courante, dans l'ordre des valeurs enregistrées (0 = noir, 1 = bleu nuit).
pub(in crate::app) fn theme_names() -> [&'static str; 4] {
    let tr = crate::i18n::tr;
    [tr("Dark"), tr("Sombre"), tr("Clair"), tr("Système")]
}

/// Minuscules sans accents, pour une recherche tolérante (« nettete » trouve « Netteté »).
pub(in crate::app) fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Mots d'un texte déjà replié (lettres et chiffres seulement).
pub(in crate::app) fn words_of(s: &str) -> Vec<&str> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Pertinence d'un mot recherché pour un réglage (0 = absent). Le libellé compte bien plus que l'explication :
/// libellé identique > libellé qui commence par le mot > un mot du libellé qui commence ainsi > libellé qui le
/// contient > nom de l'onglet > explication.
pub(in crate::app) fn word_score(w: &str, label: &str, tab: &str, help: &str) -> u32 {
    // Un mot très court (« son ») ne compte pas au milieu d'un autre mot (« person-nalisée ») : trop de faux résultats.
    let mid_word_ok = w.chars().count() >= 4;
    if label == w {
        100
    } else if label.starts_with(w) {
        80
    } else if words_of(label).iter().any(|x| x.starts_with(w)) {
        60
    } else if mid_word_ok && label.contains(w) {
        40
    } else if words_of(tab).iter().any(|x| x.starts_with(w)) {
        30
    } else if words_of(help).iter().any(|x| x.starts_with(w)) {
        15
    } else if mid_word_ok && help.contains(w) {
        5
    } else {
        0
    }
}

/// Pertinence d'un morceau de la saisie, entre deux espaces. `None` : absent, le réglage n'est pas proposé.
fn part_score(part: &str, label: &str, tab: &str, help: &str) -> Option<u32> {
    let mots = words_of(part);
    if mots.is_empty() {
        // Un signe seul (« / », « + », « = ») n'écarte rien : il départage « Volume + » et « Volume - ».
        return Some(if label.contains(part) { 40 } else { 0 });
    }
    let entier = word_score(part, label, tab, help);
    if entier > 0 {
        return Some(entier);
    }
    // « pause/lecture », « 7tv, » : les mots d'un côté et de l'autre du signe.
    let scores = mots.iter().map(|w| word_score(w, label, tab, help));
    scores.map(|s| (s > 0).then_some(s)).sum()
}

/// Réglage absent de ce système (pistes Mac et Linux) : ni affiché ni proposé par la recherche.
pub(in crate::app) fn hidden_on_this_os(label: &str) -> bool {
    !cfg!(windows) && label == "Réduire dans la zone de notification à la fermeture"
}

/// Réglages qui correspondent à la recherche (dans la langue affichée), du plus pertinent au moins pertinent.
/// Chaque mot recherché doit être trouvé ; à égalité, l'ordre des onglets est gardé.
pub(in crate::app) fn search(query: &str) -> Vec<(&'static str, u8)> {
    let query = fold(query);
    let parts: Vec<&str> = query.split_whitespace().collect();
    let mut scored: Vec<(u32, &'static str, u8)> = SEARCH_INDEX
        .iter()
        .filter(|&&(label, _)| !hidden_on_this_os(label))
        .filter_map(|&(label, tab)| {
            let shown = crate::i18n::tr(label);
            let l = fold(shown);
            let t = fold(crate::i18n::tr(SETTINGS_TABS[usize::from(tab)]));
            let mut h = crate::help::lookup(shown).map(fold).unwrap_or_default();
            for mot in mots_de(label).iter().chain(&[phrase_de(label)]) {
                h.push(' ');
                h.push_str(&fold(crate::i18n::tr(mot)));
            }
            if label == "Thème" {
                // Les noms des thèmes (dans la langue affichée) mènent aussi au réglage : « sombre » et « dark ».
                h.push(' ');
                h.push_str(&fold(&theme_names().join(" ")));
            }
            let scores = parts.iter().map(|p| part_score(p, &l, &t, &h));
            let total = scores.sum::<Option<u32>>().filter(|s| *s > 0)?;
            // Le nom exact passe devant tout : « Volume au lancement » avant « Volume fixe au lancement ».
            let exact = if l == query.trim() { 1000 } else { 0 };
            Some((total + exact, label, tab))
        })
        .collect();
    scored.sort_by_key(|x| std::cmp::Reverse(x.0)); // tri stable : l'ordre des onglets départage
    scored.into_iter().map(|(_, l, t)| (l, t)).collect()
}

/// Les messages d'erreur de connexion viennent d'une liste fixe : on les traduit si on les reconnaît.
pub(in crate::app) fn e_static(e: &str) -> &'static str {
    const KNOWN: [&str; 5] = [
        "Connexion refusée sur Twitch.",
        "Le code a expiré, recommencez.",
        "Twitch a refusé la connexion.",
        "Impossible de joindre Twitch. Vérifiez votre connexion.",
        "Twitch a refusé la demande de connexion.",
    ];
    KNOWN
        .iter()
        .copied()
        .find(|k| *k == e)
        .unwrap_or("Twitch a refusé la connexion.")
}

pub(in crate::app) fn dir_size(p: &std::path::Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else {
        return 0;
    };
    rd.flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

pub(in crate::app) fn cache_bytes() -> u64 {
    crate::cache::dirs().iter().map(|d| dir_size(d)).sum()
}

pub(in crate::app) fn clear_cache() {
    for d in crate::cache::dirs() {
        let _ = std::fs::remove_dir_all(&d);
    }
}

pub(in crate::app) fn format_bytes(n: u64) -> String {
    if n >= 1_048_576 {
        format!(
            "{} {}",
            crate::i18n::decimal(n as f64 / 1_048_576.0, 1),
            crate::i18n::tr("Mo")
        )
    } else {
        format!("{} {}", n.div_ceil(1024), crate::i18n::tr("Ko"))
    }
}

/// Nom d'une touche pour l'affichage.
pub(in crate::app) fn key_label(k: egui::Key) -> String {
    use egui::Key;
    let tr = crate::i18n::tr;
    match k {
        Key::Space => tr("Espace").to_string(),
        Key::ArrowUp => tr("Flèche haut").to_string(),
        Key::ArrowDown => tr("Flèche bas").to_string(),
        Key::ArrowLeft => tr("Flèche gauche").to_string(),
        Key::ArrowRight => tr("Flèche droite").to_string(),
        Key::Enter => tr("Entrée").to_string(),
        other => other.name().to_string(),
    }
}

#[cfg(test)]
mod tests {

    /// Durée personnalisée écrite en minutes sous une heure, puis en heures.
    #[test]
    fn duree_en_minutes_puis_en_heures() {
        let f = super::format_minutes;
        assert_eq!(
            (f(1).as_str(), f(45).as_str(), f(59).as_str()),
            ("1 min", "45 min", "59 min")
        );
        assert_eq!(
            (
                f(60).as_str(),
                f(90).as_str(),
                f(125).as_str(),
                f(720).as_str()
            ),
            ("1 h", "1 h 30", "2 h 05", "12 h")
        );
    }

    #[test]
    fn onglets_et_raccourcis_traduits() {
        for name in super::SETTINGS_TABS {
            assert!(
                crate::i18n::english(name).is_some(),
                "onglet sans traduction : {name}"
            );
        }
        for (_, label, _) in crate::app::SHORTCUTS {
            assert!(
                crate::i18n::english(label).is_some(),
                "raccourci sans traduction : {label}"
            );
        }
        for (label, tab) in super::SEARCH_INDEX {
            assert!(
                crate::i18n::english(label).is_some(),
                "réglage sans traduction : {label}"
            );
            assert!(usize::from(*tab) < super::SETTINGS_TABS.len());
        }
    }

    /// Chaque section du menu a au moins un réglage dans la recherche, et la recherche ne mène à aucune section inconnue.
    #[test]
    fn chaque_section_a_des_reglages_indexes() {
        for tab in 0..super::SETTINGS_TABS.len() as u8 {
            assert!(
                super::SEARCH_INDEX.iter().any(|(_, t)| *t == tab),
                "section sans réglage indexé : {}",
                super::SETTINGS_TABS[usize::from(tab)]
            );
        }
    }

    /// Chaque raccourci modifiable est trouvable par la recherche, dans la section « Raccourcis clavier ».
    #[test]
    fn chaque_raccourci_est_indexe() {
        for (_, label, _) in crate::app::SHORTCUTS {
            assert!(
                super::SEARCH_INDEX
                    .iter()
                    .any(|(l, tab)| *l == label && *tab == super::TAB_SHORTCUTS),
                "raccourci non indexé : {label}"
            );
        }
    }

    /// La recherche trouve les réglages déplacés et les nouveaux réglages de couleurs, et mène à « Accessibilité ».
    #[test]
    fn recherche_reglages_accessibilite() {
        for (requete, libelle) in [
            ("contraste", "Contraste élevé"),
            ("focus", "Focus clavier renforcé"),
        ] {
            let r = super::search(requete);
            assert!(
                r.iter()
                    .any(|(l, t)| *l == libelle && *t == super::TAB_ACCESSIBILITY),
                "« {requete} » devrait mener à {libelle} dans Accessibilité : {r:?}"
            );
        }
    }

    /// La taille (groupe « Mise à l'échelle ») se trouve dans « Apparence », plus dans « Accessibilité ».
    #[test]
    fn recherche_taille_dans_apparence() {
        let libelle = "Taille de l'interface";
        let r = super::search("taille interface");
        assert!(
            r.iter()
                .any(|(l, t)| *l == libelle && *t == super::TAB_APPEARANCE),
            "devrait mener à {libelle} dans Apparence : {r:?}"
        );
        assert!(
            !r.iter()
                .any(|(l, t)| *l == libelle && *t == super::TAB_ACCESSIBILITY),
            "{libelle} encore dans Accessibilité"
        );
    }

    /// La recherche trouve chaque réglage déplacé et mène à sa nouvelle section.
    #[test]
    fn recherche_reglages_deplaces() {
        for (requete, libelle, section) in [
            ("langue", "Langue", "Général"),
            ("theme", "Thème", "Apparence"),
            ("sombre", "Thème", "Apparence"),
            ("dark", "Thème", "Apparence"),
            ("mises a jour", "Vérification des mises à jour", "À propos"),
            ("version", "Version de l'application", "À propos"),
            ("journaux", "Journaux et diagnostic", "Avancé et Système"),
            (
                "journal",
                "Ouvrir le dossier du journal",
                "Avancé et Système",
            ),
            ("diagnostic", "Journaux et diagnostic", "Avancé et Système"),
            ("diagnostic", "Copier le diagnostic", "Avancé et Système"),
            (
                "plantage",
                "Copier le rapport de plantage",
                "Avancé et Système",
            ),
            ("composants", "Composants externes", "Avancé et Système"),
            ("streamlink", "Composants externes", "Avancé et Système"),
            ("libmpv", "Composants externes", "Avancé et Système"),
            (
                "chemins",
                "Chemins personnalisés (facultatif)",
                "Avancé et Système",
            ),
            ("zone", "Zone de réinitialisation", "Avancé et Système"),
            ("reinitialiser", "Réinitialiser", "Avancé et Système"),
            ("desinstaller", "Désinstaller", "Avancé et Système"),
            ("avance", "Composants externes", "Avancé et Système"),
            ("cache", "Cache des images", "Avancé et Système"),
            ("compte twitch", "Compte Twitch", "Compte"),
            ("connexion", "Compte Twitch", "Compte"),
            ("deconnecter", "Compte Twitch", "Compte"),
            ("cloche", crate::i18n::os::NOTIFY, "Notifications"),
        ] {
            let r = super::search(requete);
            assert!(
                r.iter().any(|(l, t)| *l == libelle && super::SETTINGS_TABS[usize::from(*t)] == section),
                "« {requete} » devrait mener à {libelle} dans {section} : {r:?}"
            );
        }
    }

    #[test]
    fn recherche_tolerante() {
        // Les tests partagent la langue courante (français par défaut) : on ne cherche que des libellés français.
        let r = super::search("nettete");
        assert!(r
            .iter()
            .any(|(l, t)| *l == "Netteté de l'image" && *t == super::TAB_PLAYBACK));
        assert!(super::search("   ").is_empty());
        assert!(super::search("chat gauche")
            .iter()
            .any(|(l, _)| *l == "Chat à gauche de la vidéo"));
        assert!(super::search("zzzz introuvable").is_empty());
    }

    /// Un nom tapé en entier mène au réglage, même avec un signe dedans.
    #[test]
    fn chaque_nom_exact_est_trouve_en_premier() {
        for (label, _) in super::SEARCH_INDEX {
            if super::hidden_on_this_os(label) {
                continue;
            }
            let r = super::search(label);
            assert_eq!(r.first().map(|x| x.0), Some(*label), "{r:?}");
        }
        let trouve = |q: &str| {
            super::search(q)
                .into_iter()
                .map(|x| x.0)
                .collect::<Vec<_>>()
        };
        assert_eq!(trouve("+").first(), Some(&"Volume +"));
        assert!(trouve("pause/lecture").contains(&"Pause / lecture"));
        assert!(trouve("chat - gauche").contains(&"Chat à gauche de la vidéo"));
        assert!(trouve("%%").is_empty() && trouve("volume zzzz").is_empty());
    }

    #[test]
    fn recherche_classee() {
        // « comp » : le réglage dont le libellé commence par « comp » d'abord, puis ce qui est dans l'onglet Compte (désormais seulement lui),
        // et seulement ensuite les réglages dont l'explication contient « compte ».
        let r = super::search("comp");
        assert_eq!(r.first().map(|x| x.0), Some("Compte Twitch"));
        let first = |q: &str| super::search(q).first().map(|x| x.0);
        assert_eq!(first("compte"), Some("Compte Twitch"));
        // L'ancien nom (« normalisation du son ») reste un synonyme : il est dans l'explication du réglage.
        assert_eq!(first("normalisation"), Some("Volume stable"));
        assert_eq!(first("volume stable"), Some("Volume stable"));
        // Mot court : jamais trouvé au milieu d'un autre mot (« personnalisée »).
        assert!(!super::search("son")
            .iter()
            .any(|(l, _)| l.contains("personnalisée")));
        assert_eq!(first("theme"), Some("Thème"));
        assert_eq!(first("volume max"), Some("Volume maximum"));
        assert_eq!(first("raccourci"), Some("Raccourcis clavier"));
        assert_eq!(first("veille"), Some("Minuteur de veille"));
        assert_eq!(first("emote"), Some("Émotes 7TV, BTTV et FFZ"));
        assert_eq!(first("notif"), Some(crate::i18n::os::NOTIFY));
    }
}
