//! Statut live des chaînes. Seul endroit qui parle à l'API GraphQL non officielle de Twitch :
//! en cas d'échec ou de changement de format, on retombe sur `Unknown` sans bloquer.
#![cfg_attr(not(test), deny(clippy::indexing_slicing))] // données reçues du réseau, aucune indexation qui panique
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

const GQL_URL: &str = "https://gql.twitch.tv/gql";
const CLIENT_ID: &str = "kimne78kx3ncx6brgo4mv6wki5h1ko";

#[derive(Debug, Clone, PartialEq)]
pub enum LiveStatus {
    Live {
        viewers: u64,
        game: String,
        title: String,
        /// Début du live (secondes depuis 1970), si connu.
        started_at: Option<u64>,
    },
    Offline,
    /// La chaîne n'existe pas.
    Missing,
    /// Erreur réseau ou réponse inattendue : on laisse l'utilisateur essayer.
    Unknown,
}

/// Construit la requête groupée (alias `u0`, `u1`, …). Les noms invalides sont ignorés.
pub fn build_query(logins: &[String]) -> String {
    let mut q = String::from("query{");
    for (i, l) in logins.iter().enumerate() {
        if crate::login::normalize(l).as_deref() == Some(l.as_str()) {
            q.push_str(&format!(
                "u{i}:user(login:\"{l}\"){{stream{{createdAt viewersCount game{{displayName}}}} broadcastSettings{{title}}}} "
            ));
        }
    }
    q.push('}');
    q
}

/// Retire les emojis en couleur, que les polices ne savent pas dessiner (carrés vides), et les caractères invisibles
/// de mise en forme qu'egui dessinerait en carré : sélecteurs de variante (le U+FE0F de « ❄️ »), espaces et
/// liants de largeur nulle, marques de sens, étiquettes U+E0000 (ajoutées par le chat de Twitch pour répéter un
/// message). Les symboles (❄ ❅ ★ ♥…) restent : les polices de symboles du système les dessinent (`ui::fonts`).
/// Repère aussi le chinois, le japonais et le coréen, pour charger leur police à la demande.
pub fn strip_emoji(s: &str) -> String {
    s.chars()
        .filter(|&c| {
            crate::ui::fonts::note_char(c);
            let n = c as u32;
            !(n >= 0x1F000
                || (0xFE00..=0xFE0F).contains(&n)
                || (0x200B..=0x200F).contains(&n)
                || (0x2060..=0x2064).contains(&n)
                || n == 0xFEFF)
        })
        .collect()
}

/// Convertit `AAAA-MM-JJThh:mm:ssZ` en secondes depuis 1970 (UTC).
pub fn parse_rfc3339(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    let is = |k: usize, c: u8| b.get(k) == Some(&c);
    if b.len() < 19
        || !is(4, b'-')
        || !is(7, b'-')
        || !is(10, b'T')
        || !is(13, b':')
        || !is(16, b':')
    {
        return None;
    }
    let n = |a: usize, z: usize| s.get(a..z)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (hh, mm, ss) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Jours depuis 1970 (algorithme « days from civil »).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + hh * 3600 + mm * 60 + ss).ok()
}

/// Formate une durée : « 2 h 14 min » ou « 35 min ».
pub fn format_duration(secs: u64) -> String {
    let (h, m) = (secs / 3600, (secs % 3600) / 60);
    if h > 0 {
        format!("{h} h {m:02} min")
    } else {
        format!("{m} min")
    }
}

/// Interprète la réponse pour chaque chaîne demandée.
pub fn parse_response(logins: &[String], body: &Value) -> HashMap<String, LiveStatus> {
    let mut out = HashMap::new();
    let data = body.get("data");
    for (i, l) in logins.iter().enumerate() {
        let status = match data.and_then(|d| d.get(format!("u{i}"))) {
            None => LiveStatus::Unknown,
            Some(Value::Null) => LiveStatus::Missing,
            Some(user) => match user.get("stream") {
                None => LiveStatus::Unknown,
                Some(Value::Null) => LiveStatus::Offline,
                Some(s) => LiveStatus::Live {
                    viewers: s.get("viewersCount").and_then(Value::as_u64).unwrap_or(0),
                    game: s
                        .pointer("/game/displayName")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    title: strip_emoji(
                        user.pointer("/broadcastSettings/title")
                            .and_then(Value::as_str)
                            .unwrap_or(""),
                    )
                    .trim()
                    .to_string(),
                    started_at: s
                        .get("createdAt")
                        .and_then(Value::as_str)
                        .and_then(parse_rfc3339),
                },
            },
        };
        out.insert(l.clone(), status);
    }
    out
}

/// Envoie une requête GraphQL (bloquant : à appeler depuis un thread). Connexion réutilisée (agent partagé) ;
/// pendant un recul (429, 5xx, réseau absent), rien ne part et l'appel échoue tout de suite.
fn post_query(query: &str) -> Result<Value, ureq::Error> {
    use crate::net::{report, report_response, Outcome, Service};
    if !crate::net::allowed(Service::Gql) {
        return Err(ureq::Error::StatusCode(429));
    }
    let agent = crate::net::agent_status(Duration::from_secs(5));
    let payload = serde_json::json!({ "query": query });
    let mut r = match agent
        .post(GQL_URL)
        .header("Client-ID", CLIENT_ID)
        .send_json(&payload)
    {
        Ok(r) => r,
        Err(e) => {
            report(Service::Gql, Outcome::Unreachable);
            return Err(e);
        }
    };
    report_response(Service::Gql, &r);
    let code = r.status().as_u16();
    if code >= 400 {
        return Err(ureq::Error::StatusCode(code));
    }
    r.body_mut().read_json::<Value>()
}

