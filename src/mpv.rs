//! Bindings minimaux de libmpv (chargée dynamiquement) et rendu OpenGL dans egui.
//!
//! Principe : mpv dessine dans un FBO propre à la taille de la zone vidéo, puis ce FBO est
//! copié (blit) dans la zone prévue de la fenêtre pendant le `PaintCallback` d'egui. Les
//! contrôles egui peuvent donc être superposés à la vidéo.
use eframe::egui;
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod valeurs;
pub use valeurs::AU_BOUT;
use valeurs::{Valeurs, CHARGER, SEEK};

type Handle = *mut c_void;

/// Fonction de chargement des symboles OpenGL fournie par eframe.
pub type GetProc = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

#[repr(C)]
struct RenderParam {
    kind: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct OpenGlInitParams {
    get_proc_address: extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
struct OpenGlFbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

/// `mpv_event` et, pour une valeur demandée, `mpv_event_property`.
#[repr(C)]
struct Evenement {
    id: c_int,
    erreur: c_int,
    demande: u64,
    donnees: *mut c_void,
}

#[repr(C)]
struct EvenementValeur {
    nom: *const c_char,
    format: c_int,
    donnees: *mut c_void,
}

const EVENEMENT_AUCUN: c_int = 0;
const EVENEMENT_VALEUR: c_int = 3;
const EVENEMENT_REGLAGE: c_int = 4;
const EVENEMENT_COMMANDE: c_int = 5;
/// `MPV_EVENT_END_FILE` : plus rien ne joue ; `mpv_event_end_file` commence par la raison.
const EVENEMENT_FIN: c_int = 7;
/// `MPV_END_FILE_REASON_ERROR` : adresse refusée, protocole ou format inconnu.
const FIN_EN_ERREUR: c_int = 4;
/// `MPV_EVENT_PLAYBACK_RESTART` : la lecture reprend, après un chargement ou un saut.
const EVENEMENT_REPRISE: c_int = 21;
const FORMAT_TEXTE: c_int = 1;

/// `MPV_ERROR_OPTION_NOT_FOUND` (client.h) : option inconnue de cette libmpv.
const MPV_ERROR_OPTION_NOT_FOUND: c_int = -5;

const PARAM_API_TYPE: c_int = 1;
const PARAM_OPENGL_INIT_PARAMS: c_int = 2;
const PARAM_OPENGL_FBO: c_int = 3;
const PARAM_FLIP_Y: c_int = 4;
/// `MPV_RENDER_PARAM_NEXT_FRAME_INFO`, lu par `mpv_render_context_get_info`.
const PARAM_PROCHAINE_IMAGE: c_int = 11;
/// `MPV_RENDER_FRAME_INFO_PRESENT` et `_REDRAW` : une image attend ; ce n'est que l'ancienne, ou un fond, à redessiner.
const IMAGE_PRESENTE: u64 = 1;
const IMAGE_REDESSINEE: u64 = 2;

/// `mpv_render_frame_info`.
#[repr(C)]
#[derive(Default)]
struct ProchaineImage {
    drapeaux: u64,
    heure: i64,
}

/// Fonctions de libmpv ; la bibliothèque reste chargée tant que cette structure existe.
struct Lib {
    create: unsafe extern "C" fn() -> Handle,
    initialize: unsafe extern "C" fn(Handle) -> c_int,
    set_option_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    set_property_async:
        unsafe extern "C" fn(Handle, u64, *const c_char, c_int, *mut c_void) -> c_int,
    get_property_async: unsafe extern "C" fn(Handle, u64, *const c_char, c_int) -> c_int,
    wait_event: unsafe extern "C" fn(Handle, f64) -> *mut Evenement,
    get_property_string: unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char,
    free: unsafe extern "C" fn(*mut c_void),
    command_async: unsafe extern "C" fn(Handle, u64, *mut *const c_char) -> c_int,
    terminate_destroy: unsafe extern "C" fn(Handle),
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    rc_create: unsafe extern "C" fn(*mut Handle, Handle, *mut RenderParam) -> c_int,
    rc_render: unsafe extern "C" fn(Handle, *mut RenderParam) -> c_int,
    rc_update: unsafe extern "C" fn(Handle) -> u64,
    rc_get_info: unsafe extern "C" fn(Handle, RenderParam) -> c_int,
    rc_set_update_callback:
        unsafe extern "C" fn(Handle, Option<extern "C" fn(*mut c_void)>, *mut c_void),
    rc_free: unsafe extern "C" fn(Handle),
    _lib: libloading::Library,
}

impl Lib {
    fn load(path: &Path) -> Result<Self, String> {
        // SAFETY : chargement d'une DLL choisie par l'utilisateur ou installée par l'application.
        unsafe {
            let lib = libloading::Library::new(path).map_err(|e| {
                format!("{} {e}", crate::i18n::tr("Impossible de charger libmpv :"))
            })?;
            macro_rules! sym {
                ($name:literal) => {
                    *lib.get(concat!($name, "\0").as_bytes()).map_err(|e| {
                        format!(
                            "{} {} ({e})",
                            crate::i18n::tr("Fonction libmpv manquante :"),
                            $name
                        )
                    })?
                };
            }
            Ok(Self {
                create: sym!("mpv_create"),
                initialize: sym!("mpv_initialize"),
                set_option_string: sym!("mpv_set_option_string"),
                set_property_async: sym!("mpv_set_property_async"),
                get_property_async: sym!("mpv_get_property_async"),
                wait_event: sym!("mpv_wait_event"),
                get_property_string: sym!("mpv_get_property_string"),
                free: sym!("mpv_free"),
                command_async: sym!("mpv_command_async"),
                terminate_destroy: sym!("mpv_terminate_destroy"),
                error_string: sym!("mpv_error_string"),
                rc_create: sym!("mpv_render_context_create"),
                rc_render: sym!("mpv_render_context_render"),
                rc_update: sym!("mpv_render_context_update"),
                rc_get_info: sym!("mpv_render_context_get_info"),
                rc_set_update_callback: sym!("mpv_render_context_set_update_callback"),
                rc_free: sym!("mpv_render_context_free"),
                _lib: lib,
            })
        }
    }

    fn err(&self, code: c_int) -> String {
        // SAFETY : mpv_error_string renvoie une chaîne statique.
        unsafe {
            let p = (self.error_string)(code);
            if p.is_null() {
                format!("erreur {code}")
            } else {
                CStr::from_ptr(p).to_string_lossy().into_owned()
            }
        }
    }
}

/// Ressources OpenGL de la zone vidéo (FBO + texture), créées à la demande.
#[derive(Default)]
struct GlRes {
    fbo: Option<glow::Framebuffer>,
    tex: Option<glow::Texture>,
    size: (i32, i32),
    /// Taille de la dernière image que mpv a rendue dans le FBO (à refaire si elle change).
    rendu_mpv: Option<(i32, i32)>,
    /// Vrai une fois le lecteur détruit : un rendu déjà programmé par egui ne doit plus toucher au contexte libéré.
    closed: bool,
    /// Lueur qui suit la vidéo : petite copie de l'image lue en différé.
    lueur: Lueur,
}

/// Taille de la copie réduite de l'image lue pour la lueur qui suit la vidéo (2 304 octets).
const LUEUR_TAILLE: (i32, i32) = (32, 18);
/// Intervalle entre deux lectures de l'image pour la lueur.
const LUEUR_PAS: Duration = Duration::from_millis(250);

/// Lueur qui suit la vidéo, au moindre coût : au plus 4 fois par seconde, la carte graphique réduit l'image rendue par
/// mpv à 32 × 18 pixels (`blit`), puis la copie dans un tampon (PBO) sans attendre ; le tampon est lu à la mesure
/// suivante, quand la copie est finie depuis longtemps, sans jamais bloquer l'affichage.
#[derive(Default)]
struct Lueur {
    /// Demandée par l'interface (réglage « Vidéo », page du lecteur).
    voulue: bool,
    fbo: Option<glow::Framebuffer>,
    tex: Option<glow::Texture>,
    pbo: Option<glow::Buffer>,
    /// Une copie attend dans le PBO.
    en_attente: bool,
    derniere: Option<Instant>,
    couleurs: Option<[egui::Color32; 2]>,
}

/// Ressources de lueur des lecteurs détruits (voir `DROPPED`).
type LueurLaissee = (
    Option<glow::Framebuffer>,
    Option<glow::Texture>,
    Option<glow::Buffer>,
);
static DROPPED_LUEUR: Mutex<Vec<LueurLaissee>> = Mutex::new(Vec::new());

/// FBO et texture d'un lecteur détruit, à supprimer côté OpenGL.
type Leftover = (Option<glow::Framebuffer>, Option<glow::Texture>);

/// Ressources laissées par les lecteurs détruits : `Player::drop` n'a pas le contexte OpenGL sous la
/// main, il les dépose ici et `free_dropped` les supprime à l'image suivante.
static DROPPED: Mutex<Vec<Leftover>> = Mutex::new(Vec::new());

/// Retire de `res` le FBO et la texture, et les met en file pour suppression.
fn queue_for_release(res: &mut GlRes, queue: &Mutex<Vec<Leftover>>) {
    let left: Leftover = (res.fbo.take(), res.tex.take());
    if left.0.is_some() || left.1.is_some() {
        if let Ok(mut q) = queue.lock() {
            q.push(left);
        }
    }
}

/// Vide la file et rend son contenu.
fn take_queue(queue: &Mutex<Vec<Leftover>>) -> Vec<Leftover> {
    queue
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default()
}

/// Supprime les FBO et textures des lecteurs détruits. À appeler à chaque image, contexte OpenGL courant
/// (début de `ui`) ; sans effet quand rien n'attend.
pub fn free_dropped(gl: &glow::Context) {
    let lueurs = DROPPED_LUEUR
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default();
    for (fbo, tex, pbo) in lueurs {
        // SAFETY : contexte OpenGL courant ; ces objets n'appartiennent plus à aucun lecteur.
        unsafe {
            if let Some(f) = fbo {
                gl.delete_framebuffer(f);
            }
            if let Some(t) = tex {
                gl.delete_texture(t);
            }
            if let Some(b) = pbo {
                gl.delete_buffer(b);
            }
        }
    }
    for (fbo, tex) in take_queue(&DROPPED) {
        // SAFETY : contexte OpenGL courant (voir ci-dessus) ; ces objets n'appartiennent plus à aucun lecteur.
        unsafe {
            if let Some(f) = fbo {
                gl.delete_framebuffer(f);
            }
            if let Some(t) = tex {
                gl.delete_texture(t);
            }
        }
    }
}

struct Shared {
    lib: Arc<Lib>,
    rc: Handle,
    gl: Mutex<GlRes>,
    /// Une vraie image du flux chargé est dans le FBO (voir `image_neuve`).
    neuve: AtomicBool,
}

// SAFETY : les pointeurs mpv ne sont utilisés que depuis le fil d'interface (rendu) ;
// mpv gère lui-même ses accès concurrents.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

pub struct Player {
    lib: Arc<Lib>,
    handle: Handle,
    shared: Arc<Shared>,
    update_ctx: *mut egui::Context,
    valeurs: Mutex<Valeurs>,
    /// Flux à donner à mpv dès qu'il a arrêté le précédent.
    a_charger: Mutex<Option<String>>,
    /// `scale` d'origine, lu à la création : rien ne joue, la réponse est immédiate.
    pub agrandissement: Option<String>,
    /// Options que change le profil `low-latency`, avec leur valeur d'origine.
    origine: Vec<(String, String)>,
    /// Couleur de fond : `background-color`, ou `background` avant mpv 0.38.
    nom_du_fond: &'static str,
    /// Dernière taille de la zone vidéo (pixels) et moment de son dernier changement.
    track: Mutex<((i32, i32), Instant)>,
    /// Numéro de la dernière image d'interface où la vidéo a été dessinée (voir `keep_live`).
    last_paint: AtomicU64,
    /// Moment où la vidéo a été dessinée pour la dernière fois, et vidéo coupée depuis (voir `couper_si_cachee`).
    vue_a: Mutex<Instant>,
    video_coupee: AtomicBool,
    /// Vidéo rétablie après une coupure, image complète pas encore affichée (voir `image_complete`).
    reprise: AtomicBool,
    /// Flux chargé, sa première image pas encore affichée : jusque-là, la zone vidéo garde celle du flux d'avant.
    flux_neuf: AtomicBool,
    /// mpv a annoncé cette première image : la zone vidéo est redessinée exprès, et `Res::rendu_mpv` dira quand c'est fait.
    rendu_demande: AtomicBool,
    /// Fin de la destruction (arrêt du cœur de mpv) dans un fil à part : voir `destroy_in_background`.
    destroy_async: bool,
}

/// Fenêtre réduite (rien n'est dessiné, la vidéo n'avance plus) : passé ce délai, mpv cesse de la décoder, le son
/// continue. Mesuré à l'audit du 17/12/2026 : multistream ×4 en fond, 5,3 % de processeur et GPU à 92 %.
pub const COUPER_VIDEO_REDUITE: Duration = Duration::from_secs(3);
/// Fenêtre affichée, autre page (multistream en fond, mini-lecteur masqué) : la vidéo continue, rendue hors écran
/// (`keep_live`), et n'est coupée qu'après ce délai. Un aller-retour rapide entre les pages ne recharge rien : chaque
/// reprise relance le décodeur, plus lent qu'une image déjà prête, et 2 vignettes sur 4 repassaient en décodage
/// « copie » (d3d11va-copy au lieu de nvdec) en reprenant ensemble (mesuré le 18/12/2026).
pub const COUPER_VIDEO_PAGE: Duration = Duration::from_secs(60);

extern "C" fn on_update(ctx: *mut c_void) {
    // SAFETY : `ctx` est le Box<egui::Context> créé dans `Player::new`, libéré après rc_free.
    let ctx = unsafe { &*(ctx as *const egui::Context) };
    // Délai non nul : `request_repaint` fait dessiner deux images à egui, soit toute la fenêtre deux fois par image de chaque
    // live (345 à 354 par seconde au lieu de 128 à 212 pour quatre lives sur un écran à 360 Hz, mesuré le 22/12/2026).
    ctx.request_repaint_after(Duration::from_nanos(1));
}

extern "C" fn get_proc(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    // SAFETY : `ctx` pointe vers la fonction de chargement d'eframe pendant la création.
    unsafe {
        let f = &*(ctx as *const &dyn Fn(&CStr) -> *const c_void);
        f(CStr::from_ptr(name)) as *mut c_void
    }
}

/// Options de libmpv posées avant l'initialisation, dans cet ordre.
pub const MPV_OPTIONS: &[(&str, &str)] = &[
    ("vo", "libmpv"),
    ("hwdec", HWDEC),
    ("keep-open", "no"),
    ("osc", "no"),
    ("input-default-bindings", "no"),
    ("input-vo-keyboard", "no"),
    ("terminal", "no"),
    ("idle", "yes"),
    ("msg-level", "all=warn"),
    // Aucun script (Lua/JavaScript) et pas de yt-dlp : la libmpv Windows embarque LuaJIT et le hook ytdl, qui
    // lancerait un `yt-dlp` trouvé dans le PATH si l'ouverture du flux local échouait. Velka n'utilise ni l'un ni
    // l'autre (le flux vient de Streamlink).
    // Aucun sous-titre : certains lives portent des sous-titres automatiques (CEA-608) que Twitch n'affiche pas ;
    // mpv les montrait en haut à gauche.
    ("sid", "no"),
    ("sub-create-cc-track", "no"),
    ("load-scripts", "no"),
    ("ytdl", "no"),
    ("video-timing-offset", ATTENTE_IMAGE),
    // Velka donne déjà à l'image sa place, à son format (`fit_ratio`). À un pixel près, mpv ajoutait une bande au bord.
    ("keepaspect", "no"),
];

/// Avance (secondes) avec laquelle mpv annonce une image ; son rendu attend ensuite l'heure exacte, sur le fil de
/// l'interface. Par défaut 50 ms : l'interface restait bloquée presque tout le temps et suivait la cadence du live (60 images
/// par seconde, 30 pour un live à 30). Avec 4 ms, l'attente dépassait encore une image d'un écran à 360 Hz (3,4 ms) : un défilement
/// ou une animation sautait à chaque image du live. Avec 1 ms, plus rien ne saute, et la vidéo garde sa régularité (écart type de
/// 1,3 ms, 0,6 avant, moins que le pas de l'écran ; mesuré le 25/12/2026).
pub const ATTENTE_IMAGE: &str = "0.001";

/// Cache du démultiplexeur (avance, retour). Par défaut, mpv garde jusqu'à 150 Mio d'avance et 50 Mio de retour par
/// lecteur, alors qu'un live ne se rembobine pas dans Velka. Mesuré le 17/12/2026 : −186 Mo par live, toujours 60 i/s.
pub const CACHE_LIVE: (&str, &str) = ("16MiB", "4MiB");
/// VOD : plus d'avance, pour passer une coupure du réseau, et de quoi revenir un peu en arrière sans recharger.
pub const CACHE_VOD: (&str, &str) = ("64MiB", "16MiB");

/// Valeur de `hwdec` pour le réglage du décodage matériel : 0 automatique, 1 activé (essaie tous les décodeurs de la carte graphique ; mpv
/// revient seul au décodage normal s'ils échouent), 2 désactivé.
pub fn decodage(mode: u8) -> &'static str {
    match mode {
        0 => HWDEC,
        1 => "auto",
        _ => "no",
    }
}

const HWDEC: &str = "auto-safe";

/// `MPV_OPTIONS` sous la forme attendue par `Player::new`.
pub fn default_options() -> Vec<(String, String)> {
    let mut o: Vec<_> = MPV_OPTIONS
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    if cfg!(target_os = "linux") {
        let certificats = CERTIFICATS.iter().find(|f| Path::new(f).is_file());
        o.extend(certificats.map(|f| ("tls-ca-file".to_owned(), (*f).to_owned())));
    }
    o
}

/// Certificats du système, pour les adresses « https » (VOD et clips, que mpv lit et vérifie lui-même). Leur place change d'une
/// distribution à l'autre, et l'OpenSSL de la libmpv Linux ne connaît que celle de Debian. Dans l'ordre : Debian, Ubuntu, Mint et
/// Arch ; Fedora ; openSUSE ; NixOS ; Alpine.
const CERTIFICATS: [&str; 5] = [
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/ssl/ca-bundle.pem",
    "/etc/ssl/certs/ca-bundle.crt",
    "/etc/ssl/cert.pem",
];

/// Liste des sorties audio (`audio-device-list`), par un lecteur sans image ni son, détruit aussitôt. Attend mpv : jamais depuis le fil
/// qui dessine.
pub fn sorties_audio(dll: &Path) -> Option<String> {
    let lib = Lib::load(dll).ok()?;
    let nom = cstr("audio-device-list").ok()?;
    // SAFETY : appels C documentés de l'API client de libmpv ; le lecteur n'est connu que de cette fonction.
    unsafe {
        let handle = (lib.create)();
        if handle.is_null() {
            return None;
        }
        for (k, v) in [("vo", "null"), ("config", "no"), ("terminal", "no")] {
            if let (Ok(k), Ok(v)) = (cstr(k), cstr(v)) {
                (lib.set_option_string)(handle, k.as_ptr(), v.as_ptr());
            }
        }
        let mut liste = None;
        if (lib.initialize)(handle) >= 0 {
            let p = (lib.get_property_string)(handle, nom.as_ptr());
            if !p.is_null() {
                liste = Some(CStr::from_ptr(p).to_string_lossy().into_owned());
                (lib.free)(p.cast());
            }
        }
        (lib.terminate_destroy)(handle);
        liste
    }
}

impl Player {
    /// À appeler sur le fil d'interface, contexte OpenGL courant (création de l'application).
    pub fn new(
        get_addr: GetProc,
        egui_ctx: &egui::Context,
        dll: &Path,
        log_file: Option<&Path>,
        opts: &[(String, String)],
    ) -> Result<Self, String> {
        let lib = Arc::new(Lib::load(dll)?);
        // SAFETY : appels C documentés de l'API client de libmpv.
        unsafe {
            let handle = (lib.create)();
            if handle.is_null() {
                return Err(crate::i18n::tr("Le lecteur n'a pas pu démarrer.").into());
            }
            let mut p = Self {
                lib: lib.clone(),
                handle,
                shared: Arc::new(Shared {
                    lib: lib.clone(),
                    rc: ptr::null_mut(),
                    gl: Mutex::default(),
                    neuve: AtomicBool::new(false),
                }),
                update_ctx: ptr::null_mut(),
                valeurs: Mutex::default(),
                a_charger: Mutex::default(),
                agrandissement: None,
                origine: Vec::new(),
                nom_du_fond: "background-color",
                track: Mutex::new(((0, 0), Instant::now())),
                last_paint: AtomicU64::new(0),
                vue_a: Mutex::new(Instant::now()),
                video_coupee: AtomicBool::new(false),
                reprise: AtomicBool::new(false),
                flux_neuf: AtomicBool::new(false),
                rendu_demande: AtomicBool::new(false),
                destroy_async: false,
            };
            for (k, v) in opts {
                // Option absente de cette libmpv (ex. `osc`, script Lua, sur la libmpv Mac compilée sans Lua) : notée
                // dans le journal et ignorée ; toute autre erreur (valeur refusée) bloque toujours le démarrage.
                match p.set_option_code(k, v)? {
                    0.. => {}
                    MPV_ERROR_OPTION_NOT_FOUND => crate::logging::log(&format!(
                        "Option du lecteur absente de cette libmpv, ignorée : {k}"
                    )),
                    code => {
                        return Err(format!(
                            "{} {k} : {}",
                            crate::i18n::tr("Option du lecteur refusée :"),
                            lib.err(code)
                        ))
                    }
                }
            }
            // Journal détaillé de mpv : seulement en mode diagnostic (`--diag`) ; sans lui, mpv n'écrit rien.
            if let Some(f) = log_file {
                let _ = p.set_option("log-file", &f.to_string_lossy());
            }
            let code = (lib.initialize)(handle);
            if code < 0 {
                return Err(format!(
                    "{} {}",
                    crate::i18n::tr("Initialisation du lecteur impossible :"),
                    lib.err(code)
                ));
            }

            let api = CString::new("opengl").unwrap_or_default();
            let getter: &dyn Fn(&CStr) -> *const c_void = &*get_addr;
            let mut init = OpenGlInitParams {
                get_proc_address: get_proc,
                get_proc_address_ctx: &getter as *const _ as *mut c_void,
            };
            let mut params = [
                RenderParam {
                    kind: PARAM_API_TYPE,
                    data: api.as_ptr() as *mut c_void,
                },
                RenderParam {
                    kind: PARAM_OPENGL_INIT_PARAMS,
                    data: &mut init as *mut _ as *mut c_void,
                },
                RenderParam {
                    kind: 0,
                    data: ptr::null_mut(),
                },
            ];
            let mut rc: Handle = ptr::null_mut();
            let code = (lib.rc_create)(&mut rc, handle, params.as_mut_ptr());
            if code < 0 {
                return Err(format!(
                    "{} {}",
                    crate::i18n::tr("Rendu vidéo impossible :"),
                    lib.err(code)
                ));
            }
            p.shared = Arc::new(Shared {
                lib: lib.clone(),
                rc,
                gl: Mutex::default(),
                neuve: AtomicBool::new(false),
            });
            p.agrandissement = p.lire_en_attendant("scale");
            let profils = p.lire_en_attendant("profile-list").unwrap_or_default();
            p.origine = options_du_profil(&profils, FAIBLE_LATENCE)
                .into_iter()
                .filter_map(|k| p.lire_en_attendant(&k).map(|v| (k, v)))
                .collect();
            if p.lire_en_attendant(p.nom_du_fond).is_none() {
                p.nom_du_fond = "background";
            }
            let ctx = Box::into_raw(Box::new(egui_ctx.clone()));
            p.update_ctx = ctx;
            (lib.rc_set_update_callback)(rc, Some(on_update), ctx as *mut c_void);
            Ok(p)
        }
    }

