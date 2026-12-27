//! Normalisation du nom de chaîne Twitch.

/// Normalise une saisie (`xqc`, `@xqc`, `#xqc`, URL Twitch) en login valide.
/// Renvoie `None` si le résultat ne respecte pas `^[a-z0-9_]{1,25}$`.
pub fn normalize(input: &str) -> Option<String> {
    let mut s = input.trim().to_lowercase();
    for prefix in ["https://", "http://", "www.", "m."] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.to_string();
        }
    }
    if let Some(rest) = s.strip_prefix("twitch.tv/") {
        s = rest.split(['/', '?', '#']).next().unwrap_or("").to_string();
    }
    let s = s.trim_start_matches(['@', '#']).to_string();
    let valid = !s.is_empty()
        && s.len() <= 25
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    valid.then_some(s)
}

/// Formate un nombre de spectateurs, en court et dans la langue courante : 950 → « 950 », 1234 → « 1,2 k ».
pub fn format_viewers(n: u64) -> String {
    format_viewers_in(n, crate::i18n::current())
}

/// Même chose dans une langue précise : « 1,2 k » en français, « 1.2K » en anglais, « 1.8万 » (dix-milliers) en chinois.
/// Arrondi vers le bas : 9 999 ne devient pas « 10,0 k », ni 999 950 « 1000,0 k ».
pub fn format_viewers_in(n: u64, langue: &crate::i18n::Language) -> String {
    let unites = crate::i18n::unites_courtes(langue.code);
    let Some((valeur, nom)) = unites.iter().find(|(v, _)| n >= *v) else {
        return n.to_string();
    };
    let virgule = if langue.comma { ',' } else { '.' };
    let dixieme = n % valeur / (valeur / 10);
    format!("{}{virgule}{dixieme}{nom}", n / valeur)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formes_valides() {
        for s in [
            "xqc",
            "@xqc",
            "#XQC",
            " xqc ",
            "https://www.twitch.tv/xqc",
            "twitch.tv/xqc/videos",
            "https://twitch.tv/xqc?a=1",
        ] {
            assert_eq!(normalize(s).as_deref(), Some("xqc"), "{s}");
        }
    }

    #[test]
    fn formes_invalides() {
        let long = "a".repeat(26);
        for s in ["", "   ", "@", "a b", "é", "a-b", long.as_str()] {
            assert_eq!(normalize(s), None, "{s}");
        }
        assert!(normalize(&"a".repeat(25)).is_some());
    }

    #[test]
    fn spectateurs() {
        assert_eq!(format_viewers(0), "0");
        assert_eq!(format_viewers(999), "999");
        assert_eq!(format_viewers(1234), "1,2\u{a0}k");
        assert_eq!(format_viewers(25_000), "25,0\u{a0}k");
        assert_eq!(format_viewers(1_500_000), "1,5\u{a0}M");
        // Vers le bas, comme le nombre entier écrit ailleurs.
        assert_eq!(format_viewers(9_999), "9,9\u{a0}k");
        assert_eq!(format_viewers(999_950), "999,9\u{a0}k");
        assert_eq!(format_viewers(1_999_999), "1,9\u{a0}M");
        let dans = |n, code| {
            let l = crate::i18n::LANGUAGES.iter().find(|l| l.code == code);
            format_viewers_in(n, l.unwrap())
        };
        assert_eq!(dans(1234, "en"), "1.2K");
        assert_eq!(dans(18_432, "ru"), "18,4К");
        assert_eq!(dans(1_500_000, "es"), "1,5\u{a0}M");
        // Chinois, japonais et coréen comptent par dix-milliers.
        assert_eq!(
            (dans(9_871, "ja"), dans(18_432, "zh-CN"), dans(18_432, "ko")),
            ("9871".into(), "1.8万".into(), "1.8만".into())
        );
    }
}
