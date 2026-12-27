//! Windows : processus liés à Velka, instance unique, fenêtres, écrans, raccourcis, démarrage, dossiers.
use super::*;

mod imp {
    use super::Child;
    use std::os::windows::io::AsRawHandle;
    use std::sync::OnceLock;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    struct Job(HANDLE);
    // SAFETY : un handle de Job Object peut être utilisé depuis n'importe quel thread.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    static JOB: OnceLock<Option<Job>> = OnceLock::new();

    fn job() -> Option<&'static Job> {
        JOB.get_or_init(|| unsafe {
            let h = CreateJobObjectW(None, None).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                h,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
            .ok()?;
            Some(Job(h))
        })
        .as_ref()
    }

    pub fn attach(child: &Child) {
        if let Some(j) = job() {
            // SAFETY : handle de processus valide tant que `child` existe.
            let r = unsafe { AssignProcessToJobObject(j.0, HANDLE(child.as_raw_handle())) };
            if r.is_err() {
                crate::logging::log("Job Object : affectation du processus impossible");
            }
        }
    }
}

pub fn attach(child: &Child) {
    imp::attach(child);
}

/// Vrai si Windows est en mode « contraste élevé » (thème de contraste activé dans Paramètres > Accessibilité).
pub fn system_high_contrast() -> bool {
    use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut hc = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY : `hc` est une structure valide, de la taille annoncée dans `cbSize`, pour toute la durée de l'appel.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some(&mut hc as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && (hc.dwFlags.0 & HCF_HIGHCONTRASTON.0) != 0
}

/// Rectangle du bureau virtuel (tous les écrans) en pixels : `(gauche, haut, droite, bas)`.
pub fn virtual_screen() -> (i32, i32, i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };
    // SAFETY : simple lecture de métriques système.
    unsafe {
        let (x, y) = (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
        );
        (
            x,
            y,
            x + GetSystemMetrics(SM_CXVIRTUALSCREEN),
            y + GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

/// Identifiant d'application Windows : regroupe la fenêtre sous une seule icône dans la barre des tâches.
pub fn set_app_id() {
    use windows::core::w;
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    // SAFETY : chaîne statique valide.
    let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(w!("Velka.App")) };
}

/// Identifiant d'application (voir `set_app_id`).
const APP_ID: &str = "Velka.App";

/// Icône de l'application (nouveau logo), la même que celle de l'exécutable.
const APP_ICO: &[u8] = include_bytes!("../../assets/velka.ico");

/// Raccourci « Velka » du menu Démarrer portant l'identifiant d'application : sans lui, Windows affiche
/// « Velka.App » sans logo en tête des notifications. Un raccourci existant (installateur) garde sa cible
/// et reçoit seulement l'identifiant ; sinon la version portable en crée un vers l'exécutable en cours.
/// Les versions de développement ne créent rien.
pub fn ensure_start_menu_shortcut() {
    // Instance isolée (essais) : le raccourci de l'installation habituelle n'est jamais touché.
    if crate::logging::isolated_dir().is_some() {
        return;
    }
    let Some(dir) = directories::BaseDirs::new().map(|d| {
        d.config_dir()
            .join(r"Microsoft\Windows\Start Menu\Programs")
    }) else {
        return;
    };
    let lnk = dir.join("Velka.lnk");
    let exists = lnk.exists();
    if !exists && cfg!(debug_assertions) {
        return;
    }
    // Logo actuel à côté des données : le raccourci l'affiche (menu Démarrer, notifications) même s'il
    // vise un exécutable plus ancien.
    let icon = crate::logging::data_dir().join("velka.ico");
    if std::fs::read(&icon).ok().as_deref() != Some(APP_ICO)
        && std::fs::write(&icon, APP_ICO).is_err()
    {
        return;
    }
    match write_shortcut(&lnk, exists, &icon) {
        Ok(true) => crate::logging::log("Raccourci du menu Démarrer mis à jour (notifications)"),
        Ok(false) => {}
        Err(e) => crate::logging::log(&format!("Raccourci du menu Démarrer : {e}")),
    }
}

/// COM ouvert pour ce fil, refermé à la fin : le fil resservira à d'autres tâches (`fils`). À déclarer avant toute interface COM, qui
/// doit être rendue avant lui.
struct Com(bool);

impl Com {
    fn ouvrir() -> Self {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        // SAFETY : appel sans pointeur ; chaque réussite est rendue par `drop`, sur le même fil (`Com` n'en sort pas).
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY : répond à un `CoInitializeEx` réussi sur ce fil.
            unsafe { windows::Win32::System::Com::CoUninitialize() };
        }
    }
}