    /// Code renvoyé par libmpv pour une option (0 ou plus : acceptée).
    fn set_option_code(&self, name: &str, value: &str) -> Result<c_int, String> {
        let (n, v) = (cstr(name)?, cstr(value)?);
        // SAFETY : handle valide tant que `self` existe.
        Ok(unsafe { (self.lib.set_option_string)(self.handle, n.as_ptr(), v.as_ptr()) })
    }

    pub fn set_option(&self, name: &str, value: &str) -> Result<(), String> {
        let (n, v) = (cstr(name)?, cstr(value)?);
        // SAFETY : handle valide tant que `self` existe.
        let code = unsafe { (self.lib.set_option_string)(self.handle, n.as_ptr(), v.as_ptr()) };
        if code < 0 {
            Err(format!(
                "{} {name} : {}",
                crate::i18n::tr("Option du lecteur refusée :"),
                self.lib.err(code)
            ))
        } else {
            Ok(())
        }
    }

    fn valeurs(&self) -> std::sync::MutexGuard<'_, Valeurs> {
        self.valeurs.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Règle une propriété sans attendre mpv (voir `valeurs`) ; il traite réglages et commandes dans l'ordre. Un refus arrive plus tard,
    /// dans le journal.
    pub fn set_property(&self, name: &str, value: &str) -> Result<(), String> {
        let (n, v) = (cstr(name)?, cstr(value)?);
        let id = self.valeurs().ordre(name.to_owned());
        let mut texte = v.as_ptr();
        // SAFETY : handle valide ; mpv copie le nom et la valeur (un `char **`) avant de rendre la main.
        let code = unsafe {
            (self.lib.set_property_async)(
                self.handle,
                id,
                n.as_ptr(),
                FORMAT_TEXTE,
                (&raw mut texte).cast(),
            )
        };
        self.refusee(id, code);
        if code < 0 {
            Err(format!(
                "{} {name} : {}",
                crate::i18n::tr("Propriété du lecteur refusée :"),
                self.lib.err(code)
            ))
        } else {
            Ok(())
        }
    }