/// Interroge Twitch (bloquant : à appeler depuis un thread). Pendant un recul, rien n'est demandé et les statuts
/// déjà connus sont gardés (carte vide).
/// Par paquets de `MAX_ALIASES` chaînes (au-delà, Twitch répond 400) ; un paquet qui échoue n'empêche pas les autres.
pub fn fetch_status(logins: &[String]) -> HashMap<String, LiveStatus> {
    by_chunks(logins, fetch_status_chunk)
        .into_iter()
        .flatten()
        .collect()
}

/// Requêtes envoyées en même temps au plus (`by_chunks`) : une longue liste de favoris ne part pas d'un bloc.
const CHUNKS_AT_ONCE: usize = 4;

/// Un appel de `f` par paquet de `MAX_ALIASES`, `CHUNKS_AT_ONCE` à la fois ; résultats dans l'ordre des paquets. Les
/// paquets partaient l'un après l'autre : 35 favoris = 4 requêtes, l'accueil attendait leur somme (mesuré le
/// 18/12/2026).
fn by_chunks<T: Sync, R: Send>(items: &[T], f: impl Fn(&[T]) -> R + Sync) -> Vec<R> {
    let f = &f;
    let mut out = Vec::new();
    for groupe in items.chunks(MAX_ALIASES * CHUNKS_AT_ONCE) {
        std::thread::scope(|s| {
            let fils: Vec<_> = groupe
                .chunks(MAX_ALIASES)
                .map(|c| s.spawn(move || f(c)))
                .collect();
            out.extend(fils.into_iter().filter_map(|h| h.join().ok()));
        });
    }
    out
}

fn fetch_status_chunk(chunk: &[String]) -> HashMap<String, LiveStatus> {
    if !crate::net::allowed(crate::net::Service::Gql) {
        return HashMap::new();
    }
    match post_query(&build_query(chunk)) {
        Ok(body) => parse_response(chunk, &body),
        Err(e) => {
            crate::logging::log(&format!("Statut live indisponible : {e}"));
            chunk
                .iter()
                .map(|l| (l.clone(), LiveStatus::Unknown))
                .collect()
        }
    }
}

/// Requête groupée des photos de profil (alias `u0`, `u1`, …). Les noms invalides sont ignorés.
pub fn build_avatar_query(logins: &[String]) -> String {
    let mut q = String::from("query{");
    for (i, l) in logins.iter().enumerate() {
        if crate::login::normalize(l).as_deref() == Some(l.as_str()) {
            q.push_str(&format!(
                "u{i}:user(login:\"{l}\"){{profileImageURL(width:70)}} "
            ));
        }
    }
    q.push('}');
    q
}

/// Adresses de photos par chaîne. Seules les adresses en `https://` sont acceptées.
pub fn parse_avatar_response(logins: &[String], body: &Value) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Some(data) = body.get("data") else {
        return out;
    };
    for (i, l) in logins.iter().enumerate() {
        let url = data
            .get(format!("u{i}"))
            .and_then(|u| u.get("profileImageURL"))
            .and_then(Value::as_str);
        if let Some(u) = url {
            if u.starts_with("https://") && !u.chars().any(char::is_whitespace) {
                out.insert(l.clone(), u.to_string());
            }
        }
    }
    out
}

/// Nombre maximal d'alias par requête GraphQL : Twitch répond « 400 » au-delà d'une dizaine.
pub const MAX_ALIASES: usize = 10;

/// Interroge Twitch pour les photos de profil, par paquets de `MAX_ALIASES` chaînes (bloquant : à appeler depuis un
/// thread). Un paquet qui échoue n'empêche pas les autres.
pub fn fetch_avatar_urls(logins: &[String]) -> HashMap<String, String> {
    by_chunks(logins, |chunk| {
        match post_query(&build_avatar_query(chunk)) {
            Ok(body) => parse_avatar_response(chunk, &body),
            Err(e) => {
                crate::logging::log(&format!("Photos de profil indisponibles : {e}"));
                HashMap::new()
            }
        }
    })
    .into_iter()
    .flatten()
    .collect()
}

/// Chaîne proposée par l'autocomplétion de la recherche.
#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub login: String,
    /// Spectateurs si la chaîne est en direct.
    pub viewers: Option<u64>,
}

/// Fragment utilisable pour l'autocomplétion : 2 à 25 caractères `a-z 0-9 _` (minuscules).
pub fn suggest_fragment(input: &str) -> Option<String> {
    let f = input.trim().trim_start_matches(['@', '#']).to_lowercase();
    let ok =
        (2..=25).contains(&f.len()) && f.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    ok.then_some(f)
}

