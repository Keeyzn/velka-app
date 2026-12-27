//! Analyse des lignes IRC Twitch (fonctions pures, testées).
#![cfg_attr(not(test), deny(clippy::indexing_slicing))] // données reçues du réseau, aucune indexation qui panique
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct IrcMessage {
    pub tags: HashMap<String, String>,
    pub prefix: Option<String>,
    pub command: String,
    pub params: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Segment {
    Text(String),
    Emote { id: String, name: String },
    Link(String),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChatMessage {
    /// Identifiant Twitch du message (tag `id`), pour y répondre ; vide pour nos propres messages.
    pub id: String,
    pub user: String,
    /// Pseudo de connexion en minuscules (préfixe IRC) : retrouve les messages d'un compte exclu (`CLEARCHAT`).
    pub login: String,
    /// Supprimé par la modération (`CLEARMSG`, `CLEARCHAT`) : gardé, affiché en rouge.
    pub supprime: bool,
    /// Annonce de Twitch (`USERNOTICE` : abonnement, raid, annonce d'un modérateur), au-dessus du message éventuel.
    pub annonce: Option<String>,
    /// Ligne d'information de l'application (message refusé…) : ni pseudo ni « : ».
    pub systeme: bool,
    /// Notre message, refusé par Twitch (`NOTICE`) : personne d'autre ne l'a vu.
    pub refuse: bool,
    /// Couleur Twitch `(r, g, b)` ; `None` si l'utilisateur n'en a pas choisi.
    pub color: Option<(u8, u8, u8)>,
    pub segments: Vec<Segment>,
    pub is_action: bool,
    pub is_reply: bool,
    pub is_mention: bool,
    /// Contient un des mots surlignés (réglage « Mots surlignés »).
    pub highlight: bool,
    /// Heure locale d'arrivée « HH:MM » (horodatage).
    pub time: String,
    /// Badges Twitch du message (`set/version`, dans l'ordre d'affichage).
    pub badges: Vec<String>,
}

/// Comptes de bots courants, masqués avec l'option « Masquer les bots ».
const BOTS: [&str; 12] = [
    "nightbot",
    "streamelements",
    "streamlabs",
    "moobot",
    "fossabot",
    "wizebot",
    "soundalerts",
    "commanderroot",
    "streamlabsbot",
    "sery_bot",
    "lurxx",
    "pretzelrocks",
];

pub fn is_bot(user: &str) -> bool {
    let u = user.to_lowercase();
    BOTS.contains(&u.as_str())
}

/// Virgule tapée par l'utilisateur : la nôtre, ou celles des claviers chinois et japonais.
fn virgule(c: char) -> bool {
    matches!(c, ',' | '，' | '、' | '､')
}

/// Ce compte est-il dans la liste des pseudos ignorés (séparés par des virgules, sans tenir compte de la casse ni d'un
/// « @ » devant) ?
pub fn est_ignore(liste: &str, login: &str) -> bool {
    !login.is_empty()
        && liste
            .split(virgule)
            .map(|p| p.trim().trim_start_matches('@'))
            .any(|p| p.eq_ignore_ascii_case(login))
}

/// Ajoute un pseudo à la liste des pseudos ignorés (sans doublon).
pub fn ajouter_ignore(liste: &mut String, login: &str) {
    if est_ignore(liste, login) || login.is_empty() {
        return;
    }
    let l = login.to_lowercase();
    if liste.trim().is_empty() {
        *liste = l;
    } else {
        *liste = format!("{}, {l}", liste.trim().trim_end_matches(virgule));
    }
}

/// Le message contient-il un des mots de la liste (séparés par des virgules, sans tenir compte de la casse) ?
pub fn contains_word(words: &str, m: &ChatMessage) -> bool {
    let list: Vec<String> = words
        .split(virgule)
        .map(|w| w.trim().to_lowercase())
        .filter(|w| !w.is_empty())
        .collect();
    if list.is_empty() {
        return false;
    }
    let text: String = m
        .segments
        .iter()
        .filter_map(|s| match s {
            Segment::Text(t) => Some(t.to_lowercase()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    list.iter().any(|w| text.contains(w.as_str()))
}

/// Décode les échappements des valeurs de tags (`\s`, `\:`, `\\`, `\r`, `\n`).
pub fn unescape_tag(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut it = v.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('s') => out.push(' '),
                Some(':') => out.push(';'),
                Some('r') => out.push('\r'),
                Some('n') => out.push('\n'),
                Some('\\') => out.push('\\'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn parse_line(line: &str) -> Option<IrcMessage> {
    let mut rest = line.trim_end_matches(['\r', '\n']);
    let mut tags = HashMap::new();
    if let Some(r) = rest.strip_prefix('@') {
        let (t, r) = r.split_once(' ')?;
        for pair in t.split(';') {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            tags.insert(k.to_string(), unescape_tag(v));
        }
        rest = r.trim_start();
    }
    let mut prefix = None;
    if let Some(r) = rest.strip_prefix(':') {
        let (p, r) = r.split_once(' ')?;
        prefix = Some(p.to_string());
        rest = r.trim_start();
    }
    let (head, trailing) = match rest.split_once(" :") {
        Some((h, t)) => (h, Some(t)),
        None => (rest, None),
    };
    let mut parts = head.split_whitespace();
    let command = parts.next()?.to_string();
    let mut params: Vec<String> = parts.map(str::to_string).collect();
    if let Some(t) = trailing {
        params.push(t.to_string());
    }
    Some(IrcMessage {
        tags,
        prefix,
        command,
        params,
    })
}

/// Intervalles d'emotes `(id, début, fin)` en indices de caractères, triés par début.
pub fn parse_emote_ranges(tag: &str) -> Vec<(String, usize, usize)> {
    let mut v = Vec::new();
    for entry in tag.split('/').filter(|e| !e.is_empty()) {
        let Some((id, ranges)) = entry.split_once(':') else {
            continue;
        };
        for r in ranges.split(',') {
            if let Some((a, b)) = r.split_once('-') {
                if let (Ok(a), Ok(b)) = (a.parse::<usize>(), b.parse::<usize>()) {
                    if a <= b {
                        v.push((id.to_string(), a, b));
                    }
                }
            }
        }
    }
    v.sort_by_key(|r| r.1);
    v
}

/// Découpe le texte en segments : texte, emotes (par intervalles) et liens.
pub fn build_segments(text: &str, emotes: &[(String, usize, usize)]) -> Vec<Segment> {
    let chars: Vec<char> = text.chars().collect();
    let mut raw: Vec<Segment> = Vec::new();
    let mut pos = 0;
    let push_text = |s: &str, raw: &mut Vec<Segment>| {
        for word in s.split_inclusive(' ') {
            let trimmed = word.trim_end();
            if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                raw.push(Segment::Link(trimmed.to_string()));
                if word.len() > trimmed.len() {
                    raw.push(Segment::Text(" ".into()));
                }
            } else if !word.is_empty() {
                raw.push(Segment::Text(word.to_string()));
            }
        }
    };
    for (id, a, b) in emotes {
        // Intervalle incohérent (hors du texte ou chevauchant le précédent) : ignoré.
        let (Some(before), Some(name)) = (chars.get(pos..*a), chars.get(*a..=*b)) else {
            continue;
        };
        push_text(&before.iter().collect::<String>(), &mut raw);
        raw.push(Segment::Emote {
            id: id.clone(),
            name: name.iter().collect(),
        });
        pos = *b + 1;
    }
    push_text(
        &chars
            .get(pos..)
            .unwrap_or_default()
            .iter()
            .collect::<String>(),
        &mut raw,
    );

    // Fusionne les textes adjacents.
    let mut out: Vec<Segment> = Vec::new();
    for s in raw {
        match (out.last_mut(), s) {
            (Some(Segment::Text(prev)), Segment::Text(t)) => prev.push_str(&t),
            (_, s) => out.push(s),
        }
    }
    out
}

pub fn parse_color(tag: &str) -> Option<(u8, u8, u8)> {
    let h = tag.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some(((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

pub fn is_mention(text: &str, my_login: Option<&str>) -> bool {
    let Some(me) = my_login.filter(|m| !m.is_empty()) else {
        return false;
    };
    let needle = format!("@{}", me.to_lowercase());
    text.to_lowercase().contains(&needle)
}

/// Transforme un `PRIVMSG` en message de chat affichable, ou un `USERNOTICE` (abonnement, raid, annonce) en annonce
/// suivie du message de l'abonné s'il en a écrit un.
pub fn to_chat_message(m: &IrcMessage, my_login: Option<&str>) -> Option<ChatMessage> {
    let annonce = match m.command.as_str() {
        "PRIVMSG" => None,
        // Annonce d'un modérateur (`/announce`) : Twitch laisse `system-msg` vide, on écrit « Annonce ».
        "USERNOTICE" => Some(
            m.tags
                .get("system-msg")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    (m.tags.get("msg-id").map(String::as_str) == Some("announcement"))
                        .then(|| crate::i18n::tr("Annonce").to_string())
                })?,
        ),
        _ => return None,
    };
    let vide = String::new();
    let raw = match (&annonce, m.params.get(1)) {
        (_, Some(r)) => r,
        (Some(_), None) => &vide,
        (None, None) => return None,
    };
    let (text, is_action) = match raw.strip_prefix("\u{1}ACTION ") {
        Some(t) => (t.trim_end_matches('\u{1}'), true),
        None => (raw.as_str(), false),
    };
    let user = m
        .tags
        .get("display-name")
        .filter(|n| !n.is_empty())
        .cloned()
        .or_else(|| {
            m.prefix
                .as_ref()
                .and_then(|p| p.split('!').next().map(str::to_string))
        })?;
    let emotes = m
        .tags
        .get("emotes")
        .map(|e| parse_emote_ranges(e))
        .unwrap_or_default();
    let login = m
        .tags
        .get("login")
        .cloned()
        .or_else(|| {
            m.prefix
                .as_ref()
                .and_then(|p| p.split('!').next().map(str::to_string))
        })
        .unwrap_or_default()
        .to_lowercase();
    Some(ChatMessage {
        id: m.tags.get("id").cloned().unwrap_or_default(),
        user,
        login,
        color: m.tags.get("color").and_then(|c| parse_color(c)),
        segments: build_segments(text, &emotes),
        is_action,
        is_reply: m.tags.contains_key("reply-parent-msg-id"),
        is_mention: is_mention(text, my_login),
        badges: parse_badges(m.tags.get("badges").map_or("", String::as_str)),
        annonce,
        ..Default::default()
    })
}

/// Ce que la modération retire (`CLEARMSG`, `CLEARCHAT`).
#[derive(Debug, Clone, PartialEq)]
pub enum Suppression {
    /// Un message, par son identifiant.
    Message(String),
    /// Tous les messages d'un compte exclu (pseudo de connexion en minuscules).
    Compte(String),
    /// Tout le chat (`/clear`).
    Tout,
}

pub fn to_suppression(m: &IrcMessage) -> Option<Suppression> {
    match m.command.as_str() {
        "CLEARMSG" => m
            .tags
            .get("target-msg-id")
            .filter(|id| !id.is_empty())
            .map(|id| Suppression::Message(id.clone())),
        "CLEARCHAT" => Some(match m.params.get(1).map(|l| l.trim()) {
            Some(l) if !l.is_empty() => Suppression::Compte(l.to_lowercase()),
            _ => Suppression::Tout,
        }),
        _ => None,
    }
}

/// Modes du chat lus dans un `ROOMSTATE` : `None` = inchangé (Twitch n'envoie ensuite que ce qui change).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Modes {
    /// Mode lent : secondes entre deux messages (0 = désactivé).
    pub lent: Option<u32>,
    pub abonnes: Option<bool>,
    pub emotes: Option<bool>,
}

pub fn to_modes(m: &IrcMessage) -> Option<Modes> {
    if m.command != "ROOMSTATE" {
        return None;
    }
    let drapeau = |k: &str| {
        m.tags
            .get(k)
            .and_then(|v| v.trim().parse::<u8>().ok())
            .map(|n| n != 0)
    };
    let modes = Modes {
        lent: m
            .tags
            .get("slow")
            .and_then(|v| v.trim().parse::<u32>().ok()),
        abonnes: drapeau("subs-only"),
        emotes: drapeau("emote-only"),
    };
    (modes != Modes::default()).then_some(modes)
}

/// Raison d'un `NOTICE` qui refuse notre message (tag `msg-id`), ou `None` si ce n'est pas un refus. Twitch donne
/// aussi le délai du mode lent dans son texte (« … talk again in 27 seconds »).
pub fn to_refus(m: &IrcMessage) -> Option<(String, Option<u32>)> {
    if m.command != "NOTICE" {
        return None;
    }
    let id = m.tags.get("msg-id")?;
    let refus = matches!(
        id.as_str(),
        "msg_banned"
            | "msg_bad_characters"
            | "msg_channel_blocked"
            | "msg_channel_suspended"
            | "msg_duplicate"
            | "msg_emoteonly"
            | "msg_followersonly"
            | "msg_followersonly_followed"
            | "msg_followersonly_zero"
            | "msg_r9k"
            | "msg_ratelimit"
            | "msg_rejected"
            | "msg_rejected_mandatory"
            | "msg_requires_verified_phone_number"
            | "msg_slowmode"
            | "msg_subsonly"
            | "msg_suspended"
            | "msg_timedout"
            | "msg_verified_email"
    );
    if !refus {
        return None;
    }
    // Seul le mode lent donne un délai à attendre (les autres textes parlent d'autres durées).
    let secondes = m
        .params
        .last()
        .filter(|_| id == "msg_slowmode")
        .and_then(|t| {
            let mots: Vec<&str> = t.split_whitespace().collect();
            mots.windows(2)
                .find(|w| w.get(1).is_some_and(|s| s.starts_with("second")))
                .and_then(|w| w.first()?.parse::<u32>().ok())
        });
    Some((id.clone(), secondes))
}

/// Tag `badges` (`subscriber/12,premium/1`) : liste `set/version`, au plus 6.
pub fn parse_badges(tag: &str) -> Vec<String> {
    tag.split(',')
        .filter(|b| b.contains('/') && !b.starts_with('/'))
        .take(6)
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    /// Lignes reçues du serveur, abîmées au hasard (coupées, caractères ajoutés ou remplacés, morceaux répétés) ou
    /// entièrement au hasard : jamais de panique, messages de taille bornée par la ligne.
    #[test]
    fn resistance_aux_lignes_abimees() {
        use super::*;
        use crate::testutil::{Alea, TEXTE};
        let modeles = [
            r"@badge-info=subscriber/12;badges=subscriber/12,premium/1;color=#1E90FF;display-name=Jean\sÉ;emotes=25:0-4,12-16/1902:6-10;id=b34ccfc7-4977;reply-parent-msg-id=abc :jean!jean@jean.tmi.twitch.tv PRIVMSG #xqc :Kappa Keepo Kappa https://x.test salut",
            "@emotes=;id=1 :a!a@a PRIVMSG #b :\u{1}ACTION danse\u{1}",
            "PING :tmi.twitch.tv",
            "@followers-only=10;room-id=1 :tmi.twitch.tv ROOMSTATE #xqc",
            ":tmi.twitch.tv NOTICE * :Login authentication failed",
            "@badges=moderator/1 :tmi.twitch.tv USERSTATE #xqc",
            ":tmi.twitch.tv 001 justinfan123 :Welcome, GLHF!",
            "@login=ronni;target-msg-id=abc-123 :tmi.twitch.tv CLEARMSG #dallas :HeyGuys",
            "@room-id=1;target-user-id=2 :tmi.twitch.tv CLEARCHAT #dallas :ronni",
            r"@display-name=ronni;id=db25;login=ronni;msg-id=resub;system-msg=ronni\shas\ssubscribed\sfor\s6\smonths! :tmi.twitch.tv USERNOTICE #dallas :Great stream",
            "@msg-id=msg_slowmode :tmi.twitch.tv NOTICE #bar :You will be able to talk again in 27 seconds.",
            "@emote-only=0;followers-only=-1;slow=30;subs-only=1 :tmi.twitch.tv ROOMSTATE #bar",
        ];
        let mut a = Alea::new(0x5eed_1234);
        for i in 0..20_000 {
            let ligne = if i % 10 == 0 {
                a.texte(300, &TEXTE)
            } else {
                let m = *a.choix(&modeles);
                a.abimer_texte(m, &TEXTE)
            };
            let Some(m) = parse_line(&ligne) else {
                continue;
            };
            let n = ligne.chars().count();
            assert!(m.params.len() <= n + 1 && m.tags.len() <= n + 1);
            if let Some(c) = to_chat_message(&m, Some("jean")) {
                assert!(c.segments.len() <= n + 1, "{ligne:?}");
                assert!(c.badges.len() <= 6);
                let _ = contains_word("salut kappa", &c);
            }
            let _ = parse_emote_ranges(m.tags.get("emotes").map_or("", String::as_str));
            let _ = parse_color(m.tags.get("color").map_or("", String::as_str));
        }
        // Ligne énorme (1 Mo, des milliers d'emotes et de tags) : lue d'un coup, en temps linéaire.
        let mut grosse = String::from("@emotes=");
        for k in 0..20_000 {
            grosse.push_str(&format!("{k}:{0}-{0},", k * 3));
        }
        grosse.push_str(";x=y :a!a@a PRIVMSG #b :");
        grosse.push_str(&"ab ".repeat(300_000));
        let t = std::time::Instant::now();
        let m = parse_line(&grosse).unwrap();
        let c = to_chat_message(&m, None).unwrap();
        assert!(!c.segments.is_empty());
        assert!(
            t.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            t.elapsed()
        );
    }

    /// Découpage en segments avec des intervalles d'emotes au hasard (hors du texte, chevauchants, à l'envers,
    /// immenses) : le texte est toujours rendu en entier, sans rien perdre ni ajouter.
    #[test]
    fn segments_redonnent_le_texte() {
        use super::*;
        use crate::testutil::Alea;
        let alphabet = [
            'a', 'b', ' ', ' ', 'é', '中', '😀', 'h', 't', 'p', 's', ':', '/', '.',
        ];
        let mut a = Alea::new(42);
        for _ in 0..20_000 {
            let mut texte = a.texte(60, &alphabet);
            if a.un_sur(4) {
                texte.insert_str(0, "https://x.test/a ");
            }
            let n = texte.chars().count();
            let mut tag = String::new();
            for _ in 0..a.sous(5) {
                let debut = a.sous(n + 3);
                let fin = if a.un_sur(10) {
                    usize::MAX
                } else {
                    debut + a.sous(8)
                };
                tag.push_str(&format!(
                    "{}:{debut}-{fin},{}-{}/",
                    a.sous(9),
                    a.sous(n + 2),
                    a.sous(n + 2)
                ));
            }
            let segs = build_segments(&texte, &parse_emote_ranges(&tag));
            let rendu: String = segs
                .iter()
                .map(|s| match s {
                    Segment::Text(t) => t.as_str(),
                    Segment::Emote { name, .. } => name.as_str(),
                    Segment::Link(l) => l.as_str(),
                })
                .collect::<Vec<_>>()
                .join("");
            assert_eq!(rendu, texte, "{tag:?}");
        }
    }

    #[test]
    fn bots_et_mots_surlignes() {
        assert!(is_bot("Nightbot") && is_bot("StreamElements"));
        assert!(!is_bot("jean"));
        let m = ChatMessage {
            id: String::new(),
            user: "jean".into(),
            color: None,
            segments: vec![Segment::Text("GG le Boss !".into())],
            is_action: false,
            is_reply: false,
            is_mention: false,
            highlight: false,
            time: String::new(),
            badges: Vec::new(),
            ..Default::default()
        };
        assert!(contains_word("boss, autre", &m));
        // Virgules des claviers chinois et japonais.
        for liste in ["autre，boss", "autre、boss", "autre､boss"] {
            assert!(contains_word(liste, &m), "{liste}");
            assert!(est_ignore(liste, "boss"), "{liste}");
        }
        assert!(!contains_word("  , ", &m));
        assert!(!contains_word("absent", &m));
        assert!(!contains_word("", &m));
    }

    use super::*;

    const LINE: &str = "@badge-info=;color=#FF4500;display-name=Jean\\sDupont;emotes=25:0-4,12-16/1902:6-10;reply-parent-msg-id=abc :jean!jean@jean.tmi.twitch.tv PRIVMSG #xqc :Kappa Keepo Kappa";

    #[test]
    fn ligne_privmsg() {
        let m = parse_line(LINE).unwrap();
        assert_eq!(m.command, "PRIVMSG");
        assert_eq!(m.params, vec!["#xqc", "Kappa Keepo Kappa"]);
        assert_eq!(m.tags["display-name"], "Jean Dupont");
        let c = to_chat_message(&m, None).unwrap();
        assert_eq!(c.user, "Jean Dupont");
        assert_eq!(c.color, Some((255, 69, 0)));
        assert!(c.is_reply);
        assert!(c.badges.is_empty());
        assert_eq!(
            parse_badges("subscriber/12,premium/1,,x"),
            vec!["subscriber/12".to_string(), "premium/1".to_string()]
        );
        assert_eq!(
            c.segments,
            vec![
                Segment::Emote {
                    id: "25".into(),
                    name: "Kappa".into()
                },
                Segment::Text(" ".into()),
                Segment::Emote {
                    id: "1902".into(),
                    name: "Keepo".into()
                },
                Segment::Text(" ".into()),
                Segment::Emote {
                    id: "25".into(),
                    name: "Kappa".into()
                },
            ]
        );
    }

    #[test]
    fn ping_et_sans_tags() {
        let m = parse_line("PING :tmi.twitch.tv\r\n").unwrap();
        assert_eq!(
            (m.command.as_str(), m.params[0].as_str()),
            ("PING", "tmi.twitch.tv")
        );
        let m = parse_line(":tmi.twitch.tv 001 justinfan1 :Welcome, GLHF!").unwrap();
        assert_eq!(m.command, "001");
        assert_eq!(parse_line(""), None);
    }

    #[test]
    fn emotes_unicode_et_liens() {
        // Les intervalles comptent des caractères, pas des octets.
        let segs = build_segments("é Kappa https://a.b/c fin", &parse_emote_ranges("25:2-6"));
        assert_eq!(segs[0], Segment::Text("é ".into()));
        assert_eq!(
            segs[1],
            Segment::Emote {
                id: "25".into(),
                name: "Kappa".into()
            }
        );
        assert!(segs.contains(&Segment::Link("https://a.b/c".into())));
    }

    #[test]
    fn intervalle_incoherent_ignore() {
        let segs = build_segments("abc", &parse_emote_ranges("25:5-9"));
        assert_eq!(segs, vec![Segment::Text("abc".into())]);
        // Début après la fin (envoyé par un serveur fautif) : ignoré, plus de plantage.
        let segs = build_segments("abcdef", &[("25".to_string(), 4, 1)]);
        assert_eq!(segs, vec![Segment::Text("abcdef".into())]);
    }

    #[test]
    fn action_couleur_mention() {
        let m =
            parse_line("@display-name=A :a!a@a PRIVMSG #c :\u{1}ACTION salut @Moi\u{1}").unwrap();
        let c = to_chat_message(&m, Some("moi")).unwrap();
        assert!(c.is_action && c.is_mention && c.color.is_none());
        assert_eq!(parse_color("#zzzzzz"), None);
        assert_eq!(parse_color("#abc"), None);
    }

    /// Lignes de la documentation Twitch (IRC, « commands ») : suppressions, annonces, refus et modes du chat.
    #[test]
    fn annonce_d_un_moderateur() {
        // Exemple de la documentation Twitch : `system-msg` vide.
        let l = r"@badges=broadcaster/1;color=#033700;display-name=MyStreamer;id=a1;login=mystreamer;msg-id=announcement;msg-param-color=PRIMARY;system-msg= :tmi.twitch.tv USERNOTICE #mystreamer :Hello everyone!";
        let c = to_chat_message(&parse_line(l).unwrap(), None).unwrap();
        assert_eq!(c.annonce.as_deref(), Some(crate::i18n::tr("Annonce")));
        assert!(
            matches!(c.segments.first(), Some(Segment::Text(t)) if t.contains("Hello everyone!"))
        );
    }

    #[test]
    fn moderation_annonces_refus_et_modes() {
        use super::*;
        let l = |s: &str| parse_line(s).unwrap();
        let m = l("@login=ronni;room-id=;target-msg-id=abc-123-def;tmi-sent-ts=1642720582342 :tmi.twitch.tv CLEARMSG #dallas :HeyGuys");
        assert_eq!(
            to_suppression(&m),
            Some(Suppression::Message("abc-123-def".into()))
        );
        let m = l("@room-id=12345678;target-user-id=87654321;tmi-sent-ts=1642715756806 :tmi.twitch.tv CLEARCHAT #dallas :Ronni");
        assert_eq!(
            to_suppression(&m),
            Some(Suppression::Compte("ronni".into()))
        );
        let m = l("@room-id=12345678;tmi-sent-ts=1642715695392 :tmi.twitch.tv CLEARCHAT #dallas");
        assert_eq!(to_suppression(&m), Some(Suppression::Tout));
        assert_eq!(to_suppression(&l(":a!a@a PRIVMSG #b :salut")), None);

        // Réabonnement avec un message ; raid sans message.
        let m = l(
            r"@badge-info=;badges=staff/1,broadcaster/1;color=#008000;display-name=ronni;emotes=;id=db25007f;login=ronni;msg-id=resub;system-msg=ronni\shas\ssubscribed\sfor\s6\smonths!;user-id=87654321 :tmi.twitch.tv USERNOTICE #dallas :Great stream -- keep it up!",
        );
        let c = to_chat_message(&m, None).unwrap();
        assert_eq!(
            c.annonce.as_deref(),
            Some("ronni has subscribed for 6 months!")
        );
        assert_eq!((c.user.as_str(), c.login.as_str()), ("ronni", "ronni"));
        assert_eq!(
            c.segments,
            vec![Segment::Text("Great stream -- keep it up!".into())]
        );
        let m = l(
            r"@display-name=TestChannel;id=3d830f12;login=testchannel;msg-id=raid;msg-param-viewerCount=15;system-msg=15\sraiders\sfrom\sTestChannel\shave\sjoined! :tmi.twitch.tv USERNOTICE #othertestchannel",
        );
        let c = to_chat_message(&m, None).unwrap();
        assert_eq!(
            c.annonce.as_deref(),
            Some("15 raiders from TestChannel have joined!")
        );
        assert!(c.segments.is_empty());
        assert!(to_chat_message(&l(":tmi.twitch.tv USERNOTICE #x"), None).is_none());
        // Message ordinaire : pseudo de connexion tiré du préfixe, en minuscules.
        let c = to_chat_message(
            &l("@display-name=Jean :Jean!jean@jean.tmi.twitch.tv PRIVMSG #x :yo"),
            None,
        )
        .unwrap();
        assert!(c.annonce.is_none() && c.login == "jean");

        let m = l("@msg-id=msg_slowmode :tmi.twitch.tv NOTICE #bar :This room is in slow mode and you are sending messages too quickly. You will be able to talk again in 27 seconds.");
        assert_eq!(to_refus(&m), Some(("msg_slowmode".into(), Some(27))));
        let m = l("@msg-id=msg_duplicate :tmi.twitch.tv NOTICE #bar :Your message was not sent because it is identical to the previous one you sent, less than 30 seconds ago.");
        assert_eq!(to_refus(&m), Some(("msg_duplicate".into(), None)));
        // Simple information (mode lent activé par un modérateur) : pas un refus.
        assert_eq!(
            to_refus(&l(
                "@msg-id=slow_on :tmi.twitch.tv NOTICE #bar :This room is now in slow mode."
            )),
            None
        );

        let m = l("@emote-only=0;followers-only=-1;r9k=0;room-id=12345678;slow=0;subs-only=0 :tmi.twitch.tv ROOMSTATE #bar");
        assert_eq!(
            to_modes(&m),
            Some(Modes {
                lent: Some(0),
                abonnes: Some(false),
                emotes: Some(false)
            })
        );
        let m = l("@room-id=12345678;slow=10 :tmi.twitch.tv ROOMSTATE #dallas");
        assert_eq!(
            to_modes(&m),
            Some(Modes {
                lent: Some(10),
                ..Modes::default()
            })
        );
        assert_eq!(
            to_modes(&l("@followers-only=10 :tmi.twitch.tv ROOMSTATE #x")),
            None
        );
    }
}