    /// Dernière valeur connue d'une propriété, en texte (`None` : pas disponible, ou pas encore reçue). Sans attendre mpv.
    pub fn get_property(&self, name: &str) -> Option<String> {
        self.recevoir();
        let (texte, demande) = self.valeurs().lire(name, Instant::now());
        if let Some(id) = demande {
            self.demander(name, id);
        }
        texte
    }

    /// Position dans la vidéo (secondes) ; pendant un saut, là où il va.
    pub fn position(&self) -> Option<f64> {
        let position = self.get_property("time-pos");
        let cible = self.valeurs().cible();
        cible.or_else(|| position?.parse().ok())
    }

    /// Le dernier flux chargé n'a pas pu être ouvert, ou s'est arrêté sur une erreur : rien ne joue, et mpv n'en dit pas plus.
    pub fn en_erreur(&self) -> bool {
        self.recevoir();
        self.valeurs().en_erreur()
    }

    /// mpv ne répond plus à rien : sous Linux, un serveur de son bloqué l'arrête net, sans erreur.
    pub fn bloque(&self) -> bool {
        self.recevoir();
        self.valeurs().sans_reponse(Instant::now())
    }

    /// À chaque image : les réponses arrivées, et les valeurs qui servent gardées fraîches.
    pub fn tenir_a_jour(&self) {
        self.recevoir();
        if let Err(e) = self.charger_si_arrete() {
            crate::logging::log(&e);
        }
        let demandes = self.valeurs().a_rafraichir(Instant::now());
        for (nom, id) in demandes {
            self.demander(&nom, id);
        }
    }