/// Écrit l'identifiant et l'icône dans le raccourci (et la cible s'il est nouveau). `Ok(false)` si rien n'a changé.
fn write_shortcut(
    lnk: &std::path::Path,
    exists: bool,
    icon: &std::path::Path,
) -> windows::core::Result<bool> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{
        CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READWRITE,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    let path = HSTRING::from(lnk.as_os_str());
    // SAFETY : COM initialisé pour ce fil (fil dédié) ; toutes les interfaces viennent de `CoCreateInstance`
    // et les chaînes passées restent valides pendant les appels.
    unsafe {
        let _com = Com::ouvrir();
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        if exists {
            file.Load(&path, STGM_READWRITE)?;
        } else {
            let exe = std::env::current_exe().map_err(|_| windows::core::Error::empty())?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))?;
            if let Some(d) = exe.parent() {
                link.SetWorkingDirectory(&HSTRING::from(d.as_os_str()))?;
            }
            link.SetDescription(&HSTRING::from("Velka"))?;
        }
        let icon_path = icon.to_string_lossy().to_string();
        let mut buf = [0u16; 520];
        let mut idx = 0i32;
        let icon_ok = link.GetIconLocation(&mut buf, &mut idx).is_ok() && {
            let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            String::from_utf16_lossy(&buf[..n]).eq_ignore_ascii_case(&icon_path) && idx == 0
        };
        let store: IPropertyStore = link.cast()?;
        if exists
            && icon_ok
            && store
                .GetValue(&PKEY_AppUserModel_ID)
                .is_ok_and(|v| v.to_string() == APP_ID)
        {
            return Ok(false);
        }
        link.SetIconLocation(&HSTRING::from(icon_path.as_str()), 0)?;
        store.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(APP_ID))?;
        store.Commit()?;
        file.Save(&path, true)?;
    }
    Ok(true)
}

/// Désinstallation depuis l'application : le logo du dossier de données va disparaître. Le raccourci de la version
/// portable est supprimé ; un autre (installateur) reprend l'icône de son exécutable.
pub fn forget_start_menu_shortcut() {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{
        CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READWRITE,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    let Some(lnk) = directories::BaseDirs::new().map(|d| {
        d.config_dir()
            .join(r"Microsoft\Windows\Start Menu\Programs\Velka.lnk")
    }) else {
        return;
    };
    if !lnk.exists() {
        return;
    }
    let exe = std::env::current_exe().ok();
    let installed = exe.as_ref().is_some_and(|e| {
        e.to_string_lossy()
            .to_lowercase()
            .contains(r"\programs\velka\")
    });
    // SAFETY : COM initialisé pour ce fil ; interfaces issues de `CoCreateInstance`, chaînes valides pendant les appels.
    let res: windows::core::Result<()> = unsafe {
        (|| {
            let _com = Com::ouvrir();
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let file: IPersistFile = link.cast()?;
            let path = HSTRING::from(lnk.as_os_str());
            file.Load(&path, STGM_READWRITE)?;
            let mut buf = [0u16; 520];
            link.GetPath(&mut buf, std::ptr::null_mut(), 0)?;
            let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let target = String::from_utf16_lossy(&buf[..n]);
            let ours = exe
                .as_ref()
                .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(&target));
            if ours && !installed {
                let _ = std::fs::remove_file(&lnk);
            } else {
                link.SetIconLocation(&HSTRING::from(target.as_str()), 0)?;
                file.Save(&path, true)?;
            }
            Ok(())
        })()
    };
    if let Err(e) = res {
        crate::logging::log(&format!("Raccourci du menu Démarrer : {e}"));
    }
}

/// Fenêtre Windows de choix d'un dossier (à appeler depuis un fil dédié : elle bloque jusqu'à la réponse).
/// `start` : dossier affiché à l'ouverture. `None` si l'utilisateur annule ou si la fenêtre n'a pas pu s'ouvrir.
pub fn pick_folder(start: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
    use windows::core::HSTRING;
    use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName,
        FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
    };
    // SAFETY : COM initialisé pour ce fil (fil dédié) ; interfaces issues de `CoCreateInstance`, chaînes valides pendant
    // les appels, chaîne renvoyée par Windows libérée avec `CoTaskMemFree` après copie.
    unsafe {
        let _com = Com::ouvrir();
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let options = dialog.GetOptions().ok()?;
        dialog
            .SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .ok()?;
        if let Some(dir) = start {
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                &HSTRING::from(dir.as_os_str()),
                None,
            ) {
                let _ = dialog.SetFolder(&item);
            }
        }
        dialog.Show(None).ok()?;
        let item = dialog.GetResult().ok()?;
        let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const _));
        path.map(std::path::PathBuf::from)
    }
}

