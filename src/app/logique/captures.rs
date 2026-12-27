//! Captures d'écran : l'image, et le dossier où elles vont (choix, contrôle, retour à celui d'origine).
use crate::app::*;

impl VelkaApp {
    /// Enregistre l'image en cours dans le dossier des captures (par défaut « Images\Velka », touche S).
    pub(in crate::app) fn take_screenshot(&mut self) {
        let playing = self
            .watch
            .as_ref()
            .is_some_and(|w| w.state == WatchState::Playing);
        if self.player.is_none() || !playing {
            return;
        }
        if self.shot_dossier.is_some() {
            return;
        }
        // Contrôlé dans un fil : un disque réseau absent met plusieurs secondes à répondre.
        let choisi = self.settings.screenshot_dir.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        crate::fils::lancer(move || {
            let ok = choisi.is_empty() || dir_writable(std::path::Path::new(&choisi));
            let dir = if ok && !choisi.is_empty() {
                PathBuf::from(choisi)
            } else {
                default_screenshot_dir()
            };
            let _ = std::fs::create_dir_all(&dir);
            let _ = tx.send((dir, ok));
        });
        self.shot_dossier = Some(rx);
    }

    /// Le dossier est prêt : l'image est demandée à mpv.
    fn capturer_dans(&mut self, dir: &std::path::Path) {
        let (Some(player), Some(w)) = (&self.player, &self.watch) else {
            return;
        };
        let nom = format!("{}_{}.png", w.login, crate::procs::local_stamp());
        let file = dir.join(nom);
        let res = player.command(&[
            "async",
            "screenshot-to-file",
            &file.to_string_lossy(),
            "video",
        ]);
        let text = match res {
            Ok(()) => {
                crate::logging::log("Capture d'écran demandée");
                let (tx, rx) = std::sync::mpsc::channel();
                crate::fils::lancer(move || {
                    let t0 = Instant::now();
                    while !file.exists() && t0.elapsed() < ECRITURE {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    let _ = tx.send(file.exists());
                });
                self.shot_check = Some(rx);
                format!(
                    "{} {}",
                    crate::i18n::tr("Capture enregistrée :"),
                    dir.display()
                )
            }
            Err(e) => {
                crate::logging::log(&format!("Capture d'écran impossible : {e}"));
                crate::i18n::tr("Capture impossible.").to_string()
            }
        };
        self.dire(&text);
    }

    /// Dossier des captures choisi dans les Réglages, ou celui d'origine.
    pub(in crate::app) fn screenshot_dir(&self) -> PathBuf {
        match self.settings.screenshot_dir.as_str() {
            "" => default_screenshot_dir(),
            choisi => PathBuf::from(choisi),
        }
    }

    /// Il n'existe plus ou n'accepte plus l'écriture : retour à celui d'origine, avec un message.
    fn abandonner_le_dossier(&mut self) {
        crate::logging::log(&format!(
            "Dossier des captures indisponible : {}",
            self.settings.screenshot_dir
        ));
        self.settings.screenshot_dir.clear();
        self.shot_dir_lost = true;
        self.dire(crate::i18n::tr(SHOT_DIR_LOST));
    }

    /// Réglages > Lecture vidéo > Captures d'écran : contrôle du dossier choisi toutes les 2 s tant que la page est visible,
    /// dans un fil : un disque réseau absent met plusieurs secondes à répondre.
    pub(in crate::app) fn check_screenshot_dir(&mut self, ctx: &egui::Context) {
        if self.settings.screenshot_dir.is_empty() {
            return;
        }
        const EVERY: Duration = Duration::from_secs(2);
        if self.shot_dir_check.elapsed() >= EVERY {
            self.shot_dir_check = Instant::now();
            if self.shot_dir_rx.is_none() {
                let (tx, rx) = std::sync::mpsc::channel();
                let (dir, ctx) = (self.settings.screenshot_dir.clone(), ctx.clone());
                crate::fils::lancer(move || {
                    let ok = dir_writable(std::path::Path::new(&dir));
                    let _ = tx.send((dir, ok));
                    ctx.request_repaint();
                });
                self.shot_dir_rx = Some(rx);
            }
        }
        let reponse = self.shot_dir_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some((dir, ok)) = reponse {
            self.shot_dir_rx = None;
            if !ok && dir == self.settings.screenshot_dir {
                self.abandonner_le_dossier();
                return;
            }
        }
        ctx.request_repaint_after(EVERY);
    }

    /// Ouvre la fenêtre de choix d'un dossier (fil dédié) ; la réponse est reprise par `tick_screenshot_dir`.
    pub(in crate::app) fn browse_screenshot_dir(&mut self) {
        if self.shot_pick.is_some() {
            return;
        }
        let start = if self.settings.screenshot_dir.is_empty() {
            default_screenshot_dir()
        } else {
            PathBuf::from(&self.settings.screenshot_dir)
        };
        let (tx, rx) = std::sync::mpsc::channel();
        crate::fils::lancer(move || {
            let start = if start.is_dir() {
                Some(start)
            } else {
                start.parent().filter(|p| p.is_dir()).map(PathBuf::from)
            };
            let choisi = crate::procs::pick_folder(start.as_deref());
            let _ = tx.send(choisi.map(|d| (d.clone(), dir_writable(&d))));
        });
        self.shot_pick = Some(rx);
    }

    /// Reprend le dossier choisi dans la fenêtre : il n'est enregistré que s'il accepte l'écriture.
    pub(in crate::app) fn tick_screenshot_dir(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.shot_pick else {
            return;
        };
        match rx.try_recv() {
            Ok(Some((path, ok))) => {
                self.shot_pick = None;
                if ok {
                    let same_as_default = path
                        .to_string_lossy()
                        .eq_ignore_ascii_case(&default_screenshot_dir().to_string_lossy());
                    self.settings.screenshot_dir = if same_as_default {
                        String::new()
                    } else {
                        path.to_string_lossy().into_owned()
                    };
                    self.shot_dir_err = false;
                    self.shot_dir_lost = false;
                } else {
                    crate::logging::log(&format!(
                        "Dossier des captures refusé (écriture impossible) : {}",
                        path.display()
                    ));
                    self.shot_dir_err = true;
                }
            }
            Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => self.shot_pick = None,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(200))
            }
        }
    }

    /// Le dossier d'une capture demandée est contrôlé, puis elle est écrite en arrière-plan ; si son fichier n'arrive pas, on le signale.
    pub(in crate::app) fn tick_screenshot(&mut self, ctx: &egui::Context) {
        use std::sync::mpsc::TryRecvError::Empty;
        const ENCORE: Duration = Duration::from_millis(50);
        if let Some(rx) = &self.shot_dossier {
            match rx.try_recv() {
                Err(Empty) => ctx.request_repaint_after(ENCORE),
                Err(_) => self.shot_dossier = None,
                Ok((dir, ok)) => {
                    self.shot_dossier = None;
                    if !ok {
                        self.abandonner_le_dossier();
                    }
                    self.capturer_dans(&dir);
                }
            }
        }
        if let Some(rx) = &self.shot_check {
            match rx.try_recv() {
                Err(Empty) => ctx.request_repaint_after(ENCORE),
                Err(_) | Ok(true) => self.shot_check = None,
                Ok(false) => {
                    crate::logging::log("Capture d'écran : fichier absent");
                    self.shot_check = None;
                    self.dire(crate::i18n::tr("Capture impossible."));
                }
            }
        }
    }
}

