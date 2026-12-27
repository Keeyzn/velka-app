//! Aides pour les tests : un dossier temporaire supprimé à la fin du test, même s'il échoue ; hasard ; images.
use std::path::{Path, PathBuf};

/// Tient un fichier comme le ferait un autre programme : ni lisible ni remplaçable tant que la poignée existe.
#[cfg(windows)]
pub fn tenir(p: &Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    let mut o = std::fs::OpenOptions::new();
    o.read(true).share_mode(0).open(p).unwrap()
}

/// Image PNG vide de `w` × `h`.
pub fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbaImage::new(w, h)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

pub struct TempDir(PathBuf);

impl TempDir {
    /// Dossier neuf `velka-test-<pid>-<nom>` dans le dossier temporaire du système.
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("velka-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        TempDir(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Générateur pseudo-aléatoire (xorshift64*) des essais de résistance : même graine, même suite, aucune dépendance.
pub struct Alea(u64);

impl Alea {
    pub fn new(graine: u64) -> Self {
        Alea(graine.max(1))
    }

    pub fn u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Entier dans `0..n` (0 si `n` vaut 0).
    pub fn sous(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.u64() % n as u64) as usize
        }
    }

    pub fn un_sur(&mut self, n: usize) -> bool {
        self.sous(n) == 0
    }

    pub fn choix<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.sous(v.len())]
    }

    /// Texte d'au plus `max` caractères pris dans `alphabet`.
    pub fn texte(&mut self, max: usize, alphabet: &[char]) -> String {
        let n = self.sous(max + 1);
        (0..n).map(|_| *self.choix(alphabet)).collect()
    }

    /// Texte abîmé : coupé, caractères insérés, retirés ou remplacés, morceaux répétés.
    pub fn abimer_texte(&mut self, s: &str, alphabet: &[char]) -> String {
        let mut c: Vec<char> = s.chars().collect();
        for _ in 0..=self.sous(6) {
            let i = self.sous(c.len() + 1);
            match self.sous(5) {
                0 => c.truncate(i),
                1 => c.insert(i, *self.choix(alphabet)),
                2 if i < c.len() => {
                    c.remove(i);
                }
                3 if i < c.len() => c[i] = *self.choix(alphabet),
                _ => {
                    let j = (i + self.sous(40)).min(c.len());
                    let bout: Vec<char> = c[i..j].to_vec();
                    for (k, x) in bout.into_iter().enumerate() {
                        c.insert(j + k, x);
                    }
                }
            }
        }
        c.into_iter().collect()
    }

    /// Valeur JSON au hasard (types mêlés, clés du vocabulaire, profondeur bornée).
    pub fn json(&mut self, cles: &[&str], prof: u32) -> serde_json::Value {
        use serde_json::Value;
        let feuille = prof == 0 || self.un_sur(3);
        match self.sous(if feuille { 5 } else { 7 }) {
            0 => Value::Null,
            1 => Value::Bool(self.un_sur(2)),
            2 => match self.sous(4) {
                0 => Value::from(self.u64()),
                1 => Value::from(-(self.sous(1000) as i64)),
                2 => Value::from(self.sous(1_000_000) as f64 / 7.0),
                _ => Value::from(0),
            },
            3 => Value::String(self.texte(12, &TEXTE)),
            4 => Value::String(self.choix(&VALEURS).to_string()),
            5 => Value::Array(
                (0..self.sous(5))
                    .map(|_| self.json(cles, prof - 1))
                    .collect(),
            ),
            _ => Value::Object(
                (0..self.sous(5))
                    .map(|_| (self.choix(cles).to_string(), self.json(cles, prof - 1)))
                    .collect(),
            ),
        }
    }

    /// Copie de `v` dont des parties au hasard sont remplacées par d'autres valeurs (autre type, vide, au hasard) :
    /// les chemins lus par un analyseur reçoivent de mauvaises données.
    pub fn abimer_json(&mut self, v: &serde_json::Value, cles: &[&str]) -> serde_json::Value {
        use serde_json::Value;
        if self.un_sur(6) {
            return self.json(cles, 3);
        }
        match v {
            Value::Array(a) => {
                let mut a: Vec<Value> = a.iter().map(|x| self.abimer_json(x, cles)).collect();
                if self.un_sur(4) && !a.is_empty() {
                    let i = self.sous(a.len());
                    a.remove(i);
                }
                if self.un_sur(4) {
                    a.push(self.json(cles, 2));
                }
                Value::Array(a)
            }
            Value::Object(o) => {
                let mut sortie = serde_json::Map::new();
                for (k, x) in o {
                    if !self.un_sur(8) {
                        let x = self.abimer_json(x, cles);
                        sortie.insert(k.clone(), x);
                    }
                }
                Value::Object(sortie)
            }
            autre => autre.clone(),
        }
    }
}

/// Caractères des textes au hasard : séparateurs des formats lus (IRC, JSON, adresses), accents, symboles, emoji,
/// caractères invisibles et de contrôle.
pub const TEXTE: [char; 40] = [
    'a',
    'b',
    'z',
    'Z',
    '0',
    '9',
    '_',
    '-',
    ' ',
    ' ',
    '@',
    ';',
    '=',
    ':',
    '/',
    ',',
    '.',
    '!',
    '#',
    '\\',
    's',
    'n',
    '\r',
    '\n',
    '\t',
    '\0',
    '\u{1}',
    'é',
    'ß',
    '中',
    '😀',
    '\u{200B}',
    '\u{FE0F}',
    '\u{E0001}',
    '"',
    '%',
    '?',
    '&',
    'h',
    'p',
];

/// Valeurs plausibles (adresses, identifiants, dates) mêlées aux valeurs au hasard.
const VALEURS: [&str; 12] = [
    "https://static-cdn.jtvnw.net/badges/v1/abc-123/2",
    "https://exemple.test/a b",
    "http://exemple.test/x",
    "javascript:alert(1)",
    "2024-01-02T03:04:05Z",
    "2024-13-45T99:99:99Z",
    "123456789",
    "abc-DEF-123",
    "../../x",
    "xqc",
    "",
    "{\"chansub\":{\"restricted_bitrates\":[\"x\"]}}",
];
