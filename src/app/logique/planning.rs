//! Page « Planning » : lives prévus cette semaine par les chaînes de l'utilisateur (favoris puis suivies).
use crate::app::*;
use crate::i18n::tr;

/// Âge au-delà duquel le planning est redemandé.
const RECHARGE: Duration = Duration::from_secs(600);
/// Après un échec.
const REPRISE: Duration = Duration::from_secs(10);

/// Jours de la semaine, du lundi au dimanche.
const JOURS: [&str; 7] = [
    "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
];

/// Jour d'un live par rapport à aujourd'hui (0 = aujourd'hui), jour de la semaine (0 = lundi) et « HH:MM », en
/// heure locale. `decalage` : celui de l'heure locale sur l'heure UTC à une date, l'heure d'été peut changer dans la semaine.
pub(in crate::app) fn quand(
    debut: u64,
    maintenant: u64,
    decalage: impl Fn(u64) -> i64,
) -> (i64, usize, String) {
    let local = |t: u64| i64::try_from(t).unwrap_or(0) + decalage(t);
    let (l, n) = (local(debut), local(maintenant));
    let jour = l.div_euclid(86_400);
    let s = l.rem_euclid(86_400);
    // Le 1er janvier 1970 était un jeudi (3 à partir du lundi).
    let semaine = usize::try_from((jour + 3).rem_euclid(7)).unwrap_or(0);
    (
        jour - n.div_euclid(86_400),
        semaine,
        format!("{:02}:{:02}", s / 3600, s % 3600 / 60),
    )
}

/// Nom d'un jour : « Aujourd'hui », « Demain », puis le jour de la semaine.
pub(in crate::app) fn nom_jour(ecart: i64, semaine: usize) -> &'static str {
    match ecart {
        0 => tr("Aujourd'hui"),
        1 => tr("Demain"),
        _ => tr(JOURS.get(semaine).copied().unwrap_or("Lundi")),
    }
}

const JOURS_COURTS: [&str; 7] = ["Lun.", "Mar.", "Mer.", "Jeu.", "Ven.", "Sam.", "Dim."];

const MOIS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

/// Un jour du planning et ses lives, dans l'ordre.
pub(in crate::app) struct Jour {
    /// 0 : aujourd'hui.
    pub(in crate::app) ecart: i64,
    /// « Aujourd'hui », « Jeudi ».
    pub(in crate::app) nom: &'static str,
    /// « Mardi 22 décembre » pour aujourd'hui et demain, « 24 décembre » pour les autres.
    pub(in crate::app) date: String,
    /// « Aujourd'hui », « Jeu. 24 ».
    pub(in crate::app) court: String,
    /// Heure, et rang dans la liste reçue.
    pub(in crate::app) lives: Vec<(String, usize)>,
}

/// Lives à venir, jour par jour (les jours sans live sont absents). `liste` : triée par heure.
pub(in crate::app) fn par_jour(
    liste: &[crate::twitch::Prevu],
    maintenant: u64,
    decalage: impl Fn(u64) -> i64,
) -> Vec<Jour> {
    let mut jours: Vec<Jour> = Vec::new();
    for (i, p) in liste.iter().enumerate() {
        let (ecart, semaine, heure) = quand(p.debut, maintenant, &decalage);
        // Une semaine au plus : le même jour de la semaine prochaine n'est pas montré.
        if p.debut < maintenant || !(0..7).contains(&ecart) {
            continue;
        }
        match jours.last_mut().filter(|j| j.ecart == ecart) {
            Some(j) => j.lives.push((heure, i)),
            None => {
                let (date, court) = dates(p.debut, decalage(p.debut), ecart, semaine);
                jours.push(Jour {
                    ecart,
                    nom: nom_jour(ecart, semaine),
                    date,
                    court,
                    lives: vec![(heure, i)],
                });
            }
        }
    }
    jours
}

/// Date à côté du nom du jour, et nom court du jour, dans l'ordre de la langue.
fn dates(debut: u64, decalage: i64, ecart: i64, semaine: usize) -> (String, String) {
    let local = i64::try_from(debut).unwrap_or(0) + decalage;
    let (_, mois, jour) =
        commun::civil_from_days(u32::try_from(local.div_euclid(86_400)).unwrap_or(0));
    let mois = MOIS.get(mois as usize - 1).copied().unwrap_or("janvier");
    let ecrire = |modele: &'static str, jours: [&'static str; 7]| {
        tr(modele)
            .replace("{semaine}", tr(jours.get(semaine).copied().unwrap_or("")))
            .replace("{jour}", &jour.to_string())
            .replace("{mois}", tr(mois))
    };
    if ecart < 2 {
        let date = ecrire("{semaine} {jour} {mois}", JOURS);
        (date, nom_jour(ecart, semaine).to_owned())
    } else {
        let court = ecrire("{semaine} {jour}", JOURS_COURTS);
        (ecrire("{jour} {mois}", JOURS), court)
    }
}

/// « Prochain live dans 1 h 40 min », à la minute du dessus ; « Prochain live » au-delà d'un jour (sa date est écrite à côté).
pub(in crate::app) fn prochain(debut: u64, maintenant: u64) -> String {
    let dans = debut.saturating_sub(maintenant).div_ceil(60) * 60;
    if dans >= 86_400 {
        return tr("Prochain live").to_owned();
    }
    let d = crate::twitch::format_duration(dans.max(60));
    tr("Prochain live dans {durée}").replace("{durée}", &d)
}

