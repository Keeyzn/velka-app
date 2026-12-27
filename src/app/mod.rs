//! État global du moteur (`logique`) et point d'entrée de l'interface (`interface`).
mod interface;
pub(crate) use interface::style::ajouter_polices;
mod logique;

// Noms courts des éléments les plus utilisés de `logique` (accessibles à toute l'application via `crate::app::*`).
use logique::outils::{ToolRow, ToolStatus};
use logique::{maj, multi};

use crate::auth;
use crate::chat::client::{AuthState, ChatClient, ChatEvent};
use crate::chat::emotes::Emotes;
use crate::chat::parse::ChatMessage;
use crate::chat::ChatState;
use crate::config::Settings;
use crate::history::History;
use crate::mpv::{GetProc, Player};
use crate::stream::{self, Stream, StreamError, StreamEvent};
use crate::tools::{self, Tool};
use crate::twitch::{self, LiveStatus};
use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

/// Glissement de la lueur du lecteur vers ses nouvelles couleurs : attente au plus avant l'image suivante.
const LUEUR_PAS: Duration = Duration::from_millis(33);
/// Liste complète des chaînes suivies : toutes les 10 minutes (celles en direct, bien plus souvent).
const FOLLOWS_NAMES_REFRESH: Duration = Duration::from_secs(600);
/// Délai avant de réessayer le renouvellement du jeton Twitch après une coupure réseau.
const TOKEN_RETRY: Duration = Duration::from_secs(60);
/// Pause de frappe avant de demander des propositions, et avant de vérifier le statut du nom tapé.
const SUGGEST_DEBOUNCE: Duration = Duration::from_millis(100);
const DEBOUNCE: Duration = Duration::from_millis(250);
/// Changement de page : les lives sont revérifiés si le dernier relevé a au moins cet âge.
const NAV_RELEVE: Duration = Duration::from_secs(5);
/// Durée de validité d'un statut en cache.
const CACHE_TTL: Duration = Duration::from_secs(25);
/// Le nombre de spectateurs affiché ne change qu'une fois par minute, pour que l'écran ne bouge pas sans cesse.
const VIEWERS_REFRESH: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, PartialEq)]
enum FollowsState {
    Idle,
    Loading,
    Ready,
    /// Le jeton n'a pas le droit de lire les chaînes suivies (connexion faite avant cette fonction).
    NeedsReconnect,
    Failed,
}

struct RecsData {
    login: String,
    game: Option<String>,
    same_game: Vec<twitch::StreamRec>,
    top: Vec<twitch::StreamRec>,
}

/// Aperçu de l'écran de premier lancement (version de développement seulement, variable `VELKA_APERCU_OUTILS`) :
/// les composants sont vus comme absents et « Installer » simule une progression sans rien télécharger ni écrire.
pub(crate) fn apercu_outils() -> bool {
    cfg!(debug_assertions) && std::env::var_os("VELKA_APERCU_OUTILS").is_some()
}

/// Aperçu du bandeau de mise à jour (version de développement seulement, variable `VELKA_APERCU_MAJ`) : une fausse
/// version est proposée ; son adresse est vide, « Mettre à jour » échoue sans rien télécharger (état d'erreur visible).
pub(crate) fn apercu_maj() -> Option<crate::update::Info> {
    (cfg!(debug_assertions) && std::env::var_os("VELKA_APERCU_MAJ").is_some()).then(|| {
        crate::update::Info {
            version: "9.9.9".into(),
            size: 0,
            sha256: String::new(),
            url: String::new(),
        }
    })
}

/// Aperçu en thème Clair (`VELKA_APERCU_OUTILS=clair`), sans toucher au réglage enregistré.
pub(crate) fn apercu_clair() -> bool {
    apercu_outils() && std::env::var("VELKA_APERCU_OUTILS").is_ok_and(|v| v == "clair")
}

/// Actions du lecteur qui ont un raccourci clavier : identifiant, libellé et touche par défaut.
pub(crate) const SHORTCUTS: [(&str, &str, egui::Key); 9] = [
    ("pause", "Pause / lecture", egui::Key::Space),
    ("mute", "Couper le son", egui::Key::M),
    ("volume_up", "Volume +", egui::Key::ArrowUp),
    ("volume_down", "Volume -", egui::Key::ArrowDown),
    ("fullscreen", "Plein écran", egui::Key::F),
    ("chat", "Afficher / masquer le chat", egui::Key::C),
    ("pip", "Image dans l'image", egui::Key::P),
    ("screenshot", "Capture d'écran", egui::Key::S),
    ("tech_info", "Infos techniques", egui::Key::I),
];

/// Lives d'une catégorie de la page « Parcourir » : heure de la réponse, puis les chaînes (`None` : erreur réseau).
pub(in crate::app) type ListeDeLives = (Instant, Option<Vec<String>>);

/// Point de l'historique de navigation (boutons Précédent / Suivant de la souris).
#[derive(Clone, PartialEq)]
enum NavPoint {
    Home,
    /// Les lives du multistream, et la page où on les choisit.
    Multi,
    MultiChoix,
    /// Page « VOD », sur sa chaîne à elle ou sur celle qu'on est venu y voir d'ailleurs (`vod_visite`).
    Vod(Option<String>),
    /// Page « Parcourir » : toutes les catégories, ou celle qui est ouverte et le numéro de son ouverture.
    Parcourir(Option<(String, u32)>),
    Planning,
    Watch(String),
    /// VOD ou clip en lecture (numéro) : rouverte en grand tant qu'elle n'est pas arrêtée.
    VodLecture(String),
}

/// Au plus cette longueur d'historique est gardée.
const NAV_MAX: usize = 50;
/// Sondes de connexion négatives de suite (une toutes les 3 s) avant d'afficher « La connexion Internet s'est coupée. ».
const NET_PROBE_MAX_FAILS: u8 = 3;
/// Emotes et badges gardés : (chaîne, emotes, badges), heure du chargement, données.
type ExtrasGardes = (
    (String, bool, bool),
    Instant,
    std::sync::Arc<crate::chat::extra::ChatExtras>,
);
/// Chats quittés gardés (messages et brouillon) : les 4 lives du multistream.
const CHATS_GARDES: usize = 4;
/// Temps entre deux lectures des demandes d'une seconde instance.
const DEMANDES: Duration = Duration::from_millis(250);
/// Emotes et badges gardés par chaîne, et leur durée de validité.
const EXTRAS_GARDES: usize = 8;
const EXTRAS_DUREE: Duration = Duration::from_secs(600);
/// Emotes et badges incomplets : redemandés après ce temps.
const EXTRAS_REPRISE: Duration = Duration::from_secs(30);

