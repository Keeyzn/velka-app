//! Job Object Windows « kill on close » : les processus de fond meurent avec l'application,
//! même en cas de plantage ou de fermeture brutale.
use std::process::Child;

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod unix;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub use unix::{
    acquire_single_instance, decalage_utc, local_hhmm, local_stamp, terminate_now, wait_for_exit,
};

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;
#[cfg(windows)]
mod zone;
#[cfg(windows)]
pub use zone::*;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::{
    ecrans_endormis, message_box, notify, open_folder, pick_folder, set_startup, startup_enabled,
    user_locale,
};

/// Tous les écrans dorment : seul macOS le dit sans fenêtre réduite (capot fermé). Ailleurs : toujours faux.
#[cfg(not(target_os = "macos"))]
pub fn ecrans_endormis() -> bool {
    false
}

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{
    autostart_file, ensure_start_menu_shortcut, menu_files, message_box, notify, open_folder,
    pick_folder, set_startup, startup_enabled, user_locale,
};

/// Programme à lancer pour relancer l'application (redémarrage, repli X11). Linux : le fichier AppImage s'il y en a
/// un, car l'exécutable en cours est dans l'image montée, qui disparaît quand ce processus se ferme.
pub fn relaunch_exe() -> std::io::Result<std::path::PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(p) = linux::launcher_exe() {
        return Ok(p);
    }
    std::env::current_exe()
}

/// Mac : ni Job Object ni `PR_SET_PDEATHSIG`. Les Streamlink lancés sont notés ici pour que le crochet de panique les
/// arrête avant l'abandon (sinon ils continuent de tourner après un plantage).
#[cfg(target_os = "macos")]
static CHILDREN: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());

