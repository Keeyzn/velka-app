#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Aucun unwrap()/expect() dans le code de l'application (seuls les tests en ont le droit) : une erreur réseau ou disque ne doit jamais fermer l'application.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

mod app;
mod auth;
mod avatars;
mod cache;
mod cadre;
mod chat;
mod cli;
mod config;
mod couleurs;
mod crash;
mod diag;
mod ecrivain;
mod fils;
mod follows;
mod help;
mod history;
mod i18n;
mod icone;
mod logging;
mod login;
mod mpv;
mod net;
mod polices;
mod procs;
mod proximite;
mod publication;
mod rediffusion;
mod reprises;
mod smoke;
mod stream;
mod streamlink_maj;
#[cfg(test)]
mod testutil;
mod thumbs;
mod tools;
mod twitch;
mod uninstall;
mod update;

/// Prend l'instance unique ; après une relance, réessaie 30 fois à 100 ms d'intervalle avant d'abandonner.
fn take_single_instance(patient: bool) -> bool {
    let tries = if patient { 30 } else { 1 };
    for i in 0..tries {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if procs::acquire_single_instance() {
            return true;
        }
    }
    false
}

/// Linux, X11 : sans `Xft.dpi` dans les ressources X (bureau Xfce par défaut, par exemple), winit déduit l'échelle de la
/// taille physique de l'écran (1,083 sur un 15,6 pouces 1366 x 768) alors que le bureau et ses applications restent à
/// 96 ppp : Velka paraissait 8 % plus gros et sa fenêtre minimale dépassait l'écran. On prend alors l'échelle du bureau
/// (`GDK_SCALE` s'il est posé, sinon 1). Rien ne change si `WINIT_X11_SCALE_FACTOR` est déjà posé ou si `Xft.dpi` existe.
#[cfg(target_os = "linux")]
fn x11_scale_override(
    already_set: bool,
    resources: Option<&str>,
    gdk_scale: Option<&str>,
) -> Option<String> {
    if already_set || resources?.lines().any(|l| l.starts_with("Xft.dpi:")) {
        return None;
    }
    let scale = gdk_scale
        .and_then(|s| s.trim().parse::<u32>().ok())
        .filter(|s| (1..=4).contains(s))
        .unwrap_or(1);
    Some(scale.to_string())
}

#[cfg(target_os = "linux")]
fn set_x11_scale() {
    let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    if !set("DISPLAY") || set("WAYLAND_DISPLAY") {
        return;
    }
    // `xrdb -query` lit les ressources X (propriété RESOURCE_MANAGER) ; absent ou en échec : on ne touche à rien.
    let resources = std::process::Command::new("xrdb")
        .arg("-query")
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let gdk = std::env::var("GDK_SCALE").ok();
    if let Some(v) = x11_scale_override(
        set("WINIT_X11_SCALE_FACTOR"),
        resources.as_deref(),
        gdk.as_deref(),
    ) {
        // Premier appel de `main`, avant tout fil d'exécution : la modification de l'environnement est sans risque.
        std::env::set_var("WINIT_X11_SCALE_FACTOR", v);
    }
}