    fn demander(&self, name: &str, id: u64) {
        let Ok(n) = cstr(name) else { return };
        // SAFETY : handle valide ; mpv copie le nom.
        let code =
            unsafe { (self.lib.get_property_async)(self.handle, id, n.as_ptr(), FORMAT_TEXTE) };
        self.refusee(id, code);
    }

    /// Demande refusée tout de suite (file de mpv pleine) : aucune réponse ne viendra.
    fn refusee(&self, id: u64, code: c_int) {
        if code < 0 {
            self.valeurs().recevoir(id, None, false, Instant::now());
        }
    }

    /// Vide la file des réponses de mpv, sans attendre.
    fn recevoir(&self) {
        loop {
            // SAFETY : seul le fil d'interface lit les événements ; celui-ci vaut jusqu'à l'appel suivant.
            let (id, demande, erreur, texte, en_erreur) = unsafe {
                let e = (self.lib.wait_event)(self.handle, 0.0);
                if e.is_null() || (*e).id == EVENEMENT_AUCUN {
                    return;
                }
                let e = &*e;
                let texte = (e.id == EVENEMENT_VALEUR && e.erreur >= 0 && !e.donnees.is_null())
                    .then(|| &*(e.donnees as *const EvenementValeur))
                    .filter(|v| v.format == FORMAT_TEXTE && !v.donnees.is_null())
                    .map(|v| *(v.donnees as *const *const c_char))
                    .filter(|t| !t.is_null())
                    .map(|t| CStr::from_ptr(t).to_string_lossy().into_owned());
                let en_erreur = e.id == EVENEMENT_FIN
                    && !e.donnees.is_null()
                    && *(e.donnees as *const c_int) == FIN_EN_ERREUR;
                (e.id, e.demande, e.erreur, texte, en_erreur)
            };
            if id == EVENEMENT_REPRISE {
                self.valeurs().saut_fait();
            }
            if id == EVENEMENT_FIN {
                self.valeurs().fin();
            }
            if en_erreur {
                self.valeurs().fin_en_erreur();
            }
            if !matches!(
                id,
                EVENEMENT_VALEUR | EVENEMENT_REGLAGE | EVENEMENT_COMMANDE
            ) {
                continue;
            }
            if let Some(quoi) = self
                .valeurs()
                .recevoir(demande, texte, erreur < 0, Instant::now())
            {
                let e = self.lib.err(erreur);
                crate::logging::log(&format!("Lecteur : {quoi} refusé : {e}"));
            }
        }
    }

    /// Lecture directe : seulement à la création, quand rien ne joue.
    fn lire_en_attendant(&self, name: &str) -> Option<String> {
        let n = cstr(name).ok()?;
        // SAFETY : handle valide ; la chaîne renvoyée par mpv est copiée puis libérée avec `mpv_free`.
        unsafe {
            let p = (self.lib.get_property_string)(self.handle, n.as_ptr());
            if p.is_null() {
                return None;
            }
            let v = CStr::from_ptr(p).to_string_lossy().into_owned();
            (self.lib.free)(p.cast());
            Some(v)
        }
    }

    /// Commande envoyée sans attendre mpv, comme `set_property`.
    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        let owned: Vec<CString> = args.iter().map(|a| cstr(a)).collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(ptr::null());
        let quoi = args.first().copied().unwrap_or("?").to_owned();
        if quoi == SEEK {
            // Seul un saut à un instant précis a une cible connue.
            let cible = args.get(1).filter(|_| args.get(2) == Some(&"absolute"));
            let cible = cible.and_then(|c| c.parse().ok());
            self.valeurs().saut(cible, Instant::now());
        }
        let id = self.valeurs().ordre(quoi);
        // SAFETY : tableau terminé par NULL ; mpv copie les chaînes avant de rendre la main.
        let code = unsafe { (self.lib.command_async)(self.handle, id, ptrs.as_mut_ptr()) };
        self.refusee(id, code);
        if code < 0 {
            Err(format!(
                "{} {} : {}",
                crate::i18n::tr("Commande du lecteur refusée :"),
                args.first().copied().unwrap_or("?"),
                self.lib.err(code)
            ))
        } else {
            Ok(())
        }
    }

