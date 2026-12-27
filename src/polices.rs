//! Polices du système pour ce que celles d'egui ne couvrent pas, lues en arrière-plan et seulement quand il
//! le faut : rien n'est ajouté à l'exécutable.
//! - Chinois, japonais, coréen : pour une langue de l'interface, le carrousel des langues, ou dès qu'un texte du chat
//!   ou d'un titre en contient (`note_char`).
//! - Symboles (❄ ❅ ★, tibétain…) : petites polices toujours chargées, en tout dernier recours.
use crate::i18n::Cjk;
use eframe::egui;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once, OnceLock};

/// Polices du système pour une écriture, par ordre de préférence : (fichier, n° de la police dans le fichier).
/// Windows : variantes « UI » (celles de l'interface de Windows) : kana proportionnels, interlignage serré.
#[cfg(windows)]
fn candidates(c: Cjk) -> Vec<(PathBuf, u32)> {
    let files: &[(&str, u32)] = match c {
        Cjk::ChineseSimplified => &[("msyh.ttc", 1), ("simsun.ttc", 0)],
        Cjk::ChineseTraditional => &[("msjh.ttc", 1), ("mingliu.ttc", 0)],
        Cjk::Japanese => &[
            ("YuGothM.ttc", 1),
            ("YuGothR.ttc", 1),
            ("meiryo.ttc", 0),
            ("msgothic.ttc", 0),
        ],
        Cjk::Korean => &[("malgun.ttf", 0), ("gulim.ttc", 0)],
    };
    let dir = windows_fonts();
    files.iter().map(|(f, i)| (dir.join(f), *i)).collect()
}

#[cfg(windows)]
fn windows_fonts() -> PathBuf {
    std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| "C:\\Windows".into())
        .join("Fonts")
}

#[cfg(target_os = "macos")]
fn candidates(c: Cjk) -> Vec<(PathBuf, u32)> {
    let files: &[(&str, u32)] = match c {
        Cjk::ChineseSimplified => &[
            ("/System/Library/Fonts/Hiragino Sans GB.ttc", 0),
            ("/System/Library/Fonts/STHeiti Light.ttc", 0),
        ],
        Cjk::ChineseTraditional => &[
            ("/System/Library/Fonts/STHeiti Light.ttc", 0),
            ("/System/Library/Fonts/Hiragino Sans GB.ttc", 0),
        ],
        Cjk::Japanese => &[
            ("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", 0),
            ("/System/Library/Fonts/Hiragino Sans GB.ttc", 0),
        ],
        Cjk::Korean => &[("/System/Library/Fonts/AppleSDGothicNeo.ttc", 0)],
    };
    files.iter().map(|(f, i)| (PathBuf::from(f), *i)).collect()
}