#[cfg(target_os = "macos")]
pub fn attach(child: &Child) {
    if let Ok(mut v) = CHILDREN.lock() {
        v.push(child.id());
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn attach(_child: &Child) {}

/// Processus arrêté normalement (à appeler avant `kill` + `wait`, tant que son numéro ne peut pas être réutilisé).
#[cfg(target_os = "macos")]
pub fn detach(child: &Child) {
    if let Ok(mut v) = CHILDREN.lock() {
        v.retain(|&p| p != child.id());
    }
}

#[cfg(not(target_os = "macos"))]
pub fn detach(_child: &Child) {}

/// Mac : processus de garde qui tue `child` dès que Velka disparaît, même arrêté de force (« Forcer à quitter »,
/// SIGKILL), cas que le crochet de panique ne voit pas. Il vérifie chaque seconde ; il n'agit que si Velka est parti.
/// À arrêter (`kill` + `wait`) avant `child` lors d'un arrêt normal.
#[cfg(target_os = "macos")]
pub fn guard(child: &Child) -> Option<Child> {
    guard_for(std::process::id(), child.id())
}

#[cfg(not(target_os = "macos"))]
pub fn guard(_child: &Child) -> Option<Child> {
    None
}

/// `child` n'est attendu (`wait`) par Velka qu'à son arrêt, après celui de la garde : tant que la garde tourne, son
/// numéro ne peut pas avoir été réutilisé par un autre processus.
#[cfg(target_os = "macos")]
fn guard_for(parent: u32, child: u32) -> Option<Child> {
    use std::process::{Command, Stdio};
    Command::new("/bin/sh")
        .arg("-c")
        .arg(
            "while kill -0 \"$1\" 2>/dev/null && kill -0 \"$2\" 2>/dev/null; do sleep 1; done; \
             kill -0 \"$1\" 2>/dev/null || kill -9 \"$2\" 2>/dev/null",
        )
        .args(["velka-garde", &parent.to_string(), &child.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

/// Plantage (crochet de panique) : SIGKILL aux processus notés par `attach`. `try_lock` : jamais de blocage ici.
#[cfg(target_os = "macos")]
pub fn kill_attached() {
    if let Ok(v) = CHILDREN.try_lock() {
        for &pid in v.iter() {
            if let Ok(pid) = libc::pid_t::try_from(pid) {
                // SAFETY : simple envoi de signal ; le processus n'a pas encore été attendu (`wait`), son numéro n'a pas
                // pu être réutilisé.
                unsafe { libc::kill(pid, libc::SIGKILL) };
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn kill_attached() {}

/// Linux : le processus lancé par `cmd` reçoit SIGKILL quand Velka meurt (plantage, `kill`), comme le Job Object de
/// Windows. Le signal part à la fin du FIL qui a lancé le processus : ce fil doit attendre la fin du processus. Mac : pas d'équivalent, rien n'est fait.
#[cfg(target_os = "linux")]
pub fn die_with_parent(cmd: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY : `getpid` lu avant le lancement ; dans l'enfant, `prctl`, `getppid` et `_exit` sont sûrs entre fork et exec.
    let parent = unsafe { libc::getpid() };
    unsafe {
        cmd.pre_exec(move || {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            // Velka déjà mort avant `prctl` : le signal ne viendrait jamais.
            if libc::getppid() != parent {
                libc::_exit(0);
            }
            Ok(())
        });
    }
}

#[cfg(not(target_os = "linux"))]
pub fn die_with_parent(_cmd: &mut std::process::Command) {}

#[cfg(not(windows))]
pub fn system_high_contrast() -> bool {
    false
}

#[cfg(not(windows))]
pub fn virtual_screen() -> (i32, i32, i32, i32) {
    (0, 0, 100_000, 100_000)
}

/// Vrai si la barre de titre d'une fenêtre placée en `pos` (points) reste atteignable à l'écran.
pub fn position_is_visible(pos: [f32; 2], ppp: f32) -> bool {
    let (l, t, r, b) = virtual_screen();
    let (x, y) = ((pos[0] * ppp) as i32, (pos[1] * ppp) as i32);
    x > l - 200 && x < r - 120 && y >= t - 10 && y < b - 80
}

// ---------- Identité, instance unique, écrans ----------

#[cfg(not(windows))]
pub fn set_app_id() {}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn ensure_start_menu_shortcut() {}

#[cfg(not(windows))]
pub fn forget_start_menu_shortcut() {}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn pick_folder(_start: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
    None
}

#[cfg(not(windows))]
pub fn dessin_prioritaire() {}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn wait_for_exit(_pid: u32, _max: std::time::Duration) {}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn acquire_single_instance() -> bool {
    true
}

#[cfg(not(windows))]
pub fn focus_existing_window() {}

#[cfg(not(windows))]
pub fn system_scale() -> f32 {
    1.0
}

#[cfg(not(windows))]
pub fn monitor_rects() -> Vec<(i32, i32, i32, i32)> {
    Vec::new()
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn local_hhmm() -> String {
    String::new()
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn decalage_utc(_quand: u64) -> i64 {
    0
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn local_stamp() -> String {
    commun::now_secs().to_string()
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn terminate_now() {
    std::process::exit(0);
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn open_folder(_dir: &std::path::Path) {}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn startup_enabled() -> bool {
    false
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn set_startup(_on: bool) -> bool {
    false
}

static NOTIFY_CLICKED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// Réveille l'interface (nouvelle image) quand un clic de notification arrive.
static NOTIFY_WAKE: std::sync::Mutex<Option<Box<dyn Fn() + Send>>> = std::sync::Mutex::new(None);

/// Fournit la fonction qui réveille l'interface (à appeler une fois au démarrage).
pub fn set_notify_wake(f: impl Fn() + Send + 'static) {
    if let Ok(mut w) = NOTIFY_WAKE.lock() {
        *w = Some(Box::new(f));
    }
}

/// Clic sur la notification de `login` (Windows : bulle ; Linux : action de `notify-send`) : l'interface l'ouvre.
/// macOS : les notifications d'`osascript` ouvrent l'Éditeur de script, jamais Velka.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn notification_cliquee(login: String) {
    if let Ok(mut c) = NOTIFY_CLICKED.lock() {
        *c = Some(login);
    }
    wake_ui();
}

/// Chaîne de la notification sur laquelle l'utilisateur vient de cliquer, s'il y en a une (lue une seule fois).
pub fn take_notification_click() -> Option<String> {
    NOTIFY_CLICKED.lock().ok().and_then(|mut c| c.take())
}

/// Commandes de l'icône de la zone de notification.
pub const TRAY_OPEN: u8 = 1;
pub const TRAY_QUIT: u8 = 2;

/// Réveille l'interface (nouvelle image) après un événement de la zone de notification.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn wake_ui() {
    if let Ok(w) = NOTIFY_WAKE.lock() {
        if let Some(f) = w.as_ref() {
            f();
        }
    }
}

/// Commande choisie dans l'icône depuis le dernier appel (`TRAY_OPEN`, `TRAY_QUIT`), sinon 0.
pub fn take_tray_command() -> u8 {
    #[cfg(windows)]
    {
        TRAY_CMD.swap(0, std::sync::atomic::Ordering::Relaxed)
    }
    #[cfg(not(windows))]
    {
        0
    }
}

#[cfg(not(windows))]
pub fn own_window_visible() -> bool {
    true
}

#[cfg(not(windows))]
pub fn show_own_window() {}

#[cfg(not(windows))]
pub fn tray_enable(_open: &str, _quit: &str) {}

#[cfg(not(windows))]
pub fn tray_disable() {}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn notify(_title: &str, _text: &str, _login: &str) {}

#[cfg(not(windows))]
pub fn remove_tray_icon() {}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn user_locale() -> Option<String> {
    None
}

#[cfg(not(windows))]
pub fn set_window_corners(_round: bool) {}

#[cfg(not(windows))]
pub fn round_window_corners() {}

#[cfg(not(windows))]
pub fn proteger_la_boucle() {}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn message_box(_text: &str, _warning: bool) {}

#[cfg(all(test, target_os = "macos"))]
mod tests_enfants_mac {
    use std::os::unix::process::ExitStatusExt;

    #[test]
    fn plantage_arrete_les_enfants_notes() {
        let mut garde = std::process::Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let mut libre = std::process::Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .unwrap();
        super::attach(&garde);
        super::attach(&libre);
        super::detach(&libre); // arrêté normalement : plus concerné
        super::kill_attached();
        assert_eq!(garde.wait().unwrap().signal(), Some(libc::SIGKILL));
        assert!(
            libre.try_wait().unwrap().is_none(),
            "un enfant détaché n'est pas tué"
        );
        let _ = libre.kill();
        let _ = libre.wait();
        super::detach(&garde);
    }

    fn dormeur() -> std::process::Child {
        std::process::Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .unwrap()
    }

    /// Fin de `c` attendue au plus `max`.
    fn fin(
        c: &mut std::process::Child,
        max: std::time::Duration,
    ) -> Option<std::process::ExitStatus> {
        let debut = std::time::Instant::now();
        while debut.elapsed() < max {
            if let Some(s) = c.try_wait().unwrap() {
                return Some(s);
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        None
    }

    #[test]
    fn garde_tue_l_enfant_quand_velka_disparait() {
        // « Velka » factice tué de force : la garde tue son enfant dans la seconde.
        let (mut velka, mut enfant) = (dormeur(), dormeur());
        let mut garde = super::guard_for(velka.id(), enfant.id()).unwrap();
        velka.kill().unwrap();
        velka.wait().unwrap();
        let s = fin(&mut enfant, std::time::Duration::from_secs(4));
        assert_eq!(s.and_then(|s| s.signal()), Some(libc::SIGKILL));
        assert!(
            fin(&mut garde, std::time::Duration::from_secs(4)).is_some(),
            "la garde s'arrête ensuite"
        );
    }

    #[test]
    fn garde_arretee_laisse_l_enfant() {
        // Arrêt normal : la garde est arrêtée d'abord, l'enfant n'est pas touché par elle.
        let mut enfant = dormeur();
        let mut garde = super::guard_for(std::process::id(), enfant.id()).unwrap();
        garde.kill().unwrap();
        garde.wait().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1500));
        assert!(enfant.try_wait().unwrap().is_none());
        let _ = enfant.kill();
        let _ = enfant.wait();
    }
}

#[cfg(test)]
mod tests_heure {
    /// L'heure d'été d'une date est celle de cette date, pas celle d'aujourd'hui.
    #[test]
    fn decalage_selon_la_date() {
        let (janvier, juillet) = (1_768_478_400, 1_784_116_800); // 15 janvier et 15 juillet 2026, à midi UTC
        let (hiver, ete) = (super::decalage_utc(janvier), super::decalage_utc(juillet));
        for d in [hiver, ete] {
            assert!(d % 900 == 0 && d.abs() <= 14 * 3600, "{d}");
        }
        assert!(
            [0, 1800, 3600].contains(&(ete - hiver).abs()),
            "{hiver} {ete}"
        );
    }
}