    /// Couleur des bandes autour de l'image (selon le format du live ou la taille de la fenêtre).
    pub fn set_background(&self, c: egui::Color32) {
        let hex = format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b());
        let _ = self.set_property(self.nom_du_fond, &hex);
    }

    /// Réglages d'un live à faible latence, ou ceux d'origine, avant `load`. mpv ne remet rien tout seul (`profile=default` est vide) : une
    /// VOD ouverte après un live gardait ses réglages, et son heure se décalait d'environ une minute.
    pub fn faible_latence(&self, oui: bool) {
        for (k, v) in &self.origine {
            if let Err(e) = self.set_property(k, v) {
                crate::logging::log(&e);
            }
        }
        if oui {
            let _ = self.set_property("profile", FAIBLE_LATENCE);
        }
    }

    /// Dessin trop lent pour le live : mpv peut sauter des images. En faible latence, il n'en prépare aucune d'avance ; quand le live
    /// n'annonce pas sa cadence, il ne sait pas combien de temps dure la sienne, n'en saute jamais, et passait au ralenti, de plus en
    /// plus loin derrière le son (25 s en une minute, mesuré le 25/12/2026). Une image d'avance suffit. `faible_latence` l'annule.
    pub fn sauter_les_images_en_retard(&self) {
        let _ = self.set_property("video-latency-hacks", "no");
    }

    pub fn set_volume(&self, percent: u8) {
        let _ = self.set_property("volume", &percent.to_string());
    }

    pub fn set_pause(&self, paused: bool) {
        let _ = self.set_property("pause", if paused { "yes" } else { "no" });
    }

    pub fn stop(&self) {
        let _ = self.command(&["stop"]);
        self.a_charger().take();
        let mut v = self.valeurs();
        v.autre_flux();
        v.arret(Instant::now());
    }

    /// À la destruction, le contexte de rendu est toujours libéré sur ce fil (il demande le contexte OpenGL), mais
    /// l'arrêt du cœur de mpv (`mpv_terminate_destroy`, qui attend ses fils de lecture) se fait dans un fil à part :
    /// l'interface ne se fige pas quand plusieurs lecteurs s'arrêtent (multistream).
    pub fn destroy_in_background(&mut self) {
        self.destroy_async = true;
    }

    pub fn load(&self, url: &str) -> Result<(), String> {
        self.flux_neuf.store(true, Ordering::Relaxed);
        self.rendu_demande.store(false, Ordering::Relaxed);
        if cfg!(target_os = "macos") {
            let _ = self.set_property(REPLI_LOGICIEL, REPLI_NORMAL);
        }
        *self.a_charger() = Some(url.to_owned());
        self.recevoir();
        self.charger_si_arrete()
    }

    fn a_charger(&self) -> std::sync::MutexGuard<'_, Option<String>> {
        self.a_charger.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Donne à mpv le flux demandé, une fois celui d'avant vraiment arrêté. Plus tôt, mpv garde sa sortie vidéo et la dernière image de
    /// l'ancien, et la donne pour celle du nouveau : elle restait à l'écran 0,1 s (mesuré le 27/12/2026, live préparé avant le clic).
    fn charger_si_arrete(&self) -> Result<(), String> {
        let mut attente = self.a_charger();
        if attente.is_none() || !self.valeurs().arrete(Instant::now()) {
            return Ok(());
        }
        if let Some(url) = attente.take() {
            self.shared.neuve.store(false, Ordering::Relaxed);
            self.command(&[CHARGER, &url])?;
            // Ce qu'on demande maintenant passe après ce chargement : les réponses parlent du nouveau flux.
            self.valeurs().autre_flux();
        }
        Ok(())
    }

    /// Taille du cache (`CACHE_LIVE`, `CACHE_VOD`) : prise en compte au prochain `load`.
    pub fn set_cache(&self, (avance, retour): (&str, &str)) {
        for (k, v) in [
            ("demuxer-max-bytes", avance),
            ("demuxer-max-back-bytes", retour),
        ] {
            if let Err(e) = self.set_property(k, v) {
                crate::logging::log(&e);
            }
        }
    }

    /// Lueur qui suit la vidéo : lit (ou cesse de lire) l'image rendue, au plus 4 fois par seconde.
    pub fn suivre_couleurs(&self, on: bool) {
        let mut res = self.shared.gl.lock().unwrap_or_else(|e| e.into_inner());
        if res.lueur.voulue != on {
            res.lueur.voulue = on;
            res.lueur.en_attente = false;
            res.lueur.couleurs = None;
        }
    }

    /// Dernières couleurs lues dans l'image (voir `suivre_couleurs`).
    pub fn couleurs(&self) -> Option<[egui::Color32; 2]> {
        self.shared
            .gl
            .lock()
            .map(|r| r.lueur.couleurs)
            .unwrap_or(None)
    }

    /// Dessine la vidéo dans `rect` ; les widgets ajoutés ensuite passent par-dessus.
    pub fn paint(&self, ui: &egui::Ui, rect: egui::Rect) {
        self.paint_vers(ui, rect, None);
    }

    /// Comme `paint` ; `arrivee` : la taille qu'elle aura au bout de son trajet, quand elle glisse vers une place connue.
    pub fn paint_vers(&self, ui: &egui::Ui, rect: egui::Rect, arrivee: Option<egui::Vec2>) {
        self.last_paint
            .store(ui.ctx().cumulative_pass_nr(), Ordering::Relaxed);
        self.marquer_vue();
        let shared = self.shared.clone();
        // Redimensionnement en cours (chat tiré à la souris, fenêtre) : mpv garde la taille de rendu d'avant et l'image
        // est étirée à la volée, ce qui évite de recalculer les filtres à chaque pixel (saccade puis rattrapage).
        let ppp = ui.ctx().pixels_per_point();
        let pixels = |v: egui::Vec2| ((v.x * ppp).round() as i32, (v.y * ppp).round() as i32);
        let now_size = pixels(rect.size());
        let repos = {
            let mut t = self.track.lock().unwrap_or_else(|e| e.into_inner());
            if t.0 != now_size {
                *t = (now_size, Instant::now());
            }
            t.1.elapsed()
        };
        // La taille de rendu est revue à la fin de ces deux délais, même si rien d'autre ne bouge.
        for delai in [IMMOBILE, GARDER_GRANDE] {
            if repos < delai {
                let reste = delai - repos + Duration::from_millis(10);
                ui.ctx().request_repaint_after(reste);
            }
        }
        let trajet = Trajet {
            arrivee: arrivee.map(pixels),
            repos,
        };
        let cb = egui_glow::CallbackFn::new(move |info, painter| {
            let vp = info.viewport_in_pixels();
            // SAFETY : appelé par egui avec le contexte OpenGL courant.
            unsafe {
                render(
                    &shared,
                    &info,
                    painter,
                    (vp.left_px, vp.from_bottom_px, vp.width_px, vp.height_px),
                    trajet,
                    true,
                )
            };
        });
        ui.painter().add(egui::PaintCallback {
            rect,
            callback: Arc::new(cb),
        });
    }

    /// À appeler en fin d'image : si la vidéo n'a pas été dessinée (Réglages ouverts par-dessus l'accueil, mini-lecteur
    /// masqué), mpv est quand même rendu, dans une toute petite zone et sans rien afficher. Sans cela mpv n'avance
    /// plus ses images, prend du retard sur le son et les rattrape en accéléré au retour.
    pub fn keep_live(&self, ctx: &egui::Context) {
        if self.last_paint.load(Ordering::Relaxed) == ctx.cumulative_pass_nr()
            || self.couper_si_cachee(COUPER_VIDEO_PAGE)
        {
            return;
        }
        let shared = self.shared.clone();
        // Cachée depuis peu : elle garde sa taille de rendu, au cas où l'on revient tout de suite.
        let trajet = Trajet {
            arrivee: None,
            repos: self.vue_a.lock().map(|t| t.elapsed()).unwrap_or_default(),
        };
        let cb = egui_glow::CallbackFn::new(move |info, painter| {
            let vp = info.viewport_in_pixels();
            // SAFETY : appelé par egui avec le contexte OpenGL courant.
            unsafe {
                render(
                    &shared,
                    &info,
                    painter,
                    (vp.left_px, vp.from_bottom_px, vp.width_px, vp.height_px),
                    trajet,
                    false,
                )
            };
        });
        let rect = egui::Rect::from_min_size(ctx.content_rect().min, egui::vec2(32.0, 18.0));
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Background,
            egui::Id::unique("mpv_keep_live"),
        ))
        .add(egui::PaintCallback {
            rect,
            callback: Arc::new(cb),
        });
    }

    /// Place de la vidéo à l'écran (dessinée, ou écran d'attente de sa première image à sa place) : elle n'est pas
    /// coupée, et reprend si elle l'était (l'image d'avant reste dans le FBO jusqu'à la suivante).
    pub fn marquer_vue(&self) {
        *self.vue_a.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
        if self.video_coupee.swap(false, Ordering::Relaxed) {
            if cfg!(target_os = "macos") {
                let _ = self.set_property(REPLI_LOGICIEL, REPLI_A_LA_REPRISE);
            }
            let _ = self.set_property("vid", "auto");
            self.reprise.store(true, Ordering::Relaxed);
        }
    }

    /// Vidéo rétablie après une coupure, en attente d'une image complète : la vue garde son écran d'attente.
    pub fn en_reprise(&self) -> bool {
        self.reprise.load(Ordering::Relaxed)
    }

    /// Fin de l'attente après une coupure (image complète vue, audio seul ou délai dépassé).
    pub fn fin_reprise(&self) {
        self.reprise.store(false, Ordering::Relaxed);
        self.flux_neuf.store(false, Ordering::Relaxed);
        self.rendu_demande.store(false, Ordering::Relaxed);
    }

    /// Image prête à montrer : sortie vidéo configurée et, pour un nouveau flux ou après une coupure, une première image affichée (voir la
    /// fonction `image_complete` plus bas).
    pub fn image_complete(&self) -> bool {
        // Le flux d'avant n'est pas encore arrêté : tout ce que mpv dit parle de lui.
        if self.a_charger().is_some() {
            return false;
        }
        let neuf = self.flux_neuf.load(Ordering::Relaxed);
        if neuf && !self.en_reprise() && self.shared.neuve.load(Ordering::Relaxed) {
            return true;
        }
        let attend = self.en_reprise() || neuf;
        let annoncee = image_complete(
            self.get_property("vo-configured").as_deref(),
            attend
                .then(|| self.get_property("video-frame-info/picture-type"))
                .flatten()
                .as_deref(),
            attend,
        );
        if !annoncee || !attend {
            return annoncee;
        }
        // Annoncée, pas encore dessinée : la zone vidéo montre toujours le flux d'avant (0,05 s, mesuré le 23/12/2026).
        let mut res = self.shared.gl.lock().unwrap_or_else(|e| e.into_inner());
        if !self.rendu_demande.swap(true, Ordering::Relaxed) {
            res.rendu_mpv = None;
        }
        res.rendu_mpv.is_some()
    }

    /// Vidéo plus dessinée depuis `apres` (`COUPER_VIDEO_REDUITE`, `COUPER_VIDEO_PAGE`) : mpv cesse de la décoder et de
    /// la rendre (`vid=no`), le son continue ; `paint` la rétablit. Vrai si la vidéo est coupée.
    pub fn couper_si_cachee(&self, apres: Duration) -> bool {
        if self.video_coupee.load(Ordering::Relaxed) {
            return true;
        }
        if self
            .vue_a
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .elapsed()
            < apres
        {
            return false;
        }
        let _ = self.set_property("vid", "no");
        self.video_coupee.store(true, Ordering::Relaxed);
        true
    }
}