enum Msg {
    Progress(Tool, f32, String),
    Done(Tool, Result<PathBuf, tools::Echec>),
    Finished,
    Status(u64, LiveStatus),
    Statuses(HashMap<String, LiveStatus>),
    /// Texte cherché, chaînes proposées, et vrai si la liste est complète.
    Suggest(String, Vec<twitch::Suggestion>, bool),
    /// Jeton de la demande (jamais journalisé), réponse.
    Follows(
        String,
        Result<crate::follows::Snapshot, crate::follows::FollowsError>,
    ),
    Recs(
        String,
        Option<String>,
        Vec<twitch::StreamRec>,
        Vec<twitch::StreamRec>,
    ),
    Stream(u64, StreamEvent),
    /// Chat rejoué d'une VOD : session (`generation`), série, instant demandé, messages (`None` : erreur réseau).
    Rejeu(u64, u32, u64, Option<Vec<(u64, ChatMessage)>>),
    /// Premier lancement : taille des composants à installer, lue dans les Releases GitHub.
    Tailles(Option<Vec<(Tool, u64)>>),
    /// Après une coupure : GitHub répond de nouveau, ou pas.
    GithubRepond(bool),
    /// Page « Parcourir » : catégories les plus regardées (`None` : erreur réseau).
    Categories(Option<Vec<twitch::Categorie>>),
    /// Lives d'une catégorie (catégorie, toutes langues ?, lives).
    LivesCategorie(String, bool, Option<Vec<(String, LiveStatus)>>),
    /// Lives les plus regardés dans la langue de l'interface (accueil sans favori en direct).
    /// `None` : Twitch n'a pas répondu.
    Populaires(Option<&'static str>, Option<Vec<(String, LiveStatus)>>),
    /// Des lives du multistream sont arrêtés par une coupure : Twitch répond-il de nouveau ?
    MultiReseau(bool),
    /// Une seconde instance a été lancée : ses options.
    Demande(Box<crate::cli::Cli>),
    /// Twitch ne répondait plus : répond-il de nouveau ?
    TwitchRevenu(bool),
    /// Catégories trouvées pour un texte cherché.
    Jeux(String, Vec<twitch::Categorie>),
    /// VOD (ou clips si `true`) d'une chaîne pour la page « VOD », et période de ces clips (`None` : erreur réseau).
    Vods(String, bool, usize, Option<twitch::Vods>),
    /// Planning des chaînes (`None` : Twitch n'a pas répondu).
    Planning(Option<Vec<twitch::Prevu>>),
    /// Adresse HLS d'une VOD obtenue par Streamlink (génération du lecteur).
    VodUrl(u64, Result<String, crate::stream::StreamError>),
    /// Résultat de la sonde de connexion Internet pendant un live (génération du live, Internet joignable).
    NetProbe(u64, bool),
    Chat(u64, ChatEvent),
    /// Emotes externes et badges chargés pour le chat d'un live (époque du chat).
    /// Faux : il en manque (réseau), à redemander.
    ChatExtras(u64, crate::chat::extra::ChatExtras, bool),
    /// Époque du chat ; `None` : échec.
    AutourDuChat(u64, Option<twitch::AutourDuChat>),
    Auth(auth::AuthEvent),
    /// Renouvellement du jeton Twitch en arrière-plan : jeton de renouvellement envoyé, résultat.
    TokenRefreshed(String, Result<auth::Tokens, auth::RefreshError>),
    /// Réponse de la recherche de mise à jour (une erreur réseau est ignorée).
    UpdateInfo(Result<Option<crate::update::Info>, String>),
    UpdateProgress(f32),
    UpdateReady(Result<PathBuf, String>),
    /// Taille du cache d'images et démarrage avec Windows, lus en arrière-plan à l'ouverture des Réglages.
    SettingsInfo(u64, bool),
    /// Démarrage avec Windows écrit en arrière-plan : valeur demandée, réussite.
    StartupSet(bool, bool),
    /// Cache d'images vidé en arrière-plan.
    CacheCleared,
    /// Résultat de la vérification des composants (Streamlink, libmpv).
    ToolsChecked(Result<Vec<tools::ToolReport>, String>),
    /// Manifeste de Streamlink relevé : une nouvelle version attend d'être mise en place.
    StreamlinkPret(Result<bool, String>),
    /// Live refusé par la version à l'essai de Streamlink : l'ancienne l'ouvre-t-elle ?
    StreamlinkCompare(bool),
    /// Diagnostic pour le support, composé en arrière-plan : à copier dans le presse-papiers.
    Diagnostic(String),
    /// Multistream : statut d'une chaîne ajoutée (numéro de la vignette).
    MultiStatus(u64, LiveStatus),
    /// Multistream : événement du Streamlink d'une vignette (numéro de la vignette, numéro de son lancement).
    MultiStream(u64, u64, StreamEvent),
}

#[derive(PartialEq, Clone, Copy)]
enum View {
    FirstRun,
    Home,
    /// Page « Multistream » : jusqu'à 4 lives ensemble.
    Multi,
    /// Page « VOD » : anciens lives des chaînes.
    Vod,
    /// Page « Parcourir » : catégories les plus regardées et leurs lives.
    Parcourir,
    /// Page « Planning » : lives prévus cette semaine par les chaînes.
    Planning,
    Watch,
    Settings,
}

#[derive(PartialEq, Clone)]
enum WatchState {
    Checking,
    Starting,
    /// Changement de qualité en cours : le flux est relancé.
    Switching,
    /// Actualisation demandée par l'utilisateur : même relance, autre libellé.
    Refreshing,
    Playing,
    Error(String),
}

struct Watch {
    login: String,
    state: WatchState,
    status: Option<LiveStatus>,
    /// Streamlink signale une coupure du flux : pastille « Reprise dans un instant… ».
    on_break: bool,
    /// Flux confié à mpv mais première image pas encore prête : état d'avant (son écran d'attente reste affiché, sans
    /// écran vide entre les deux) et heure du lancement.
    image_attendue: Option<(WatchState, Instant)>,
    /// Ancien live (VOD) lu à la place du direct : pas de chat, barre de progression.
    vod: Option<twitch::Vod>,
    /// Nouvel essai automatique après une coupure : l'erreur reste affichée tant que le flux n'est pas là.
    essai: Option<String>,
    /// Position à reprendre (secondes) au prochain chargement de la VOD (qualité changée, actualisation).
    reprise: Option<f64>,
}

/// L'un des messages de coupure : ce qui s'est arrêté avec lui repart seul.
fn erreur_de_connexion(m: &str) -> bool {
    [
        "La connexion Internet s'est coupée.",
        "Pas de connexion Internet.",
        "Pas de connexion à Twitch. Vérifiez votre réseau.",
    ]
    .iter()
    .any(|t| m == crate::i18n::tr(t))
}

impl Watch {
    /// Le live est arrêté faute de connexion : reprise automatique au retour.
    fn net_lost(&self) -> bool {
        matches!(&self.state, WatchState::Error(m) if erreur_de_connexion(m))
    }