fn main() -> eframe::Result<()> {
    // Sert aussi d'essai à la mise à jour Linux : la nouvelle AppImage doit pouvoir démarrer sur ce PC.
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("Velka {}", update::current());
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    set_x11_scale();
    // Décodage NVIDIA : une file de commandes par lecteur au lieu de 8, Velka n'en utilise qu'une. Environ 28 Mo de mémoire
    // en moins par live (1 953 -> 1 843 Mo pour quatre, mesuré le 22/12/2026). Lue par le pilote au premier lecteur.
    if std::env::var_os("CUDA_DEVICE_MAX_CONNECTIONS").is_none() {
        // Avant tout fil d'exécution : la modification de l'environnement est sans risque.
        std::env::set_var("CUDA_DEVICE_MAX_CONNECTIONS", "1");
    }
    logging::init();
    crash::install();
    crash::prune();
    if crash::read().is_some() {
        logging::log("Plantage précédent : rapport dans crash.txt (Réglages > Avancé et Système > Journaux et diagnostic)");
    }
    procs::set_app_id();

    // Une seule instance : une seconde ouverture transmet sa demande à la première.
    let cli = cli::current();
    for w in &cli.warnings {
        logging::log(&format!("Ligne de commande : {w}"));
    }
    if cli.diag {
        logging::log("Mode diagnostic (--diag) : journal détaillé du lecteur dans mpv.log");
    }
    // Relance par une mise à jour (`--wait-pid`) : on attend la fermeture de l'ancien processus (au plus 30 s),
    // puis on réessaie la prise de l'instance unique pendant 3 s, le temps que Windows libère son verrou.
    let relaunched = cli.wait_pid.is_some();
    if let Some(pid) = cli.wait_pid {
        procs::wait_for_exit(pid, std::time::Duration::from_secs(30));
    }
    // L'essai de démarrage a son propre dossier : il ne transmet rien à une instance déjà ouverte.
    // Instance isolée (`VELKA_DATA_DIR`, développement) : ses propres données, elle peut tourner à côté de l'autre.
    if !smoke::enabled() && logging::isolated_dir().is_none() && !take_single_instance(relaunched) {
        let args: Vec<String> = std::env::args().skip(1).collect();
        cli::send_to_running(&args);
        procs::focus_existing_window();
        return Ok(());
    }

    // Nettoyage d'une mise à jour précédente ; si la nouvelle version n'avait jamais démarré, l'ancienne est remise.
    if update::startup() {
        return Ok(());
    }
    if !smoke::enabled() {
        // Nom et logo dans les notifications Windows (en arrière-plan : n'allonge pas le démarrage).
        fils::lancer(procs::ensure_start_menu_shortcut);
        // Cache d'images : fichiers de plus de 30 jours et dépassement de 100 Mo supprimés (puis toutes les heures).
        fils::lancer(cache::prune_toutes_les_heures);
    }
    let mut settings = config::Settings::load();

    // Place utile de l'écran principal (points) : la fenêtre agrandie de 20 % ne la dépasse pas (petit écran).
    let limit = procs::monitor_rects().first().map_or([f32::MAX; 2], |r| {
        let scale = procs::system_scale();
        [
            (r.2 - r.0) as f32 / scale - 40.0,
            (r.3 - r.1) as f32 / scale - 90.0,
        ]
    });
    // Anciennes installations : la taille mémorisée est agrandie de 20 % une seule fois.
    if settings.grow_window_once(limit) && !smoke::enabled() {
        let _ = settings.save();
    }

    // Taille et position mémorisées (la position n'est reprise que si elle est visible à l'écran).
    let size = settings
        .window_size
        .filter(|s| s[0] >= config::MIN_WINDOW[0] && s[1] >= config::MIN_WINDOW[1])
        .unwrap_or([0, 1].map(|i| {
            config::DEFAULT_WINDOW[i]
                .min(limit[i])
                .max(config::MIN_WINDOW[i])
        }));
    let mut viewport = cadre::fenetre(eframe::egui::ViewportBuilder::default())
        .with_title("Velka")
        .with_inner_size(size)
        .with_min_inner_size(config::MIN_WINDOW)
        .with_maximized(settings.window_maximized);
    if let Some(icon) = icone::window_icon() {
        viewport = viewport.with_icon(icon);
    }
    // Linux : identifiant de la fenêtre (Wayland `app_id`, X11 `WM_CLASS`) ; le bureau s'en sert pour retrouver le
    // lanceur `velka.desktop` du paquet (icône dans la barre des tâches, regroupement).
    #[cfg(target_os = "linux")]
    {
        viewport = viewport.with_app_id("velka");
    }
    let saved_pos = settings
        .window_pos
        .filter(|p| procs::position_is_visible(*p, settings.window_ppp));
    // `--screen N` : ouvre la fenêtre sur l'écran demandé.
    let screen_pos = cli.screen.and_then(|n| {
        let rect = *procs::monitor_rects().get(n - 1)?;
        let scale = procs::system_scale();
        Some([
            (rect.0 as f32 + 60.0) / scale,
            (rect.1 as f32 + 60.0) / scale,
        ])
    });
    let start_pos = screen_pos.or(saved_pos);
    if let Some(pos) = start_pos {
        viewport = viewport.with_position(pos);
        if screen_pos.is_some() {
            viewport = viewport.with_maximized(false);
        }
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        // Première ouverture (aucune position mémorisée ou visible) : fenêtre au centre de l'écran, pas dans le coin.
        centered: start_pos.is_none(),
        ..Default::default()
    };
    // Langue des messages d'erreur d'affichage ci-dessous (l'application la règle aussi à sa création).
    i18n::set(settings.language);
    #[cfg(debug_assertions)]
    if diag::opengl_test() == Some("absent") {
        display_failed("essai VELKA_ESSAI_OPENGL=absent");
        return Ok(());
    }
    let result = eframe::run_native(
        "Velka",
        options,
        Box::new(|cc| Ok(Box::new(app::VelkaApp::new(cc)))),
    );
    if let Err(e) = &result {
        #[cfg(target_os = "linux")]
        if retry_with_x11(&e.to_string()) {
            return Ok(());
        }
        display_failed(&e.to_string());
    }
    result
}