/// Vrai pour la première instance ; faux si Velka tourne déjà.
pub fn acquire_single_instance() -> bool {
    use windows::core::w;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    // SAFETY : le handle est volontairement conservé jusqu'à la fin du processus.
    unsafe {
        match CreateMutexW(None, true, w!("Local\\Velka.SingleInstance")) {
            Ok(handle) => {
                let first = GetLastError() != ERROR_ALREADY_EXISTS;
                if !first {
                    // Poignée rendue : sinon ce processus garderait le verrou en vie et une nouvelle tentative (relance
                    // après mise à jour) échouerait même une fois l'autre instance fermée.
                    let _ = windows::Win32::Foundation::CloseHandle(handle);
                }
                first
            }
            Err(_) => true, // en cas de doute, on laisse démarrer
        }
    }
}

/// Le fil qui dessine (celui qui appelle) passe avant ceux des autres programmes : sur un PC occupé (jeu, compilation), l'interface et
/// la vidéo gardent leur rythme. Il dort presque tout le temps, il ne prend rien à personne.
pub fn dessin_prioritaire() {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
    };
    // SAFETY : poignée du fil courant, toujours valide.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
}

/// Attend la fin du processus `pid`, au plus `max`. Rend la main tout de suite s'il n'existe plus ou s'il est inaccessible.
pub fn wait_for_exit(pid: u32, max: std::time::Duration) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };
    // SAFETY : la poignée est obtenue puis fermée dans cette fonction ; `WaitForSingleObject` ne fait que l'attendre.
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else {
            return;
        };
        let _ = WaitForSingleObject(h, u32::try_from(max.as_millis()).unwrap_or(u32::MAX));
        let _ = CloseHandle(h);
    }
}

/// Titre de la fenêtre principale.
const WINDOW_TITLE: &str = "Velka";

/// Deux chemins désignent-ils un programme de même nom (sans tenir compte de la casse) ?
fn same_exe_name(a: &std::path::Path, b: &std::path::Path) -> bool {
    match (a.file_name(), b.file_name()) {
        (Some(x), Some(y)) => x
            .to_string_lossy()
            .eq_ignore_ascii_case(&y.to_string_lossy()),
        _ => false,
    }
}

struct WindowSearch {
    /// `true` : la fenêtre de ce processus ; `false` : celle d'un autre processus `velka.exe` (instance déjà ouverte).
    own: bool,
    found: Option<windows::Win32::Foundation::HWND>,
}

/// Le processus `pid` exécute-t-il un programme de même nom que le nôtre ?
fn is_same_program(pid: u32) -> bool {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    let Ok(me) = std::env::current_exe() else {
        return false;
    };
    // SAFETY : la poignée obtenue est fermée avant de rendre la main ; le tampon et `len` sont valides pendant l'appel.
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(h);
        ok && same_exe_name(
            &std::path::PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])),
            &me,
        )
    }
}

unsafe extern "system" fn window_search_cb(
    hwnd: windows::Win32::Foundation::HWND,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::core::BOOL {
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowTextW, GetWindowThreadProcessId, InternalGetWindowText,
    };
    // SAFETY : `lparam` est le pointeur vers le `WindowSearch` de `find_window`, vivant pendant toute l'énumération.
    let st = unsafe { &mut *(lparam.0 as *mut WindowSearch) };
    let mut pid = 0u32;
    // SAFETY : `pid` est valide pour la durée de l'appel.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    let mine = pid == unsafe { GetCurrentProcessId() };
    let mut title = [0u16; 32];
    // Fenêtre de notre processus : `GetWindowTextW` lui enverrait WM_GETTEXT et attendrait sans fin si son fil ne
    // traite pas ses messages (fenêtre d'une surcouche injectée…) ; `InternalGetWindowText` lit le titre sans message.
    // SAFETY : tampon valide pour la durée de l'appel.
    let n = unsafe {
        if mine {
            InternalGetWindowText(hwnd, &mut title)
        } else {
            GetWindowTextW(hwnd, &mut title)
        }
    };
    if n <= 0 || String::from_utf16_lossy(&title[..n as usize]) != WINDOW_TITLE {
        return true.into();
    }
    if (st.own && mine) || (!st.own && !mine && is_same_program(pid)) {
        st.found = Some(hwnd);
        return false.into(); // trouvée : on arrête l'énumération
    }
    true.into()
}

