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

/// `MPV_ERROR_OPTION_NOT_FOUND` (client.h) : option inconnue de cette libmpv.
const MPV_ERROR_OPTION_NOT_FOUND: c_int = -5;

const PARAM_API_TYPE: c_int = 1;
const PARAM_OPENGL_INIT_PARAMS: c_int = 2;
const PARAM_OPENGL_FBO: c_int = 3;
const PARAM_FLIP_Y: c_int = 4;

/// Fonctions de libmpv ; la bibliothèque reste chargée tant que cette structure existe.
struct Lib {
    create: unsafe extern "C" fn() -> Handle,
    initialize: unsafe extern "C" fn(Handle) -> c_int,
    set_option_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    set_property_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    get_property_string: unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char,
    free: unsafe extern "C" fn(*mut c_void),
    command: unsafe extern "C" fn(Handle, *mut *const c_char) -> c_int,
    terminate_destroy: unsafe extern "C" fn(Handle),
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    rc_create: unsafe extern "C" fn(*mut Handle, Handle, *mut RenderParam) -> c_int,
    rc_render: unsafe extern "C" fn(Handle, *mut RenderParam) -> c_int,
    rc_update: unsafe extern "C" fn(Handle) -> u64,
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
                set_property_string: sym!("mpv_set_property_string"),
                get_property_string: sym!("mpv_get_property_string"),
                free: sym!("mpv_free"),
                command: sym!("mpv_command"),
                terminate_destroy: sym!("mpv_terminate_destroy"),
                error_string: sym!("mpv_error_string"),
                rc_create: sym!("mpv_render_context_create"),
                rc_render: sym!("mpv_render_context_render"),
                rc_update: sym!("mpv_render_context_update"),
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
    /// Dernière taille rendue à l'exacte dimension de la zone (référence pendant un redimensionnement).
    rendered: Option<(i32, i32)>,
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
    /// Dernière taille de la zone vidéo (pixels) et moment de son dernier changement.
    track: Mutex<((i32, i32), Instant)>,
    /// Numéro de la dernière image d'interface où la vidéo a été dessinée (voir `keep_live`).
    last_paint: AtomicU64,
    /// Moment où la vidéo a été dessinée pour la dernière fois, et vidéo coupée depuis (voir `couper_si_cachee`).
    vue_a: Mutex<Instant>,
    video_coupee: AtomicBool,
    /// Vidéo rétablie après une coupure, image complète pas encore affichée (voir `image_complete`).
    reprise: AtomicBool,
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
    ctx.request_repaint();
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
    ("hwdec", "auto-safe"),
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
];

/// Cache du démultiplexeur (avance, retour). Par défaut, mpv garde jusqu'à 150 Mio d'avance et 50 Mio de retour par
/// lecteur, alors qu'un live ne se rembobine pas dans Velka. Mesuré le 17/12/2026 : −186 Mo par live, toujours 60 i/s.
pub const CACHE_LIVE: (&str, &str) = ("16MiB", "4MiB");
/// VOD : plus d'avance, pour passer une coupure du réseau, et de quoi revenir un peu en arrière sans recharger.
pub const CACHE_VOD: (&str, &str) = ("64MiB", "16MiB");