/// Partie testable de `Player::image_complete`. Nouveau flux ou coupure : la sortie vidéo est prête avant la première image,
/// entre les deux, le FBO montre une bande étroite sur du noir (0,3 à 2 s, mesuré le 18/12/2026). Le décodeur ne sort
/// ses images qu'à partir d'une image clé : dès qu'une image est affichée (type connu, `I`, `P` ou `B` : l'image clé
/// elle-même peut être sautée pour rester à l'heure), elle est complète. La vue abandonne l'attente au bout de 4 s.
fn image_complete(vo: Option<&str>, type_image: Option<&str>, reprise: bool) -> bool {
    vo == Some("yes") && (!reprise || type_image.is_some())
}

/// Sans changement de taille pendant ce temps, elle est arrivée.
const IMMOBILE: Duration = Duration::from_millis(150);
/// Devenue bien plus petite (mini-lecteur, page quittée), la vidéo est encore rendue en grand pendant ce temps : revenir tout de
/// suite, même plusieurs fois, ne fait rien refaire à mpv.
const GARDER_GRANDE: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy)]
struct Trajet {
    /// Taille au bout du trajet, quand elle est connue.
    arrivee: Option<(i32, i32)>,
    /// Temps depuis le dernier changement de taille.
    repos: Duration,
}

/// Taille à demander à mpv pour une vidéo montrée en `ici`. En changer lui fait refaire ses filtres et sa texture : une image en retard à
/// chaque fois. On en change donc le moins possible, et la carte graphique met l'image à l'échelle en attendant.
fn taille_de_rendu(avant: Option<(i32, i32)>, ici: (i32, i32), t: Trajet) -> (i32, i32) {
    let Some(avant) = avant else {
        return t.arrivee.unwrap_or(ici);
    };
    let format = |(l, h): (i32, i32)| l as f32 / h.max(1) as f32;
    let meme_format = |a, b| (format(a) / format(b) - 1.0).abs() < 0.03;
    let couvre = |b: (i32, i32)| avant.0 >= b.0 && avant.1 >= b.1 && meme_format(avant, b);
    if let Some(arrivee) = t.arrivee.filter(|a| *a != ici) {
        // En route : une seule taille pour tout le trajet, la plus grande des deux.
        return if couvre(arrivee) { avant } else { arrivee };
    }
    // Chat ou fenêtre tirés à la souris : la taille d'avant, tant qu'elle reste proche.
    let proche = |a: i32, b: i32| (a as f32 - b as f32).abs() <= 0.35 * b as f32;
    if proche(ici.0, avant.0) && proche(ici.1, avant.1) {
        return if t.repos < IMMOBILE { avant } else { ici };
    }
    if couvre(ici) && t.repos < GARDER_GRANDE {
        return avant;
    }
    ici
}

/// Images refusées de suite par la puce graphique avant que mpv décode par le processeur, pour tout le reste du flux.
const REPLI_LOGICIEL: &str = "vd-lavc-software-fallback";
/// Valeur d'origine de mpv.
const REPLI_NORMAL: &str = "3";
/// Vidéo rétablie en cours de flux, sur Mac : VideoToolbox refuse tout jusqu'à la prochaine image clé (2 s au plus sur Twitch, 60
/// images par seconde), et mpv l'abandonnait. Il marchait avant la coupure : on l'attend.
const REPLI_A_LA_REPRISE: &str = "600";

const FAIBLE_LATENCE: &str = "low-latency";

/// Noms des options que change le profil `nom`, d'après la propriété `profile-list` de mpv (JSON).
fn options_du_profil(json: &str, nom: &str) -> Vec<String> {
    let profils: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let profil = profils
        .as_array()
        .and_then(|l| l.iter().find(|p| p["name"] == nom));
    let options = profil.and_then(|p| p["options"].as_array());
    let noms = options
        .into_iter()
        .flatten()
        .filter_map(|o| o["key"].as_str());
    // `demuxer-lavf-o-add` ajoute à `demuxer-lavf-o`.
    noms.map(|k| k.strip_suffix("-add").unwrap_or(k).to_owned())
        .collect()
}

fn cstr(s: &str) -> Result<CString, String> {
    CString::new(s).map_err(|_| "Texte invalide pour mpv.".to_string())
}

/// # Safety
/// Doit être appelée avec le contexte OpenGL de `painter` courant.
unsafe fn render(
    sh: &Shared,
    _info: &egui::PaintCallbackInfo,
    painter: &egui_glow::Painter,
    (x, y, w, h): (i32, i32, i32, i32),
    trajet: Trajet,
    show: bool,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let gl = painter.gl();
    let Ok(mut res) = sh.gl.lock() else { return };
    if res.closed {
        return;
    }
    // Pendant le redimensionnement (chat, fenêtre), la taille change à chaque image : la texture n'est
    // réallouée que si elle devient trop petite ou beaucoup trop grande (marge de 128 px), pas à chaque pixel.
    let (rw, rh) = taille_de_rendu(res.rendu_mpv, (w, h), trajet);
    // Cachée, elle garde sa grande texture : elle resservira au retour.
    let cachee = !show && rw <= res.size.0 && rh <= res.size.1;
    let fits = res.fbo.is_some() && (cachee || texture_convient(res.size, (rw, rh)));
    if !fits {
        let (aw, ah) = taille_texture((rw, rh));
        if let Some(f) = res.fbo.take() {
            gl.delete_framebuffer(f);
        }
        if let Some(t) = res.tex.take() {
            gl.delete_texture(t);
        }
        let Some((tex, fbo)) = zone_gl(gl) else {
            return;
        };
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            aw,
            ah,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MAG_FILTER,
            glow::LINEAR as i32,
        );
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(tex),
            0,
        );
        res.tex = Some(tex);
        res.fbo = Some(fbo);
        res.size = (aw, ah);
    }
    let Some(fbo) = res.fbo else { return };

    // mpv ne rend que s'il a une nouvelle image (MPV_RENDER_UPDATE_FRAME), ou si le FBO est neuf ou la taille changée :
    // sinon l'image déjà dans le FBO est recopiée (pause : 75 rendus par seconde pour aucune image nouvelle).
    let nouvelle = (sh.lib.rc_update)(sh.rc) & 1 != 0;
    if nouvelle && !sh.neuve.load(Ordering::Relaxed) && image_neuve(sh) {
        sh.neuve.store(true, Ordering::Relaxed);
    }
    if nouvelle || !fits || res.rendu_mpv != Some((rw, rh)) {
        rendre_mpv(sh, fbo, (rw, rh));
        res.rendu_mpv = Some((rw, rh));
    }

    if show && res.lueur.voulue && res.lueur.derniere.is_none_or(|t| t.elapsed() >= LUEUR_PAS) {
        echantillonner(gl, &mut res.lueur, fbo, (rw, rh));
    }
    let dst = painter.intermediate_fbo();
    if !show {
        gl.bind_framebuffer(glow::FRAMEBUFFER, dst);
        return;
    }
    gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(fbo));
    gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, dst);
    if (rw, rh) == (w, h) {
        gl.blit_framebuffer(
            0,
            0,
            w,
            h,
            x,
            y,
            x + w,
            y + h,
            glow::COLOR_BUFFER_BIT,
            glow::NEAREST,
        );
    } else {
        gl.blit_framebuffer(
            0,
            0,
            rw,
            rh,
            x,
            y,
            x + w,
            y + h,
            glow::COLOR_BUFFER_BIT,
            glow::LINEAR,
        );
    }
    gl.bind_framebuffer(glow::FRAMEBUFFER, dst);
}