/// Fenêtre principale titrée « Velka » qui appartient bien à Velka : la nôtre (`own`) ou celle d'une instance
/// déjà ouverte. Une autre fenêtre de même titre (navigateur, document…) n'est jamais prise.
pub(super) fn find_window(own: bool) -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::UI::WindowsAndMessaging::EnumWindows;
    let mut st = WindowSearch { own, found: None };
    // SAFETY : `st` reste valide pendant toute l'énumération (appel synchrone).
    unsafe {
        let _ = EnumWindows(Some(window_search_cb), LPARAM((&raw mut st) as isize));
    }
    st.found
}

/// Notre fenêtre, retrouvée une seule fois puis gardée : `find_window` parcourt toutes les fenêtres du système
/// (et lit leur titre), ce qui ralentissait chaque bascule de plein écran.
pub(super) fn own_window() -> Option<windows::Win32::Foundation::HWND> {
    use std::sync::atomic::{AtomicIsize, Ordering};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::IsWindow;
    static CACHE: AtomicIsize = AtomicIsize::new(0);
    let cached = CACHE.load(Ordering::Relaxed);
    if cached != 0 {
        let hwnd = HWND(cached as *mut std::ffi::c_void);
        // SAFETY : simple vérification qu'une poignée existe encore.
        if unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            return Some(hwnd);
        }
    }
    let hwnd = find_window(true)?;
    CACHE.store(hwnd.0 as isize, Ordering::Relaxed);
    Some(hwnd)
}

/// Ramène la fenêtre de l'instance déjà ouverte au premier plan.
pub fn focus_existing_window() {
    use windows::Win32::UI::WindowsAndMessaging::{SetForegroundWindow, ShowWindow, SW_RESTORE};
    // SAFETY : appels Win32 simples sur une fenêtre de l'instance déjà ouverte.
    unsafe {
        if let Some(hwnd) = find_window(false) {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

/// Échelle d'affichage du système (1.0 = 100 %).
pub fn system_scale() -> f32 {
    use windows::Win32::UI::HiDpi::GetDpiForSystem;
    // SAFETY : simple lecture.
    (unsafe { GetDpiForSystem() } as f32 / 96.0).max(1.0)
}

/// Rectangles des écrans en pixels `(gauche, haut, droite, bas)`, écran principal en premier.
pub fn monitor_rects() -> Vec<(i32, i32, i32, i32)> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };

    unsafe extern "system" fn cb(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        // SAFETY : `data` pointe vers le Vec créé ci-dessous, vivant pendant l'énumération.
        let list = unsafe { &mut *(data.0 as *mut Vec<(bool, RECT)>) };
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(m, &mut info) }.as_bool() {
            list.push((info.dwFlags & 1 != 0, info.rcMonitor));
        }
        BOOL(1)
    }

    let mut list: Vec<(bool, RECT)> = Vec::new();
    // SAFETY : voir `cb`.
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut list as *mut _ as isize));
    }
    list.sort_by_key(|(primary, r)| (!*primary, r.left, r.top));
    list.into_iter()
        .map(|(_, r)| (r.left, r.top, r.right, r.bottom))
        .collect()
}

