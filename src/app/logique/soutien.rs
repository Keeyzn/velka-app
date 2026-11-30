//! Rappel de soutien : de temps en temps, un bandeau sur l'accueil propose de soutenir le projet (lien de don).
//! Jamais aux premiers lancements, et au plus une fois tous les `INTERVALLE_JOURS`.
use crate::app::*;

/// Formulaire de don de la page Ko-fi du projet (dons sans contrepartie), ouvert directement, sans le reste de la
/// page.
pub(crate) const SUPPORT_URL: &str =
    "https://ko-fi.com/velkaapp/?hidefeed=true&widget=true&embed=true";

/// Nombre de lancements avant le premier rappel.
const LANCEMENTS_MIN: u32 = 5;
/// Jours d'utilisation avant le premier rappel.
const JOURS_MIN: u32 = 7;
/// Jours entre deux rappels.
const INTERVALLE_JOURS: u32 = 30;

/// Le rappel est-il dû ce jour (`today`, jours depuis 1970) ?
fn support_due(launches: u32, first_day: u32, last_day: u32, today: u32) -> bool {
    launches >= LANCEMENTS_MIN
        && first_day > 0
        && today >= first_day.saturating_add(JOURS_MIN)
        && (last_day == 0 || today >= last_day.saturating_add(INTERVALLE_JOURS))
}

impl VelkaApp {
    /// Au démarrage : compte le lancement et décide si le bandeau s'affiche pendant cette session. S'il s'affiche, la
    /// date est retenue tout de suite : un bandeau ignoré ne revient qu'au prochain intervalle.
    pub(in crate::app) fn init_support_reminder(&mut self) {
        if crate::smoke::enabled() {
            return;
        }
        let today = commun::today_days();
        let s = &mut self.settings;
        if s.first_use_day == 0 {
            s.first_use_day = today;
        }
        s.launch_count = s.launch_count.saturating_add(1);
        self.support_visible =
            support_due(s.launch_count, s.first_use_day, s.support_last_day, today);
        if self.support_visible {
            s.support_last_day = today;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::support_due;

    #[test]
    fn rappel_de_temps_en_temps_seulement() {
        let jour = 20_000;
        // Premiers lancements ou première semaine : jamais.
        assert!(!support_due(1, jour, 0, jour));
        assert!(!support_due(4, jour, 0, jour + 60));
        assert!(!support_due(10, jour, 0, jour + 6));
        // Ensuite, une première fois…
        assert!(support_due(5, jour, 0, jour + 7));
        // …puis pas avant 30 jours.
        assert!(!support_due(50, jour, jour + 7, jour + 36));
        assert!(support_due(50, jour, jour + 7, jour + 37));
        // Date de première utilisation inconnue : jamais.
        assert!(!support_due(50, 0, 0, jour + 100));
    }
}
