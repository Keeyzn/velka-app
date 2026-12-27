//! Page « VOD » : chaînes (favoris puis suivies), anciens lives ou clips de la chaîne choisie.
use crate::app::*;
use crate::i18n::tr;

/// Pause de frappe avant de proposer la chaîne tapée (photo et VOD demandées seulement ensuite).
pub(in crate::app) const RECHERCHE_PAUSE: Duration = Duration::from_millis(250);
/// Âge au-delà duquel la liste des VOD ou des clips d'une chaîne est redemandée.
const RECHARGE: Duration = Duration::from_secs(600);
/// Après un échec.
const REPRISE: Duration = Duration::from_secs(10);
/// « Cette semaine », puis « Avant ».
const SEMAINE: u64 = 7 * 86_400;

/// Chaînes de la page : favoris puis chaînes suivies, sans doublon (casse ignorée).
pub(in crate::app) fn chaines_vod(favoris: &[String], suivies: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in favoris.iter().chain(suivies) {
        if !out.iter().any(|x| x.eq_ignore_ascii_case(l)) {
            out.push(l.clone());
        }
    }
    out
}

/// Chaînes affichées pour une recherche : celles dont le nom ressemble au texte (`proximite`), puis la chaîne
/// tapée elle-même si c'est un nom Twitch valide absent de la liste (pour voir les VOD de n'importe quelle chaîne).
/// `avec_tapee` faux pendant la frappe : pas de photo ni de VOD demandées pour « z », « ze », « zer »…
pub(in crate::app) fn filtrer_chaines(
    chaines: &[String],
    recherche: &str,
    avec_tapee: bool,
) -> Vec<String> {
    if recherche.trim().is_empty() {
        return chaines.to_vec();
    }
    let mut out = crate::proximite::trouver(recherche, chaines.iter().cloned());
    if let Some(l) = crate::login::normalize(recherche).filter(|_| avec_tapee) {
        if !out.iter().any(|x| x.eq_ignore_ascii_case(&l)) {
            out.push(l);
        }
    }
    out
}

/// Date d'une VOD, relative à `maintenant` (secondes depuis 1970) : « Aujourd'hui », « Hier », « Il y a 3 jours ».
pub(in crate::app) fn date_vod(debut: u64, maintenant: u64) -> String {
    match maintenant.saturating_sub(debut) / 86_400 {
        0 => tr("Aujourd'hui").to_string(),
        1 => tr("Hier").to_string(),
        n => tr("Il y a {n} jours").replace("{n}", &n.to_string()),
    }
}

/// Vidéos de la semaine, en tête de `liste` (de la plus récente à la plus ancienne).
pub(in crate::app) fn de_la_semaine(liste: &[twitch::Vod], maintenant: u64) -> usize {
    liste
        .iter()
        .take_while(|v| maintenant.saturating_sub(v.created_at) < SEMAINE)
        .count()
}