/// Les deux, ou rien : si une seule création a réussi, son résultat est supprimé.
fn les_deux<A, B, E, F>(
    a: Result<A, E>,
    b: Result<B, F>,
    supprimer_a: impl FnOnce(A),
    supprimer_b: impl FnOnce(B),
) -> Option<(A, B)> {
    match (a, b) {
        (Ok(a), Ok(b)) => return Some((a, b)),
        (Ok(a), Err(_)) => supprimer_a(a),
        (Err(_), Ok(b)) => supprimer_b(b),
        (Err(_), Err(_)) => {}
    }
    None
}

/// Une texture et un FBO neufs, ou rien.
///
/// # Safety
/// Contexte OpenGL courant.
unsafe fn zone_gl(gl: &glow::Context) -> Option<(glow::Texture, glow::Framebuffer)> {
    les_deux(
        gl.create_texture(),
        gl.create_framebuffer(),
        |t| gl.delete_texture(t),
        |f| gl.delete_framebuffer(f),
    )
}

/// Taille de la texture pour un rendu de `rw` × `rh` : au multiple de 128 supérieur.
fn taille_texture((rw, rh): (i32, i32)) -> (i32, i32) {
    ((rw + 127) / 128 * 128, (rh + 127) / 128 * 128)
}

/// La texture `(cw, ch)` peut garder un rendu de `rendu` : assez grande, et pas plus du double de celle qu'on créerait.
/// Comparée au rendu lui-même, la petite zone de `keep_live` (32 × 18, texture de 128 × 128) n'allait jamais : texture
/// recréée et vidéo rendue de nouveau à chaque image, pour chaque live en fond.
fn texture_convient((cw, ch): (i32, i32), rendu: (i32, i32)) -> bool {
    let (aw, ah) = taille_texture(rendu);
    rendu.0 <= cw && rendu.1 <= ch && cw <= aw * 2 && ch <= ah * 2
}

/// L'image que mpv va rendre vient du décodeur : ni l'ancienne ni un fond redessinés. Répond tout de suite, alors qu'une propriété attend
/// que mpv ait fini d'ouvrir le son (0,1 s de plus).
///
/// # Safety
/// Contexte de rendu vivant, juste après `rc_update`.
unsafe fn image_neuve(sh: &Shared) -> bool {
    let mut i = ProchaineImage::default();
    let p = RenderParam {
        kind: PARAM_PROCHAINE_IMAGE,
        data: (&raw mut i).cast(),
    };
    (sh.lib.rc_get_info)(sh.rc, p) >= 0
        && i.drapeaux & IMAGE_PRESENTE != 0
        && i.drapeaux & IMAGE_REDESSINEE == 0
}

/// # Safety
/// Contexte OpenGL courant, `fbo` vivant.
unsafe fn rendre_mpv(sh: &Shared, fbo: glow::Framebuffer, (rw, rh): (i32, i32)) {
    let mut target = OpenGlFbo {
        fbo: fbo.0.get() as c_int,
        w: rw,
        h: rh,
        internal_format: 0,
    };
    let mut flip: c_int = 1;
    let mut params = [
        RenderParam {
            kind: PARAM_OPENGL_FBO,
            data: &mut target as *mut _ as *mut c_void,
        },
        RenderParam {
            kind: PARAM_FLIP_Y,
            data: &mut flip as *mut _ as *mut c_void,
        },
        RenderParam {
            kind: 0,
            data: ptr::null_mut(),
        },
    ];
    (sh.lib.rc_render)(sh.rc, params.as_mut_ptr());
}

/// Une mesure de la lueur (voir `Lueur`) : lit la copie précédente, puis lance la suivante.
///
/// # Safety
/// Contexte OpenGL courant ; `src` est le FBO où mpv vient de rendre une image de `rw` × `rh`.
unsafe fn echantillonner(
    gl: &glow::Context,
    l: &mut Lueur,
    src: glow::Framebuffer,
    (rw, rh): (i32, i32),
) {
    let (w, h) = LUEUR_TAILLE;
    let n = (w * h * 4) as usize;
    if l.en_attente {
        if let Some(pbo) = l.pbo {
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(pbo));
            let p = gl.map_buffer_range(glow::PIXEL_PACK_BUFFER, 0, n as i32, glow::MAP_READ_BIT);
            if !p.is_null() {
                // SAFETY : tampon de `n` octets projeté en lecture jusqu'à `unmap_buffer`.
                let octets = std::slice::from_raw_parts(p, n);
                l.couleurs = Some(crate::thumbs::vives_video(&reduire(octets, w, h)));
                gl.unmap_buffer(glow::PIXEL_PACK_BUFFER);
            }
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
        }
        l.en_attente = false;
    }
    if l.fbo.is_none() {
        let zone = zone_gl(gl).ok_or(());
        let Some(((tex, fbo), pbo)) = les_deux(
            zone,
            gl.create_buffer(),
            |(t, f)| {
                gl.delete_texture(t);
                gl.delete_framebuffer(f);
            },
            |b| gl.delete_buffer(b),
        ) else {
            return;
        };
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            w,
            h,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(tex),
            0,
        );
        gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(pbo));
        gl.buffer_data_size(glow::PIXEL_PACK_BUFFER, n as i32, glow::STREAM_READ);
        gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
        (l.fbo, l.tex, l.pbo) = (Some(fbo), Some(tex), Some(pbo));
    }
    let (Some(petit), Some(pbo)) = (l.fbo, l.pbo) else {
        return;
    };
    gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(src));
    gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(petit));
    gl.blit_framebuffer(
        0,
        0,
        rw,
        rh,
        0,
        0,
        w,
        h,
        glow::COLOR_BUFFER_BIT,
        glow::LINEAR,
    );
    gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(petit));
    gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(pbo));
    gl.read_pixels(
        0,
        0,
        w,
        h,
        glow::RGBA,
        glow::UNSIGNED_BYTE,
        glow::PixelPackData::BufferOffset(0),
    );
    gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
    l.en_attente = true;
    l.derniere = Some(Instant::now());
}

/// Moyenne de la copie `w` × `h` (RGBA) par blocs de 4 × 3 pixels : 8 × 6 couleurs, sans le bruit d'un seul pixel.
fn reduire(octets: &[u8], w: i32, h: i32) -> egui::ColorImage {
    let (w, h) = (w as usize, h as usize);
    let (bw, bh) = (w / 8, h / 6);
    let mut pixels = Vec::with_capacity(48);
    for by in 0..6 {
        for bx in 0..8 {
            let mut s = [0u32; 3];
            for y in by * bh..(by + 1) * bh {
                for x in bx * bw..(bx + 1) * bw {
                    let i = (y * w + x) * 4;
                    if let Some(p) = octets.get(i..i + 3) {
                        for c in 0..3 {
                            s[c] += u32::from(p[c]);
                        }
                    }
                }
            }
            let k = (bw * bh).max(1) as u32;
            pixels.push(egui::Color32::from_rgb(
                (s[0] / k) as u8,
                (s[1] / k) as u8,
                (s[2] / k) as u8,
            ));
        }
    }
    egui::ColorImage::new([8, 6], pixels)
}

