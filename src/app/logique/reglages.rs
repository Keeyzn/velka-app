//! Actions des Réglages qui font plus qu'écrire une valeur dans `settings` (enregistré seul : `save_settings_if_changed`).
use super::recherche::{cache_bytes, clear_cache, e_static};
use crate::app::*;
use crate::i18n::tr;

/// Libellés par valeur enregistrée (0 à 4 ; 1080p est en dernier pour garder les anciens réglages valides).
pub(in crate::app) const QUALITIES: [&str; 5] = ["Source", "720p", "480p", "Audio", "1080p"];
/// Ordre d'affichage, du plus haut au plus bas (valeurs enregistrées).
pub(in crate::app) const QUALITY_ORDER: [u8; 5] = [0, 4, 1, 2, 3];

/// Dépôt qui compile les builds libmpv utilisés (sources LGPL) : lien à garder dans « Licences des composants ».
pub(in crate::app) const LGPL_SOURCES_URL: &str = if cfg!(target_os = "macos") {
    "https://github.com/Keeyzn/velka-composants-mac"
} else if cfg!(target_os = "linux") {
    "https://github.com/Keeyzn/velka-composants-linux"
} else {
    "https://github.com/Keeyzn/velka-composants-windows"
};

/// Langue `i` retenue par le filtre `besoin` (en minuscules) : nom dans la langue, nom traduit, nom français ou code.
pub(in crate::app) fn langue_correspond(i: usize, besoin: &str) -> bool {
    let l = &crate::i18n::LANGUAGES[i];
    besoin.is_empty()
        || [l.native, tr(l.name), l.name, l.code]
            .iter()
            .any(|n| n.to_lowercase().contains(besoin))
}

impl VelkaApp {
    /// À l'ouverture des Réglages : lit une fois, en arrière-plan, la taille du cache et l'état du démarrage avec le
    /// système (`cache_size`, `startup_on`).
    pub(in crate::app) fn settings_prepare(&mut self, ctx: &egui::Context) {
        if (self.cache_size.is_none() || self.startup_on.is_none()) && !self.settings_info_inflight
        {
            self.settings_info_inflight = true;
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            crate::fils::lancer(move || {
                let _ = tx.send(Msg::SettingsInfo(
                    cache_bytes(),
                    crate::procs::startup_enabled(),
                ));
                ctx.request_repaint();
            });
        }
    }

    // ---------- Lecture ----------

    /// Qualité du lecteur : un live en cours est relancé tout de suite.
    pub(in crate::app) fn changer_qualite(&mut self, ctx: &egui::Context, q: u8) {
        self.settings.quality = q;
        self.relancer_si_en_cours(ctx);
    }

    /// Qualité commune des lives du multistream : ceux en cours sont relancés.
    pub(in crate::app) fn changer_qualite_multi(&mut self, ctx: &egui::Context, q: u8) {
        self.settings.multi_quality = q;
        self.multi_restart_streams(ctx);
    }

    /// Décodage matériel (0 automatique, 1 activé, 2 désactivé) : un live en cours est relancé.
    pub(in crate::app) fn changer_decodage(&mut self, ctx: &egui::Context, mode: u8) {
        self.settings.hw_decode = mode;
        self.relancer_si_en_cours(ctx);
        self.multi_restart_streams(ctx);
    }

    /// Faible latence : les lives en cours sont relancés, une VOD non (elle n'en dépend pas).
    pub(in crate::app) fn changer_latence(&mut self, ctx: &egui::Context, on: bool) {
        self.settings.low_latency = on;
        if self.watch.as_ref().is_some_and(|w| w.vod.is_none()) {
            self.relancer_si_en_cours(ctx);
        }
        self.multi_restart_streams(ctx);
    }

    fn relancer_si_en_cours(&mut self, ctx: &egui::Context) {
        if self.watch.as_ref().is_some_and(|w| {
            matches!(
                w.state,
                WatchState::Playing
                    | WatchState::Starting
                    | WatchState::Switching
                    | WatchState::Refreshing
            )
        }) {
            self.restart_stream(ctx);
        }
    }