    /// Internet répond, mais Twitch n'a pas donné le flux : repris aussi, moins souvent.
    fn twitch_perdu(&self) -> bool {
        matches!(&self.state, WatchState::Error(m)
            if m.as_str() == crate::i18n::tr("Pas de connexion à Twitch. Vérifiez votre réseau."))
    }
}

/// Deux couleurs, en nombres à virgule : elles glissent aussi lentement qu'on veut, quel que soit le rythme des images.
type Glissantes = [[f32; 3]; 2];

fn en_glissantes(v: [egui::Color32; 2]) -> Glissantes {
    v.map(|c| [c.r(), c.g(), c.b()].map(f32::from))
}

/// Un pas de `v` vers `cible`, après `dt` secondes : jamais de saut, constante de temps de 0,6 s.
fn glisser_les_couleurs(mut v: Glissantes, cible: Glissantes, dt: f32) -> Glissantes {
    let k = 1.0 - (-dt.clamp(0.0, 0.1) / 0.6).exp();
    for (a, b) in v.iter_mut().flatten().zip(cible.iter().flatten()) {
        *a = if (*b - *a).abs() < 0.5 {
            *b
        } else {
            *a + (*b - *a) * k
        };
    }
    v
}

pub struct VelkaApp {
    settings: Settings,
    saved_settings: Settings,
    history: History,
    view: View,
    /// Dernière page choisie (Accueil, Parcourir, Planning…), où le lecteur revient.
    prev_view: View,
    rows: Vec<ToolRow>,
    busy: bool,
    /// Redémarrage demandé à cet instant : voile sombre et barre de chargement en boucle jusqu'à la fermeture.
    restarting: Option<Instant>,
    /// Dernière vérification des versions des composants, dernières versions connues (et quand) et erreurs de la
    /// dernière mise à jour (composant, message).
    tools_check: tools::ToolsCheck,
    tools_latest: Vec<(Tool, String)>,
    tools_latest_at: Option<Instant>,
    tool_errors: Vec<(Tool, String)>,
    /// Chemins personnalisés sans fichier, donc ignorés : vus au démarrage et à chaque changement.
    chemins_faux: Vec<Tool>,
    /// Le contrôle du premier lancement après mise à jour de l'application a été examiné.
    tools_boot_checked: bool,
    /// La chaîne « ouverte au démarrage » a déjà été vérifiée pour cette session.
    startup_ch_done: bool,
    /// Le champ « chaîne au démarrage » des Réglages est en cours de saisie (l'autocomplétion lui est réservée), et le
    /// pointeur est sur sa liste de suggestions.
    startup_editing: bool,
    startup_draft: String,
    /// Redémarrage demandé pour mettre à jour libmpv : une fois les versions contrôlées, tout ce qui est à mettre à
    /// jour l'est automatiquement.
    tools_update_after_check: bool,
    maj_streamlink: logique::streamlink::MajStreamlink,
    // Accueil
    input: String,
    last_input: String,
    input_changed: Instant,
    status_cache: HashMap<String, (Instant, LiveStatus)>,
    /// Chaînes dont la dernière réponse sûre de Twitch est « hors ligne » : en direct ensuite, elles préviennent.
    vues_hors_ligne: HashSet<String>,
    /// Dernière mise à jour du nombre de spectateurs affiché, par chaîne.
    viewer_stamp: HashMap<String, Instant>,
    status_inflight: bool,
    /// Dernière actualisation des statuts sans réponse de Twitch (réseau coupé, Twitch en panne) : l'accueil le dit
    /// au lieu de « Aucun favori en direct ».
    twitch_injoignable: bool,
    /// Prochaine sonde pendant que Twitch est injoignable, et sonde en cours.
    sonde_twitch: (Option<Instant>, bool),
    /// Dernière sonde pour les lives du multistream arrêtés par une coupure, et sonde en cours.
    multi_sonde: (Option<Instant>, bool),
    /// « Actualiser » demandé : l'icône tourne jusqu'à la réponse.
    actualise_a: Option<Instant>,
    /// Catégories proposées par la recherche.
    jeux_cherches: logique::parcourir::JeuxCherches,
    /// Chaînes suivies sur le compte Twitch connecté.
    followed: Vec<String>,
    /// Page « VOD » : chaîne choisie, onglet Clips, et VOD ou clips par (chaîne, clips) (`None` : chargement ;
    /// `Some(None)` : erreur réseau).
    vod_chaine: Option<String>,
    vod_clips: bool,
    vods: HashMap<(String, bool), Option<Option<Vec<twitch::Vod>>>>,
    /// Heure de la dernière demande de chaque liste de `vods` (rechargée après `logique::vod::RECHARGE`).
    vods_at: HashMap<(String, bool), Instant>,
    /// Chaînes demandées à la page « VOD » que Twitch ne connaît pas.
    vods_inconnues: HashSet<String>,
    /// Chaîne dont on est venu voir les VOD depuis une autre page (« Dernières VOD ») ; et ce que la page montrait avant.
    vod_visite: Option<String>,
    vod_avant: Option<(Option<String>, bool)>,
    /// Clips de la période précédente, par chaîne : affichés atténués le temps que la nouvelle période arrive.
    clips_perimes: HashMap<String, Vec<twitch::Vod>>,
    /// Chat fermé pour cette chaîne, ouverte hors ligne depuis le Planning, sans toucher à son réglage : jusqu'à ce qu'elle joue.
    chat_ferme_pour: Option<String>,
    /// Planning des chaînes : `None` en chargement, `Some(None)` en échec (« Réessayer »).
    planning: Option<Option<Vec<twitch::Prevu>>>,
    /// Heure de la dernière demande du planning (redemandé après `logique::planning::RECHARGE`).
    planning_at: Option<Instant>,
    /// Chaînes de cette demande, triées : la liste change (favori, compte), le planning est redemandé.
    planning_de: Vec<String>,
    /// Demande en route, et dernière réponse en échec (redemandé plus tôt).
    planning_en_cours: bool,
    planning_echec: bool,
    /// Période des clips : rang dans `twitch::PERIODES_CLIPS` (2 = 30 jours).
    vod_periode: usize,
    /// Texte du champ de recherche de la page VOD, et heure de la dernière frappe.
    vod_recherche: String,
    vod_recherche_at: Instant,
    /// Jeu choisi dans la barre de l'accueil : ses lives passent en premier.
    home_game: Option<String>,
    /// Recommandations quand un live est hors ligne ou terminé : chaîne, jeu, lives du même jeu, lives les plus regardés.
    recs: Option<RecsData>,
    recs_inflight: bool,
    /// Lives populaires de l'accueil (sans favori en direct) : heure de la réponse et chaînes, dans l'ordre de Twitch.
    populaires: Option<(Instant, Option<&'static str>, Vec<String>)>,
    populaires_inflight: bool,
    /// Chat rejoué de la VOD en cours.
    rejeu: Option<logique::rejeu::Rejeu>,
    /// Page « Parcourir » (`logique::parcourir::Parcourir`).
    parcourir: logique::parcourir::Parcourir,
    /// Positions de lecture des VOD, gardées d'une session à l'autre (`reprises.json`).
    reprises: crate::reprises::Reprises,
    /// Dernier essai de `relire_les_fichiers`.
    relu_a: Instant,
    /// Premier lancement : installation des composants.
    installation: logique::outils::Installation,
    /// Liste des langues affichée pendant cette image (il faut alors les polices chinoise et coréenne).
    lang_list_shown: bool,
    /// Page affichée sous l'overlay des Réglages (celle d'où on l'a ouvert : accueil ou live).
    overlay_base: View,
    /// Coins arrondis de Windows 11 déjà demandés pour la fenêtre sans bordure.
    corners_done: bool,
    /// Raccourci en cours de réaffectation dans les réglages.
    capture_shortcut: Option<&'static str>,
    /// Fermeture voulue (menu « Quitter », mise à jour, redémarrage, désinstallation) : jamais interceptée par l'option
    /// « Réduire dans la zone de notification à la fermeture ».
    quitting: bool,
    /// Icône permanente de la zone de notification en place, et langue de ses libellés.
    tray_on: bool,
    tray_lang: u8,
    /// Fenêtre cachée dans la zone de notification (par la croix de fermeture), depuis quand.
    hidden_in_tray: Option<Instant>,
    /// Onglet ouvert dans les Réglages (pour la session).
    settings_tab: u8,
    /// Texte de la recherche des Réglages.
    settings_query: String,
    /// Taille du cache d'images et état du démarrage avec Windows, lus à l'ouverture des réglages.
    cache_size: Option<u64>,
    /// Dernier zoom appliqué à la fenêtre (pour détecter Ctrl + / Ctrl − et appliquer le curseur au relâchement).
    zoom_applied: f32,
    settings_info_inflight: bool,
    startup_on: Option<bool>,
    /// Écriture du démarrage avec Windows et vidage du cache en cours (fils de fond).
    startup_busy: bool,
    cache_clearing: bool,
    nav_cur: NavPoint,
    nav_back: Vec<NavPoint>,
    nav_fwd: Vec<NavPoint>,
    follows_state: FollowsState,
    follows_at: Option<Instant>,
    follows_names_at: Option<Instant>,
    /// Autocomplétion de la recherche : fragment voulu, depuis quand, dernier demandé, résultats.
    suggest_want: String,
    suggest_want_at: Instant,
    suggest_for: String,
    suggest_inflight: bool,
    suggestions: Vec<twitch::Suggestion>,
    last_status_req: Option<Instant>,
    /// Page vue à l'image précédente : un changement de page relance la vérification des lives (`NAV_RELEVE`).
    vue_relevee: View,
    /// Rapport du dernier plantage (`crash.txt`), lu au démarrage ; `crash_copied` : copié dans le presse-papiers.
    crash_report: Option<String>,
    crash_copied: bool,
    /// Diagnostic (version, Windows, carte graphique, composants) copié dans le presse-papiers.
    diag_copied: bool,
    /// Première actualisation des statuts au démarrage (voir `first_status_delay`).
    status_start: Instant,
    /// Part aléatoire (0 à 10 % de l'intervalle) ajoutée à la prochaine actualisation périodique : les clients ne se
    /// resynchronisent pas.
    poll_jitter: Duration,
    /// Dernière action de l'utilisateur (souris, clavier) : intervalle plus long quand l'application est au repos.
    last_activity: Instant,
    /// Dernière validation horaire du jeton Twitch (indépendante de la vue, exigence Twitch).
    identity_at: Option<Instant>,
    // Lecture
    get_proc: Option<GetProc>,
    player: Option<Player>,
    stream: Option<Stream>,
    /// Recherche de l'adresse d'une VOD en cours : mis à `true`, son Streamlink est arrêté.
    vod_resolve_stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    watch: Option<Watch>,
    paused: bool,
    muted: bool,
    /// Volumes à rendre quand on remet le son après l'avoir amené à zéro : le général, et celui de chaque live du multistream.
    volume_avant: logique::son::AvantZero,
    multi_volumes_avant: HashMap<String, logique::son::AvantZero>,
    controls_seen: Instant,
    /// Connexion Twitch en cours : code à confirmer, annulation, dernière erreur.
    auth_code: Option<auth::DeviceCode>,
    auth_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    auth_error: Option<String>,
    auth_error_at: Option<Instant>,
    /// Instant où l'utilisateur a lui-même annulé la connexion (message « Connexion annulée », quelques secondes).
    auth_cancelled_at: Option<Instant>,
    /// Renouvellement du jeton Twitch en cours, et dernier échec réseau (pour ne pas réessayer en boucle).
    token_refresh_inflight: bool,
    token_retry_at: Option<Instant>,
    /// Mise à jour : version proposée, avancement du téléchargement, dernière erreur, dernière recherche.
    update_info: Option<crate::update::Info>,
    update_progress: Option<f32>,
    update_error: Option<String>,
    update_checked: Option<Instant>,
    /// Une recherche de mise à jour est en cours ; la dernière a été demandée par le bouton ; son résultat.
    update_inflight: bool,
    update_manual: bool,
    update_check: maj::UpdateCheck,
    /// Bandeau de soutien affiché pendant cette session (décidé au démarrage, `soutien.rs`).
    support_visible: bool,
    uninstalling: bool,
    pending_channel: Option<String>,
    pending_pip: bool,
    /// Réglages avant / après les options de la ligne de commande (valables pour cette session seulement).
    cli_guard: Option<(Settings, Settings)>,
    /// Dernier changement de volume (pour l'indication affichée sur la vidéo).
    volume_toast: Option<Instant>,
    /// Message bref affiché sur la vidéo (capture d'écran…).
    brefs: Vec<logique::annuler::Bref>,
    /// Capture d'écran en cours d'écriture : le fil qui attend son fichier dit s'il est arrivé.
    shot_check: Option<Receiver<bool>>,
    /// Capture demandée : le dossier où l'écrire, contrôlé dans un fil. Faux : celui qui était choisi n'est plus utilisable.
    shot_dossier: Option<Receiver<(PathBuf, bool)>>,
    /// Fenêtre de choix du dossier des captures ouverte (réponse attendue).
    shot_pick: Option<Receiver<Option<(PathBuf, bool)>>>,
    /// Dernier contrôle du dossier des captures choisi (Réglages).
    shot_dir_check: Instant,
    /// Contrôle en cours, dans un fil : le dossier contrôlé, et s'il accepte l'écriture.
    shot_dir_rx: Option<Receiver<(String, bool)>>,
    /// Le dossier des captures choisi a disparu : message dans les Réglages jusqu'au prochain choix.
    shot_dir_lost: bool,
    /// Le dossier choisi dans la fenêtre n'accepte pas l'écriture : refusé, message dans les Réglages.
    shot_dir_err: bool,
    /// Panneau d'infos techniques du lecteur (touche I), pour la session seulement.
    tech_info: bool,
    /// Valeurs du panneau d'infos techniques, relues deux fois par seconde.
    tech_cache: Option<(Instant, Vec<(&'static str, String)>)>,
    /// Fin du minuteur de veille pour le live en cours.
    sleep_deadline: Option<Instant>,
    /// Filtre d'agrandissement d'origine de mpv (lu au premier réglage de l'image).
    scale_default: Option<String>,
    /// Netteté ou agrandissement déjà posés sur le lecteur (sinon mpv n'est pas touché).
    video_opts_set: bool,
    /// Périphériques de sortie audio connus de mpv (nom, description), relus régulièrement (voir `tick_audio_device`).
    audio_devices: Vec<(String, String)>,
    /// Dernière lecture de la liste des périphériques.
    audio_dev_check: Instant,
    /// Vrai une fois `audio-device` modifié : permet de revenir à `auto` en retrouvant le choix par défaut.
    audio_dev_set: bool,
    /// Le périphérique choisi a disparu : message discret dans les Réglages jusqu'au prochain choix.
    audio_dev_lost: bool,
    /// La liste a déjà été demandée depuis qu'elle est ouverte dans les Réglages.
    audio_dev_tried: bool,
    /// Leur liste, demandée dans un fil quand aucun lecteur n'existe.
    audio_dev_rx: Option<Receiver<Option<String>>>,
    /// La liste des périphériques est ouverte dans les Réglages.
    audio_dev_voulus: bool,
    /// Emotes externes et badges du live en cours.
    chat_extras: Option<std::sync::Arc<crate::chat::extra::ChatExtras>>,
    /// Dernière demande d'emotes externes/badges : (époque du chat, emotes, badges).
    extras_req: Option<(u64, bool, bool)>,
    /// Dernière demande du message épinglé (époque du chat, heure), et échecs de suite.
    autour_req: Option<(u64, Instant)>,
    autour_echecs: u8,
    /// Reçus incomplets : heure de la nouvelle demande.
    extras_reprise: Option<Instant>,
    /// VOD arrêtée avant sa fin par une coupure : laquelle, où (secondes), et combien de fois de suite au même endroit.
    vod_coupee: Option<(String, f64, u8)>,
    /// Emotes et badges déjà chargés, par (chaîne, emotes, badges) : un retour sur un chat récent (multistream, « Suivre
    /// le son ») ne recharge rien. Au plus `EXTRAS_GARDES` entrées, valables `EXTRAS_DUREE`.
    extras_cache: Vec<ExtrasGardes>,
    /// Clé de la demande d'emotes en cours (voir `extras_cache`).
    extras_cle: Option<(String, bool, bool)>,
    /// Chaîne du chat ouvert, et chats quittés récemment : messages et brouillon de chaque chaîne, retrouvés au retour
    /// (IRC ne renvoie aucun historique ; un brouillon ne part jamais dans le chat d'un autre streamer).
    chat_ouvert: Option<String>,
    chats_gardes: Vec<(String, (ChatState, String))>,
    volume_acc: f32,
    /// Rectangle cible de la vidéo (sa place finale, sans l'animation en cours).
    last_video_rect: egui::Rect,
    fullscreen: bool,
    pip: bool,
    pip_restore: Option<(egui::Vec2, Option<egui::Pos2>)>,
    /// Fenêtre agrandie avant le PiP : elle l'est de nouveau à la sortie.
    pip_was_maximized: bool,
    /// Dernière taille minimale envoyée au système (`fit_window_to_screen`) ; `None` : à renvoyer.
    min_size_sent: Option<egui::Vec2>,
    /// PiP gardé au premier plan (vrai à chaque entrée en PiP, comme avant ; l'icône « punaise » de la barre du haut du
    /// PiP le coupe ou le remet pour la durée de ce PiP).
    pip_on_top: bool,
    /// macOS : PiP demandé depuis le plein écran, en attente de la fin de sa sortie (début de l'attente, dernière
    /// taille vue, moment où elle a changé). Voir `VelkaApp::tick_pip_wait`.
    pip_wait: Option<(Instant, egui::Vec2, Instant)>,
    /// Dernière vérification du format de la fenêtre PiP.
    pip_fit_at: Instant,
    geometry_hold: Instant,
    last_save: Instant,
    /// Demande d'une seconde instance, à appliquer (`run_pending`).
    demande: Option<Box<crate::cli::Cli>>,
    // Chat
    chat: ChatState,
    chat_client: Option<ChatClient>,
    emotes: Emotes,
    avatars: crate::avatars::Avatars,
    thumbs: crate::thumbs::Thumbs,
    chat_jump: bool,
    chat_input: String,
    /// Message auquel la saisie du chat répond (clic sur un pseudo).
    chat_reply: Option<crate::chat::saisie::Reponse>,
    chat_epoch: u64,
    generation: u64,
    /// Sonde de connexion pendant un live : dernier envoi, sonde en cours, échecs de suite.
    net_probe_at: Option<Instant>,
    net_probe_busy: bool,
    net_probe_fails: u8,
    /// Dernière relance d'un flux qui s'est arrêté pendant la lecture (live principal).
    relance_at: Option<Instant>,
    /// Image arrêtée et retour au direct après un blocage (live principal).
    suivi_direct: logique::suivi::SuiviDirect,
    // Multistream
    /// Lives de la page « Multistream » (au plus `multi::MULTI_MAX`), dans l'ordre d'ajout.
    multi: Vec<multi::Slot>,
    /// Dernier numéro de vignette donné (jamais réutilisé).
    multi_next: u64,
    /// Vignettes qui ont le son (une, ou plusieurs avec le réglage « Cumuler le son des lives en Multistream »), la plus récente en
    /// dernier ; et l'heure du dernier changement (contour d'accent affiché quelques secondes).
    multi_audio: Vec<u64>,
    multi_audio_at: Option<Instant>,
    /// Son passé à un autre live par une erreur, à rendre si l'ancien repart.
    multi_son_perdu: Option<multi::SonPerdu>,
    /// Lives qui avaient le son avant « Couper tous les sons » (rétablis par « Réactiver le son »).
    multi_muted: Vec<u64>,
    /// Plein écran d'un seul live du multistream (son numéro) ; `None` : toute la grille.
    multi_solo: Option<u64>,
    /// La page Multistream montre le choix des lives alors que certains jouent, en fond (Retour depuis eux).
    multi_choix: bool,
    /// Lecteurs créés d'avance, au calme (`logique/reserve.rs`) ; combien la page du multistream en demandera ; une création a échoué.
    reserve: Vec<Player>,
    /// Streamlink démarré, et live préparé, avant le clic (`logique/avance.rs`).
    avance: logique::avance::Avance,
    /// Le flux du lecteur principal a été préparé avant le clic.
    flux_prepare: bool,
    multi_a_creer: usize,
    reserve_ratee: bool,
    reserve_utile_a: Instant,
    /// Temps entre deux images qui se suivent (secondes), et heure de la dernière.
    rythme: f32,
    image_a: f64,
    lancee_a: Instant,
    /// Dernières couleurs rendues par `couleurs_du_live`.
    lueur_vives: Option<Glissantes>,
    /// Live du multistream dont la lueur prend les couleurs, et celui dont la vidéo est analysée.
    multi_lueur: Option<u64>,
    multi_analyse: Option<u64>,
    /// Lecteurs des lives retirés, prêts à resservir, détruits plus tard un par image
    /// (`multi_free_one`) pour ne pas figer l'interface.
    multi_dying: Vec<multi::Arrete>,
    /// Live du multistream repris dans le lecteur principal (vignette, lancement) : ses événements Streamlink arrivent
    /// encore en `Msg::MultiStream` et sont traités comme ceux du lecteur. Remis à zéro par `stop_stream`.
    multi_adopte: Option<(u64, u64)>,
    /// Chaîne dont le chat est ouvert sur la page Multistream (`tick_multi_chat`) ; `None` : pas de chat du multistream.
    multi_chat: Option<String>,
    /// Chat du multistream choisi avant sa fermeture (autre page, live seul), repris au retour.
    multi_saved_chat: Option<String>,
    /// Dernier live qui avait le son et état de « Suivre le son » vus par `tick_multi_chat` (changement = suivi).
    multi_son_vu: Option<u64>,
    multi_suivre_vu: bool,
    /// Lives mis de côté quand un live est ouvert seul (ou la fenêtre cachée), et celui qui avait le son : relancés au
    /// retour sur la page (en mémoire seulement).
    multi_saved: Vec<String>,
    multi_saved_audio: Vec<String>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

impl VelkaApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut settings = Settings::load();
        // Le minuteur de veille ne se garde pas d'un lancement à l'autre : il repart sur « Désactivé ».
        settings.sleep_timer = 0;
        if apercu_clair() {
            settings.theme = 2; // Clair, en mémoire seulement (l'aperçu n'écrit aucun réglage)
        }
        let (tx, rx) = channel();
        // Un clic sur une notification de live réveille l'interface, qui ouvre alors la chaîne (voir `ui`).
        crate::procs::set_notify_wake({
            let ctx = cc.egui_ctx.clone();
            move || ctx.request_repaint()
        });
        let maj_streamlink = logique::streamlink::MajStreamlink::au_demarrage();
        let rows: Vec<ToolRow> = Tool::ALL
            .iter()
            .map(|&tool| {
                let status = match tools::detect(tool, custom_path(&settings, tool))
                    .filter(|_| !apercu_outils())
                {
                    Some(_) => ToolStatus::Ready,
                    None => ToolStatus::Missing,
                };
                ToolRow { tool, status }
            })
            .collect();
        let all_ready = rows.iter().all(|r| matches!(r.status, ToolStatus::Ready));
        crate::i18n::set(settings.language);
        apply_scroll_speed(&cc.egui_ctx, settings.scroll_speed);
        apply_access(&cc.egui_ctx, &settings);
        let zoom0 = settings.ui_zoom;
        crate::polices::ensure(&cc.egui_ctx, false);
        apply_animations(&cc.egui_ctx, &settings);
        apply_on_top(&cc.egui_ctx, settings.on_top);
        // Diagnostic pour le support : carte graphique lue maintenant (le contexte OpenGL est actif), puis
        // version, Windows, carte graphique et composants écrits dans le journal, en arrière-plan.
        if let Some(gl) = cc.gl.as_ref() {
            crate::diag::set_gpu(gl);
        }
        crate::procs::dessin_prioritaire();
        // OpenGL avant 3.0 : la fenêtre s'ouvre mais la vidéo risque de rester noire ; prévenu une fois par lancement,
        // sans bloquer le démarrage.
        if crate::diag::gl_too_old() {
            crate::logging::log("OpenGL antérieur à 3.0 : la vidéo peut rester noire");
            if !crate::smoke::enabled() {
                let text = crate::i18n::tr("La carte graphique n'annonce pas OpenGL 3.0 : la vidéo peut rester noire. Mettez à jour le pilote de la carte graphique. Sur un bureau à distance ou une machine virtuelle, l'affichage peut ne pas être pris en charge.");
                crate::fils::lancer(move || crate::procs::message_box(text, true));
            }
        }
        {
            let (streamlink, libmpv) = (
                settings.streamlink_path.clone(),
                settings.libmpv_path.clone(),
            );
            crate::fils::lancer(move || {
                for line in crate::diag::collect(&streamlink, &libmpv).lines() {
                    crate::logging::log(&format!("Diagnostic : {line}"));
                }
            });
        }
        let now = Instant::now();
        if settings.fixed_volume_on {
            settings.volume = settings.fixed_volume.min(settings.volume_max);
        }
        let start_muted = settings.start_muted;
        let home_game0 = (settings.remember_game && !settings.home_game.is_empty())
            .then(|| settings.home_game.clone());
        let chemins_faux = logique::outils::chemins_faux(&settings);
        let mut app = Self {
            saved_settings: settings.clone(),
            settings,
            history: History::load(),
            view: if all_ready {
                View::Home
            } else {
                View::FirstRun
            },
            prev_view: View::Home,
            rows,
            busy: false,
            restarting: None,
            tools_check: tools::ToolsCheck::Idle,
            tools_latest: Vec::new(),
            tools_latest_at: None,
            tool_errors: Vec::new(),
            chemins_faux,
            tools_boot_checked: false,
            startup_ch_done: false,
            startup_editing: false,
            startup_draft: String::new(),
            tools_update_after_check: tools::take_update_pending(),
            maj_streamlink,
            input: String::new(),
            last_input: String::new(),
            input_changed: now,
            status_cache: HashMap::new(),
            vues_hors_ligne: HashSet::new(),
            viewer_stamp: HashMap::new(),
            status_inflight: false,
            twitch_injoignable: false,
            sonde_twitch: (None, false),
            multi_sonde: (None, false),
            actualise_a: None,
            jeux_cherches: Default::default(),
            followed: Vec::new(),
            vod_chaine: None,
            vods: HashMap::new(),
            vods_at: HashMap::new(),
            vods_inconnues: HashSet::new(),
            vod_visite: None,
            vod_avant: None,
            clips_perimes: HashMap::new(),
            chat_ferme_pour: None,
            planning: None,
            planning_at: None,
            planning_de: Vec::new(),
            planning_en_cours: false,
            planning_echec: false,
            vod_periode: 2,
            vod_recherche: String::new(),
            vod_recherche_at: Instant::now(),
            vod_clips: false,
            home_game: home_game0,
            recs: None,
            recs_inflight: false,
            populaires: None,
            populaires_inflight: false,
            rejeu: None,
            parcourir: Default::default(),
            reprises: crate::reprises::Reprises::load(),
            relu_a: now,
            installation: Default::default(),
            lang_list_shown: false,
            overlay_base: View::Home,
            corners_done: false,
            capture_shortcut: None,
            quitting: false,
            tray_on: false,
            tray_lang: 0,
            hidden_in_tray: None,
            settings_tab: 0,
            settings_query: String::new(),
            cache_size: None,
            zoom_applied: zoom0,
            settings_info_inflight: false,
            startup_on: None,
            startup_busy: false,
            cache_clearing: false,
            nav_cur: NavPoint::Home,
            nav_back: Vec::new(),
            nav_fwd: Vec::new(),
            follows_state: FollowsState::Idle,
            follows_at: None,
            follows_names_at: None,
            suggest_want: String::new(),
            suggest_want_at: now,
            suggest_for: String::new(),
            suggest_inflight: false,
            suggestions: Vec::new(),
            last_status_req: None,
            vue_relevee: View::FirstRun,
            crash_report: crate::crash::read(),
            crash_copied: false,
            diag_copied: false,
            status_start: now
                + logique::statuts::first_status_delay(crate::cli::current().wait_pid.is_some()),
            poll_jitter: Duration::ZERO,
            last_activity: now,
            identity_at: None,
            get_proc: cc.get_proc_address.clone(),
            player: None,
            stream: None,
            vod_resolve_stop: None,
            watch: None,
            paused: false,
            muted: start_muted,
            volume_avant: Default::default(),
            multi_volumes_avant: Default::default(),
            controls_seen: now,
            auth_code: None,
            auth_cancel: None,
            auth_error: None,
            auth_error_at: None,
            auth_cancelled_at: None,
            token_refresh_inflight: false,
            token_retry_at: None,
            update_info: apercu_maj(),
            update_progress: None,
            update_error: None,
            update_checked: None,
            update_inflight: false,
            update_manual: false,
            update_check: maj::UpdateCheck::Idle,
            support_visible: false,
            uninstalling: false,
            pending_channel: None,
            pending_pip: false,
            cli_guard: None,
            volume_toast: None,
            brefs: Vec::new(),
            shot_check: None,
            shot_dossier: None,
            shot_pick: None,
            shot_dir_check: Instant::now(),
            shot_dir_rx: None,
            shot_dir_lost: false,
            shot_dir_err: false,
            tech_info: false,
            tech_cache: None,
            sleep_deadline: None,
            scale_default: None,
            video_opts_set: false,
            audio_devices: Vec::new(),
            audio_dev_check: Instant::now(),
            audio_dev_set: false,
            audio_dev_lost: false,
            audio_dev_tried: false,
            audio_dev_rx: None,
            audio_dev_voulus: false,
            chat_extras: None,
            extras_req: None,
            autour_req: None,
            autour_echecs: 0,
            extras_reprise: None,
            vod_coupee: None,
            extras_cache: Vec::new(),
            extras_cle: None,
            chat_ouvert: None,
            chats_gardes: Vec::new(),
            volume_acc: 0.0,
            last_video_rect: egui::Rect::NOTHING,
            fullscreen: false,
            pip: false,
            pip_restore: None,
            pip_was_maximized: false,
            min_size_sent: None,
            pip_on_top: true,
            pip_wait: None,
            pip_fit_at: now,
            geometry_hold: now,
            last_save: now,
            demande: None,
            chat: ChatState::new(),
            chat_client: None,
            emotes: Emotes::new(&cc.egui_ctx),
            avatars: crate::avatars::Avatars::new(&cc.egui_ctx),
            thumbs: crate::thumbs::Thumbs::new(&cc.egui_ctx),
            chat_jump: false,
            chat_input: String::new(),
            chat_reply: None,
            chat_epoch: 0,
            generation: 0,
            net_probe_at: None,
            net_probe_busy: false,
            net_probe_fails: 0,
            relance_at: None,
            suivi_direct: Default::default(),
            multi: Vec::new(),
            multi_next: 0,
            multi_audio: Vec::new(),
            multi_audio_at: None,
            multi_son_perdu: None,
            multi_muted: Vec::new(),
            multi_solo: None,
            multi_choix: false,
            reserve: Vec::new(),
            avance: Default::default(),
            flux_prepare: false,
            multi_a_creer: 0,
            reserve_ratee: false,
            reserve_utile_a: now,
            rythme: 1.0 / 60.0,
            image_a: 0.0,
            lancee_a: now,
            lueur_vives: None,
            multi_lueur: None,
            multi_analyse: None,
            multi_dying: Vec::new(),
            multi_adopte: None,
            multi_chat: None,
            multi_saved: Vec::new(),
            multi_saved_chat: None,
            multi_son_vu: None,
            multi_suivre_vu: false,
            multi_saved_audio: Vec::new(),
            tx,
            rx,
        };
        app.attendre_les_demandes(&cc.egui_ctx);
        app.apply_cli(&cc.egui_ctx, crate::cli::current());
        app.init_support_reminder();
        app
    }

    /// Remet réglages, favoris et historique à zéro (les outils restent installés).
    fn reset_all(&mut self, ctx: &egui::Context) {
        if self.watch.is_some() {
            self.stop_watch(ctx);
        }
        // Le compte part avec le reste : jeton révoqué, chaînes suivies oubliées (elles restaient dans le menu), chat en lecture seule.
        self.logout();
        let avant = std::mem::take(&mut self.settings);
        self.cli_guard = None;
        self.history = History::default();
        self.history.enregistrer();
        self.status_cache.clear();
        self.vues_hors_ligne.clear();
        self.reprises = Default::default();
        self.reprises.enregistrer();
        crate::i18n::set(self.settings.language);
        apply_access(ctx, &self.settings);
        apply_on_top(ctx, self.settings.on_top);
        self.settings.clone().enregistrer();
        self.saved_settings = self.settings.clone();
        self.reappliquer_les_reglages(ctx, &avant);
        self.tools_check = tools::ToolsCheck::Idle;
        self.redetect_tools();
        self.view = View::Settings;
    }

    /// Ferme proprement l'application puis la relance. Le live est arrêté d'abord (flux et lecteur libérés) ; la
    /// fermeture normale enregistre les réglages et libère l'instance unique à la fin du processus. Un petit processus
    /// caché attend cette fin avant de relancer (voir `update::relaunch`). Refusé pendant une installation d'outil.
    fn restart_app(&mut self, ctx: &egui::Context) {
        if self.busy || self.restarting.is_some() {
            return;
        }
        if let Err(e) = crate::update::relaunch() {
            crate::logging::log(&format!("Redémarrage impossible : {e}"));
            self.dire(&e);
            return;
        }
        if self.watch.is_some() {
            self.stop_watch(ctx);
        }
        self.multi_stop_all();
        self.player = None;
        crate::logging::log("Redémarrage de l'application demandé");
        // La fenêtre se ferme après `RESTART_SHOW` (voir `tick_redemarrage`) : le temps de voir la barre de chargement.
        self.restarting = Some(Instant::now());
        ctx.request_repaint();
    }

    /// Supprime toutes les données de l'application, puis la ferme.
    fn uninstall(&mut self, ctx: &egui::Context) {
        if self.watch.is_some() {
            self.stop_watch(ctx);
        }
        self.multi_stop_all();
        self.player = None;
        self.uninstalling = true;
        if crate::uninstall::spawn_cleanup(&crate::logging::data_dir()) {
            crate::logging::log("Désinstallation demandée");
            crate::procs::forget_start_menu_shortcut();
            // Plus de démarrage avec Windows : sinon Windows chercherait encore l'application après la suppression.
            crate::procs::set_startup(false);
        } else {
            crate::logging::log("Désinstallation refusée : dossier non sûr");
            self.uninstalling = false;
            return;
        }
        self.quitting = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// Applique les options de la ligne de commande (au démarrage ou depuis une seconde instance).
    fn apply_cli(&mut self, ctx: &egui::Context, cli: &crate::cli::Cli) {
        // Les choix faits depuis la ligne de commande précédente sont ceux de l'utilisateur : ils restent.
        let before = self.persistable();
        cli.apply(&mut self.settings);
        self.cli_guard = Some((before, self.settings.clone()));
        if cli.on_top {
            apply_on_top(ctx, true);
        }
        if cli.channel.is_some() {
            self.pending_channel.clone_from(&cli.channel);
            self.pending_pip = cli.pip;
        } else if cli.pip && self.watch.is_some() {
            self.pending_pip = true;
        }
    }

    /// Demandes d'une seconde instance (un fichier), attendues dans un fil à part : lues sur celui qui dessine, elles pouvaient
    /// l'arrêter quand le disque était occupé (jusqu'à 59 ms, mesuré le 25/12/2026).
    fn attendre_les_demandes(&self, ctx: &egui::Context) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || loop {
            std::thread::sleep(DEMANDES);
            if let Some(cli) = crate::cli::take_inbox() {
                if tx.send(Msg::Demande(Box::new(cli))).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
    }

    /// Ouvre la chaîne demandée dès que l'application est prête (outils installés).
    fn run_pending(&mut self, ctx: &egui::Context) {
        // Rafraîchissement lent : ce qui dépend de l'heure avance même en veille.
        ctx.request_repaint_after(Duration::from_secs(2));
        if self.relu_a.elapsed() >= Duration::from_secs(2) {
            self.relu_a = Instant::now();
            self.relire_les_fichiers();
        }
        if let Some(cli) = self.demande.take() {
            for w in &cli.warnings {
                crate::logging::log(&format!("Ligne de commande : {w}"));
            }
            self.apply_cli(ctx, &cli);
        }
        if self.view != View::FirstRun {
            if let Some(login) = self.pending_channel.take() {
                self.start_watch(ctx, login);
            }
        }
        if self.pending_pip && self.view == View::Watch && !self.pip {
            self.pending_pip = false;
            self.enter_pip(ctx);
        }
        self.tick_pip_wait(ctx);
    }

    /// Historique et reprises tenus par un autre programme au démarrage : relus dès qu'ils sont libres, puis enregistrés avec ce qui
    /// s'est passé depuis.
    fn relire_les_fichiers(&mut self) {
        if self.history.non_lu && self.history.relire(&crate::history::history_path()) {
            self.history.enregistrer();
        }
        if self.reprises.non_lues && self.reprises.relire(&crate::reprises::fichier()) {
            self.reprises.enregistrer();
        }
    }

    // ---------- Outils ----------

    /// Photos de profil des favoris, des récents et de la chaîne en cours (chacune une seule fois).
    fn request_avatars(&mut self) {
        let logins = self
            .settings
            .favorites
            .iter()
            .chain(self.history.items.iter());
        for l in logins {
            self.avatars.request(l);
        }
        if let Some(w) = &self.watch {
            self.avatars.request(&w.login);
        }
        for l in self.live_followed(20) {
            self.avatars.request(&l);
        }
    }

    // ---------- Navigation (Précédent / Suivant) ----------

    /// Retour, partout (bouton, Échap, bouton Précédent de la souris) : la page réellement d'avant, telle qu'elle était, ou l'accueil
    /// s'il n'y en a pas. Les Réglages, posés sur une page, se ferment.
    pub(super) fn go_back(&mut self, ctx: &egui::Context) {
        if self.view == View::Settings {
            self.view = self.page_active();
            return;
        }
        if !self.nav_pas(ctx, true) {
            self.nav_vers(ctx, NavPoint::Home, true);
        }
    }

    // ---------- Couleurs du live ----------

    /// Deux couleurs vives du live mis en avant, pour la lueur (réglage `player_glow` : 0 aucune, 1 aperçu du live, 2 suit la vidéo).
    /// Elles glissent vers chaque nouvelle mesure, d'un live à l'autre aussi. `None` : rien à peindre (autre page, un seul live en
    /// plein écran, PiP, couleurs pas encore connues).
    pub(super) fn couleurs_du_live(&mut self, ctx: &egui::Context) -> Option<[egui::Color32; 2]> {
        let mode = self.settings.player_glow.min(2);
        let page = self.page_active();
        let au_multi = mode > 0 && self.lives_du_multi_affiches() && self.multi_solo.is_none();
        let lecteur = mode > 0 && page == View::Watch && !self.fullscreen && !self.pip;
        // Suit la vidéo : seulement quand une image est à l'écran (pas en audio seul, pas pendant la connexion).
        let video = lecteur
            && mode == 2
            && self.settings.quality != 3
            && self
                .watch
                .as_ref()
                .is_some_and(|w| w.state == WatchState::Playing && w.image_attendue.is_none());
        if let Some(p) = &self.player {
            p.suivre_couleurs(video);
        }
        let choisi = if au_multi {
            self.multi_en_avant()
        } else {
            None
        };
        self.multi_suivre_couleurs(choisi.filter(|_| mode == 2));
        let (cle, mesure) =
            if let Some(s) = choisi.and_then(|id| self.multi.iter().find(|s| s.id == id)) {
                let joue = s.player.as_ref().filter(|_| mode == 2);
                (s.login.clone(), joue.and_then(Player::couleurs))
            } else if lecteur {
                // VOD : couleurs de sa vignette, pas de l'aperçu du direct (ou de l'image « hors ligne ») de la chaîne.
                let cle = self.watch.as_ref().map(|w| match &w.vod {
                    Some(v) if !v.thumb_url.is_empty() => v.thumb_url.clone(),
                    _ => w.login.clone(),
                })?;
                let p = self.player.as_ref().filter(|_| video);
                (cle, p.and_then(Player::couleurs))
            } else {
                self.lueur_vives = None;
                return None;
            };
        self.thumbs.get(&cle); // garde l'aperçu (et ses couleurs) à jour tant que le live est affiché
        let connue = mesure.or_else(|| self.thumbs.vives(&cle));
        // Pas encore connues : celles d'avant restent. La première lueur monte depuis le fond.
        let montrees = match (self.lueur_vives, connue) {
            (v, None) => v?,
            (v, Some(cible)) => {
                // Le multistream est toujours en thème noir.
                let _sombre = au_multi.then(interface::style::Sombre::entrer);
                let fond = [interface::style::palette().fond; 2];
                let v = v.unwrap_or_else(|| en_glissantes(fond));
                let dt = ctx.input(|i| i.stable_dt);
                let suite = glisser_les_couleurs(v, en_glissantes(cible), dt);
                if suite != v {
                    // Jamais `request_repaint` : les couleurs bougent sans cesse quand la lueur suit la vidéo, et toute la fenêtre
                    // était dessinée au rythme de l'écran (358 images/s, un cœur entier, mesuré le 22/12/2026). Les images de la
                    // vidéo font déjà redessiner ; ce délai ne sert qu'en pause.
                    ctx.request_repaint_after(LUEUR_PAS);
                }
                suite
            }
        };
        self.lueur_vives = Some(montrees);
        Some(montrees.map(|[r, g, b]| egui::Color32::from_rgb(r as u8, g as u8, b as u8)))
    }

    // ---------- Recommandations ----------

    /// Chaînes à proposer quand `login` est hors ligne ou vient de se terminer (voir `twitch::rank_recommendations`).
    /// Lance au besoin la recherche des lives du même jeu et des lives les plus regardés.
    pub(super) fn recommendations(
        &mut self,
        ctx: &egui::Context,
        login: &str,
        known_game: Option<&str>,
    ) -> Vec<twitch::StreamRec> {
        let have = self.recs.as_ref().is_some_and(|r| r.login == login);
        if !have && !self.recs_inflight {
            self.recs_inflight = true;
            let (tx, ctx, login, game) = (
                self.tx.clone(),
                ctx.clone(),
                login.to_string(),
                known_game.map(str::to_string),
            );
            crate::fils::lancer(move || {
                let game = game.or_else(|| twitch::fetch_channel_game(&login));
                let same = game
                    .as_deref()
                    .map(|g| twitch::fetch_streams_list(Some(g)))
                    .unwrap_or_default();
                let top = twitch::fetch_streams_list(None);
                let _ = tx.send(Msg::Recs(login, game, same, top));
                ctx.request_repaint();
            });
        }
        let (game, same, top) = match self.recs.as_ref().filter(|r| r.login == login) {
            Some(r) => (
                r.game.clone().or_else(|| known_game.map(str::to_string)),
                r.same_game.clone(),
                r.top.clone(),
            ),
            None => (known_game.map(str::to_string), Vec::new(), Vec::new()),
        };
        let mut seen: Vec<&String> = Vec::new();
        let mut followed_live: Vec<twitch::StreamRec> = Vec::new();
        for l in self.settings.favorites.iter().chain(self.followed.iter()) {
            if seen.contains(&l) {
                continue;
            }
            seen.push(l);
            if let Some((_, LiveStatus::Live { viewers, game, .. })) = self.status_cache.get(l) {
                followed_live.push(twitch::StreamRec {
                    login: l.clone(),
                    viewers: *viewers,
                    game: game.clone(),
                });
            }
        }
        twitch::rank_recommendations(
            game.as_deref(),
            &followed_live,
            &same,
            &top,
            login,
            self.settings.recs_limit(),
        )
    }

    // ---------- Plein écran, PiP, raccourcis ----------

    /// Touche d'une action : celle choisie dans les réglages, sinon la touche par défaut ; `None` si désactivée.
    pub(super) fn shortcut_key(&self, action: &str) -> Option<egui::Key> {
        match self.settings.shortcuts.get(action) {
            Some(name) if name.is_empty() => None,
            Some(name) => egui::Key::from_name(name),
            None => {
                let key = SHORTCUTS
                    .iter()
                    .find(|(id, _, _)| *id == action)
                    .map(|(_, _, k)| *k)?;
                // Une touche par défaut déjà choisie pour une autre action (ex. S réaffectée avant l'ajout de la
                // capture d'écran) est laissée à cette action : une touche ne sert qu'à une seule action.
                let taken = self.settings.shortcuts.iter().any(|(other, name)| {
                    other != action && egui::Key::from_name(name) == Some(key)
                });
                (!taken).then_some(key)
            }
        }
    }
}

/// Moyenne glissante du temps entre deux images. Une attente (rien à dessiner) ou une image isolée n'y comptent pas.
fn rythme(avant: f32, dt: f64) -> f32 {
    const ECRANS: std::ops::RangeInclusive<f32> = 0.0015..=0.021;
    let dt = dt as f32;
    if ECRANS.contains(&dt) {
        avant + (dt - avant) * 0.1
    } else {
        avant
    }
}

fn custom_path(s: &Settings, tool: Tool) -> &str {
    match tool {
        Tool::Streamlink => &s.streamlink_path,
        Tool::Libmpv => &s.libmpv_path,
    }
}

/// Égalisation dynamique du volume (`dynaudnorm`). Fenêtre courte (`g`) : le filtre retient environ
/// `f × g` ms d'audio avant sa première sortie, et mpv n'ouvre la sortie audio (donc ne montre la première image,
/// `video-sync=audio`) qu'à ce moment. Avec `f=250:g=31` la vidéo restait figée ~6 s à chaque live ; ici moins d'1 s.
const NORMALIZE_FILTER: &str = "lavfi=[dynaudnorm=f=150:g=9:p=0.9]";

/// Filtre audio mpv : égalisation dynamique du volume, ou aucun filtre.
fn audio_filter(on: bool) -> &'static str {
    if on {
        NORMALIZE_FILTER
    } else {
        ""
    }
}

/// Applique la taille de l'interface, et clair ou sombre selon le réglage « thème ». Couleurs, contraste élevé et focus renforcé :
/// `interface::style::suivre`, à chaque image.
pub(crate) fn apply_access(ctx: &egui::Context, s: &Settings) {
    ctx.set_theme(match s.theme {
        2 => egui::ThemePreference::Light,
        crate::config::THEME_SYSTEM => egui::ThemePreference::System,
        _ => egui::ThemePreference::Dark,
    });
    ctx.set_zoom_factor(s.ui_zoom);
}

/// Applique le niveau d'animations choisi (`Settings::motion_level` : complet, réduit, désactivé). Le réglage d'animations de
/// Windows n'est volontairement jamais lu.
pub(crate) fn apply_animations(ctx: &egui::Context, s: &Settings) {
    use egui::style::ScrollAnimation;
    use interface::style::{GLISSEMENT, OUVERTURE};
    let (secs, defilement) = if s.animations {
        (OUVERTURE, ScrollAnimation::duration(GLISSEMENT))
    } else {
        (0.0, ScrollAnimation::none())
    };
    ctx.global_style_mut(|s| {
        s.animation_time = secs;
        s.scroll_animation = defilement;
    });
}

/// 75 px par ligne de molette à 1,0 × (egui lisse lui-même le mouvement : rapide mais fluide).
fn apply_scroll_speed(ctx: &egui::Context, speed: f32) {
    ctx.options_mut(|o| o.input_options.line_scroll_speed = 75.0 * speed.clamp(0.5, 3.0));
}

fn apply_on_top(ctx: &egui::Context, on_top: bool) {
    ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if on_top {
        egui::WindowLevel::AlwaysOnTop
    } else {
        egui::WindowLevel::Normal
    }));
}

impl eframe::App for VelkaApp {
    /// Le rythme réel de l'écran, pour la première image d'un mouvement : egui la compte à 1/60 s, et sur un écran à 360 Hz un survol
    /// sautait d'un coup de la moitié de son chemin.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        let Some(t) = raw.time else { return };
        self.rythme = rythme(self.rythme, t - std::mem::replace(&mut self.image_a, t));
        raw.predicted_dt = self.rythme;
    }