/// Requête d'autocomplétion (la même que celle de la recherche de twitch.tv).
pub fn build_suggest_query(fragment: &str) -> Option<String> {
    let f = suggest_fragment(fragment)?;
    Some(format!(
        "query{{searchSuggestions(queryFragment:\"{f}\",requestID:\"velka\"){{edges{{node{{content{{__typename ... on SearchSuggestionChannel{{user{{login stream{{viewersCount}}}}}}}}}}}}}}}}"
    ))
}

/// Chaînes proposées, dans l'ordre de Twitch (les autres types de résultats sont ignorés).
pub fn parse_suggestions(body: &Value) -> Vec<Suggestion> {
    let edges = body
        .pointer("/data/searchSuggestions/edges")
        .and_then(Value::as_array);
    let mut out: Vec<Suggestion> = Vec::new();
    for e in edges.into_iter().flatten() {
        let Some(user) = e.pointer("/node/content/user") else {
            continue;
        };
        let Some(login) = user.get("login").and_then(Value::as_str) else {
            continue;
        };
        if crate::login::normalize(login).as_deref() != Some(login)
            || out.iter().any(|s| s.login == login)
        {
            continue;
        }
        out.push(Suggestion {
            login: login.to_string(),
            viewers: user.pointer("/stream/viewersCount").and_then(Value::as_u64),
        });
    }
    out
}

/// Interroge Twitch pour l'autocomplétion (bloquant : à appeler depuis un thread).
pub fn fetch_suggestions(fragment: &str) -> Vec<Suggestion> {
    let Some(q) = build_suggest_query(fragment) else {
        return Vec::new();
    };
    match post_query(&q) {
        Ok(body) => parse_suggestions(&body),
        Err(e) => {
            crate::logging::log(&format!("Autocomplétion indisponible : {e}"));
            Vec::new()
        }
    }
}

/// Chaîne en direct proposée en recommandation.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamRec {
    pub login: String,
    pub viewers: u64,
    pub game: String,
}

/// Un nom de jeu est accepté dans une requête seulement sans guillemet, barre oblique inverse ni caractère de contrôle.
fn safe_game_name(g: &str) -> bool {
    !g.is_empty() && g.len() <= 100 && !g.chars().any(|c| c == '"' || c == '\\' || c.is_control())
}

/// Dernier jeu diffusé par une chaîne (même hors ligne).
pub fn build_game_query(login: &str) -> Option<String> {
    (crate::login::normalize(login).as_deref() == Some(login)).then(|| {
        format!("query{{user(login:\"{login}\"){{broadcastSettings{{game{{displayName}}}}}}}}")
    })
}

pub fn parse_game(body: &Value) -> Option<String> {
    body.pointer("/data/user/broadcastSettings/game/displayName")
        .and_then(Value::as_str)
        .filter(|g| !g.is_empty())
        .map(str::to_string)
}

/// Lives les plus regardés d'un jeu, ou de toute la plateforme si `game` est `None`.
pub fn build_streams_query(game: Option<&str>) -> Option<String> {
    match game {
        Some(g) if !safe_game_name(g) => None,
        Some(g) => Some(format!(
            "query{{game(name:\"{g}\"){{streams(first:12){{edges{{node{{viewersCount broadcaster{{login}}}}}}}}}}}}"
        )),
        None => Some(
            "query{streams(first:12){edges{node{viewersCount game{displayName} broadcaster{login}}}}}".to_string(),
        ),
    }
}

pub fn parse_streams_list(body: &Value, game: Option<&str>) -> Vec<StreamRec> {
    let path = if game.is_some() {
        "/data/game/streams/edges"
    } else {
        "/data/streams/edges"
    };
    let mut out: Vec<StreamRec> = Vec::new();
    for e in body
        .pointer(path)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(node) = e.get("node") else {
            continue;
        };
        let Some(login) = node.pointer("/broadcaster/login").and_then(Value::as_str) else {
            continue;
        };
        if crate::login::normalize(login).as_deref() != Some(login)
            || out.iter().any(|r| r.login == login)
        {
            continue;
        }
        let g = node
            .pointer("/game/displayName")
            .and_then(Value::as_str)
            .or(game)
            .unwrap_or("")
            .to_string();
        out.push(StreamRec {
            login: login.to_string(),
            viewers: node
                .get("viewersCount")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            game: g,
        });
    }
    out
}

/// Identifiant de la chaîne, badges de la chaîne et badges globaux (pour le chat).
pub fn build_badges_query(login: &str) -> Option<String> {
    (crate::login::normalize(login).as_deref() == Some(login)).then(|| {
        format!(
            "query{{user(login:\"{login}\"){{id broadcastBadges{{setID version imageURL(size:DOUBLE)}}}} badges{{setID version imageURL(size:DOUBLE)}}}}"
        )
    })
}

/// `(identifiant, badges globaux, badges de la chaîne)` ; `None` si la chaîne est introuvable ou la requête échoue.
pub fn fetch_badges(login: &str) -> Option<(String, Value, Value)> {
    let body = post_query(&build_badges_query(login)?).ok()?;
    let id = body.pointer("/data/user/id")?.as_str()?.to_string();
    let global = body.pointer("/data/badges").cloned().unwrap_or(Value::Null);
    let channel = body
        .pointer("/data/user/broadcastBadges")
        .cloned()
        .unwrap_or(Value::Null);
    Some((id, global, channel))
}

pub fn fetch_channel_game(login: &str) -> Option<String> {
    parse_game(&post_query(&build_game_query(login)?).ok()?)
}