    /// Volume maximum (100 ou 130) : les volumes enregistrés sont ramenés dessous.
    pub(in crate::app) fn changer_volume_max(&mut self, max: u8) {
        let s = &mut self.settings;
        s.volume_max = max;
        s.volume = s.volume.min(max);
        s.fixed_volume = s.fixed_volume.min(max);
        self.apply_volume();
    }

    /// Périphérique de sortie (nom mpv de `audio_devices`, vide = celui du système).
    pub(in crate::app) fn changer_peripherique_audio(&mut self, nom: String) {
        self.settings.audio_device = nom;
        self.audio_dev_lost = false;
        self.apply_audio_device();
        self.multi_appliquer_sortie();
    }

    // ---------- Général ----------

    pub(in crate::app) fn changer_langue(&mut self, i: u8) {
        self.settings.language = i;
        crate::i18n::set(i);
        // Les lives « dans ma langue » d'une catégorie sont ceux de l'ancienne.
        self.parcourir.lives.retain(|(_, toutes), _| *toutes);
    }

    /// Démarrage avec le système, écrit en arrière-plan ; le résultat arrive par `Msg::StartupSet` (`startup_on` revient en
    /// arrière si le système a refusé).
    pub(in crate::app) fn regler_demarrage(&mut self, ctx: &egui::Context, on: bool) {
        // Instance isolée (développement) : cette entrée du système est celle du Velka installé.
        if self.startup_busy || crate::logging::isolated_dir().is_some() {
            return;
        }
        self.startup_busy = true;
        self.startup_on = Some(on);
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || {
            let ok = crate::procs::set_startup(on);
            let _ = tx.send(Msg::StartupSet(on, ok));
            ctx.request_repaint();
        });
    }

    /// Chaîne ouverte au démarrage, d'après la saisie (nom ou adresse). Faux : nom invalide, rien ne change.
    pub(in crate::app) fn choisir_chaine_au_demarrage(&mut self, saisie: &str) -> bool {
        let Some(l) = crate::login::normalize(saisie) else {
            return false;
        };
        self.startup_draft.clone_from(&l);
        self.settings.startup_channel = l;
        true
    }

    pub(in crate::app) fn effacer_historique(&mut self) {
        self.history = History::default();
        self.history.enregistrer();
    }

    /// Didacticiel de bienvenue à montrer maintenant (nouvelle installation, accueil affiché). `onboarding_done` le ferme.
    pub(in crate::app) fn onboarding_active(&self) -> bool {
        // Son écran n'est pas encore dessiné : sans cela, une nouvelle installation l'attendrait sans fin, et la chaîne
        // choisie pour le démarrage ne s'ouvrirait jamais.
        const DESSINE: bool = false;
        DESSINE
            && !self.settings.onboarding_done
            && !self.settings.non_lus
            && self.view == View::Home
            && !self.busy
    }

    // ---------- Compte ----------

    /// Message sur la connexion Twitch : (texte, est une erreur). Un échec reste jusqu'au prochain essai tant que les Réglages
    /// sont ouverts (on revient souvent du navigateur), quelques secondes ailleurs ; une annulation voulue, un peu moins.
    pub(in crate::app) fn login_notice(&self, ctx: &egui::Context) -> Option<(String, bool)> {
        if self.auth_cancel.is_some() || self.connected() {
            return None;
        }
        const ECHEC: Duration = Duration::from_secs(15);
        let age = self.auth_error_at.map_or(ECHEC, |t| t.elapsed());
        let ouverts = self.view == View::Settings;
        if let Some(e) = self.auth_error.as_ref().filter(|_| ouverts || age < ECHEC) {
            if !ouverts {
                ctx.request_repaint_after(ECHEC - age);
            }
            return Some((
                format!("{} {}", tr("Échec de la connexion."), tr(e_static(e))),
                true,
            ));
        }
        const SHOWN: Duration = Duration::from_secs(8);
        let at = self.auth_cancelled_at?;
        if at.elapsed() < SHOWN {
            ctx.request_repaint_after(SHOWN - at.elapsed());
            return Some((tr("Connexion annulée").to_string(), false));
        }
        None
    }

    // ---------- Raccourcis ----------

    /// Donne une touche à une action de `SHORTCUTS`. Une touche ne sert qu'à une seule action : l'autre la perd.
    pub(in crate::app) fn affecter_raccourci(&mut self, action: &str, touche: egui::Key) {
        for (autre, _, _) in SHORTCUTS {
            if autre != action && self.shortcut_key(autre) == Some(touche) {
                self.effacer_raccourci(autre);
            }
        }
        self.settings
            .shortcuts
            .insert(action.to_string(), touche.name().to_string());
    }

    /// « Aucun » : valeur vide mémorisée (absente = touche par défaut).
    pub(in crate::app) fn effacer_raccourci(&mut self, action: &str) {
        self.settings
            .shortcuts
            .insert(action.to_string(), String::new());
    }

    // ---------- Système ----------

    /// Chemins personnalisés des composants changés : leur état est à refaire.
    pub(in crate::app) fn chemins_changes(&mut self) {
        self.tools_check = tools::ToolsCheck::Idle;
        // Les lecteurs d'avance venaient de l'ancien chemin.
        self.reserve.clear();
        self.reserve_ratee = false;
        self.avance.oublier();
        self.redetect_tools();
    }

    /// Vide le cache d'images en arrière-plan ; `cache_size` est à relire ensuite (`settings_prepare`).
    pub(in crate::app) fn vider_cache(&mut self, ctx: &egui::Context) {
        if self.cache_clearing {
            return;
        }
        self.cache_clearing = true;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || {
            clear_cache();
            let _ = tx.send(Msg::CacheCleared);
            ctx.request_repaint();
        });
    }

    /// Diagnostic pour le support, composé en arrière-plan puis copié (`diag_copied`).
    pub(in crate::app) fn copier_diagnostic(&self, ctx: &egui::Context) {
        let (streamlink, libmpv) = (
            self.settings.streamlink_path.clone(),
            self.settings.libmpv_path.clone(),
        );
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || {
            let _ = tx.send(Msg::Diagnostic(crate::diag::collect(&streamlink, &libmpv)));
            ctx.request_repaint();
        });
    }

    /// Rapport du dernier plantage (`crash_report`), copié pour le support (`crash_copied`).
    pub(in crate::app) fn copier_rapport_de_plantage(&mut self, ctx: &egui::Context) {
        if let Some(r) = &self.crash_report {
            ctx.copy_text(r.clone());
            self.crash_copied = true;
        }
    }

    /// Dossier des réglages et du journal.
    pub(in crate::app) fn ouvrir_dossier_donnees(&self) {
        crate::procs::open_folder(&crate::logging::data_dir());
    }

    /// Dossier des captures (créé au besoin : il n'existe qu'après la première capture).
    pub(in crate::app) fn ouvrir_dossier_captures(&mut self) {
        let dir = self.screenshot_dir();
        let _ = std::fs::create_dir_all(&dir);
        crate::procs::open_folder(&dir);
    }

    pub(in crate::app) fn notification_de_test(&self) {
        crate::procs::notify("Velka", tr("Notification de test : tout fonctionne."), "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn langues_filtrees() {
        let trouvees = |q: &str| {
            (0..crate::i18n::LANGUAGES.len())
                .filter(|i| langue_correspond(*i, q))
                .count()
        };
        assert_eq!(trouvees(""), crate::i18n::LANGUAGES.len());
        assert!(langue_correspond(1, "english"));
        assert_eq!(trouvees("zzzz"), 0);
    }

    #[test]
    fn chaque_qualite_affichee_une_fois() {
        let mut o = QUALITY_ORDER.to_vec();
        o.sort_unstable();
        assert_eq!(o, (0..QUALITIES.len() as u8).collect::<Vec<_>>());
    }
}
