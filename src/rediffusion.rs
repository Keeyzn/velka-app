//! Un live qui repasse un ancien live. Twitch ne le signale pas (`type` vaut « live » pour tous, vérifié le 27/12/2026) : seuls le titre
//! et les étiquettes le disent. Beaucoup de vrais directs portent l'étiquette « Rediffusion » par erreur : seule, elle ne suffit pas.

/// Mots qui, dans un titre, le disent à eux seuls.
const MOTS: [&str; 10] = [
    "rerun",
    "reruns",
    "re-run",
    "re-runs",
    "rediffusion",
    "rediff",
    "wiederholung",
    "powtórka",
    "再放送",
    "재방송",
];
/// Avant le mot (à trois mots près), ils disent le contraire.
const NEGATIONS: [&str; 10] = [
    "no", "not", "pas", "non", "aucune", "sans", "without", "kein", "keine", "nie",
];
/// Après le mot, ils parlent d'une rediffusion à voir ailleurs ou plus tard.
const AILLEURS: [&str; 12] = [
    "sur",
    "on",
    "auf",
    "dispo",
    "disponible",
    "available",
    "demain",
    "tomorrow",
    "à",
    "at",
    "après",
    "after",
];
/// Étiquettes : les mêmes, sans signe ni majuscule.
const ETIQUETTES: [&str; 10] = [
    "rerun",
    "reruns",
    "rediffusion",
    "rediffusions",
    "rediff",
    "wiederholung",
    "wiederholen",
    "powtórka",
    "再放送",
    "재방송",
];
const VOD: [&str; 6] = ["vod", "vods", "vods/yt", "replay", "replays", "archives"];
/// Fin du nom d'une chaîne qui repasse les lives d'une autre.
const CHAINES: [&str; 7] = ["247", "24_7", "24h", "alwayson", "rerun", "reruns", "vods"];

/// Clairement une rediffusion, d'après le titre, les étiquettes et le nom de la chaîne.
pub fn est_rediffusion(login: &str, titre: &str, etiquettes: &[String]) -> bool {
    let titre = titre.to_lowercase();
    // « !rerun » est une commande du chat, pas une information.
    let mots: Vec<&str> = titre
        .split_whitespace()
        .filter(|m| {
            !m.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '!')
                .starts_with('!')
        })
        .map(|m| m.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|m| !m.is_empty())
        .collect();
    let ailleurs = |i: usize| mots.get(i + 1).is_some_and(|m| AILLEURS.contains(m));
    let dit = |(i, m): (usize, &&str)| {
        MOTS.contains(m)
            && !ailleurs(i)
            && !mots
                .iter()
                .take(i)
                .rev()
                .take(3)
                .any(|m| NEGATIONS.contains(m))
    };
    if mots.iter().enumerate().any(dit) {
        return true;
    }
    let en_continu = mots.contains(&"24/7");
    let vod = mots
        .iter()
        .enumerate()
        .any(|(i, m)| VOD.contains(m) && !ailleurs(i));
    if en_continu && vod {
        return true;
    }
    let etiquette = etiquettes.iter().any(|e| {
        let e: String = e
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect();
        ETIQUETTES.contains(&e.as_str())
    });
    etiquette
        && (en_continu
            || vod
            || mots.iter().any(|m| est_une_date(m))
            || CHAINES.iter().any(|f| login.ends_with(f)))
}