/// Variable posée sur la relance par X11 : un seul nouvel essai.
#[cfg(target_os = "linux")]
const X11_RETRY: &str = "VELKA_REPLI_X11";

/// Linux : fenêtre Wayland impossible (pilote OpenGL qui n'initialise pas EGL sous Wayland, vu dans WSLg) alors qu'un
/// affichage X11 existe (XWayland) : on relance l'application sans `WAYLAND_DISPLAY`, donc par X11, une seule fois.
/// La relance attend la fin de ce processus (`--wait-pid`) avant de prendre l'instance unique.
#[cfg(target_os = "linux")]
fn retry_with_x11(detail: &str) -> bool {
    let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    if !set("WAYLAND_DISPLAY") || !set("DISPLAY") || set(X11_RETRY) {
        return false;
    }
    let Ok(exe) = procs::relaunch_exe() else {
        return false;
    };
    logging::log(&format!(
        "Fenêtre impossible à créer sous Wayland ({detail}) : nouvel essai par X11"
    ));
    std::process::Command::new(exe)
        .args(args_without_wait_pid(std::env::args().skip(1)))
        .arg("--wait-pid")
        .arg(std::process::id().to_string())
        .env_remove("WAYLAND_DISPLAY")
        .env(X11_RETRY, "1")
        .spawn()
        .is_ok()
}

/// Arguments de la ligne de commande sans `--wait-pid` (remplacé par celui de la relance).
#[cfg(any(target_os = "linux", test))]
fn args_without_wait_pid(args: impl Iterator<Item = String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip = false;
    for a in args {
        if std::mem::take(&mut skip) {
            continue;
        }
        if a == "--wait-pid" {
            skip = true;
        } else if !a.starts_with("--wait-pid=") {
            out.push(a);
        }
    }
    out
}

/// La fenêtre n'a pas pu être créée (le plus souvent : pas d'OpenGL 3.0, pilote générique de Windows, bureau à
/// distance, machine virtuelle). Sans fenêtre ni console, l'utilisateur ne voyait rien : message clair.
fn display_failed(detail: &str) {
    logging::log(&format!("Fenêtre impossible à créer (OpenGL) : {detail}"));
    if !smoke::enabled() {
        procs::message_box(
            i18n::tr("Velka n'a pas pu ouvrir sa fenêtre : la carte graphique ou son pilote ne prend pas en charge OpenGL 3.0. Mettez à jour le pilote de la carte graphique, puis relancez Velka. Sur un bureau à distance ou une machine virtuelle, l'affichage peut ne pas être pris en charge."),
            false,
        );
    }
}

#[cfg(test)]
mod tests_relance {
    #[test]
    fn relance_sans_ancien_wait_pid() {
        let a = |v: &[&str]| super::args_without_wait_pid(v.iter().map(|s| s.to_string()));
        assert_eq!(a(&["xqc", "--wait-pid", "12", "--diag"]), ["xqc", "--diag"]);
        assert_eq!(a(&["--wait-pid=7", "xqc"]), ["xqc"]);
        assert!(a(&[]).is_empty());
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests_echelle_x11 {
    use super::x11_scale_override as f;

    #[test]
    fn echelle_du_bureau_sans_xft_dpi() {
        let sans = Some("Xft.antialias:\t1\nXft.hinting:\t1\n");
        assert_eq!(f(false, sans, None).as_deref(), Some("1"));
        assert_eq!(f(false, sans, Some("2")).as_deref(), Some("2"));
        assert_eq!(f(false, sans, Some("abc")).as_deref(), Some("1"));
        assert_eq!(f(false, Some(""), None).as_deref(), Some("1"));
        // Xft.dpi présent, variable déjà posée ou ressources illisibles : winit décide seul.
        assert_eq!(f(false, Some("Xft.dpi:\t120\n"), None), None);
        assert_eq!(f(true, sans, None), None);
        assert_eq!(f(false, None, None), None);
    }
}