/// Texte du message (bulle et Réglages) quand le dossier des captures choisi a disparu.
pub(in crate::app) const SHOT_DIR_LOST: &str =
    "Le dossier des captures n'est plus disponible : retour au dossier par défaut.";

/// Temps laissé à mpv pour écrire une capture.
const ECRITURE: Duration = Duration::from_secs(4);

/// Texte affiché quand le dossier choisi dans la fenêtre n'accepte pas l'écriture (il n'est pas retenu).
pub(in crate::app) const SHOT_DIR_REFUSED: &str =
    "Ce dossier n'accepte pas l'écriture : choisissez-en un autre.";

/// Dossier d'origine des captures : « Images\Velka » (à défaut, un dossier « captures » des données de l'application).
pub(in crate::app) fn default_screenshot_dir() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|d| d.picture_dir().map(|p| p.join("Velka")))
        .unwrap_or_else(|| crate::logging::data_dir().join("captures"))
}

/// Vrai si le dossier existe et accepte l'écriture (un petit fichier d'essai est créé puis supprimé).
pub(in crate::app) fn dir_writable(dir: &std::path::Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let probe = dir.join(format!(".velka-ecriture-{}.tmp", std::process::id()));
    let ok = std::fs::write(&probe, b"x").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dossier_des_captures_doit_accepter_l_ecriture() {
        let dir = std::env::temp_dir().join(format!("velka-test-captures-{}", std::process::id()));
        assert!(!dir_writable(&dir), "dossier absent");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(dir_writable(&dir));
        assert!(
            std::fs::read_dir(&dir).unwrap().next().is_none(),
            "le fichier d'essai est supprimé"
        );
        let file = dir.join("fichier.txt");
        std::fs::write(&file, "x").unwrap();
        assert!(!dir_writable(&file), "un fichier n'est pas un dossier");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