    /// eframe l'appelle avant chaque `ui` (qui fait tout : `tick_all`), et seul quand la fenêtre est cachée (réduite,
    /// recouverte) : la logique de fond tourne alors ici.
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().visible()) == Some(false) {
            self.tick_fond(ctx);
            self.emotes.poll_fond(ctx, frame.gl().map(|gl| &**gl));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Zone vidéo OpenGL d'un lecteur détruit (fenêtre cachée, redémarrage) : supprimée ici, contexte courant (S5).
        if let Some(gl) = frame.gl() {
            crate::mpv::free_dropped(gl);
        }
        // Lecteurs du multistream retirés : un détruit par image (contexte OpenGL courant).
        self.multi_free_one(&ctx);
        // Retour arrière des mises à jour (S7) : démarrage confirmé après quelques secondes de fonctionnement
        // (en tête de fonction : plein écran et mini-lecteur sortent de `ui` plus bas).
        if let Some(left) = crate::update::trial_tick() {
            ctx.request_repaint_after(left);
        }
        // Mac, tous les écrans endormis (capot fermé, écran en veille) : personne ne voit la fenêtre, et sans
        // synchronisation d'écran egui dessinait jusqu'à 1 350 images/s (mesuré le 17/12/2026). Même traitement
        // qu'une fenêtre réduite : logique de fond, vidéo coupée au bout de 3 s, le son continue.
        if crate::procs::ecrans_endormis() {
            self.tick_fond(&ctx);
            self.emotes.poll_fond(&ctx, frame.gl().map(|gl| &**gl));
            ctx.request_repaint_after(Duration::from_millis(500));
            return;
        }
        if ctx.input(|i| !i.events.is_empty() || i.pointer.is_moving()) {
            self.last_activity = Instant::now();
        }
        self.tick_zoom(&ctx);
        self.lang_list_shown = false;
        if self.view != View::Settings {
            self.overlay_base = self.view;
        }
        if !std::mem::replace(&mut self.corners_done, true) {
            crate::procs::round_window_corners();
            crate::procs::proteger_la_boucle();
        }
        self.tick_all(&ctx);
        self.dessiner(ui, &ctx);
        self.apres_dessin(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.noter_position_vod();
        self.relire_les_fichiers();
        crate::update::confirm(); // fermée normalement : la version démarre, l'ancienne n'est plus utile
        crate::procs::remove_tray_icon();
        // Aperçu : aucun réglage écrit. Désinstallation : rien à enregistrer, le dossier va être supprimé.
        if !apercu_outils() && !self.uninstalling {
            self.persistable().enregistrer();
        }
        // `fast_exit` termine le processus aussitôt : tout doit être sur le disque avant.
        if !crate::ecrivain::finir(Duration::from_secs(10)) {
            crate::logging::log("Fermeture : le disque ne répond pas, enregistrement incomplet");
        }
        self.fast_exit();
    }
}

impl VelkaApp {
    /// Fermeture après un live (seul ou multistream) : une fois les réglages enregistrés, les Streamlink sont arrêtés
    /// puis le processus se termine aussitôt, sans attendre la destruction des lecteurs libmpv (plusieurs centaines de
    /// millisecondes chacun, fenêtre figée pendant ce temps ; et sortie parfois bloquée sous Windows). Rien d'autre n'attend la fin normale : réglages, historique et journal sont déjà
    /// écrits sur le disque. Sans lecteur créé, la fermeture reste la fermeture normale.
    fn fast_exit(&mut self) {
        let had_video = self.player.is_some()
            || self.reserve.len() + self.multi.len() + self.multi_dying.len() > 0;
        // `Drop` de `Stream` tue Streamlink (sur Mac et Linux, rien d'autre ne le ferait après un arrêt immédiat).
        self.stream = None;
        self.avance.vider();
        self.multi_kill_streams();
        if had_video && !crate::smoke::enabled() {
            crate::logging::log("Fermeture rapide après un live");
            crate::procs::terminate_now();
        }
    }
}

#[cfg(test)]
mod tests_du_rythme {
    #[test]
    fn suit_l_ecran_sans_les_attentes() {
        let mut r = 1.0 / 60.0;
        for _ in 0..60 {
            r = super::rythme(r, 1.0 / 360.0);
            r = super::rythme(r, 2.0);
        }
        assert!((r - 1.0 / 360.0).abs() < 0.0002, "{r}");
    }
}

#[cfg(test)]
mod tests_de_la_lueur {
    use super::*;

    /// Du bleu au jaune : aucun saut, même durée à 30 ou à 360 images par seconde, et on y arrive.
    #[test]
    fn les_couleurs_glissent() {
        let bleu = en_glissantes([egui::Color32::from_rgb(20, 40, 220); 2]);
        let jaune = en_glissantes([egui::Color32::from_rgb(240, 220, 30); 2]);
        let apres = |rythme: u16, secs: f32| {
            let dt = 1.0 / f32::from(rythme);
            let mut v = bleu;
            for _ in 0..(secs * f32::from(rythme)) as u32 {
                let suite = glisser_les_couleurs(v, jaune, dt);
                let pas = (suite[0][0] - v[0][0]).abs();
                assert!(pas <= 220.0 * dt / 0.6 + 0.5, "saut de {pas}");
                v = suite;
            }
            v
        };
        let (lent, vite) = (apres(30, 0.6), apres(360, 0.6));
        assert!((lent[0][0] - vite[0][0]).abs() < 4.0, "{lent:?} {vite:?}");
        assert!(vite[0][0] > 120.0 && vite[0][0] < 200.0);
        assert_eq!(apres(60, 5.0), jaune);
    }
}