/// Heure locale « HH:MM » (horodatage du chat).
pub fn local_hhmm() -> String {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY : simple lecture de l'heure système.
    let t = unsafe { GetLocalTime() };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

/// Décalage de l'heure locale sur l'heure UTC à cette date (secondes depuis 1970), en secondes (planning des chaînes).
pub fn decalage_utc(quand: u64) -> i64 {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{
        FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
    };
    /// Du 1er janvier 1601 (dates de Windows, par 100 ns) au 1er janvier 1970, en secondes.
    const DEPUIS_1601: u64 = 11_644_473_600;
    let t = (quand + DEPUIS_1601) * 10_000_000;
    let date = FILETIME {
        dwLowDateTime: t as u32,
        dwHighDateTime: (t >> 32) as u32,
    };
    let (mut utc, mut locale) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let mut fin = FILETIME::default();
    // SAFETY : les quatre structures sont locales et vivantes ; sans fuseau donné, Windows prend celui de l'ordinateur.
    let lu = unsafe {
        FileTimeToSystemTime(&date, &mut utc)
            .and_then(|()| SystemTimeToTzSpecificLocalTime(None, &utc, &mut locale))
            .and_then(|()| SystemTimeToFileTime(&locale, &mut fin))
    };
    if lu.is_err() {
        return 0;
    }
    let locale = u64::from(fin.dwHighDateTime) << 32 | u64::from(fin.dwLowDateTime);
    i64::try_from(locale / 10_000_000).unwrap_or(0) - i64::try_from(t / 10_000_000).unwrap_or(0)
}

/// Date et heure locales pour un nom de fichier : `2026-11-20_14-03-22`.
pub fn local_stamp() -> String {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY : simple lecture de l'heure système.
    let t = unsafe { GetLocalTime() };
    format!(
        "{}-{:02}-{:02}_{:02}-{:02}-{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// Clé « Run » de l'utilisateur (démarrage avec Windows) et nom de notre valeur.
const RUN_SUBKEY: windows::core::PCWSTR =
    windows::core::w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

const RUN_VALUE: windows::core::PCWSTR = windows::core::w!("Velka");

/// Chemin complet d'un programme du dossier système de Windows (`System32`). Jamais un nom nu : Windows chercherait
/// d'abord dans le dossier de l'application, qui est inscriptible par l'utilisateur.
pub fn system_exe(name: &str) -> std::path::PathBuf {
    use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut buf = [0u16; 260];
    // SAFETY : tampon valide ; la fonction renvoie le nombre de caractères écrits (0 en cas d'échec).
    let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    let dir = if n > 0 && n < buf.len() {
        std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n]))
    } else {
        std::path::PathBuf::from(
            std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()),
        )
        .join("System32")
    };
    dir.join(name)
}

/// Chemin complet d'un programme du dossier de Windows (par exemple `explorer.exe`).
pub fn windows_exe(name: &str) -> std::path::PathBuf {
    use windows::Win32::System::SystemInformation::GetWindowsDirectoryW;
    let mut buf = [0u16; 260];
    // SAFETY : voir `system_exe`.
    let n = unsafe { GetWindowsDirectoryW(Some(&mut buf)) } as usize;
    let dir = if n > 0 && n < buf.len() {
        std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n]))
    } else {
        std::path::PathBuf::from(
            std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()),
        )
    };
    dir.join(name)
}

/// Termine le processus tout de suite, sans fermeture normale (essai de démarrage vidéo, `smoke.rs` ; fermeture de
/// l'application après un live, `VelkaApp::fast_exit`, une fois les réglages enregistrés).
pub fn terminate_now() {
    use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
    // SAFETY : arrêt immédiat de ce processus ; rien n'est utilisé après.
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), 0) };
}

/// Ouvre un dossier dans l'Explorateur.
pub fn open_folder(dir: &std::path::Path) {
    let _ = std::process::Command::new(windows_exe("explorer.exe"))
        .arg(dir)
        .spawn();
}

/// L'application démarre-t-elle avec Windows ? (lecture directe du registre, sans lancer `reg.exe`)
pub fn startup_enabled() -> bool {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    // SAFETY : chaînes constantes terminées par un zéro ; aucune donnée n'est demandée en retour.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_SUBKEY,
            RUN_VALUE,
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
    };
    r.0 == 0
}

/// Active ou retire le démarrage avec Windows (clé « Run » de l'utilisateur, sans droits administrateur).
pub fn set_startup(on: bool) -> bool {
    use windows::Win32::System::Registry::{
        RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
    };
    if on {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let value: Vec<u16> = format!("\"{}\"", exe.display())
            .encode_utf16()
            .chain(Some(0))
            .collect();
        // SAFETY : `value` est terminée par un zéro et vivante pendant l'appel ; la taille est donnée en octets.
        let r = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_SUBKEY,
                RUN_VALUE,
                REG_SZ.0,
                Some(value.as_ptr().cast()),
                (value.len() * 2) as u32,
            )
        };
        r.0 == 0
    } else {
        // SAFETY : chaînes constantes terminées par un zéro.
        let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_SUBKEY, RUN_VALUE) };
        // Valeur déjà absente (code 2) : c'est l'état voulu.
        r.0 == 0 || r.0 == 2
    }
}

