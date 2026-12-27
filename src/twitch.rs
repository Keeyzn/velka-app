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
/// message). Les symboles (❄ ❅ ★ ♥…) restent : les polices de symboles du système les dessinent (`polices`).
/// Repère aussi le chinois, le japonais et le coréen, pour charger leur police à la demande.
pub fn strip_emoji(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    // Emoji retiré : souvent un séparateur (« AGAIN🎄CLICK HERE »). Entre deux mots il laisse une espace, entre deux
    // espaces il n'en laisse qu'une ; en début ou en fin de texte, rien.
    let mut retire = false;
    for c in s.chars() {
        crate::polices::note_char(c);
        let n = c as u32;
        let invisible = (0xFE00..=0xFE0F).contains(&n)
            || (0x200B..=0x200F).contains(&n)
            || (0x2060..=0x2064).contains(&n)
            || (0xE0000..=0xE007F).contains(&n)
            || n == 0xFEFF;
        if invisible {
            continue;
        }
        if n >= 0x1F000 {
            retire = true;
            continue;
        }
        if std::mem::take(&mut retire) {
            match out.chars().next_back() {
                Some(a) if a.is_whitespace() && c.is_whitespace() => continue,
                Some(a) if !a.is_whitespace() && !c.is_whitespace() => out.push(' '),
                // « 🔥 TITRE » : pas d'espace en tête.
                None if c.is_whitespace() => continue,
                _ => {}
            }
        }
        out.push(c);
    }
    out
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

/// Formate une durée dans la langue courante : « 2 h 14 min » ou « 35 min ».
pub fn format_duration(secs: u64) -> String {
    let (h, m) = (secs / 3600, (secs % 3600) / 60);
    if h > 0 {
        crate::i18n::heures_et_minutes(crate::i18n::tr("{h} h {m} min"), h, m)
    } else {
        crate::i18n::tr("{m} min").replace("{m}", &m.to_string())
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
    avec_donnees(r.body_mut().read_json()?)
}

/// Twitch refuse parfois avec un statut 200 et `"data":null` : c'est un échec, pas une liste vide.
fn avec_donnees(corps: Value) -> Result<Value, ureq::Error> {
    if corps.get("data").is_some_and(Value::is_object) {
        Ok(corps)
    } else {
        Err(ureq::Error::Other("réponse de Twitch sans données".into()))
    }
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
fn by_chunks<T, R>(items: &[T], f: impl Fn(&[T]) -> R + Send + Sync + 'static) -> Vec<R>
where
    T: Clone + Send + 'static,
    R: Send + 'static,
{
    let f = std::sync::Arc::new(f);
    let mut out = Vec::new();
    for groupe in items.chunks(MAX_ALIASES * CHUNKS_AT_ONCE) {
        let f = f.clone();
        let paquets: Vec<Vec<T>> = groupe.chunks(MAX_ALIASES).map(<[T]>::to_vec).collect();
        out.extend(crate::fils::ensemble(paquets, move |c| f(&c)));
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

/// Largeur des photos de profil : dans une liste, et en grand (deux tailles que Twitch prépare).
const PHOTO: u32 = 70;
const GRANDE_PHOTO: u32 = 300;

/// Requête groupée des photos de profil (alias `u0`, `u1`, …). Les noms invalides sont ignorés.
pub fn build_avatar_query(logins: &[String], largeur: u32) -> String {
    let mut q = String::from("query{");
    for (i, l) in logins.iter().enumerate() {
        if crate::login::normalize(l).as_deref() == Some(l.as_str()) {
            q.push_str(&format!(
                "u{i}:user(login:\"{l}\"){{profileImageURL(width:{largeur})}} "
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
/// thread). Un paquet qui échoue n'empêche pas les autres : ses chaînes sont rendues à part, à redemander.
pub fn fetch_avatar_urls(logins: &[String]) -> (HashMap<String, String>, Vec<String>) {
    let paquets = by_chunks(logins, |chunk| {
        match post_query(&build_avatar_query(chunk, PHOTO)) {
            Ok(body) => Ok(parse_avatar_response(chunk, &body)),
            Err(e) => {
                crate::logging::log(&format!("Photos de profil indisponibles : {e}"));
                Err(chunk.to_vec())
            }
        }
    });
    let (mut adresses, mut ratees) = (HashMap::new(), Vec::new());
    for p in paquets {
        match p {
            Ok(a) => adresses.extend(a),
            Err(l) => ratees.extend(l),
        }
    }
    (adresses, ratees)
}

/// Adresse de la photo de profil en grand (bloquant : à appeler depuis un thread).
pub fn fetch_grande_photo(login: &str) -> Option<String> {
    let noms = [login.to_owned()];
    let body = post_query(&build_avatar_query(&noms, GRANDE_PHOTO)).ok()?;
    parse_avatar_response(&noms, &body).remove(login)
}

/// Chaîne proposée par l'autocomplétion de la recherche.
#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub login: String,
    /// Spectateurs si la chaîne est en direct.
    pub viewers: Option<u64>,
    /// Abonnés à la chaîne : ce qui distingue une grande chaîne hors ligne d'un homonyme.
    pub abonnes: Option<u64>,
}

impl Suggestion {
    fn lire(user: &Value) -> Option<Self> {
        let login = user.get("login").and_then(Value::as_str)?;
        (crate::login::normalize(login).as_deref() == Some(login)).then(|| Self {
            login: login.to_owned(),
            viewers: user.pointer("/stream/viewersCount").and_then(Value::as_u64),
            abonnes: user
                .pointer("/followers/totalCount")
                .and_then(Value::as_u64),
        })
    }
}

/// Ce que `Suggestion::lire` attend d'une chaîne.
const CHAMPS_SUGGESTION: &str = "login stream{viewersCount} followers{totalCount}";

/// Fragment utilisable pour l'autocomplétion : 2 à 25 caractères `a-z 0-9 _` et espaces (minuscules). Twitch accepte les
/// espaces et les petites fautes : « jl remmy » trouve `jlremy`.
pub fn suggest_fragment(input: &str) -> Option<String> {
    let f = input.trim().trim_start_matches(['@', '#']).to_lowercase();
    let f = f.split_whitespace().collect::<Vec<_>>().join(" ");
    let permis = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == ' ';
    let ok = (2..=25).contains(&f.len()) && f.chars().all(permis);
    ok.then_some(f)
}

/// Requête d'autocomplétion (la même que celle de la recherche de twitch.tv).
pub fn build_suggest_query(fragment: &str) -> Option<String> {
    let f = suggest_fragment(fragment)?;
    Some(format!(
        "query{{searchSuggestions(queryFragment:\"{f}\",requestID:\"velka\"){{edges{{node{{text content{{__typename ... on SearchSuggestionChannel{{user{{{CHAMPS_SUGGESTION}}}}}}}}}}}}}}}"
    ))
}

/// Chaînes proposées, dans l'ordre de Twitch (les autres types de résultats sont ignorés).
pub fn parse_suggestions(body: &Value) -> Vec<Suggestion> {
    let edges = body
        .pointer("/data/searchSuggestions/edges")
        .and_then(Value::as_array);
    let mut out: Vec<Suggestion> = Vec::new();
    for e in edges.into_iter().flatten() {
        let lue = e.pointer("/node/content/user").and_then(Suggestion::lire);
        if let Some(s) = lue.filter(|s| out.iter().all(|o| o.login != s.login)) {
            out.push(s);
        }
    }
    out
}

/// Celles de ces chaînes qui existent. `noms` : des noms valides.
fn build_noms_query(noms: &[String]) -> String {
    let mut q = String::from("query{");
    for (i, l) in noms.iter().enumerate() {
        q.push_str(&format!("u{i}:user(login:\"{l}\"){{{CHAMPS_SUGGESTION}}} "));
    }
    q.push('}');
    q
}

fn parse_noms(nombre: usize, body: &Value) -> Vec<Suggestion> {
    (0..nombre)
        .filter_map(|i| Suggestion::lire(body.pointer(&format!("/data/u{i}"))?))
        .collect()
}

/// Noms que Twitch propose par leur texte seul, sans dire si c'est une chaîne : presque toutes celles hors ligne (« ZeratoR »
/// pour « zerat »), et des recherches fréquentes. Ceux qui ressemblent à `fragment` et peuvent être un nom de chaîne.
fn noms_a_verifier(fragment: &str, body: &Value) -> Vec<String> {
    use crate::proximite::{proximite, Proximite};
    let edges = body
        .pointer("/data/searchSuggestions/edges")
        .and_then(Value::as_array);
    let connues = parse_suggestions(body);
    let mut out: Vec<String> = Vec::new();
    for e in edges.into_iter().flatten() {
        if e.pointer("/node/content").is_some_and(|c| !c.is_null()) {
            continue;
        }
        let texte = e.pointer("/node/text").and_then(Value::as_str);
        let Some(nom) = texte.and_then(crate::login::normalize) else {
            continue;
        };
        if proximite(fragment, &nom) != Proximite::Autre
            && !out.contains(&nom)
            && !connues.iter().any(|s| s.login == nom)
        {
            out.push(nom);
        }
    }
    out.truncate(MAX_ALIASES);
    out
}

/// Interroge Twitch pour l'autocomplétion (bloquant : à appeler depuis un thread). « zera tor » ne trouve rien, « zerator » si.
/// `partiel` reçoit d'abord ce que la première réponse contient déjà : vérifier les noms hors ligne prend une demande de plus.
pub fn fetch_suggestions(fragment: &str, partiel: impl Fn(Vec<Suggestion>)) -> Vec<Suggestion> {
    let v = suggestions_de(fragment, &partiel);
    if v.is_empty() && fragment.contains(' ') {
        return suggestions_de(&fragment.replace(' ', ""), &partiel);
    }
    v
}

fn suggestions_de(fragment: &str, partiel: &impl Fn(Vec<Suggestion>)) -> Vec<Suggestion> {
    let Some(q) = build_suggest_query(fragment) else {
        return Vec::new();
    };
    match post_query(&q) {
        Ok(body) => {
            let mut v = parse_suggestions(&body);
            let noms = noms_a_verifier(fragment, &body);
            if noms.is_empty() {
                return v;
            }
            if !v.is_empty() {
                partiel(v.clone());
            }
            match post_query(&build_noms_query(&noms)) {
                Ok(b) => v.extend(parse_noms(noms.len(), &b)),
                Err(e) => crate::logging::log(&format!("Chaînes hors ligne non vérifiées : {e}")),
            }
            v
        }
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

/// Langue de diffusion Twitch (`broadcasterLanguages`) d'une langue de l'interface (`i18n::LANGUAGES`).
pub fn langue_twitch(code: &str) -> Option<&'static str> {
    Some(match code {
        "fr" => "FR",
        "en" => "EN",
        "es" => "ES",
        "pt-BR" => "PT",
        "de" => "DE",
        "it" => "IT",
        "nl" => "NL",
        "pl" => "PL",
        "ru" => "RU",
        "uk" => "UK",
        "tr" => "TR",
        "sv" => "SV",
        "da" => "DA",
        "nb" => "NO",
        "fi" => "FI",
        "cs" => "CS",
        "hu" => "HU",
        "el" => "EL",
        "ro" => "RO",
        "vi" => "VI",
        "id" => "ID",
        "ja" => "JA",
        "ko" => "KO",
        "zh-CN" | "zh-TW" => "ZH",
        _ => return None,
    })
}

/// Lives les plus regardés en ce moment, dans une langue de diffusion (`langue_twitch`) ou toutes langues.
pub fn build_populaires_query(langue: Option<&str>) -> String {
    let options = match langue {
        Some(l) if l.chars().all(|c| c.is_ascii_uppercase() || c == '_') => {
            format!(",options:{{broadcasterLanguages:[{l}]}}")
        }
        _ => String::new(),
    };
    format!(
        "query{{streams(first:{POPULAIRES_MAX}{options}){{edges{{node{{viewersCount title createdAt game{{displayName}} broadcaster{{login}}}}}}}}}}"
    )
}

/// Nombre de lives populaires demandés à Twitch (accueil d'un nouvel utilisateur).
pub const POPULAIRES_MAX: usize = 24;

pub fn parse_populaires(body: &Value) -> Vec<(String, LiveStatus)> {
    parse_lives(body, "/data/streams/edges")
}

/// Lives d'une liste de la réponse (`chemin` vers ses `edges`), avec leur statut complet.
fn parse_lives(body: &Value, chemin: &str) -> Vec<(String, LiveStatus)> {
    let mut out: Vec<(String, LiveStatus)> = Vec::new();
    for node in body
        .pointer(chemin)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| e.get("node"))
    {
        let Some(login) = node.pointer("/broadcaster/login").and_then(Value::as_str) else {
            continue;
        };
        if crate::login::normalize(login).as_deref() != Some(login)
            || out.iter().any(|(l, _)| l == login)
        {
            continue;
        }
        let texte = |p: &str| node.pointer(p).and_then(Value::as_str).unwrap_or_default();
        out.push((
            login.to_string(),
            LiveStatus::Live {
                viewers: node
                    .get("viewersCount")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                game: texte("/game/displayName").to_string(),
                title: strip_emoji(texte("/title")),
                started_at: parse_rfc3339(texte("/createdAt")),
            },
        ));
    }
    out
}

/// Lives populaires dans la langue de l'interface ; trop peu (langue peu diffusée) : toutes langues. `None` : pas de réponse.
pub fn fetch_populaires(langue: Option<&str>) -> Option<Vec<(String, LiveStatus)>> {
    let demander = |l: Option<&str>| match post_query(&build_populaires_query(l)) {
        Ok(body) => Some(parse_populaires(&body)),
        Err(e) => {
            crate::logging::log(&format!("Lives populaires indisponibles : {e}"));
            None
        }
    };
    let v = demander(langue)?;
    if langue.is_some() && v.len() < 8 {
        let mut tous = demander(None).unwrap_or_default();
        tous.retain(|(l, _)| !v.iter().any(|(x, _)| x == l));
        return Some(v.into_iter().chain(tous).take(POPULAIRES_MAX).collect());
    }
    Some(v)
}

/// Catégorie (jeu) de la page « Parcourir ».
#[derive(Debug, Clone, PartialEq)]
pub struct Categorie {
    /// Nom exact, pour les requêtes.
    pub nom: String,
    /// Nom affiché.
    pub affiche: String,
    pub spectateurs: u64,
    /// Jaquette 285 × 380 (https), vide si absente.
    pub jaquette: String,
}

/// Les 100 catégories les plus regardées en ce moment. Twitch n'en donne pas plus d'un coup, et refuse la suite sans compte
/// (`after` : « failed integrity check »).
pub const CATEGORIES_REQUETE: &str = "query{games(first:100){edges{node{name displayName viewersCount boxArtURL(width:285,height:380)}}}}";

pub fn parse_categories(body: &Value) -> Vec<Categorie> {
    body.pointer("/data/games/edges")
        .or_else(|| body.pointer("/data/searchCategories/edges"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let n = e.get("node")?;
            let nom = n.get("name")?.as_str()?;
            if !safe_game_name(nom) {
                return None;
            }
            Some(Categorie {
                nom: nom.to_string(),
                affiche: n
                    .get("displayName")
                    .and_then(Value::as_str)
                    .filter(|d| !d.is_empty())
                    .unwrap_or(nom)
                    .to_string(),
                spectateurs: n.get("viewersCount").and_then(Value::as_u64).unwrap_or(0),
                jaquette: https_url(n.get("boxArtURL")),
            })
        })
        .collect()
}

/// Catégories les plus regardées (bloquant). `None` = erreur réseau.
pub fn fetch_categories() -> Option<Vec<Categorie>> {
    match post_query(CATEGORIES_REQUETE) {
        Ok(b) => Some(parse_categories(&b)),
        Err(e) => {
            crate::logging::log(&format!("Catégories indisponibles : {e}"));
            None
        }
    }
}

/// Texte à chercher parmi les catégories : au moins deux caractères, sans rien qui casse la requête.
pub fn jeu_cherche(saisie: &str) -> Option<String> {
    let t = saisie.trim().to_lowercase();
    (t.chars().count() >= 2 && safe_game_name(&t)).then_some(t)
}

pub fn build_jeux_query(saisie: &str) -> Option<String> {
    let t = jeu_cherche(saisie)?;
    Some(format!("query{{searchCategories(query:\"{t}\",first:20){{edges{{node{{name displayName viewersCount boxArtURL(width:285,height:380)}}}}}}}}"))
}

/// Catégories dont le nom ressemble à `saisie`, les plus regardées d'abord. Vide aussi en cas d'erreur.
pub fn fetch_jeux(saisie: &str) -> Vec<Categorie> {
    let Some(q) = build_jeux_query(saisie) else {
        return Vec::new();
    };
    match post_query(&q) {
        Ok(b) => {
            let mut v = parse_categories(&b);
            // Une catégorie que personne ne diffuse n'a rien à montrer.
            v.retain(|c| c.spectateurs > 0);
            v.sort_by_key(|c| std::cmp::Reverse(c.spectateurs));
            v
        }
        Err(e) => {
            crate::logging::log(&format!("Recherche de catégories indisponible : {e}"));
            Vec::new()
        }
    }
}

/// Les 100 lives les plus regardés d'une catégorie (même limite que `CATEGORIES_REQUETE`), dans une langue de diffusion
/// (`langue_twitch`) ou toutes.
pub fn build_lives_categorie_query(jeu: &str, langue: Option<&str>) -> Option<String> {
    if !safe_game_name(jeu) {
        return None;
    }
    let options = match langue {
        Some(l) if l.chars().all(|c| c.is_ascii_uppercase() || c == '_') => {
            format!(",options:{{broadcasterLanguages:[{l}]}}")
        }
        _ => String::new(),
    };
    Some(format!(
        "query{{game(name:\"{jeu}\"){{streams(first:100{options}){{edges{{node{{viewersCount title createdAt game{{displayName}} broadcaster{{login}}}}}}}}}}}}"
    ))
}

/// Lives d'une catégorie (bloquant). `None` = erreur réseau.
pub fn fetch_lives_categorie(jeu: &str, langue: Option<&str>) -> Option<Vec<(String, LiveStatus)>> {
    match post_query(&build_lives_categorie_query(jeu, langue)?) {
        Ok(b) => {
            let mut v = parse_lives(&b, "/data/game/streams/edges");
            // Catégorie sans jeu dans la réponse : son nom, pour la ligne « jeu ● spectateurs ».
            for (_, st) in &mut v {
                if let LiveStatus::Live { game, .. } = st {
                    if game.is_empty() {
                        *game = jeu.to_string();
                    }
                }
            }
            Some(v)
        }
        Err(e) => {
            crate::logging::log(&format!("Lives de la catégorie indisponibles : {e}"));
            None
        }
    }
}

/// Ce que le chat d'une chaîne montre en plus de ses messages : le message épinglé et les étiquettes du live.
#[derive(Debug, PartialEq)]
pub struct AutourDuChat {
    pub epingle: Option<crate::chat::epingle::Epingle>,
    pub etiquettes: Vec<String>,
}

pub fn build_autour_du_chat_query(login: &str) -> Option<String> {
    crate::login::normalize(login).map(|login| {
        format!(
            "query{{user(login:\"{login}\"){{stream{{freeformTags{{name}}}} channel{{pinnedChatMessages{{edges{{node{{id type pinnedBy{{displayName}} pinnedMessage{{content{{fragments{{text content{{... on Emote{{id}}}}}}}} sender{{displayName chatColor}}}}}}}}}}}}}}}}"
        )
    })
}

/// `None` : cette partie de la réponse manque ou a changé de forme.
pub fn parse_autour_du_chat(body: &Value) -> Option<AutourDuChat> {
    let epingles = body.pointer("/data/user/channel/pinnedChatMessages");
    let etiquettes = body
        .pointer("/data/user/stream/freeformTags")
        .and_then(Value::as_array);
    Some(AutourDuChat {
        epingle: crate::chat::epingle::lire(epingles).ok()?,
        etiquettes: etiquettes
            .into_iter()
            .flatten()
            .filter_map(|e| Some(e.get("name")?.as_str()?.to_owned()))
            .collect(),
    })
}

/// Sans compte, comme toutes les demandes d'ici.
pub fn fetch_autour_du_chat(login: &str) -> Option<AutourDuChat> {
    parse_autour_du_chat(&post_query(&build_autour_du_chat_query(login)?).ok()?)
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

/// Live prévu par une chaîne dans son planning Twitch (page « Planning »).
#[derive(Debug, Clone, PartialEq)]
pub struct Prevu {
    pub login: String,
    /// Début prévu (secondes depuis 1970, UTC).
    pub debut: u64,
    pub titre: String,
    pub categorie: String,
}

/// Lives prévus au plus loin : une semaine.
pub const PLANNING_HORIZON: u64 = 7 * 86_400;

/// Requête groupée des plannings (alias `u0`, `u1`, …). Les noms invalides sont ignorés.
pub fn build_planning_query(logins: &[String]) -> String {
    let mut q = String::from("query{");
    for (i, l) in logins.iter().enumerate() {
        if crate::login::normalize(l).as_deref() == Some(l.as_str()) {
            q.push_str(&format!(
                "u{i}:user(login:\"{l}\"){{channel{{schedule{{segments{{startAt title isCancelled categories{{displayName}}}}}}}}}} "
            ));
        }
    }
    q.push('}');
    q
}

/// Lives prévus entre `maintenant` et une semaine plus tard, annulés retirés. `None` : réponse inattendue.
pub fn parse_planning(logins: &[String], body: &Value, maintenant: u64) -> Option<Vec<Prevu>> {
    let data = body.get("data")?;
    let mut out = Vec::new();
    for (i, l) in logins.iter().enumerate() {
        let segments = data
            .pointer(&format!("/u{i}/channel/schedule/segments"))
            .and_then(Value::as_array);
        for s in segments.into_iter().flatten() {
            let Some(debut) = s
                .get("startAt")
                .and_then(Value::as_str)
                .and_then(parse_rfc3339)
            else {
                continue;
            };
            if s.get("isCancelled").and_then(Value::as_bool) == Some(true)
                || debut < maintenant
                || debut > maintenant + PLANNING_HORIZON
            {
                continue;
            }
            out.push(Prevu {
                login: l.clone(),
                debut,
                titre: strip_emoji(s.get("title").and_then(Value::as_str).unwrap_or(""))
                    .trim()
                    .to_string(),
                categorie: s
                    .pointer("/categories/0/displayName")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            });
        }
    }
    Some(out)
}

/// Plannings des chaînes (bloquant : à appeler depuis un thread), triés par heure. `None` si aucun paquet n'a
/// répondu (erreur affichée avec « Réessayer ») ; un paquet en échec n'empêche pas les autres.
pub fn fetch_planning(logins: &[String]) -> Option<Vec<Prevu>> {
    let maintenant = u64::from(commun::now_secs());
    let paquets = by_chunks(logins, move |c| {
        let body = post_query(&build_planning_query(c)).ok()?;
        parse_planning(c, &body, maintenant)
    });
    if !logins.is_empty() && paquets.iter().all(Option::is_none) {
        return None;
    }
    let mut tout: Vec<Prevu> = paquets.into_iter().flatten().flatten().collect();
    tout.sort_by(|a, b| (a.debut, &a.login).cmp(&(b.debut, &b.login)));
    Some(tout)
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
    /// Sorte de vidéo : 0 = rediffusion d'un live (ou clip), 1 = temps fort, 2 = vidéo importée.
    pub sorte: u8,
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

/// Vidéos ou clips demandés : le plus que Twitch donne en une fois. Il refuse la page suivante à qui n'est pas son site.
const AU_PLUS: u8 = 100;

/// Vidéos d'une chaîne (rediffusions, temps forts, vidéos importées), de la plus récente à la plus ancienne.
pub fn build_videos_query(login: &str) -> Option<String> {
    (crate::login::normalize(login).as_deref() == Some(login)).then(|| {
        format!(
            "query{{user(login:\"{login}\"){{videos(first:{AU_PLUS},types:[ARCHIVE,HIGHLIGHT,UPLOAD],sort:TIME){{edges{{node{{id title lengthSeconds createdAt broadcastType previewThumbnailURL(width:640,height:360)}}}}}}}}}}"
        )
    })
}

/// Réponse pour la page « VOD ».
pub enum Vods {
    Liste(Vec<Vod>),
    ChaineInconnue,
}

impl Vods {
    pub fn liste(self) -> Vec<Vod> {
        match self {
            Self::Liste(l) => l,
            Self::ChaineInconnue => Vec::new(),
        }
    }

    /// `quoi` : `videos` ou `clips`. `None` : Twitch a refusé de répondre.
    fn lire(body: &Value, quoi: &str, lire: impl Fn(&Value) -> Vec<Vod>) -> Option<Self> {
        let refuse = body
            .get("errors")
            .and_then(Value::as_array)
            .is_some_and(|e| !e.is_empty());
        match body.pointer("/data/user")? {
            Value::Null if !refuse => Some(Self::ChaineInconnue),
            u if u.get(quoi).is_some_and(|l| !l.is_null()) => Some(Self::Liste(lire(body))),
            _ => None,
        }
    }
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
                sorte: match n.get("broadcastType").and_then(Value::as_str) {
                    Some("HIGHLIGHT") => 1,
                    Some("UPLOAD") => 2,
                    _ => 0,
                },
            })
        })
        .collect()
}

/// Périodes des clips proposées (rang de `VelkaApp::vod_periode`) : dernier jour, semaine, mois, depuis toujours.
pub const PERIODES_CLIPS: [&str; 4] = ["LAST_DAY", "LAST_WEEK", "LAST_MONTH", "ALL_TIME"];

/// Les clips les plus vus de la chaîne sur la période (`PERIODES_CLIPS[periode]`).
pub fn build_clips_query(login: &str, periode: usize) -> Option<String> {
    let periode = PERIODES_CLIPS.get(periode)?;
    (crate::login::normalize(login).as_deref() == Some(login)).then(|| {
        format!(
            "query{{user(login:\"{login}\"){{clips(first:{AU_PLUS},criteria:{{period:{periode},sort:VIEWS_DESC}}){{edges{{node{{slug title durationSeconds createdAt thumbnailURL}}}}}}}}}}"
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
                sorte: 0,
            })
        })
        .collect()
}

/// Clips d'une chaîne (bloquant : à appeler depuis un thread). `None` = erreur réseau, ou Twitch refuse.
pub fn fetch_clips(login: &str, periode: usize) -> Option<Vods> {
    match post_query(&build_clips_query(login, periode)?) {
        Ok(b) => Vods::lire(&b, "clips", parse_clips),
        Err(e) => {
            crate::logging::log(&format!("Clips indisponibles : {e}"));
            None
        }
    }
}

/// Messages du chat d'une VOD autour de `offset` (secondes depuis le début) : le chat rejoué. Environ 60 messages par
/// réponse, à partir d'un peu avant `offset`.
pub fn build_commentaires_query(video: &str, offset: u64) -> Option<String> {
    (!video.is_empty() && video.len() <= 20 && video.chars().all(|c| c.is_ascii_digit())).then(|| {
        format!(
            "query{{video(id:\"{video}\"){{comments(contentOffsetSeconds:{offset}){{edges{{node{{id contentOffsetSeconds commenter{{login displayName}} message{{userColor fragments{{text emote{{emoteID}}}} userBadges{{setID version}}}}}}}}}}}}}}"
        )
    })
}

fn build_video_query(video: &str) -> Option<String> {
    let ok = !video.is_empty() && video.len() <= 20 && video.bytes().all(|b| b.is_ascii_digit());
    ok.then(|| format!("query{{video(id:\"{video}\"){{id}}}}"))
}

/// Twitch connaît toujours cette vidéo (bloquant). Faux aussi si on n'a pas pu le demander.
pub fn video_existe(video: &str) -> bool {
    let reponse = build_video_query(video).and_then(|q| post_query(&q).ok());
    reponse.is_some_and(|r| {
        r.pointer("/data/video/id")
            .is_some_and(|id| id.as_str() == Some(video))
    })
}

/// Messages lisibles de la réponse, avec leur instant dans la VOD (secondes) ; triés par instant.
pub fn parse_commentaires(body: &Value) -> Vec<(u64, crate::chat::parse::ChatMessage)> {
    use crate::chat::parse::{parse_color, ChatMessage, Segment};
    let mut out: Vec<(u64, ChatMessage)> = body
        .pointer("/data/video/comments/edges")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let n = e.get("node")?;
            let offset = n.get("contentOffsetSeconds")?.as_u64()?;
            let login = n.pointer("/commenter/login")?.as_str()?;
            crate::login::normalize(login).filter(|l| l == login)?;
            let user = n
                .pointer("/commenter/displayName")
                .and_then(Value::as_str)
                .filter(|d| !d.is_empty())
                .unwrap_or(login);
            let mut segments: Vec<Segment> = Vec::new();
            for f in n.pointer("/message/fragments")?.as_array()? {
                let texte = f.get("text").and_then(Value::as_str).unwrap_or_default();
                let emote = f
                    .pointer("/emote/emoteID")
                    .and_then(Value::as_str)
                    .filter(|id| {
                        !id.is_empty()
                            && id.len() <= 64
                            && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                    });
                match emote {
                    Some(id) => segments.push(Segment::Emote {
                        id: id.to_string(),
                        name: texte.to_string(),
                    }),
                    None => segments.extend(crate::chat::parse::build_segments(texte, &[])),
                }
            }
            let badges = n
                .pointer("/message/userBadges")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|b| {
                    let (set, v) = (b.get("setID")?.as_str()?, b.get("version")?.as_str()?);
                    (!set.is_empty()).then(|| format!("{set}/{v}"))
                })
                .take(6)
                .collect();
            Some((
                offset,
                ChatMessage {
                    id: n
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    user: user.to_string(),
                    login: login.to_string(),
                    color: n
                        .pointer("/message/userColor")
                        .and_then(Value::as_str)
                        .and_then(parse_color),
                    segments,
                    badges,
                    ..Default::default()
                },
            ))
        })
        .collect();
    out.sort_by_key(|(o, _)| *o);
    out
}

/// Chat rejoué d'une VOD (bloquant : à appeler depuis un thread). `None` = erreur réseau.
pub fn fetch_commentaires(
    video: &str,
    offset: u64,
) -> Option<Vec<(u64, crate::chat::parse::ChatMessage)>> {
    match post_query(&build_commentaires_query(video, offset)?) {
        Ok(b) => Some(parse_commentaires(&b)),
        Err(e) => {
            crate::logging::log(&format!("Chat de la VOD indisponible : {e}"));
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

/// VOD d'une chaîne (bloquant : à appeler depuis un thread). `None` = erreur réseau, ou Twitch refuse.
/// Une vérification d'abonnement qui échoue laisse la VOD lisible (la lecture dira alors pourquoi elle échoue).
pub fn fetch_videos(login: &str) -> Option<Vods> {
    let body = match post_query(&build_videos_query(login)?) {
        Ok(b) => b,
        Err(e) => {
            crate::logging::log(&format!("VOD indisponibles : {e}"));
            return None;
        }
    };
    let Vods::Liste(mut vods) = Vods::lire(&body, "videos", parse_videos)? else {
        return Some(Vods::ChaineInconnue);
    };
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
    Some(Vods::Liste(vods))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn message_epingle_et_etiquettes() {
        assert_eq!(build_autour_du_chat_query("a\"b"), None);
        assert!(build_autour_du_chat_query("Lune")
            .unwrap()
            .contains("(login:\"lune\")"));
        let corps = json!({"data": {"user": {
            "stream": {"freeformTags": [{"name": "Français"}, {"name": "Rerun"}, {}]},
            "channel": {"pinnedChatMessages": {"edges": []}}
        }}});
        let x = parse_autour_du_chat(&corps).unwrap();
        assert_eq!(
            (x.epingle, x.etiquettes),
            (None, vec!["Français".into(), "Rerun".into()])
        );
        // Hors ligne : pas d'étiquettes. Twitch refuse, ou répond autrement : un échec, pas « rien d'épinglé ».
        let hors_ligne = json!({"data": {"user": {"stream": null, "channel": {"pinnedChatMessages": {"edges": []}}}}});
        assert_eq!(
            parse_autour_du_chat(&hors_ligne).unwrap().etiquettes,
            Vec::<String>::new()
        );
        let refus = json!({"errors": [{"message": "x"}], "data": {"user": null}});
        assert_eq!(parse_autour_du_chat(&refus), None);
    }

    #[test]
    fn planning_semaine_sans_annules() {
        let logins = vec![
            "caedrel".to_string(),
            "gotaga".to_string(),
            "absent".to_string(),
        ];
        let maintenant = parse_rfc3339("2026-12-20T10:00:00Z").unwrap();
        let body = json!({"data": {
            "u0": {"channel": {"schedule": {"segments": [
                {"startAt": "2026-12-20T13:00:00Z", "title": " LEC ", "isCancelled": false,
                 "categories": [{"displayName": "League of Legends"}]},
                {"startAt": "2026-12-21T13:00:00Z", "title": "Annulé", "isCancelled": true, "categories": []},
                {"startAt": "2026-12-20T09:00:00Z", "title": "Déjà passé", "isCancelled": false, "categories": []},
                {"startAt": "2026-12-28T13:00:00Z", "title": "Trop loin", "isCancelled": false, "categories": []},
                {"startAt": "pas une date", "title": "Abîmé"}
            ]}}},
            "u1": {"channel": {"schedule": {"segments": null}}},
            "u2": null
        }});
        let p = parse_planning(&logins, &body, maintenant).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].login, "caedrel");
        assert_eq!(p[0].titre, "LEC");
        assert_eq!(p[0].categorie, "League of Legends");
        assert_eq!(p[0].debut, maintenant + 3 * 3600);
        assert!(parse_planning(&logins, &json!({"errors": []}), maintenant).is_none());
        assert!(build_planning_query(&["Pas un nom!".to_string()]) == "query{}");
    }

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
        static EN_COURS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        static PIC: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let items: Vec<u32> = (0..95).collect();
        let r = by_chunks(&items, |c| {
            use std::sync::atomic::Ordering::SeqCst;
            let n = EN_COURS.fetch_add(1, SeqCst) + 1;
            PIC.fetch_max(n, SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(20));
            EN_COURS.fetch_sub(1, SeqCst);
            c[0]
        });
        assert_eq!(r, (0..10).map(|i| i * 10).collect::<Vec<u32>>());
        assert!(PIC.load(std::sync::atomic::Ordering::SeqCst) <= CHUNKS_AT_ONCE);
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
        // Emoji séparateur : les mots ne se collent pas, et pas d'espace double (titre réel du 18/12/2026).
        assert_eq!(
            strip_emoji("\u{1F384}BUILDING AGAIN\u{1F384}CLICK HERE\u{1F384}DAY 1/7\u{1F384}"),
            "BUILDING AGAIN CLICK HERE DAY 1/7"
        );
        assert_eq!(
            strip_emoji("80K RECAUDADOS \u{1F525} PAQUETE"),
            "80K RECAUDADOS PAQUETE"
        );
        assert_eq!(strip_emoji("GG \u{1F389}\u{1F389} bien"), "GG bien");
        assert_eq!(strip_emoji("ok \u{1F44D}\u{FE0F}"), "ok ");
        assert_eq!(strip_emoji("\u{1F525} LES WINTER"), "LES WINTER");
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
            assert!(
                build_avatar_query(c, PHOTO)
                    .matches("profileImageURL")
                    .count()
                    <= MAX_ALIASES
            );
        }
    }

    #[test]
    fn refus_sans_donnees() {
        assert!(avec_donnees(json!({"errors":[{"message":"x"}],"data":null})).is_err());
        assert!(avec_donnees(json!({"errors":[]})).is_err());
        assert!(avec_donnees(json!([1])).is_err());
        assert!(avec_donnees(json!({"data":{"u0":null}})).is_ok());
    }

    #[test]
    fn requete_photos() {
        let noms = ["xqc".into(), "Mauvais Nom".into(), "a_b".into()];
        let q = build_avatar_query(&noms, PHOTO);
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
        let q = build_suggest_query(" JL   Remmy ").unwrap();
        assert!(q.contains("queryFragment:\"jl remmy\""));
        let nombre = |c: char| q.matches(c).count();
        assert_eq!(nombre('{'), nombre('}'), "{q}");
    }

    #[test]
    fn reponse_autocompletion() {
        let body = json!({"data": {"searchSuggestions": {"edges": [
            {"node": {"content": {"__typename": "SearchSuggestionChannel", "user": {"login": "chaine_test", "stream": {"viewersCount": 41519}, "followers": {"totalCount": 7}}}}},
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
                viewers: Some(41519),
                abonnes: Some(7),
            }
        );
        assert_eq!((r[1].viewers, r[1].abonnes), (None, None));
        assert!(parse_suggestions(&json!({"errors": []})).is_empty());
    }

    #[test]
    fn video_demandee_par_son_numero() {
        let q = build_video_query("2404404").unwrap();
        assert_eq!(q, "query{video(id:\"2404404\"){id}}");
        for faux in ["", "12\"){id}", "abc", "123456789012345678901"] {
            assert_eq!(build_video_query(faux), None, "{faux}");
        }
    }

    /// Les chaînes hors ligne n'arrivent que par leur texte.
    #[test]
    fn noms_sans_chaine_a_verifier() {
        let texte = |t: &str| json!({"node": {"text": t, "content": null}});
        let body = json!({"data": {"searchSuggestions": {"edges": [
            {"node": {"text": "ZeratoR_247", "content": {"__typename": "SearchSuggestionChannel", "user": {"login": "zerator_247", "stream": {"viewersCount": 5}}}}},
            {"node": {"text": "Zeraora", "content": {"__typename": "SearchSuggestionCategory"}}},
            texte("ZeratoR"), texte("zerator"), texte("zerator_247"), texte("zerator 247"), texte("KaiCenat"), texte("제라")
        ]}}});
        assert_eq!(noms_a_verifier("zera", &body), ["zerator"]);
        let q = build_noms_query(&["zerator".into(), "zeraa".into()]);
        assert!(q.contains("u1:user(login:\"zeraa\"){login stream{viewersCount}"));
        let body = json!({"data": {"u0": null, "u1": {"login": "zeraa", "stream": null, "followers": {"totalCount": 3}}}});
        let trouvees = parse_noms(2, &body);
        assert_eq!(
            trouvees.len(),
            1,
            "une chaîne qui n'existe pas n'est pas proposée"
        );
        assert_eq!(
            (trouvees[0].login.as_str(), trouvees[0].abonnes),
            ("zeraa", Some(3))
        );
        assert!(noms_a_verifier("zera", &json!({"errors": []})).is_empty());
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
    fn parcourir() {
        let body = json!({"data":{"games":{"edges":[
            {"node":{"name":"Just Chatting","displayName":"Just Chatting","viewersCount":374000,
                "boxArtURL":"https://static-cdn.jtvnw.net/ttv-boxart/509658-144x192.jpg"}},
            {"node":{"name":"a\"b","viewersCount":3}},
            {"node":{"name":"Rocket League","displayName":"","viewersCount":5,"boxArtURL":"http://x"}}
        ]}}});
        let c = parse_categories(&body);
        assert_eq!(c.len(), 2, "nom dangereux pour une requête : ignoré");
        assert_eq!(
            (c[0].spectateurs, c[0].jaquette.as_str()),
            (
                374000,
                "https://static-cdn.jtvnw.net/ttv-boxart/509658-144x192.jpg"
            )
        );
        assert_eq!(
            (c[1].affiche.as_str(), c[1].jaquette.as_str()),
            ("Rocket League", "")
        );
        let q = build_lives_categorie_query("Just Chatting", Some("FR")).unwrap();
        assert!(q.contains(
            "game(name:\"Just Chatting\"){streams(first:100,options:{broadcasterLanguages:[FR]})"
        ));
        assert!(!build_lives_categorie_query("Just Chatting", None)
            .unwrap()
            .contains("options"));
        assert!(build_lives_categorie_query("a\"b", None).is_none());
        let lives = json!({"data":{"game":{"streams":{"edges":[
            {"node":{"viewersCount":1050,"title":"Repreneurs","createdAt":"2026-12-18T17:42:24Z","broadcaster":{"login":"chez_lex"}}}
        ]}}}});
        assert_eq!(parse_lives(&lives, "/data/game/streams/edges").len(), 1);
    }

    #[test]
    fn lives_populaires() {
        assert_eq!(langue_twitch("nb"), Some("NO"));
        assert_eq!(langue_twitch("zh-TW"), Some("ZH"));
        assert_eq!(langue_twitch("xx"), None);
        for (code, _) in crate::i18n::LANGUAGES.iter().map(|l| (l.code, ())) {
            assert!(
                langue_twitch(code).is_some(),
                "langue de diffusion pour {code}"
            );
        }
        let q = build_populaires_query(Some("FR"));
        assert!(q.contains("streams(first:24,options:{broadcasterLanguages:[FR]})"));
        assert!(!build_populaires_query(Some("FR]){x}")).contains("options"));
        assert!(build_populaires_query(None).starts_with("query{streams(first:24){"));
        let body = json!({"data":{"streams":{"edges":[
            {"node":{"viewersCount":45479,"title":"LE JOUR \u{1F389} DE GLOIRE","createdAt":"2026-12-18T15:00:00Z",
                "game":{"displayName":"IRL"},"broadcaster":{"login":"youladecadd"}}},
            {"node":{"viewersCount":3,"title":"doublon","broadcaster":{"login":"youladecadd"}}},
            {"node":{"viewersCount":3,"title":"mauvais","broadcaster":{"login":"Pas Valide"}}},
            {"node":{"viewersCount":7,"broadcaster":{"login":"sansjeu"}}}
        ]}}});
        let v = parse_populaires(&body);
        assert_eq!(v.len(), 2);
        assert_eq!(
            v[0],
            (
                "youladecadd".to_string(),
                LiveStatus::Live {
                    viewers: 45479,
                    game: "IRL".into(),
                    title: "LE JOUR DE GLOIRE".into(),
                    started_at: parse_rfc3339("2026-12-18T15:00:00Z"),
                }
            )
        );
        assert!(
            matches!(&v[1].1, LiveStatus::Live { game, title, started_at: None, .. } if game.is_empty() && title.is_empty())
        );
    }

    /// Essai réel (réseau) : `cargo test chat_rejoue_reel -- --ignored`. VOD publique de ZeratoR du 13/12/2026 ; si elle
    /// a expiré, en prendre une autre (onglet VOD).
    #[test]
    #[ignore]
    fn chat_rejoue_reel() {
        let v = fetch_commentaires("2958725980", 600).expect("Twitch répond");
        assert!(v.len() > 10, "{} messages", v.len());
        assert!(v.windows(2).all(|w| w[0].0 <= w[1].0));
        assert!(v.iter().any(|(o, _)| *o >= 600));
    }

    #[test]
    fn chat_rejoue() {
        assert!(build_commentaires_query("2958725980", 600)
            .unwrap()
            .contains("comments(contentOffsetSeconds:600)"));
        assert!(
            build_commentaires_query("12\"x", 0).is_none()
                && build_commentaires_query("", 0).is_none()
        );
        let body = json!({"data":{"video":{"comments":{"edges":[
            {"node":{"id":"b","contentOffsetSeconds":553,"commenter":{"login":"otrubs","displayName":"otrubs"},
                "message":{"userColor":"#FF0000","fragments":[{"text":"qq https://x.test","emote":null}],
                "userBadges":[{"setID":"","version":""},{"setID":"golden-iguana","version":"1"}]}}},
            {"node":{"id":"a","contentOffsetSeconds":543,"commenter":{"login":"xarendal_","displayName":"Xarendal_"},
                "message":{"userColor":null,"fragments":[{"text":"Riz eau ","emote":null},{"text":"LUL","emote":{"emoteID":"425618"}}],
                "userBadges":[]}}},
            {"node":{"id":"c","contentOffsetSeconds":560,"commenter":null,"message":{"fragments":[]}}},
            {"node":{"id":"d","contentOffsetSeconds":561,"commenter":{"login":"Pas Valide"},"message":{"fragments":[]}}}
        ]}}}});
        let v = parse_commentaires(&body);
        assert_eq!(
            v.len(),
            2,
            "commentateur absent ou pseudo invalide : ignoré"
        );
        assert_eq!(v[0].0, 543, "triés par instant");
        let (_, m) = &v[0];
        assert_eq!(
            (m.user.as_str(), m.login.as_str(), m.id.as_str()),
            ("Xarendal_", "xarendal_", "a")
        );
        assert!(m.segments.contains(&crate::chat::parse::Segment::Emote {
            id: "425618".into(),
            name: "LUL".into()
        }));
        assert_eq!(v[1].1.color, Some((255, 0, 0)));
        assert_eq!(v[1].1.badges, vec!["golden-iguana/1".to_string()]);
        assert!(v[1]
            .1
            .segments
            .contains(&crate::chat::parse::Segment::Link("https://x.test".into())));
    }

    #[test]
    fn requete_des_videos() {
        let q = build_videos_query("xqc").unwrap();
        assert!(q.contains("user(login:\"xqc\")") && q.contains("videos(first:100,"));
        assert!(q.contains("types:[ARCHIVE,HIGHLIGHT,UPLOAD]"));
        assert!(build_videos_query("Mauvais Nom").is_none());
        assert!(build_videos_query("a\"b").is_none());
    }

    #[test]
    fn chaine_inconnue_ou_refus() {
        let lire = |b: Value| Vods::lire(&b, "videos", parse_videos);
        let inconnue = lire(json!({"data":{"user":null}}));
        assert!(matches!(inconnue, Some(Vods::ChaineInconnue)));
        let vide = lire(json!({"data":{"user":{"videos":{"edges":[]}}}}));
        assert!(matches!(vide, Some(Vods::Liste(l)) if l.is_empty()));
        // Contrôle refusé : ce n'est pas une liste vide.
        let refus = json!({"errors":[{"message":"failed integrity check"}],"data":{"user":{"videos":null}}});
        assert!(lire(refus).is_none());
        assert!(lire(json!({"errors":[{"message":"x"}],"data":{"user":null}})).is_none());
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
        assert_eq!(v[0].title, "Soirée ranked");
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
        let q = build_clips_query("xqc", 2).unwrap();
        assert!(q.contains("user(login:\"xqc\")") && q.contains("clips(first:100,"));
        assert!(q.contains("period:LAST_MONTH"));
        assert!(build_clips_query("xqc", 9).is_none());
        assert!(build_clips_query("a\"b", 2).is_none());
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
