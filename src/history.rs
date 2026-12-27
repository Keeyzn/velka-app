//! Historique des chaînes (15 max, `history.txt`) et gestion des favoris.
use std::path::{Path, PathBuf};

pub const MAX_HISTORY: usize = 15;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct History {
    /// Le plus récent en premier.
    pub items: Vec<String>,
    /// Le fichier existe mais un autre programme le tient : `items` n'a que les chaînes ouvertes depuis, et rien n'est écrit avant `relire`.
    pub non_lu: bool,
}

fn chaines(texte: &str) -> Vec<String> {
    let noms = texte.lines().filter_map(crate::login::normalize);
    noms.take(MAX_HISTORY).collect()
}

impl History {
    pub fn load_from(path: &Path) -> Self {
        match crate::config::lire_donnees(path, true) {
            Ok(t) => Self {
                items: t.as_deref().map(chaines).unwrap_or_default(),
                non_lu: false,
            },
            Err(e) => {
                crate::logging::log(&format!("Historique non lu, nouvel essai plus tard : {e}"));
                Self {
                    items: Vec::new(),
                    non_lu: true,
                }
            }
        }
    }

    /// Nouvel essai de lecture : les chaînes du fichier reviennent derrière celles ouvertes depuis. Vrai : lu, à enregistrer.
    pub fn relire(&mut self, path: &Path) -> bool {
        let Ok(t) = crate::config::lire_donnees(path, false) else {
            return false;
        };
        for l in t.as_deref().map(chaines).unwrap_or_default() {
            if !self.items.contains(&l) {
                self.items.push(l);
            }
        }
        self.items.truncate(MAX_HISTORY);
        self.non_lu = false;
        true
    }

    pub fn load() -> Self {
        Self::load_from(&history_path())
    }

    /// Ajoute une chaîne en tête, sans doublon, limité à `MAX_HISTORY`.
    pub fn push(&mut self, login: &str) {
        self.items.retain(|l| l != login);
        self.items.insert(0, login.to_string());
        self.items.truncate(MAX_HISTORY);
    }

    pub fn remove(&mut self, login: &str) {
        self.items.retain(|l| l != login);
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        crate::config::write_atomic(path, self.items.join("\n").as_bytes())
    }

    /// Enregistre en arrière-plan (voir `ecrivain`).
    pub fn enregistrer(&self) {
        if self.non_lu {
            return;
        }
        let h = self.clone();
        crate::ecrivain::ecrire("historique", move || {
            if let Err(e) = h.save_to(&history_path()) {
                crate::logging::log(&format!("Historique non enregistré : {e}"));
            }
        });
    }
}

pub fn history_path() -> PathBuf {
    crate::logging::data_dir().join("history.txt")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn push_sans_doublon_et_limite() {
        let mut h = History::default();
        for i in 0..20 {
            h.push(&format!("chan{i}"));
        }
        assert_eq!(h.items.len(), MAX_HISTORY);
        h.push("chan10");
        assert_eq!(h.items[0], "chan10");
        assert_eq!(h.items.iter().filter(|l| *l == "chan10").count(), 1);
    }

    /// Tenu plus d'une demi-seconde au démarrage : ni vu comme vide, ni réécrit ; relu ensuite, rien n'est perdu.
    #[cfg(windows)]
    #[test]
    fn historique_tenu_par_un_autre_programme() {
        let dir = crate::testutil::TempDir::new("historique-tenu");
        let p = dir.path().join("history.txt");
        fs::write(&p, "a\nb\n").unwrap();
        let tenu = crate::testutil::tenir(&p);
        let mut h = History::load_from(&p);
        assert!(h.non_lu && h.items.is_empty());
        h.push("c");
        h.push("b");
        assert!(!h.relire(&p) && h.non_lu, "toujours tenu");
        drop(tenu);
        assert_eq!(fs::read_to_string(&p).unwrap(), "a\nb\n");
        assert!(h.relire(&p) && !h.non_lu);
        assert_eq!(h.items, ["b", "c", "a"]);
    }

    /// Absent : vide. Abîmé : gardé à côté.
    #[test]
    fn historique_absent_ou_abime() {
        let dir = crate::testutil::TempDir::new("historique-abime");
        let p = dir.path().join("history.txt");
        assert_eq!(History::load_from(&p), History::default());
        fs::write(&p, [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(History::load_from(&p), History::default());
        assert!(!p.exists() && dir.path().join("history.txt.illisible").exists());
    }

    #[test]
    fn sauvegarde_et_lecture() {
        let p = std::env::temp_dir().join(format!("velka-hist-{}.txt", std::process::id()));
        let mut h = History::default();
        h.push("a");
        h.push("b");
        h.save_to(&p).unwrap();
        assert_eq!(History::load_from(&p), h);
        let _ = fs::remove_file(&p);
    }
}