/// Notre fenêtre est-elle affichée (ni cachée dans la zone de notification) ?
pub fn own_window_visible() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    // SAFETY : simple lecture sur une fenêtre de ce processus.
    own_window().is_none_or(|h| unsafe { IsWindowVisible(h) }.as_bool())
}

/// Réaffiche notre fenêtre (cachée ou réduite) au premier plan.
pub fn show_own_window() {
    use windows::Win32::UI::WindowsAndMessaging::{
        IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };
    // SAFETY : appels Win32 simples sur une fenêtre de ce processus.
    unsafe {
        if let Some(hwnd) = own_window() {
            let _ = ShowWindow(hwnd, SW_SHOW);
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

/// Langue d'affichage de Windows pour l'utilisateur (« es-ES », « zh-TW »…).
pub fn user_locale() -> Option<String> {
    use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    let mut buf = [0u16; 85];
    // SAFETY : appels Win32 sans pointeur conservé ; la mémoire tampon est locale et de taille connue.
    let n = unsafe { LCIDToLocaleName(u32::from(GetUserDefaultUILanguage()), Some(&mut buf), 0) };
    (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
}

/// Fenêtre invisible par laquelle winit réveille l'interface (`EventLoopProxy`). Pour Windows elle est « visible » et passe
/// devant la nôtre quand celle-ci est réduite : une demande de fermeture faite au processus (`CloseMainWindow`) tombe
/// alors sur elle. Elle se détruisait : Velka restait ouvert, et les réveils des autres fils (chat, relevés) étaient
/// perdus. La demande est maintenant transmise à la vraie fenêtre. À appeler depuis le fil d'interface.
pub fn proteger_la_boucle() {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::EnumThreadWindows;
    // SAFETY : énumération synchrone des fenêtres de ce fil, sans donnée transmise.
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(proteger_cb), LPARAM(0));
    }
}

unsafe extern "system" fn proteger_cb(
    hwnd: windows::Win32::Foundation::HWND,
    _lparam: windows::Win32::Foundation::LPARAM,
) -> windows::core::BOOL {
    use windows::Win32::UI::Shell::SetWindowSubclass;
    use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;
    let mut classe = [0u16; 64];
    // SAFETY : tampon valide pour la durée de l'appel ; la fenêtre appartient à ce fil et la procédure est statique.
    unsafe {
        let n = GetClassNameW(hwnd, &mut classe);
        if String::from_utf16_lossy(&classe[..n.max(0) as usize]) == BOUCLE_DE_WINIT {
            let _ = SetWindowSubclass(hwnd, Some(boucle_subclass), 1, 0);
        }
    }
    true.into()
}

/// Classe de la fenêtre de winit (0.30) ; un test vérifie qu'elle porte toujours ce nom.
const BOUCLE_DE_WINIT: &str = "Winit Thread Event Target";

unsafe extern "system" fn boucle_subclass(
    hwnd: windows::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
    _id: usize,
    _data: usize,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::Shell::DefSubclassProc;
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    // SAFETY : messages simples vers notre propre fenêtre, ou transmission à la procédure précédente.
    unsafe {
        if msg == WM_CLOSE {
            if let Some(fenetre) = own_window() {
                let _ = PostMessageW(Some(fenetre), WM_CLOSE, wparam, lparam);
            }
            return windows::Win32::Foundation::LRESULT(0);
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}

/// Coins arrondis de Windows 11 pour la fenêtre sans bordure (sans effet sur Windows 10).
pub fn round_window_corners() {
    set_window_corners(true);
}

/// Coins arrondis de la fenêtre (Windows 11) et liseré de bordure. En plein écran : ni coins ni liseré, sinon un
/// filet clair et des coins entamés restent visibles sur les bords de l'image.
pub fn set_window_corners(round: bool) {
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_COLOR_NONE,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
    };
    // SAFETY : les valeurs passées vivent pendant l'appel ; la fenêtre est celle de ce processus.
    unsafe {
        if let Some(hwnd) = own_window() {
            let pref = if round {
                DWMWCP_ROUND
            } else {
                DWMWCP_DONOTROUND
            };
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const pref).cast(),
                std::mem::size_of_val(&pref) as u32,
            );
            let border: u32 = if round {
                DWMWA_COLOR_DEFAULT
            } else {
                DWMWA_COLOR_NONE
            };
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&raw const border).cast(),
                std::mem::size_of_val(&border) as u32,
            );
            // Pas d'ombre portée autour de la fenêtre (winit la demande pour toute fenêtre sans bordure) : marges nulles.
            if round {
                let none = windows::Win32::UI::Controls::MARGINS::default();
                let _ = windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea(hwnd, &none);
            }
        }
    }
}