pub fn fetch_streams_list(game: Option<&str>) -> Vec<StreamRec> {
    let Some(q) = build_streams_query(game) else {
        return Vec::new();
    };
    match post_query(&q) {
        Ok(body) => parse_streams_list(&body, game),
        Err(e) => {
            crate::logging::log(&format!("Recommandations indisponibles : {e}"));
            Vec::new()
        }
    }
}

/// Ordre des recommandations : 1) chaînes suivies en direct qui jouent au même jeu, 2) autres lives
/// de ce jeu, 3) autres chaînes suivies en direct, 4) lives les plus regardés. Sans doublon ni `exclude`.
pub fn rank_recommendations(
    game: Option<&str>,
    followed_live: &[StreamRec],
    same_game: &[StreamRec],
    top: &[StreamRec],
    exclude: &str,
    limit: usize,
) -> Vec<StreamRec> {
    let same = |r: &StreamRec| game.is_some_and(|g| r.game.eq_ignore_ascii_case(g));
    let mut followed: Vec<&StreamRec> = followed_live.iter().collect();
    followed.sort_by_key(|r| std::cmp::Reverse(r.viewers));
    let mut ordered: Vec<&StreamRec> = followed.iter().copied().filter(|r| same(r)).collect();
    ordered.extend(same_game.iter());
    ordered.extend(followed.iter().copied().filter(|r| !same(r)));
    ordered.extend(top.iter());
    let mut out: Vec<StreamRec> = Vec::new();
    for r in ordered {
        if r.login != exclude && !out.iter().any(|o| o.login == r.login) {
            out.push(r.clone());
        }
        if out.len() >= limit {
            break;
        }
    }
    out
}

/// Ancien live (VOD) ou clip d'une chaîne, tel qu'affiché dans l'onglet « VOD ».
#[derive(Debug, Clone, PartialEq)]
pub struct Vod {
    /// Numéro de la vidéo, ou nom du clip (`slug`) pour un clip.
    pub id: String,
    pub title: String,
    pub length_secs: u64,
    /// Début du live (secondes depuis 1970).
    pub created_at: u64,
    pub thumb_url: String,
    /// Réservée aux abonnés : Velka ne peut pas la lire (le jeton du compte n'est jamais donné à Streamlink).
    pub subs_only: bool,
    pub clip: bool,
}

impl Vod {
    /// Adresse donnée à Streamlink.
    pub fn target(&self) -> String {
        if self.clip {
            format!("clips.twitch.tv/{}", self.id)
        } else {
            format!("twitch.tv/videos/{}", self.id)
        }
    }
}

/// Adresse d'image en `https://` sans espace, sinon vide.
fn https_url(v: Option<&Value>) -> String {
    v.and_then(Value::as_str)
        .filter(|u| u.starts_with("https://") && !u.chars().any(char::is_whitespace))
        .unwrap_or_default()
        .to_string()
}

/// Les 30 derniers lives archivés d'une chaîne, du plus récent au plus ancien.
pub fn build_videos_query(login: &str) -> Option<String> {
    (crate::login::normalize(login).as_deref() == Some(login)).then(|| {
        format!(
            "query{{user(login:\"{login}\"){{videos(first:30,type:ARCHIVE,sort:TIME){{edges{{node{{id title lengthSeconds createdAt previewThumbnailURL(width:640,height:360)}}}}}}}}}}"
        )
    })
}

/// Vidéos lisibles de la réponse ; un nœud sans identifiant numérique ou sans date est ignoré.
pub fn parse_videos(body: &Value) -> Vec<Vod> {
    let Some(edges) = body
        .pointer("/data/user/videos/edges")
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    edges
        .iter()
        .filter_map(|e| {
            let n = e.get("node")?;
            let id = n.get("id")?.as_str()?;
            if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let thumb = https_url(n.get("previewThumbnailURL"));
            Some(Vod {
                id: id.to_string(),
                title: strip_emoji(n.get("title").and_then(Value::as_str).unwrap_or_default()),
                length_secs: n.get("lengthSeconds").and_then(Value::as_u64).unwrap_or(0),
                created_at: parse_rfc3339(n.get("createdAt")?.as_str()?)?,
                thumb_url: thumb,
                subs_only: false,
                clip: false,
            })
        })
        .collect()
}

/// Les 30 clips les plus vus de la chaîne sur les 30 derniers jours.
pub fn build_clips_query(login: &str) -> Option<String> {
    (crate::login::normalize(login).as_deref() == Some(login)).then(|| {
        format!(
            "query{{user(login:\"{login}\"){{clips(first:30,criteria:{{period:LAST_MONTH,sort:VIEWS_DESC}}){{edges{{node{{slug title durationSeconds createdAt thumbnailURL}}}}}}}}}}"
        )
    })
}