/// Un message épinglé dit que le live en cours est une rediffusion : « C'est une rediffusion », « Rediffusion du live de mardi »,
/// « You're watching a rerun ». Une seule phrase doit le dire, au présent ; une rediffusion à venir, passée ou à voir ailleurs ne compte pas.
pub fn le_message_le_dit(texte: &str) -> bool {
    const MOTS: [&str; 7] = [
        "rediffusion",
        "rediff",
        "redif",
        "rerun",
        "re-run",
        "wiederholung",
        "repetición",
    ];
    /// Juste avant (à trois mots près) : c'est bien de ce live qu'on parle.
    const PRESENT: [&str; 16] = [
        "est",
        "c'est",
        "cest",
        "en",
        "this",
        "is",
        "it's",
        "its",
        "watching",
        "regardez",
        "regardes",
        "ist",
        "es",
        "actuellement",
        "currently",
        "aktuell",
    ];
    /// Dans la même phrase : un autre moment, un autre endroit, ou une condition.
    const AUTREMENT: [&str; 48] = [
        "demain",
        "tomorrow",
        "morgen",
        "mañana",
        "bientôt",
        "soon",
        "prochaine",
        "prochain",
        "next",
        "sera",
        "seront",
        "will",
        "wird",
        "était",
        "was",
        "sur",
        "on",
        "auf",
        "youtube",
        "yt",
        "tiktok",
        "kick",
        "discord",
        "dispo",
        "disponible",
        "disponibles",
        "available",
        "si",
        "if",
        "wenn",
        "quand",
        "when",
        "après",
        "after",
        "avant",
        "before",
        "sans",
        "without",
        "aucune",
        "vote",
        "votez",
        "tonight",
        "commande",
        "voir",
        "watch",
        "retrouvez",
        "retrouver",
        "lien",
    ];
    let texte = texte.to_lowercase().replace('\u{2019}', "'");
    let mut phrases: Vec<Vec<&str>> = vec![Vec::new()];
    let mut question = Vec::new();
    for brut in texte.split_whitespace() {
        let lien = brut.contains("://") || brut.contains("www.");
        let commande = brut.starts_with('!') && brut.len() > 1;
        let mot = brut.trim_matches(|c: char| !c.is_alphanumeric());
        if let Some(p) = phrases.last_mut() {
            if lien || commande {
                p.push("lien");
            } else if !mot.is_empty() {
                p.push(mot);
            }
        }
        // Une ponctuation, un tiret ou un symbole seul ouvre une autre phrase ; « : » annonce la suite de la même.
        let fin = !lien
            && (mot.is_empty() && brut != ":"
                || brut.ends_with([',', '.', '!', '?', ';', '|', ')', ']']));
        if fin {
            question.push(brut.ends_with('?'));
            phrases.push(Vec::new());
        }
    }
    question.push(false);
    phrases.iter().zip(question).any(|(p, question)| {
        let avant = |i: usize| p.iter().take(i).rev().take(3);
        let nie = |m: &&str| NEGATIONS.contains(m) || m.ends_with("n't");
        let ici = |i: usize| i == 0 || avant(i).any(|m| PRESENT.contains(m));
        let ce_soir = p.windows(2).any(|d| d == ["ce", "soir"]);
        let heure = |m: &&str| {
            m.split_once('h')
                .is_some_and(|(h, _)| h.parse::<u8>().is_ok())
        };
        // « This is a VOD channel », « their 24/7 VOD channel » : la chaîne entière ne passe que des rediffusions.
        let chaine = |i: usize, m: &str| {
            matches!(m, "vod" | "vods") && p.get(i + 1) == Some(&"channel") && {
                let mut avant = p.iter().take(i).rev().take(4);
                avant.any(|m| PRESENT.contains(m))
            }
        };
        !question
            && !ce_soir
            && !p
                .iter()
                .any(|m| AUTREMENT.contains(m) || heure(m) || nie(m))
            && p.iter()
                .enumerate()
                .any(|(i, m)| MOTS.contains(m) && ici(i) || chaine(i, m))
    })
}