impl VelkaApp {
    /// Demande le planning en arrière-plan : au plus toutes les 10 min, peu après un échec, ou tout de suite après « Réessayer ».
    pub(in crate::app) fn demander_planning(
        &mut self,
        ctx: &egui::Context,
        chaines: &[String],
        forcer: bool,
    ) {
        let memes = chaines.len() == self.planning_de.len()
            && chaines
                .iter()
                .all(|c| self.planning_de.binary_search(c).is_ok());
        if forcer {
            self.planning = None;
        }
        if chaines.is_empty() || self.planning_en_cours {
            return;
        }
        let delai = if self.planning_echec {
            REPRISE
        } else {
            RECHARGE
        };
        let age = self.planning_at.map(|t| t.elapsed());
        if let Some(age) = age.filter(|a| !forcer && memes && *a < delai) {
            ctx.request_repaint_after(delai - age);
            return;
        }
        self.planning_en_cours = true;
        self.planning_de = chaines.to_vec();
        self.planning_de.sort();
        self.planning_at = Some(Instant::now());
        let (tx, ctx, chaines) = (self.tx.clone(), ctx.clone(), chaines.to_vec());
        crate::fils::lancer(move || {
            let _ = tx.send(Msg::Planning(crate::twitch::fetch_planning(&chaines)));
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lives_ranges_par_jour() {
        let t = |s: &str| crate::twitch::parse_rfc3339(s).unwrap();
        let prevu = |s: &str| crate::twitch::Prevu {
            login: "pinceau_vif".into(),
            debut: t(s),
            titre: String::new(),
            categorie: String::new(),
        };
        let maintenant = t("2026-12-22T18:00:00Z"); // mardi
        let liste = [
            prevu("2026-12-22T17:00:00Z"), // déjà commencé
            prevu("2026-12-22T18:30:00Z"),
            prevu("2026-12-22T23:30:00Z"), // demain à Paris
            prevu("2026-12-24T16:00:00Z"),
            prevu("2027-01-02T16:00:00Z"), // plus d'une semaine
        ];
        let j = par_jour(&liste, maintenant, |_| 3600);
        let vus: Vec<_> = j
            .iter()
            .map(|j| (j.nom, j.date.as_str(), j.court.as_str(), j.lives.len()))
            .collect();
        assert_eq!(
            vus,
            [
                ("Aujourd'hui", "Mardi 22 décembre", "Aujourd'hui", 1),
                ("Demain", "Mercredi 23 décembre", "Demain", 1),
                ("Jeudi", "24 décembre", "Jeu. 24", 1),
            ]
        );
        assert_eq!(j[1].lives, [("00:30".to_owned(), 2)]);
    }

    /// Paris passe à l'heure d'hiver le dimanche 25 octobre 2026 à 1 h UTC : les lives d'après gardent leur heure.
    #[test]
    fn changement_d_heure_dans_la_semaine() {
        let t = |s: &str| crate::twitch::parse_rfc3339(s).unwrap();
        let hiver = t("2026-10-25T01:00:00Z");
        let paris = |d: u64| if d < hiver { 7200 } else { 3600 };
        let maintenant = t("2026-10-23T10:00:00Z"); // vendredi
        let vu = |s: &str| quand(t(s), maintenant, paris);
        assert_eq!(vu("2026-10-24T18:00:00Z"), (1, 5, "20:00".to_owned()));
        assert_eq!(vu("2026-10-25T19:00:00Z"), (2, 6, "20:00".to_owned()));
        // 23 h 30 le lundi : avec l'heure d'été, il passait au mardi.
        assert_eq!(vu("2026-10-26T22:30:00Z"), (3, 0, "23:30".to_owned()));
        let liste = [crate::twitch::Prevu {
            login: "pinceau_vif".into(),
            debut: t("2026-10-26T22:30:00Z"),
            titre: String::new(),
            categorie: String::new(),
        }];
        let j = par_jour(&liste, maintenant, paris);
        assert_eq!((j[0].nom, j[0].date.as_str()), ("Lundi", "26 octobre"));
    }

    #[test]
    fn compte_a_rebours() {
        assert_eq!(prochain(6_000, 0), "Prochain live dans 1 h 40 min");
        assert_eq!(prochain(5_941, 0), "Prochain live dans 1 h 40 min");
        assert_eq!(prochain(10, 0), "Prochain live dans 1 min");
        assert_eq!(prochain(200_000, 0), "Prochain live");
    }

    #[test]
    fn jour_et_heure_locale() {
        let maintenant = crate::twitch::parse_rfc3339("2026-12-20T10:00:00Z").unwrap(); // dimanche
        let t = |s: &str| crate::twitch::parse_rfc3339(s).unwrap();
        // Paris en hiver : UTC+1.
        assert_eq!(
            quand(t("2026-12-20T19:00:00Z"), maintenant, |_| 3600),
            (0, 6, "20:00".to_string())
        );
        // 23 h 30 UTC = 0 h 30 le lendemain à Paris (lundi).
        assert_eq!(
            quand(t("2026-12-20T23:30:00Z"), maintenant, |_| 3600),
            (1, 0, "00:30".to_string())
        );
        // New York (UTC-5) : 3 h UTC le 21 = 22 h le 20, encore aujourd'hui.
        assert_eq!(
            quand(t("2026-12-21T03:00:00Z"), maintenant, |_| -5 * 3600),
            (0, 6, "22:00".to_string())
        );
        assert_eq!(
            quand(t("2026-12-26T13:00:00Z"), maintenant, |_| 0),
            (6, 5, "13:00".to_string())
        );
    }
}