/// Clips de la réponse ; un nœud sans nom valide (lettres, chiffres, `-`, `_`) ou sans date est ignoré.
pub fn parse_clips(body: &Value) -> Vec<Vod> {
    let Some(edges) = body
        .pointer("/data/user/clips/edges")
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    edges
        .iter()
        .filter_map(|e| {
            let n = e.get("node")?;
            let slug = n.get("slug")?.as_str()?;
            let valide = !slug.is_empty()
                && slug.len() <= 100
                && slug
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            if !valide {
                return None;
            }
            Some(Vod {
                id: slug.to_string(),
                title: strip_emoji(n.get("title").and_then(Value::as_str).unwrap_or_default()),
                length_secs: n
                    .get("durationSeconds")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                created_at: parse_rfc3339(n.get("createdAt")?.as_str()?)?,
                // Twitch donne le 1920×1080 (80 Ko) ; le 640×360 du même dossier suffit à une carte (20 Ko).
                thumb_url: https_url(n.get("thumbnailURL")).replace("-1920x1080.", "-640x360."),
                subs_only: false,
                clip: true,
            })
        })
        .collect()
}

/// Clips d'une chaîne (bloquant : à appeler depuis un thread). `None` = erreur réseau ; liste vide = aucun clip.
pub fn fetch_clips(login: &str) -> Option<Vec<Vod>> {
    match post_query(&build_clips_query(login)?) {
        Ok(b) => Some(parse_clips(&b)),
        Err(e) => {
            crate::logging::log(&format!("Clips indisponibles : {e}"));
            None
        }
    }
}

/// Jetons de lecture groupés (alias `v0`, `v1`, …) : seule façon de savoir si une VOD est réservée aux abonnés.
/// Les identifiants non numériques sont ignorés.
pub fn build_restriction_query(ids: &[String]) -> String {
    let mut q = String::from("query{");
    for (i, id) in ids.iter().enumerate() {
        if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) {
            q.push_str(&format!(
                "v{i}:videoPlaybackAccessToken(id:\"{id}\",params:{{platform:\"web\",playerBackend:\"mediaplayer\",playerType:\"site\"}}){{value}} "
            ));
        }
    }
    q.push('}');
    q
}

/// Identifiants des VOD réservées aux abonnés : `chansub.restricted_bitrates` non vide dans le jeton.
pub fn parse_restrictions(ids: &[String], body: &Value) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    for (i, id) in ids.iter().enumerate() {
        let value = body
            .pointer(&format!("/data/v{i}/value"))
            .and_then(Value::as_str)
            .and_then(|s| serde_json::from_str::<Value>(s).ok());
        let restricted = value
            .as_ref()
            .and_then(|v| v.pointer("/chansub/restricted_bitrates"))
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty());
        if restricted {
            out.insert(id.clone());
        }
    }
    out
}