/// « 05/01/2026 », « 25-05-2025 », « 08.12.2026 » : le jour du live d'origine.
fn est_une_date(m: &str) -> bool {
    let mut parties = m.split(['/', '-', '.']);
    let mut nombre = |tailles: std::ops::RangeInclusive<usize>| {
        parties
            .next()
            .is_some_and(|p| tailles.contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
    };
    nombre(1..=2) && nombre(1..=2) && nombre(4..=4) && parties.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn est(login: &str, titre: &str, etiquettes: &[&str]) -> bool {
        let e: Vec<String> = etiquettes.iter().map(|e| (*e).to_owned()).collect();
        est_rediffusion(login, titre, &e)
    }

    #[test]
    fn clairement_une_rediffusion() {
        for (login, titre, etiquettes) in [
            ("a", "VOD ReRuns", &[][..]),
            ("a", "↪ Rerun - Finale du marathon", &[]),
            ("a", "Live du 20/02/2026 • Les archives [Rediffusion]", &[]),
            ("a", "🔁 24/7 RE-RUN | jeux calmes", &[]),
            ("a", "24/7 @lune VODS/YT | aventures", &[]),
            ("a", "[24/7 VOD] | bonsoir", &[]),
            ("lune_247", "Soirée du lundi", &["Rediffusion"]),
            ("lune24h", "Un vrai défi #03", &["Français", "ReRun"]),
            ("a", "Soirée jeux · 05/01/2026", &["Rediffusion"]),
            ("a", "Le meilleur de lune 24/7", &["Rerun"]),
        ] {
            assert!(est(login, titre, etiquettes), "{titre}");
        }
    }

    /// Titres de vrais directs, relevés le 27/12/2026 (noms changés) : l'étiquette seule, une commande, une négation.
    #[test]
    fn pas_de_fausse_alerte() {
        for (login, titre, etiquettes) in [
            (
                "a",
                "ranked console | !youtube !tiktok",
                &["Rediffusion"][..],
            ),
            (
                "a",
                "Viens voter pour tes chansons !discord",
                &["Rediffusion"],
            ),
            ("a", "MARATHON 24H !discord !rediff !prog", &["24h"]),
            ("a", "Vote pour la suite (!rerun)", &[]),
            ("a", "Ce n'est PAS une rediffusion", &[]),
            ("a", "NO RERUN, live for real", &[]),
            ("a", "Rediffusion sur YouTube demain", &[]),
            ("a", "Soirée jeux, VOD sur YouTube", &["Rediffusion"]),
            ("a", "24/7 lofi pour travailler", &["24h", "247"]),
            ("a", "LIVE !247 !vod !insta", &[]),
            ("lune_247", "On joue ensemble", &["247"]),
            ("a", "", &[]),
        ] {
            assert!(!est(login, titre, etiquettes), "{titre}");
        }
    }

    #[test]
    fn message_epingle_qui_le_dit() {
        for t in [
            "C’est une rediffusion en live",
            "C'est une rediff !",
            "⚠️ REDIFFUSION ⚠️",
            "Rediffusion du live de mardi, retour en direct demain à 21 h !",
            "Rediffusion du live d'hier soir",
            "Bonsoir ! Le live est en rediffusion, je reviens lundi.",
            "Pas de live ce soir, ceci est une redif",
            "This is a RERUN | Live again tomorrow",
            "You're watching a rerun, follow on https://exemple.test",
            "@lune is offline right now, so you're watching their 24/7 VOD channel. Follow them at https://exemple.test",
            "THIS IS A VOD CHANNEL, MAIN STREAM: https://exemple.test",
            "Das ist eine Wiederholung",
        ] {
            assert!(le_message_le_dit(t), "{t}");
        }
    }

    /// Une rediffusion dont on parle, mais pas celle qu'on regarde.
    #[test]
    fn message_epingle_qui_parle_d_autre_chose() {
        for t in [
            "",
            "Rediffusion demain",
            "Rediffusion demain à 18h",
            "Rediffusion ce soir",
            "Rediffusion à 18h30",
            "Ce n'est pas une rediffusion",
            "C'est pas une rediff, on est en direct",
            "This is not a rerun",
            "This isn't a rerun!",
            "Les rediffusions sont sur YouTube",
            "La rediffusion est sur YouTube",
            "La rediffusion du live de mardi : https://exemple.test",
            "Rediffusion : https://exemple.test",
            "Rediffusion disponible sur la chaîne YouTube",
            "Rediffusions disponibles sur https://exemple.test",
            "Le live sera en rediffusion",
            "C'est une rediffusion ?",
            "Si c'est une rediffusion, le chat est fermé",
            "VOTE for the next VOD! → https://exemple.test",
            "Can vote for the next thing we ReRun on the !rerun streams!",
            "My VOD channel: https://exemple.test",
            "YouTube : lune VOD | TikTok : lune",
            "Règlement, preuves de VOD et lives des participants sur le site",
        ] {
            assert!(!le_message_le_dit(t), "{t}");
        }
    }

    #[test]
    fn dates() {
        assert!(est_une_date("5/1/2026") && est_une_date("25-05-2025"));
        assert!(!est_une_date("24/7") && !est_une_date("1.0") && !est_une_date("2026"));
        assert!(!est_une_date("1/2/2026/4") && !est_une_date("a/b/2026"));
    }
}
