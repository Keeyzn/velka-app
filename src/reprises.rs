//! Positions de lecture des VOD, pour reprendre là où on s'était arrêté d'une session à l'autre (`reprises.json` du
//! dossier de données). Rien pour les clips (courts), ni pour une VOD à peine commencée ou presque finie.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Au plus ce nombre de VOD retenues : les plus anciennes partent.
const MAX: usize = 200;
/// Moins que ça depuis le début : rien à reprendre.
const DEBUT: u64 = 30;
/// Moins que ça avant la fin : VOD vue, oubliée.
const FIN: u64 = 90;

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Reprises {
    /// Identifiant de la VOD : (position en secondes, moment de l'arrêt en secondes depuis 1970).
    positions: BTreeMap<String, (u64, u64)>,
    /// Le fichier existe mais un autre programme le tient : rien n'est écrit avant `relire`.
    #[serde(skip)]
    pub non_lues: bool,
}

pub fn fichier() -> PathBuf {
    crate::logging::data_dir().join("reprises.json")
}

impl Reprises {
    /// Fichier absent, ou abîmé et mis de côté : aucune reprise. `Err` : pas lisible pour l'instant.
    fn lire(path: &Path, insister: bool) -> std::io::Result<Self> {
        let Some(t) = crate::config::lire_donnees(path, insister)? else {
            return Ok(Self::default());
        };
        match serde_json::from_str(&t) {
            Ok(r) => Ok(r),
            Err(_) => crate::config::ecarter(path).map(|()| Self::default()),
        }
    }

    pub fn load() -> Self {
        Self::load_from(&fichier())
    }

    fn load_from(path: &Path) -> Self {
        Self::lire(path, true).unwrap_or_else(|e| {
            crate::logging::log(&format!(
                "Reprises des VOD non lues, nouvel essai plus tard : {e}"
            ));
            Self {
                non_lues: true,
                ..Self::default()
            }
        })
    }

    /// Nouvel essai de lecture : les positions du fichier reviennent, sauf celles notées depuis. Vrai : lues, à enregistrer.
    pub fn relire(&mut self, path: &Path) -> bool {
        let Ok(fichier) = Self::lire(path, false) else {
            return false;
        };
        for (id, p) in fichier.positions {
            self.positions.entry(id).or_insert(p);
        }
        self.limiter();
        self.non_lues = false;
        true
    }

    /// Enregistre en arrière-plan (voir `ecrivain`).
    pub fn enregistrer(&self) {
        if self.non_lues {
            return;
        }
        let Ok(t) = serde_json::to_vec(self) else {
            return;
        };
        crate::ecrivain::ecrire("reprises", move || {
            if let Err(e) = crate::config::write_atomic(&fichier(), &t) {
                crate::logging::log(&format!("Reprises des VOD non enregistrées : {e}"));
            }
        });
    }

    pub fn position(&self, id: &str) -> Option<u64> {
        self.positions.get(id).map(|(p, _)| *p)
    }

    /// Retient où en est la VOD `id` (durée `duree`), ou l'oublie si elle est à peine commencée ou presque finie.
    /// Renvoie vrai si quelque chose a changé.
    pub fn noter(&mut self, id: &str, pos: u64, duree: u64, maintenant: u64) -> bool {
        if id.is_empty() {
            return false;
        }
        if pos < DEBUT || (duree > 0 && pos + FIN >= duree) {
            return self.positions.remove(id).is_some();
        }
        self.positions.insert(id.to_string(), (pos, maintenant));
        self.limiter();
        true
    }

    fn limiter(&mut self) {
        while self.positions.len() > MAX {
            let Some(ancienne) = self
                .positions
                .iter()
                .min_by_key(|(_, (_, quand))| *quand)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.positions.remove(&ancienne);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn reprises_tenues_par_un_autre_programme() {
        let dir = crate::testutil::TempDir::new("reprises-tenues");
        let p = dir.path().join("reprises.json");
        let texte = r#"{"positions":{"1":[600,5],"2":[700,6]}}"#;
        std::fs::write(&p, texte).unwrap();
        let tenu = crate::testutil::tenir(&p);
        let mut r = Reprises::load_from(&p);
        assert!(r.non_lues);
        r.noter("2", 900, 7200, 10);
        assert!(!r.relire(&p) && r.non_lues, "toujours tenu");
        drop(tenu);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), texte);
        assert!(r.relire(&p) && !r.non_lues);
        assert_eq!((r.position("1"), r.position("2")), (Some(600), Some(900)));
        // Abîmé : gardé à côté.
        std::fs::write(&p, "{").unwrap();
        assert!(!Reprises::load_from(&p).non_lues && !p.exists());
        assert!(dir.path().join("reprises.json.illisible").exists());
    }

    #[test]
    fn positions_retenues_et_oubliees() {
        let mut r = Reprises::default();
        assert!(r.noter("1", 600, 7200, 10));
        assert_eq!(r.position("1"), Some(600));
        assert!(r.noter("1", 7150, 7200, 11), "presque finie : oubliée");
        assert_eq!(r.position("1"), None);
        assert!(!r.noter("2", 10, 7200, 12), "à peine commencée : rien");
        assert!(!r.noter("", 600, 7200, 12));
        for i in 0..(MAX as u64 + 5) {
            r.noter(&i.to_string(), 100, 0, i);
        }
        assert_eq!(r.positions.len(), MAX);
        assert_eq!(r.position("0"), None, "la plus ancienne part");
        assert_eq!(r.position(&(MAX as u64 + 4).to_string()), Some(100));
        let t = serde_json::to_string(&r).unwrap();
        let relu: Reprises = serde_json::from_str(&t).unwrap();
        assert_eq!(relu.positions.len(), MAX);
    }
}