/// `MPV_OPTIONS` sous la forme attendue par `Player::new`.
pub fn default_options() -> Vec<(String, String)> {
    MPV_OPTIONS
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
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
                }),
                update_ctx: ptr::null_mut(),
                track: Mutex::new(((0, 0), Instant::now())),
                last_paint: AtomicU64::new(0),
                vue_a: Mutex::new(Instant::now()),
                video_coupee: AtomicBool::new(false),
                reprise: AtomicBool::new(false),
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
            });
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

    pub fn set_property(&self, name: &str, value: &str) -> Result<(), String> {
        let (n, v) = (cstr(name)?, cstr(value)?);
        // SAFETY : voir `set_option`.
        let code = unsafe { (self.lib.set_property_string)(self.handle, n.as_ptr(), v.as_ptr()) };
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

    /// Valeur d'une propriété sous forme de texte (`None` si elle n'est pas disponible).
    pub fn get_property(&self, name: &str) -> Option<String> {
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

    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        let owned: Vec<CString> = args.iter().map(|a| cstr(a)).collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(ptr::null());
        // SAFETY : tableau terminé par NULL, chaînes vivantes pendant l'appel.
        let code = unsafe { (self.lib.command)(self.handle, ptrs.as_mut_ptr()) };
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
    /// Selon la version de libmpv l'option s'appelle `background-color` ou `background` : on essaie les deux.
    pub fn set_background(&self, c: egui::Color32) {
        let hex = format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b());
        if self.set_property("background-color", &hex).is_err() {
            let _ = self.set_property("background", &hex);
        }
    }

    pub fn set_volume(&self, percent: u8) {
        let _ = self.set_property("volume", &percent.to_string());
    }

    pub fn set_pause(&self, paused: bool) {
        let _ = self.set_property("pause", if paused { "yes" } else { "no" });
    }

    pub fn stop(&self) {
        let _ = self.command(&["stop"]);
    }

    /// À la destruction, le contexte de rendu est toujours libéré sur ce fil (il demande le contexte OpenGL), mais
    /// l'arrêt du cœur de mpv (`mpv_terminate_destroy`, qui attend ses fils de lecture) se fait dans un fil à part :
    /// l'interface ne se fige pas quand plusieurs lecteurs s'arrêtent (multistream).
    pub fn destroy_in_background(&mut self) {
        self.destroy_async = true;
    }

    pub fn load(&self, url: &str) -> Result<(), String> {
        self.command(&["loadfile", url])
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
        self.last_paint
            .store(ui.ctx().cumulative_pass_nr(), Ordering::Relaxed);
        self.marquer_vue();
        let shared = self.shared.clone();
        // Redimensionnement en cours (chat tiré à la souris, fenêtre) : mpv garde la taille de rendu d'avant et l'image
        // est étirée à la volée, ce qui évite de recalculer les filtres à chaque pixel (saccade puis rattrapage).
        let ppp = ui.ctx().pixels_per_point();
        let now_size = (
            (rect.width() * ppp).round() as i32,
            (rect.height() * ppp).round() as i32,
        );
        let settle = {
            let mut t = self.track.lock().unwrap_or_else(|e| e.into_inner());
            if t.0 != now_size {
                *t = (now_size, Instant::now());
            }
            t.1.elapsed() < Duration::from_millis(150)
        };
        if settle {
            ui.ctx().request_repaint_after(Duration::from_millis(160));
        }
        let cb = egui_glow::CallbackFn::new(move |info, painter| {
            let vp = info.viewport_in_pixels();
            // SAFETY : appelé par egui avec le contexte OpenGL courant.
            unsafe {
                render(
                    &shared,
                    &info,
                    painter,
                    (vp.left_px, vp.from_bottom_px, vp.width_px, vp.height_px),
                    settle,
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
        let cb = egui_glow::CallbackFn::new(move |info, painter| {
            let vp = info.viewport_in_pixels();
            // SAFETY : appelé par egui avec le contexte OpenGL courant.
            unsafe {
                render(
                    &shared,
                    &info,
                    painter,
                    (vp.left_px, vp.from_bottom_px, vp.width_px, vp.height_px),
                    false,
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
    }

    /// Image prête à montrer : sortie vidéo configurée et, après une coupure, une première image affichée (voir la
    /// fonction `image_complete` plus bas).
    pub fn image_complete(&self) -> bool {
        let reprise = self.en_reprise();
        image_complete(
            self.get_property("vo-configured").as_deref(),
            reprise
                .then(|| self.get_property("video-frame-info/picture-type"))
                .flatten()
                .as_deref(),
            reprise,
        )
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

/// Partie testable de `Player::image_complete`. Après une coupure, la sortie vidéo est prête avant la première image :
/// entre les deux, le FBO montre une bande étroite sur du noir (0,3 à 2 s, mesuré le 18/12/2026). Le décodeur ne sort
/// ses images qu'à partir d'une image clé : dès qu'une image est affichée (type connu, `I`, `P` ou `B` : l'image clé
/// elle-même peut être sautée pour rester à l'heure), elle est complète. La vue abandonne l'attente au bout de 4 s.
fn image_complete(vo: Option<&str>, type_image: Option<&str>, reprise: bool) -> bool {
    vo == Some("yes") && (!reprise || type_image.is_some())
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
    settle: bool,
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
    // Taille de rendu : celle de la zone, sauf pendant un redimensionnement modéré (±35 %) où l'on garde la précédente.
    let close = |a: i32, b: i32| (a as f32 - b as f32).abs() <= 0.35 * b as f32;
    let (rw, rh) = match res.rendered {
        Some((pw, ph)) if settle && close(w, pw) && close(h, ph) => (pw, ph),
        _ => (w, h),
    };
    let (cw, ch) = res.size;
    let fits = res.fbo.is_some() && rw <= cw && rh <= ch && cw <= rw * 2 && ch <= rh * 2;
    if !fits {
        let (aw, ah) = ((rw + 127) / 128 * 128, (rh + 127) / 128 * 128);
        if let Some(f) = res.fbo.take() {
            gl.delete_framebuffer(f);
        }
        if let Some(t) = res.tex.take() {
            gl.delete_texture(t);
        }
        let (Ok(tex), Ok(fbo)) = (gl.create_texture(), gl.create_framebuffer()) else {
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
        res.rendered = Some((w, h));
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
        let (Ok(tex), Ok(fbo), Ok(pbo)) = (
            gl.create_texture(),
            gl.create_framebuffer(),
            gl.create_buffer(),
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
                std::thread::spawn(move || (lib.terminate_destroy)(handle as Handle));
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
    use std::num::NonZeroU32;

    fn fbo(n: u32) -> glow::Framebuffer {
        glow::NativeFramebuffer(NonZeroU32::new(n).unwrap())
    }

    fn tex(n: u32) -> glow::Texture {
        glow::NativeTexture(NonZeroU32::new(n).unwrap())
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

    /// à la destruction d'un lecteur, son FBO et sa texture passent dans la file de suppression, une seule
    /// fois ; un lecteur qui n'a jamais rendu (rien d'alloué) n'ajoute rien.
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
