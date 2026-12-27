//! Windows : icône de la zone de notification, son menu, et les notifications.
use super::*;

/// Fenêtre principale (titre « Velka »), nécessaire pour la zone de notification.
fn base_icon_data() -> Option<windows::Win32::UI::Shell::NOTIFYICONDATAW> {
    use windows::core::PCWSTR;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Shell::{NIF_ICON, NIF_TIP, NOTIFYICONDATAW};
    use windows::Win32::UI::WindowsAndMessaging::LoadIconW;
    let hwnd = find_window(true)?;
    // SAFETY : appels Win32 simples ; les pointeurs passés sont valides pour la durée de l'appel.
    unsafe {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            ..Default::default()
        };
        nid.uFlags = NIF_ICON | NIF_TIP;
        if let Ok(h) = GetModuleHandleW(None) {
            // L'icône de l'exécutable est la ressource n° 1 (voir build.rs).
            if let Ok(icon) = LoadIconW(
                Some(h.into()),
                PCWSTR(std::ptr::without_provenance::<u16>(1)),
            ) {
                nid.hIcon = icon;
            }
        }
        copy_wide(&mut nid.szTip, "Velka");
        Some(nid)
    }
}

fn copy_wide(dst: &mut [u16], s: &str) {
    let max = dst.len().saturating_sub(1);
    for (slot, c) in dst.iter_mut().zip(s.encode_utf16().take(max)) {
        *slot = c;
    }
}

/// Date du dernier message envoyé : l'icône de la zone de notification n'existe que le temps de la bulle.
static TRAY_SINCE: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// Chaîne à ouvrir quand on clique sur la dernière notification, et clic reçu (lu par l'interface).
static NOTIFY_TARGET: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Message envoyé par la zone de notification à la fenêtre (WM_APP + 1).
const TRAY_CALLBACK: u32 = 0x8000 + 1;

/// Option « Réduire dans la zone de notification à la fermeture » : l'icône reste en place au lieu de disparaître
/// après la bulle.
static PERMANENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Commande choisie dans l'icône (0 aucune, `TRAY_OPEN`, `TRAY_QUIT`), lue une fois par l'interface.
pub(super) static TRAY_CMD: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Libellés (traduits) du menu de l'icône : « Ouvrir Velka » et « Quitter ».
static TRAY_LABELS: std::sync::Mutex<(String, String)> =
    std::sync::Mutex::new((String::new(), String::new()));

/// Menu du clic droit sur l'icône : renvoie la commande choisie (0 si le menu est fermé sans choix).
fn tray_menu(hwnd: windows::Win32::Foundation::HWND) -> u8 {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, PostMessageW, SetForegroundWindow,
        TrackPopupMenu, MF_STRING, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_NULL,
    };
    let (open, quit) = TRAY_LABELS.lock().map(|l| l.clone()).unwrap_or_default();
    let wide = |s: &str| {
        s.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let (open, quit) = (wide(&open), wide(&quit));
    let mut pt = POINT::default();
    // SAFETY : menu créé, rempli, affiché puis détruit ici ; les chaînes (terminées par un zéro) vivent pendant les appels.
    unsafe {
        if GetCursorPos(&mut pt).is_err() {
            return 0;
        }
        let Ok(menu) = CreatePopupMenu() else {
            return 0;
        };
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            usize::from(TRAY_OPEN),
            PCWSTR(open.as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            usize::from(TRAY_QUIT),
            PCWSTR(quit.as_ptr()),
        );
        // Sans premier plan, le menu ne se ferme pas quand on clique ailleurs.
        let _ = SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            Some(0),
            hwnd,
            None,
        );
        let _ = PostMessageW(
            Some(hwnd),
            WM_NULL,
            windows::Win32::Foundation::WPARAM(0),
            windows::Win32::Foundation::LPARAM(0),
        );
        let _ = DestroyMenu(menu);
        u8::try_from(chosen.0).unwrap_or(0)
    }
}

/// Installe (une seule fois) la procédure qui reçoit les messages de la zone de notification.
fn ensure_subclass(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::UI::Shell::SetWindowSubclass;
    static SUBCLASSED: std::sync::Once = std::sync::Once::new();
    // La fenêtre appartient au fil d'interface, qui appelle cette fonction : on peut la « sous-classer » ici.
    SUBCLASSED.call_once(|| {
        // SAFETY : la procédure est une fonction statique ; la fenêtre est celle de ce processus.
        let _ = unsafe { SetWindowSubclass(hwnd, Some(tray_subclass), 1, 0) };
    });
}