/// VOD d'une chaîne (bloquant : à appeler depuis un thread). `None` = erreur réseau ; liste vide = aucune VOD.
/// Une vérification d'abonnement qui échoue laisse la VOD lisible (la lecture dira alors pourquoi elle échoue).
pub fn fetch_videos(login: &str) -> Option<Vec<Vod>> {
    let body = match post_query(&build_videos_query(login)?) {
        Ok(b) => b,
        Err(e) => {
            crate::logging::log(&format!("VOD indisponibles : {e}"));
            return None;
        }
    };
    let mut vods = parse_videos(&body);
    let ids: Vec<String> = vods.iter().map(|v| v.id.clone()).collect();
    let restreintes = by_chunks(&ids, |chunk| {
        match post_query(&build_restriction_query(chunk)) {
            Ok(b) => parse_restrictions(chunk, &b),
            Err(e) => {
                crate::logging::log(&format!("Restrictions des VOD inconnues : {e}"));
                Default::default()
            }
        }
    });
    for r in restreintes {
        for v in vods.iter_mut().filter(|v| r.contains(&v.id)) {
            v.subs_only = true;
        }
    }
    Some(vods)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Réponses de Twitch abîmées ou au hasard, pour chaque analyseur : jamais de panique, et ce qui est gardé reste
    /// sûr (noms de chaînes valides, adresses en https sans espace, identifiants de VOD en chiffres, noms de clips
    /// sans caractère spécial : ils servent à construire des requêtes, des adresses et des noms de fichiers).
    #[test]
    fn reponses_abimees() {
        use crate::testutil::Alea;
        let cles = [
            "data",
            "u0",
            "u1",
            "u2",
            "stream",
            "viewersCount",
            "game",
            "displayName",
            "broadcastSettings",
            "title",
            "createdAt",
            "profileImageURL",
            "searchSuggestions",
            "edges",
            "node",
            "content",
            "user",
            "login",
            "streams",
            "broadcaster",
            "videos",
            "id",
            "lengthSeconds",
            "previewThumbnailURL",
            "clips",
            "slug",
            "durationSeconds",
            "thumbnailURL",
            "v0",
            "value",
            "pagination",
            "cursor",
            "broadcaster_login",
            "user_login",
            "type",
            "viewer_count",
            "game_name",
            "started_at",
        ];
        let modeles = [
            json!({"data": {"u0": {"stream": {"createdAt": "2024-01-02T03:04:05Z", "viewersCount": 12,
                "game": {"displayName": "Jeu"}}, "broadcastSettings": {"title": "Titre 😀"},
                "profileImageURL": "https://static-cdn.jtvnw.net/a.png"}, "u1": null, "u2": {"stream": null}}}),
            json!({"data": {"searchSuggestions": {"edges": [{"node": {"content": {"user": {"login": "xqc",
                "stream": {"viewersCount": 5}}}}}]}}}),
            json!({"data": {"streams": {"edges": [{"node": {"viewersCount": 3, "game": {"displayName": "J"},
                "broadcaster": {"login": "abc"}}}]}, "game": {"streams": {"edges": []}},
                "user": {"broadcastSettings": {"game": {"displayName": "J"}}}}}),
            json!({"data": {"user": {"videos": {"edges": [{"node": {"id": "123", "title": "T",
                "lengthSeconds": 60, "createdAt": "2024-01-02T03:04:05Z",
                "previewThumbnailURL": "https://x.test/a.jpg"}}]},
                "clips": {"edges": [{"node": {"slug": "Abc-1_x", "title": "C", "durationSeconds": 30,
                "createdAt": "2024-01-02T03:04:05Z", "thumbnailURL": "https://x.test/c-1920x1080.jpg"}}]}}}}),
            json!({"data": {"v0": {"value": "{\"chansub\":{\"restricted_bitrates\":[\"x\"]}}"}}}),
            json!({"data": [{"broadcaster_login": "abc", "user_login": "abc", "type": "live",
                "viewer_count": 4, "game_name": "J", "title": "T", "started_at": "2024-01-02T03:04:05Z"}],
                "pagination": {"cursor": "xyz"}}),
        ];
        let logins: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        let valide = |l: &str| crate::login::normalize(l).as_deref() == Some(l);
        let https = |u: &str| {
            u.is_empty() || (u.starts_with("https://") && !u.contains(char::is_whitespace))
        };
        let mut a = Alea::new(2024);
        for i in 0..20_000 {
            let r = if i % 5 == 0 {
                a.json(&cles, 6)
            } else {
                let m = a.choix(&modeles).clone();
                a.abimer_json(&m, &cles)
            };
            let _ = parse_response(&logins, &r);
            assert!(parse_avatar_response(&logins, &r)
                .values()
                .all(|u| !u.is_empty() && https(u)));
            assert!(parse_suggestions(&r).iter().all(|s| valide(&s.login)));
            let _ = parse_game(&r);
            for jeu in [None, Some("J")] {
                assert!(parse_streams_list(&r, jeu).iter().all(|s| valide(&s.login)));
            }
            for v in parse_videos(&r) {
                assert!(
                    v.id.chars().all(|c| c.is_ascii_digit()) && https(&v.thumb_url),
                    "{v:?}"
                );
            }
            for c in parse_clips(&r) {
                assert!(
                    c.id.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                        && https(&c.thumb_url),
                    "{c:?}"
                );
            }
            let _ = parse_restrictions(&logins, &r);
            let (suivies, _) = crate::follows::parse_followed(&r);
            assert!(suivies.iter().all(|l| valide(l)));
            let (lives, _) = crate::follows::parse_streams(&r);
            assert!(lives.iter().all(|(l, _)| valide(l)));
        }
    }

    #[test]
    fn paquets_tous_appeles_dans_l_ordre() {
        let items: Vec<u32> = (0..25).collect();
        let r = by_chunks(&items, |c| (c.len(), c[0]));
        assert_eq!(r, vec![(10, 0), (10, 10), (5, 20)]);
        assert!(by_chunks(&[] as &[u32], |c| c.len()).is_empty());
        // 95 chaînes : 10 paquets, jamais plus de `CHUNKS_AT_ONCE` en même temps.
        let en_cours = std::sync::atomic::AtomicUsize::new(0);
        let pic = std::sync::atomic::AtomicUsize::new(0);
        let items: Vec<u32> = (0..95).collect();
        let r = by_chunks(&items, |c| {
            use std::sync::atomic::Ordering::SeqCst;
            let n = en_cours.fetch_add(1, SeqCst) + 1;
            pic.fetch_max(n, SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(20));
            en_cours.fetch_sub(1, SeqCst);
            c[0]
        });
        assert_eq!(r, (0..10).map(|i| i * 10).collect::<Vec<u32>>());
        assert!(pic.into_inner() <= CHUNKS_AT_ONCE);
    }

    #[test]
    fn dates_et_durees() {
        assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_rfc3339("2023-11-14T22:13:20Z"), Some(1_700_000_000));
        assert_eq!(parse_rfc3339("n'importe quoi"), None);
        assert_eq!(format_duration(8040), "2 h 14 min");
        assert_eq!(format_duration(2100), "35 min");
    }

    #[test]
    fn emojis_retires() {
        assert_eq!(strip_emoji("\u{1F334}GTA\u{1F334}"), "GTA");
        assert_eq!(strip_emoji("Café ça va"), "Café ça va");
        // Titre réel : symboles gardés, sélecteur de variante retiré ; étiquette du chat et liant retirés.
        assert_eq!(
            strip_emoji("happy !december ❆༄࿔*:･❅༄˖°.❄\u{FE0F} | !discord"),
            "happy !december ❆༄࿔*:･❅༄˖°.❄ | !discord"
        );
        assert_eq!(strip_emoji("gg \u{E0000}"), "gg ");
        assert_eq!(strip_emoji("a\u{200D}b\u{200B}c\u{FEFF}"), "abc");
    }

    #[test]
    fn requete() {
        let q = build_query(&["xqc".into(), "Mauvais Nom".into(), "a_b".into()]);
        assert!(q.contains("u0:user(login:\"xqc\")"));
        assert!(!q.contains("u1:"));
        assert!(q.contains("u2:user(login:\"a_b\")"));
    }

    #[test]
    fn reponse() {
        let logins: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        let body = json!({"data": {
            "u0": {"stream": {"createdAt": "2023-11-14T22:13:20Z", "viewersCount": 1234, "game": {"displayName": "Jeu"}}, "broadcastSettings": {"title": "Titre"}},
            "u1": {"stream": null, "broadcastSettings": {"title": "x"}},
            "u2": null
        }});
        let r = parse_response(&logins, &body);
        assert_eq!(
            r["a"],
            LiveStatus::Live {
                viewers: 1234,
                game: "Jeu".into(),
                title: "Titre".into(),
                started_at: Some(1_700_000_000),
            }
        );
        assert_eq!(r["b"], LiveStatus::Offline);
        assert_eq!(r["c"], LiveStatus::Missing);
        assert_eq!(r["d"], LiveStatus::Unknown);
        assert_eq!(
            parse_response(&logins, &json!({"errors": []}))["a"],
            LiveStatus::Unknown
        );
    }

    /// Plus de 10 chaînes (cache vide) : une requête par paquet de 10 au plus, sinon Twitch répond 400.
    #[test]
    fn photos_par_paquets_de_dix() {
        let logins: Vec<String> = (0..25).map(|i| format!("chaine{i}")).collect();
        let tailles: Vec<usize> = logins.chunks(MAX_ALIASES).map(|c| c.len()).collect();
        assert_eq!(tailles, vec![10, 10, 5]);
        for c in logins.chunks(MAX_ALIASES) {
            assert!(build_avatar_query(c).matches("profileImageURL").count() <= MAX_ALIASES);
        }
    }

    #[test]
    fn requete_photos() {
        let q = build_avatar_query(&["xqc".into(), "Mauvais Nom".into(), "a_b".into()]);
        assert!(q.contains("u0:user(login:\"xqc\"){profileImageURL(width:70)}"));
        assert!(!q.contains("u1:"));
        assert!(q.contains("u2:user(login:\"a_b\")"));
    }

    #[test]
    fn reponse_photos() {
        let logins: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        let body = json!({"data": {
            "u0": {"profileImageURL": "https://static-cdn.jtvnw.net/jtv_user_pictures/a-70x70.png"},
            "u1": {"profileImageURL": "http://static-cdn.jtvnw.net/b.png"},
            "u2": null
        }});
        let r = parse_avatar_response(&logins, &body);
        assert_eq!(
            r["a"],
            "https://static-cdn.jtvnw.net/jtv_user_pictures/a-70x70.png"
        );
        assert!(!r.contains_key("b"));
        assert!(!r.contains_key("c"));
        assert!(!r.contains_key("d"));
        assert!(parse_avatar_response(&logins, &json!({"errors": []})).is_empty());
    }

    #[test]
    fn requete_autocompletion() {
        let q = build_suggest_query(" @XQ ").unwrap();
        assert!(q.contains("queryFragment:\"xq\""));
        assert!(build_suggest_query("x").is_none());
        assert!(build_suggest_query("a\"b").is_none());
    }

    #[test]
    fn reponse_autocompletion() {
        let body = json!({"data": {"searchSuggestions": {"edges": [
            {"node": {"content": {"__typename": "SearchSuggestionChannel", "user": {"login": "chaine_test", "stream": {"viewersCount": 41519}}}}},
            {"node": {"content": {"__typename": "SearchSuggestionChannel", "user": {"login": "xqc247", "stream": null}}}},
            {"node": {"content": {"__typename": "SearchSuggestionGame"}}},
            {"node": {"content": {"__typename": "SearchSuggestionChannel", "user": {"login": "chaine_test", "stream": null}}}}
        ]}}});
        let r = parse_suggestions(&body);
        assert_eq!(r.len(), 2);
        assert_eq!(
            r[0],
            Suggestion {
                login: "chaine_test".into(),
                viewers: Some(41519)
            }
        );
        assert_eq!(r[1].viewers, None);
        assert!(parse_suggestions(&json!({"errors": []})).is_empty());
    }

    #[test]
    fn requetes_recommandations() {
        assert!(build_game_query("chaine_test")
            .unwrap()
            .contains("user(login:\"chaine_test\")"));
        assert!(build_game_query("Mauvais Nom").is_none());
        assert!(build_streams_query(Some("VALORANT"))
            .unwrap()
            .contains("game(name:\"VALORANT\")"));
        assert!(build_streams_query(Some("a\"b")).is_none());
        assert!(build_streams_query(None)
            .unwrap()
            .starts_with("query{streams(first:12)"));
    }

    #[test]
    fn analyse_des_recommandations() {
        let body = json!({"data": {"game": {"streams": {"edges": [
            {"node": {"viewersCount": 2561, "broadcaster": {"login": "florescent"}}},
            {"node": {"viewersCount": 5, "broadcaster": {"login": "Mauvais Nom"}}},
            {"node": {"viewersCount": 9, "broadcaster": {"login": "florescent"}}}
        ]}}}});
        let r = parse_streams_list(&body, Some("VALORANT"));
        assert_eq!(
            r,
            vec![StreamRec {
                login: "florescent".into(),
                viewers: 2561,
                game: "VALORANT".into()
            }]
        );
        assert_eq!(parse_game(&json!({"data": {"user": {"broadcastSettings": {"game": {"displayName": "Hades II"}}}}})).as_deref(), Some("Hades II"));
        assert!(parse_game(&json!({"data": {"user": null}})).is_none());
    }

    #[test]
    fn ordre_des_recommandations() {
        let rec = |l: &str, v: u64, g: &str| StreamRec {
            login: l.into(),
            viewers: v,
            game: g.into(),
        };
        let followed = vec![
            rec("suivi_gta", 500, "GTA"),
            rec("suivi_valo_petit", 10, "VALORANT"),
            rec("suivi_valo", 300, "VALORANT"),
        ];
        let same = vec![
            rec("autre_valo", 9000, "VALORANT"),
            rec("suivi_valo", 300, "VALORANT"),
        ];
        let top = vec![rec("star", 100_000, "GTA")];
        let r = rank_recommendations(Some("VALORANT"), &followed, &same, &top, "moi", 10);
        let names: Vec<&str> = r.iter().map(|x| x.login.as_str()).collect();
        assert_eq!(
            names,
            [
                "suivi_valo",
                "suivi_valo_petit",
                "autre_valo",
                "suivi_gta",
                "star"
            ]
        );
        let r = rank_recommendations(None, &followed, &[], &top, "suivi_gta", 2);
        assert_eq!(r.len(), 2);
        assert!(r.iter().all(|x| x.login != "suivi_gta"));
    }

    #[test]
    fn requete_des_videos() {
        let q = build_videos_query("xqc").unwrap();
        assert!(q.contains("user(login:\"xqc\")"));
        assert!(q.contains("type:ARCHIVE"));
        assert!(build_videos_query("Mauvais Nom").is_none());
        assert!(build_videos_query("a\"b").is_none());
    }

    #[test]
    fn lecture_des_videos() {
        let body = json!({"data":{"user":{"videos":{"edges":[
            {"node":{"id":"2948350880","title":"Soirée 🎉 ranked","lengthSeconds":11655,
                "createdAt":"2026-12-02T18:00:00Z",
                "previewThumbnailURL":"https://static-cdn.jtvnw.net/x-640x360.jpg"}},
            {"node":{"title":"sans id","lengthSeconds":10,"createdAt":"2026-12-02T18:00:00Z"}}
        ]}}}});
        let v = parse_videos(&body);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].id, "2948350880");
        assert_eq!(v[0].title, "Soirée  ranked");
        assert_eq!(v[0].length_secs, 11655);
        assert_eq!(
            v[0].created_at,
            parse_rfc3339("2026-12-02T18:00:00Z").unwrap()
        );
        assert_eq!(v[0].thumb_url, "https://static-cdn.jtvnw.net/x-640x360.jpg");
        assert!(!v[0].subs_only);
        assert_eq!(v[0].target(), "twitch.tv/videos/2948350880");
    }

    #[test]
    fn clips() {
        let q = build_clips_query("xqc").unwrap();
        assert!(q.contains("user(login:\"xqc\")") && q.contains("clips(first:30"));
        assert!(build_clips_query("a\"b").is_none());
        let body = json!({"data":{"user":{"clips":{"edges":[
            {"node":{"slug":"VivaciousCallous-tcAg_2","title":"GTA 6","durationSeconds":33,
                "createdAt":"2026-11-19T05:44:23Z",
                "thumbnailURL":"https://static-cdn.jtvnw.net/v/thumb-0000000000-1920x1080.jpg"}},
            {"node":{"slug":"a/../b","title":"x","durationSeconds":3,"createdAt":"2026-11-19T05:44:23Z"}},
            {"node":{"slug":"sansdate","title":"x","durationSeconds":3}}
        ]}}}});
        let c = parse_clips(&body);
        assert_eq!(c.len(), 1);
        assert!(c[0].clip);
        assert_eq!(c[0].length_secs, 33);
        assert_eq!(c[0].target(), "clips.twitch.tv/VivaciousCallous-tcAg_2");
        assert_eq!(
            c[0].thumb_url,
            "https://static-cdn.jtvnw.net/v/thumb-0000000000-640x360.jpg"
        );
        assert!(parse_clips(&json!({"data":{"user":null}})).is_empty());
    }

    #[test]
    fn chaine_sans_video() {
        assert!(parse_videos(&json!({"data":{"user":{"videos":{"edges":[]}}}})).is_empty());
        assert!(parse_videos(&json!({"data":{"user":null}})).is_empty());
    }

    #[test]
    fn videos_reservees_aux_abonnes() {
        let ids = vec!["1".to_string(), "2".to_string(), "x\"".to_string()];
        let q = build_restriction_query(&ids);
        assert!(q.contains("v0:videoPlaybackAccessToken(id:\"1\""));
        assert!(q.contains("v1:videoPlaybackAccessToken(id:\"2\""));
        assert!(!q.contains("x\\\""), "identifiant non numérique ignoré");
        let body = json!({"data":{
            "v0":{"value":"{\"chansub\":{\"restricted_bitrates\":[\"1080p60\",\"chunked\"]}}"},
            "v1":{"value":"{\"chansub\":{\"restricted_bitrates\":[]}}"}
        }});
        let r = parse_restrictions(&ids, &body);
        assert!(r.contains("1"));
        assert!(!r.contains("2"));
    }
}