/// Linux : fontconfig choisit la police installée pour la langue (Noto CJK, Droid Sans Fallback, WenQuanYi…),
/// puis deux emplacements courants si `fc-match` manque.
#[cfg(target_os = "linux")]
fn candidates(c: Cjk) -> Vec<(PathBuf, u32)> {
    let (lang, noto) = match c {
        Cjk::ChineseSimplified => ("zh-cn", 2),
        Cjk::ChineseTraditional => ("zh-tw", 3),
        Cjk::Japanese => ("ja", 0),
        Cjk::Korean => ("ko", 1),
    };
    let mut v: Vec<_> = fc_match(&format!("sans-serif:lang={lang}"))
        .into_iter()
        .collect();
    v.push((
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into(),
        noto,
    ));
    v.push((
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf".into(),
        0,
    ));
    v
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn candidates(_c: Cjk) -> Vec<(PathBuf, u32)> {
    Vec::new()
}

/// Polices de symboles, toutes chargées (chacune couvre ce que les autres n'ont pas) : Dingbats (❄ ❅ ❆), symboles
/// divers, tibétain. Mesuré avec les titres réels de Twitch.
fn symbol_candidates() -> Vec<(PathBuf, u32)> {
    #[cfg(windows)]
    {
        let dir = windows_fonts();
        vec![(dir.join("seguisym.ttf"), 0), (dir.join("himalaya.ttf"), 0)]
    }
    #[cfg(target_os = "macos")]
    {
        [
            "/System/Library/Fonts/Apple Symbols.ttf",
            "/System/Library/Fonts/ZapfDingbats.ttf",
            "/System/Library/Fonts/Supplemental/Kailasa.ttc",
        ]
        .iter()
        .map(|f| (PathBuf::from(f), 0))
        .collect()
    }
    #[cfg(target_os = "linux")]
    {
        let mut v: Vec<(PathBuf, u32)> = Vec::new();
        // U+2744 (❄, Dingbats) : DejaVu Sans en général ; U+0F04 : une police tibétaine (Noto) ; U+2B50 (⭐, fréquent
        // dans les titres des lives) : Noto Sans Symbols2 en général.
        for c in ["2744", "0f04", "2b50"] {
            if let Some(f) = fc_match(&format!("sans-serif:charset={c}")) {
                if !v.contains(&f) {
                    v.push(f);
                }
            }
        }
        v
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        Vec::new()
    }
}

/// `fc-match` : fichier et n° de la police que fontconfig choisit pour `pattern`.
#[cfg(target_os = "linux")]
fn fc_match(pattern: &str) -> Option<(PathBuf, u32)> {
    let out = std::process::Command::new("fc-match")
        .args(["-f", "%{file}\n%{index}", pattern])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    parse_fc_match(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(target_os = "linux")]
fn parse_fc_match(text: &str) -> Option<(PathBuf, u32)> {
    let mut lines = text.lines();
    let file = PathBuf::from(lines.next()?.trim());
    let index = lines
        .next()
        .and_then(|i| i.trim().parse().ok())
        .unwrap_or(0);
    file.is_absolute().then_some((file, index))
}

/// Écritures dont la police est actuellement chargée.
static INSTALLED: Mutex<Vec<Cjk>> = Mutex::new(Vec::new());
/// Vrai quand les polices installées comprennent les polices de symboles.
static WITH_SYMBOLS: AtomicBool = AtomicBool::new(false);
/// Un texte affiché contient du chinois, du japonais ou du coréen : leurs polices sont chargées.
static CJK_SEEN: AtomicBool = AtomicBool::new(false);
/// Polices de symboles lues (une seule fois, en arrière-plan).
static SYMBOLS: OnceLock<Loaded> = OnceLock::new();
static SYMBOLS_START: Once = Once::new();

/// Chargement en arrière-plan : écritures demandées et polices lues, prêtes à être installées.
type Loaded = Vec<(String, egui::FontData)>;

struct Loading {
    loading: Option<Vec<Cjk>>,
    ready: Option<(Vec<Cjk>, Loaded)>,
}
static STATE: Mutex<Loading> = Mutex::new(Loading {
    loading: None,
    ready: None,
});

/// Idéogrammes, kana, hangul et ponctuation d'Extrême-Orient (dont le point médian demi-chasse ･).
fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x11FF | 0x3000..=0x30FF | 0x3130..=0x318F | 0x3400..=0x4DBF | 0x4E00..=0x9FFF
        | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// Appelé pour chaque caractère d'un texte venu de Twitch (titres, chat) : le premier caractère chinois, japonais ou
/// coréen fait charger leurs polices.
pub fn note_char(c: char) {
    if !c.is_ascii() && is_cjk(c) && !CJK_SEEN.load(Ordering::Relaxed) {
        CJK_SEEN.store(true, Ordering::Relaxed);
    }
}

fn read(name: &str, files: &[(PathBuf, u32)]) -> Option<(String, egui::FontData)> {
    for (f, index) in files {
        #[cfg(windows)]
        let data = projeter(f).map(egui::FontData::from_static);
        #[cfg(not(windows))]
        let data = std::fs::read(f).ok().map(egui::FontData::from_owned);
        if let Some(mut data) = data {
            data.index = *index;
            return Some((name.to_owned(), data));
        }
    }
    None
}

/// Fichier de police projeté en mémoire : ses pages restent celles du fichier (partagées, rendues au système à la
/// demande) au lieu d'une copie privée. Mesuré le 17/12/2026 : japonais +11,6 Mo de mémoire privée lu en entier ;
/// un titre chinois ou coréen faisait lire 33 Mo. Une seule projection par fichier, gardée jusqu'à la fin.
#[cfg(windows)]
fn projeter(f: &std::path::Path) -> Option<&'static [u8]> {
    use std::collections::BTreeMap;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, GENERIC_READ};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, OPEN_EXISTING,
    };
    use windows::Win32::System::Memory::{
        CreateFileMappingW, MapViewOfFile, FILE_MAP_READ, PAGE_READONLY,
    };
    static VUES: Mutex<BTreeMap<PathBuf, &'static [u8]>> = Mutex::new(BTreeMap::new());
    let mut vues = VUES.lock().ok()?;
    if let Some(v) = vues.get(f) {
        return Some(v);
    }
    let taille = usize::try_from(std::fs::metadata(f).ok()?.len()).ok()?;
    if taille == 0 {
        return None;
    }
    let nom: Vec<u16> = f.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY : chemin terminé par 0 ; les poignées sont fermées une fois la vue créée (la vue garde le fichier
    // ouvert) ; la vue, en lecture seule, n'est jamais libérée : les octets restent valides jusqu'à la fin.
    let vue = unsafe {
        let fichier = CreateFileW(
            PCWSTR(nom.as_ptr()),
            GENERIC_READ.0,
            FILE_SHARE_READ,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
        .ok()?;
        let projection = CreateFileMappingW(fichier, None, PAGE_READONLY, 0, 0, PCWSTR::null());
        let _ = CloseHandle(fichier);
        let projection = projection.ok()?;
        let vue = MapViewOfFile(projection, FILE_MAP_READ, 0, 0, 0);
        let _ = CloseHandle(projection);
        if vue.Value.is_null() {
            return None;
        }
        std::slice::from_raw_parts(vue.Value as *const u8, taille)
    };
    vues.insert(f.to_path_buf(), vue);
    Some(vue)
}

fn load(c: Cjk) -> Option<(String, egui::FontData)> {
    let found = read(&format!("{c:?}"), &candidates(c));
    if found.is_none() {
        crate::logging::log(&format!("Police introuvable pour {c:?}"));
    }
    found
}

/// Installe les polices d'egui, puis `extra` (écritures d'Extrême-Orient), puis les symboles déjà lus. Les polices de
/// l'interface sont en tête des familles (`style::ajouter_polices`).
fn installer(ctx: &egui::Context, extra: Loaded) {
    let mut f = egui::FontDefinitions::default();
    crate::app::ajouter_polices(&mut f);
    let symboles = SYMBOLS.get().cloned().unwrap_or_default();
    for (nom, data) in extra.into_iter().chain(symboles) {
        for famille in f.families.values_mut() {
            famille.push(nom.clone());
        }
        f.font_data.insert(nom, std::sync::Arc::new(data));
    }
    ctx.set_fonts(f);
}

/// Charge la police de la langue courante si elle en a besoin. Avec `carousel` (carrousel des langues affiché),
/// charge aussi le chinois (qui couvre aussi le japonais) et le coréen pour écrire le nom de chaque langue ; de même
/// dès qu'un texte en contient. Les polices inutiles sont libérées dès qu'elles ne servent plus.
pub fn ensure(ctx: &egui::Context, carousel: bool) {
    SYMBOLS_START.call_once(|| {
        let ctx = ctx.clone();
        crate::fils::lancer(move || {
            let fonts: Loaded = symbol_candidates()
                .into_iter()
                .enumerate()
                .filter_map(|(i, f)| read(&format!("Symboles{i}"), &[f]))
                .collect();
            let _ = SYMBOLS.set(fonts);
            ctx.request_repaint();
        });
    });
    let mut want = Vec::new();
    if let Some(c) = crate::i18n::current().cjk {
        want.push(c);
    }
    if carousel || CJK_SEEN.load(Ordering::Relaxed) {
        for c in [Cjk::ChineseSimplified, Cjk::Korean] {
            if !want.contains(&c) {
                want.push(c);
            }
        }
    }
    let Ok(mut installed) = INSTALLED.lock() else {
        return;
    };
    // Dès la première image : les polices de l'interface, sans attendre celles lues en arrière-plan (sinon, des carrés
    // vides à la place de tous les textes).
    let cle = egui::Id::unique("polices_installees");
    if !ctx.data(|d| d.get_temp::<bool>(cle)).unwrap_or(false) {
        ctx.data_mut(|d| d.insert_temp(cle, true));
        installer(ctx, Vec::new());
        installed.clear();
        WITH_SYMBOLS.store(SYMBOLS.get().is_some(), Ordering::Relaxed);
    }
    let symbols = SYMBOLS.get().is_some();
    if *installed == want && WITH_SYMBOLS.load(Ordering::Relaxed) == symbols {
        return;
    }
    if want.is_empty() {
        installer(ctx, Vec::new());
        *installed = want;
        WITH_SYMBOLS.store(symbols, Ordering::Relaxed);
        return;
    }
    // La lecture des fichiers de police se fait en arrière-plan : l'interface ne fige pas.
    let Ok(mut st) = STATE.lock() else {
        return;
    };
    if let Some((c, fonts)) = st.ready.take() {
        if c == want {
            installer(ctx, fonts);
            *installed = want;
            WITH_SYMBOLS.store(symbols, Ordering::Relaxed);
            ctx.request_repaint(); // la liste des langues attend cette installation pour se dérouler
            return;
        }
    }
    if st.loading.as_ref() != Some(&want) {
        st.loading = Some(want.clone());
        let ctx = ctx.clone();
        crate::fils::lancer(move || {
            let fonts: Vec<_> = want.iter().filter_map(|c| load(*c)).collect();
            if let Ok(mut st) = STATE.lock() {
                st.loading = None;
                st.ready = Some((want, fonts));
            }
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn sortie_de_fc_match() {
        assert_eq!(
            parse_fc_match("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc\n2"),
            Some((
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into(),
                2
            ))
        );
        assert_eq!(
            parse_fc_match("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf\n"),
            Some(("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into(), 0))
        );
        assert_eq!(parse_fc_match("DejaVuSans.ttf\n0"), None);
        assert_eq!(parse_fc_match(""), None);
    }

    #[test]
    fn ecritures_d_extreme_orient() {
        for c in ['中', 'ひ', 'カ', '한', '･', '、'] {
            assert!(is_cjk(c), "{c}");
        }
        for c in ['a', 'é', '❄', '༄', 'Я'] {
            assert!(!is_cjk(c), "{c}");
        }
    }
}