/// Garde l'icône dans la zone de notification (menu « Ouvrir » / « Quitter », clic gauche = rouvrir). À appeler depuis
/// le fil d'interface ; peut être rappelée pour changer les libellés (changement de langue).
pub fn tray_enable(open: &str, quit: &str) {
    use windows::Win32::UI::Shell::{Shell_NotifyIconW, NIF_MESSAGE, NIM_ADD, NIM_MODIFY};
    if let Ok(mut l) = TRAY_LABELS.lock() {
        *l = (open.to_string(), quit.to_string());
    }
    let Some(mut nid) = base_icon_data() else {
        return;
    };
    ensure_subclass(nid.hWnd);
    nid.uFlags |= NIF_MESSAGE;
    nid.uCallbackMessage = TRAY_CALLBACK;
    let Ok(mut since) = TRAY_SINCE.lock() else {
        return;
    };
    PERMANENT.store(true, std::sync::atomic::Ordering::Relaxed);
    // SAFETY : `nid` est une structure complète et valide pendant l'appel.
    unsafe {
        let _ = Shell_NotifyIconW(if since.is_none() { NIM_ADD } else { NIM_MODIFY }, &nid);
    }
    *since = Some(std::time::Instant::now());
}

/// Retire l'icône permanente (option désactivée).
pub fn tray_disable() {
    PERMANENT.store(false, std::sync::atomic::Ordering::Relaxed);
    remove_tray_icon();
}

/// Procédure de la fenêtre : reçoit les messages de la zone de notification ; un clic sur la bulle mémorise la chaîne.
unsafe extern "system" fn tray_subclass(
    hwnd: windows::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
    _id: usize,
    _data: usize,
) -> windows::Win32::Foundation::LRESULT {
    // NIN_BALLOONUSERCLICK = WM_USER + 5 ; clics sur l'icône permanente : WM_LBUTTONUP, WM_LBUTTONDBLCLK, WM_RBUTTONUP.
    const NIN_BALLOONUSERCLICK: usize = 0x0400 + 5;
    const WM_LBUTTONUP: usize = 0x0202;
    const WM_LBUTTONDBLCLK: usize = 0x0203;
    const WM_RBUTTONUP: usize = 0x0205;
    if msg == TRAY_CALLBACK {
        let event = lparam.0 as usize & 0xFFFF;
        if event == NIN_BALLOONUSERCLICK {
            if let Some(login) = NOTIFY_TARGET.lock().ok().and_then(|t| t.clone()) {
                notification_cliquee(login);
            }
        } else if PERMANENT.load(std::sync::atomic::Ordering::Relaxed) {
            let cmd = match event {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => TRAY_OPEN,
                WM_RBUTTONUP => tray_menu(hwnd),
                _ => 0,
            };
            if cmd != 0 {
                TRAY_CMD.store(cmd, std::sync::atomic::Ordering::Relaxed);
                wake_ui();
            }
        }
    }
    // SAFETY : transmission du message d'origine à la procédure précédente de la fenêtre.
    unsafe { windows::Win32::UI::Shell::DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// Affiche une notification Windows (bulle). Sans effet si la fenêtre est introuvable. `login` : chaîne ouverte au clic
/// sur la bulle (vide : le clic ne fait rien).
pub fn notify(title: &str, text: &str, login: &str) {
    use windows::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_INFO, NIF_MESSAGE, NIIF_LARGE_ICON, NIIF_USER, NIM_ADD, NIM_MODIFY,
    };
    let Some(mut nid) = base_icon_data() else {
        return;
    };
    if let Ok(mut t) = NOTIFY_TARGET.lock() {
        *t = (!login.is_empty()).then(|| login.to_string());
    }
    ensure_subclass(nid.hWnd);
    nid.uFlags |= NIF_INFO | NIF_MESSAGE;
    nid.uCallbackMessage = TRAY_CALLBACK;
    // Le logo de l'application dans la bulle (au lieu du « i » bleu par défaut).
    nid.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON;
    nid.hBalloonIcon = nid.hIcon;
    copy_wide(&mut nid.szInfoTitle, title);
    copy_wide(&mut nid.szInfo, text);
    let Ok(mut since) = TRAY_SINCE.lock() else {
        return;
    };
    // SAFETY : `nid` est une structure complète et valide pendant les appels.
    unsafe {
        if since.is_none() {
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        }
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
    *since = Some(std::time::Instant::now());
    drop(since);
    crate::fils::lancer(|| {
        std::thread::sleep(std::time::Duration::from_secs(12));
        let idle = TRAY_SINCE
            .lock()
            .ok()
            .is_some_and(|s| s.is_some_and(|t| t.elapsed() >= std::time::Duration::from_secs(12)));
        // L'icône permanente (option de fermeture) reste en place.
        if idle && !PERMANENT.load(std::sync::atomic::Ordering::Relaxed) {
            remove_tray_icon();
        }
    });
}

/// Retire l'icône de la zone de notification (fin de la bulle, ou fermeture de l'application).
pub fn remove_tray_icon() {
    use windows::Win32::UI::Shell::{Shell_NotifyIconW, NIM_DELETE};
    let Ok(mut since) = TRAY_SINCE.lock() else {
        return;
    };
    if since.take().is_some() {
        if let Some(nid) = base_icon_data() {
            // SAFETY : structure valide pendant l'appel.
            let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
        }
    }
}