impl Drop for Player {
    fn drop(&mut self) {
        // Verrou pris pendant la destruction : un rendu en cours finit avant, un rendu suivant voit `closed`.
        let mut gl = self.shared.gl.lock().unwrap_or_else(|e| e.into_inner());
        gl.closed = true;
        // Le FBO et la texture de la zone vidéo sont supprimés à l'image suivante (`free_dropped`).
        queue_for_release(&mut gl, &DROPPED);
        let l = std::mem::take(&mut gl.lueur);
        if l.fbo.is_some() || l.tex.is_some() || l.pbo.is_some() {
            if let Ok(mut q) = DROPPED_LUEUR.lock() {
                q.push((l.fbo, l.tex, l.pbo));
            }
        }
        // SAFETY : ordre imposé par libmpv : contexte de rendu, puis lecteur.
        unsafe {
            if !self.shared.rc.is_null() {
                (self.lib.rc_set_update_callback)(self.shared.rc, None, ptr::null_mut());
                (self.lib.rc_free)(self.shared.rc);
            }
            if self.destroy_async {
                // Le pointeur passe d'un fil à l'autre sous forme de nombre ; `lib` garde la bibliothèque chargée
                // jusqu'à la fin. Plus rien d'autre n'utilise ce lecteur (le contexte de rendu est déjà libéré).
                let (lib, handle) = (self.lib.clone(), self.handle as usize);
                // SAFETY (bloc `unsafe` englobant) : l'API cliente de libmpv accepte cet appel depuis n'importe quel fil.
                crate::fils::lancer(move || (lib.terminate_destroy)(handle as Handle));
            } else {
                (self.lib.terminate_destroy)(self.handle);
            }
            if !self.update_ctx.is_null() {
                drop(Box::from_raw(self.update_ctx));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une seule création OpenGL réussie : elle est supprimée, jamais laissée derrière.
    #[test]
    fn creation_a_moitie_reussie() {
        let essai = |a: Result<u8, ()>, b: Result<u8, ()>| {
            let supprimes = std::cell::RefCell::new(Vec::new());
            let noter = |n| supprimes.borrow_mut().push(n);
            let r = les_deux(a, b, noter, noter);
            (r, supprimes.into_inner())
        };
        assert_eq!(essai(Ok(1), Ok(2)), (Some((1, 2)), vec![]));
        assert_eq!(essai(Ok(1), Err(())), (None, vec![1]));
        assert_eq!(essai(Err(()), Ok(2)), (None, vec![2]));
        assert_eq!(essai(Err(()), Err(())), (None, vec![]));
    }
    use std::num::NonZeroU32;

    #[test]
    fn options_a_remettre() {
        let json = r#"[{"name":"default","options":[]},{"name":"low-latency","options":[
            {"key":"cache-pause","value":"no"},{"key":"demuxer-lavf-o-add","value":"fflags=+nobuffer"}]}]"#;
        assert_eq!(
            options_du_profil(json, FAIBLE_LATENCE),
            ["cache-pause", "demuxer-lavf-o"]
        );
        assert!(options_du_profil("", FAIBLE_LATENCE).is_empty());
    }

    const GRANDE: (i32, i32) = (1920, 1080);
    const PETITE: (i32, i32) = (320, 180);

    /// Tailles demandées à mpv, sans les répétitions, pour des places montrées toutes les 3 ms.
    fn rendus(avant: (i32, i32), trajets: &[[(i32, i32); 2]]) -> Vec<(i32, i32)> {
        let mut vus = vec![avant];
        for [de, vers] in trajets {
            for i in 0..=60 {
                let k = i as f32 / 60.0;
                let entre = |a: i32, b: i32| (a as f32 + (b - a) as f32 * k).round() as i32;
                let ici = (entre(de.0, vers.0), entre(de.1, vers.1));
                let t = Trajet {
                    arrivee: Some(*vers),
                    repos: Duration::ZERO,
                };
                let r = taille_de_rendu(vus.last().copied(), ici, t);
                if vus.last() != Some(&r) {
                    vus.push(r);
                }
            }
        }
        vus
    }

    #[test]
    fn allers_retours_sans_rien_refaire() {
        let aller_retour = [[GRANDE, PETITE], [PETITE, GRANDE]].repeat(5);
        assert_eq!(rendus(GRANDE, &aller_retour), [GRANDE]);
        // Ouvert depuis le mini-lecteur : une seule fois, au départ.
        assert_eq!(rendus(PETITE, &[[PETITE, GRANDE]]), [PETITE, GRANDE]);
    }

    #[test]
    fn a_sa_taille_une_fois_arrivee() {
        let t = |ms| Trajet {
            arrivee: None,
            repos: Duration::from_millis(ms),
        };
        assert_eq!(taille_de_rendu(None, PETITE, t(0)), PETITE);
        assert_eq!(taille_de_rendu(Some(GRANDE), PETITE, t(1000)), GRANDE);
        assert_eq!(taille_de_rendu(Some(GRANDE), PETITE, t(1500)), PETITE);
        // Fenêtre tirée à la souris.
        let tiree = (1700, 1080);
        assert_eq!(taille_de_rendu(Some(GRANDE), tiree, t(100)), GRANDE);
        assert_eq!(taille_de_rendu(Some(GRANDE), tiree, t(150)), tiree);
        // Autre format : jamais étirée.
        assert_eq!(taille_de_rendu(Some(GRANDE), (300, 600), t(0)), (300, 600));
    }

    fn fbo(n: u32) -> glow::Framebuffer {
        glow::NativeFramebuffer(NonZeroU32::new(n).unwrap())
    }

    fn tex(n: u32) -> glow::Texture {
        glow::NativeTexture(NonZeroU32::new(n).unwrap())
    }

    /// Une texture créée pour un rendu doit lui convenir à l'image suivante, sinon elle est recréée sans fin.
    #[test]
    fn texture_gardee_d_une_image_a_l_autre() {
        for rendu in [(32, 18), (35, 20), (1, 1), (640, 360), (1920, 1080)] {
            assert!(texture_convient(taille_texture(rendu), rendu), "{rendu:?}");
        }
        assert!(!texture_convient((128, 128), (640, 360)), "trop petite");
        assert!(
            !texture_convient((1920, 1152), (32, 18)),
            "bien trop grande"
        );
    }

    /// Après une coupure de la vidéo, l'écran d'attente reste jusqu'à la première image ; sinon la sortie prête suffit.
    #[test]
    fn image_complete_apres_coupure() {
        assert!(!image_complete(Some("no"), None, false));
        assert!(!image_complete(None, None, false));
        assert!(image_complete(Some("yes"), None, false));
        assert!(image_complete(Some("yes"), Some("P"), false));
        assert!(image_complete(Some("yes"), Some("P"), true));
        assert!(image_complete(Some("yes"), Some("B"), true));
        assert!(!image_complete(Some("no"), Some("I"), true));
        assert!(image_complete(Some("yes"), Some("I"), true));
        // Sortie prête mais aucune image encore : c'est là que la bande étroite s'affichait.
        assert!(!image_complete(Some("yes"), None, true));
    }

    /// Copie 32 × 18 moitié rouge, moitié bleue : 8 × 6 blocs, rouges à gauche, bleus à droite.
    #[test]
    fn copie_reduite_par_blocs() {
        let (w, h) = LUEUR_TAILLE;
        let mut octets = Vec::new();
        for _y in 0..h {
            for x in 0..w {
                octets.extend(if x < w / 2 {
                    [200, 0, 0, 255]
                } else {
                    [0, 0, 200, 255]
                });
            }
        }
        let img = reduire(&octets, w, h);
        assert_eq!(img.resolution(), [8, 6]);
        assert_eq!(img.pixels()[0], egui::Color32::from_rgb(200, 0, 0));
        assert_eq!(img.pixels()[7], egui::Color32::from_rgb(0, 0, 200));
        // Tampon trop court (jamais attendu) : pas de panique, blocs noirs.
        assert_eq!(reduire(&[], w, h).pixels()[0], egui::Color32::BLACK);
    }

    /// À la destruction d'un lecteur, son FBO et sa texture passent dans la file de suppression, une seule fois ; un lecteur qui n'a
    /// jamais rendu (rien d'alloué) n'ajoute rien.
    #[test]
    fn ressources_d_un_lecteur_detruit_mises_en_file() {
        let queue = Mutex::new(Vec::new());

        let mut res = GlRes {
            fbo: Some(fbo(3)),
            tex: Some(tex(5)),
            ..GlRes::default()
        };
        queue_for_release(&mut res, &queue);
        assert!(
            res.fbo.is_none() && res.tex.is_none(),
            "plus rien ne reste dans le lecteur"
        );
        queue_for_release(&mut res, &queue);
        assert_eq!(queue.lock().unwrap().len(), 1, "supprimé une seule fois");

        // Un seul des deux alloués (création interrompue) : l'autre est quand même supprimé.
        let mut partiel = GlRes {
            tex: Some(tex(9)),
            ..GlRes::default()
        };
        queue_for_release(&mut partiel, &queue);
        queue_for_release(&mut GlRes::default(), &queue);

        let attente = take_queue(&queue);
        assert_eq!(
            attente,
            vec![(Some(fbo(3)), Some(tex(5))), (None, Some(tex(9)))]
        );
        assert!(
            take_queue(&queue).is_empty(),
            "la file est vidée par la suppression"
        );
    }
}