/// Durée d'une VOD au format du lecteur : « 3:09:15 », « 4:05 ».
pub(in crate::app) fn format_position(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    let (h, m, s) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

impl VelkaApp {
    /// Demande les VOD (ou les clips) d'une chaîne en arrière-plan (une seule demande à la fois par chaîne et onglet).
    /// Une liste déjà affichée le reste pendant son rechargement.
    pub(in crate::app) fn demander_vods(&mut self, ctx: &egui::Context, login: &str, clips: bool) {
        let cle = (login.to_string(), clips);
        self.vods_at.insert(cle.clone(), Instant::now());
        self.vods.entry(cle).or_insert(None);
        self.lancer_vods(ctx, login, clips);
    }

    /// À chaque image de la page, pour la chaîne affichée : la liste est demandée au premier besoin, puis au plus toutes
    /// les `RECHARGE`, ou peu après un échec.
    pub(in crate::app) fn vods_a_jour(&mut self, ctx: &egui::Context, login: &str, clips: bool) {
        let cle = (login.to_string(), clips);
        let echec = matches!(self.vods.get(&cle), Some(Some(None)));
        let delai = if echec { REPRISE } else { RECHARGE };
        match self.vods_at.get(&cle).map(|t| t.elapsed()) {
            Some(age) if age < delai => ctx.request_repaint_after(delai - age),
            _ => self.demander_vods(ctx, login, clips),
        }
    }

    /// Autre période des clips : toutes les listes de clips sont à redemander ; les anciennes restent dans
    /// `clips_perimes`, à montrer atténuées en attendant.
    pub(in crate::app) fn changer_periode_clips(&mut self, periode: usize) {
        self.vod_periode = periode.min(twitch::PERIODES_CLIPS.len() - 1);
        self.clips_perimes = self
            .vods
            .iter()
            .filter_map(|((l, c), v)| match v {
                Some(Some(liste)) if *c && !liste.is_empty() => Some((l.clone(), liste.clone())),
                _ => None,
            })
            .collect();
        self.vods.retain(|(_, c), _| !*c);
        self.vods_at.retain(|(_, c), _| !*c);
    }

    fn lancer_vods(&mut self, ctx: &egui::Context, login: &str, clips: bool) {
        let (tx, ctx, login, periode) = (
            self.tx.clone(),
            ctx.clone(),
            login.to_string(),
            self.vod_periode,
        );
        crate::fils::lancer(move || {
            let r = if clips {
                crate::twitch::fetch_clips(&login, periode)
            } else {
                crate::twitch::fetch_videos(&login)
            };
            let _ = tx.send(Msg::Vods(login, clips, periode, r));
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaines_de_la_page_vod() {
        let f = vec!["kameto".to_string(), "xqc".to_string()];
        let s = vec!["XQC".to_string(), "gotaga".to_string()];
        assert_eq!(chaines_vod(&f, &s), ["kameto", "xqc", "gotaga"]);
        assert!(chaines_vod(&[], &[]).is_empty());
    }

    #[test]
    fn recherche_de_chaines() {
        let c = vec!["kameto".to_string(), "xqc".to_string()];
        assert_eq!(filtrer_chaines(&c, "", true), ["kameto", "xqc"]);
        assert_eq!(filtrer_chaines(&c, "KAM", true), ["kameto", "kam"]);
        assert_eq!(filtrer_chaines(&c, "xqc", true), ["xqc"]);
        assert_eq!(filtrer_chaines(&c, "twitch.tv/Gotaga", true), ["gotaga"]);
        assert!(filtrer_chaines(&c, "é?", true).is_empty());
        let l = vec!["okam".to_string(), "kameto".to_string()];
        assert_eq!(filtrer_chaines(&l, "kam", false), ["kameto", "okam"]);
        // Pendant la frappe : seulement les chaînes de la liste.
        assert_eq!(filtrer_chaines(&c, "KAM", false), ["kameto"]);
        assert!(filtrer_chaines(&c, "gotaga", false).is_empty());
    }

    #[test]
    fn semaine_puis_avant() {
        let j = 86_400;
        let v = |age: u64| twitch::Vod {
            id: age.to_string(),
            title: String::new(),
            length_secs: 0,
            created_at: 100 * j - age,
            thumb_url: String::new(),
            subs_only: false,
            clip: false,
            sorte: 0,
        };
        let liste = [v(10), v(6 * j), v(7 * j), v(30 * j)];
        assert_eq!(de_la_semaine(&liste, 100 * j), 2);
        assert_eq!(de_la_semaine(&[], 100 * j), 0);
    }

    #[test]
    fn dates_et_positions() {
        let j = 86_400;
        assert_eq!(date_vod(10 * j, 10 * j + 3600), "Aujourd'hui");
        assert_eq!(date_vod(10 * j, 11 * j + 5), "Hier");
        assert_eq!(date_vod(10 * j, 13 * j), "Il y a 3 jours");
        assert_eq!(date_vod(20 * j, 10 * j), "Aujourd'hui");
        assert_eq!(format_position(3725.4), "1:02:05");
        assert_eq!(format_position(59.0), "0:59");
        assert_eq!(format_position(-3.0), "0:00");
    }
}