#[cfg(test)]
mod tests_chemins_systeme {
    /// Les programmes système sont appelés par un chemin complet qui existe (pas un nom nu).
    #[test]
    fn chemins_complets_vers_le_systeme() {
        let cmd = super::system_exe("cmd.exe");
        assert!(cmd.is_absolute() && cmd.is_file(), "{}", cmd.display());
        let explorer = super::windows_exe("explorer.exe");
        assert!(
            explorer.is_absolute() && explorer.is_file(),
            "{}",
            explorer.display()
        );
    }
}

/// Boîte de message Windows bloquante (affichage impossible). `warning` : icône d'avertissement, sinon
/// d'erreur. Sert quand la fenêtre de l'application n'existe pas ou ne peut rien afficher.
pub fn message_box(text: &str, warning: bool) {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND,
    };
    let wide = |s: &str| {
        s.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let (text, title) = (wide(text), wide("Velka"));
    let icon = if warning {
        MB_ICONWARNING
    } else {
        MB_ICONERROR
    };
    // SAFETY : chaînes terminées par un zéro, vivantes pendant l'appel ; pas de fenêtre parente.
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | icon | MB_SETFOREGROUND,
        );
    }
}

#[cfg(test)]
mod tests_boucle {
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, IsWindow, SendMessageW, WM_CLOSE,
    };

    /// La fenêtre de winit porte toujours le nom attendu, et une demande de fermeture ne la détruit plus.
    #[test]
    fn la_boucle_survit_a_une_fermeture() {
        use winit::platform::windows::EventLoopBuilderExtWindows;
        let _boucle = winit::event_loop::EventLoop::builder()
            .with_any_thread(true)
            .build()
            .unwrap();
        super::proteger_la_boucle();
        let classe: Vec<u16> = super::BOUCLE_DE_WINIT.encode_utf16().chain([0]).collect();
        // SAFETY : texte terminé par zéro, fenêtre de ce fil.
        unsafe {
            let classe = windows::core::PCWSTR(classe.as_ptr());
            let mut h = None;
            let hwnd = loop {
                let suivante = FindWindowExW(None, h, classe, None).unwrap();
                let fil = windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
                    suivante, None,
                );
                if fil == windows::Win32::System::Threading::GetCurrentThreadId() {
                    break suivante;
                }
                h = Some(suivante);
            };
            SendMessageW(hwnd, WM_CLOSE, None, None);
            assert!(IsWindow(Some(hwnd)).as_bool());
        }
    }
}

#[cfg(test)]
mod tests_fenetre {
    use super::same_exe_name;
    use std::path::Path;

    /// Une fenêtre n'est prise que si son processus est bien `velka.exe` (même nom, casse ignorée).
    #[test]
    fn meme_programme() {
        assert!(same_exe_name(
            Path::new(r"C:\a\VELKA.exe"),
            Path::new(r"D:\b\velka.exe")
        ));
        assert!(!same_exe_name(
            Path::new(r"C:\Program Files\Google\chrome.exe"),
            Path::new(r"D:\b\velka.exe")
        ));
        assert!(!same_exe_name(Path::new(""), Path::new(r"D:\b\velka.exe")));
    }

    /// Sans fenêtre « Velka » ouverte par ce processus de test, aucune n'est trouvée (une autre fenêtre de même
    /// titre appartenant à un autre programme ne compte pas).
    #[cfg(windows)]
    #[test]
    fn aucune_fenetre_dans_les_tests() {
        assert!(super::find_window(true).is_none());
    }
}
