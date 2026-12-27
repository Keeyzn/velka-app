//! Raid qui part de la chaîne regardée (EventSub `channel.raid`, compte connecté seulement) : connexion WebSocket à
//! EventSub, abonnement au raid de la chaîne, puis `ChatEvent::RaidSortant` quand le raid part. Le jeton n'est jamais
//! journalisé. Twitch : WebSocket = jeton de l'utilisateur ; `channel.raid` ne demande aucune autorisation.
#![cfg_attr(not(test), deny(clippy::indexing_slicing))] // données reçues du réseau
use super::client::{lire_jeton, ChatEvent, Jeton, OUVERTURE};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::Message;

const WS_URL: &str = "wss://eventsub.wss.twitch.tv/ws?keepalive_timeout_seconds=30";
const SUBSCRIPTIONS_URL: &str = "https://api.twitch.tv/helix/eventsub/subscriptions";
const USERS_URL: &str = "https://api.twitch.tv/helix/users?login=";
/// Adresse de reconnexion envoyée par Twitch : acceptée seulement sur ce serveur.
const HOTE_EVENTSUB: &str = "wss://eventsub.wss.twitch.tv/";

/// Avant de reprendre une connexion perdue, doublée à chaque échec ; une connexion qui a tenu `STABLE` la remet à zéro.
const PAUSE: Duration = Duration::from_secs(5);
const STABLE: Duration = Duration::from_secs(60);

/// Message d'EventSub utile à Velka.
#[derive(Debug, PartialEq)]
pub enum Evenement {
    /// Connexion prête : identifiant de session, délai de garde (secondes).
    Bienvenue(String, u64),
    /// Raid parti : chaîne de destination (login, nom affiché), spectateurs envoyés.
    Raid(String, String, u64),
    /// Twitch demande de passer sur une autre connexion (abonnements gardés).
    Reconnexion(String),
    /// Garde (`session_keepalive`) ou message sans intérêt.
    Autre,
}

/// Lit un message texte d'EventSub. `None` : illisible.
pub fn lire(texte: &str) -> Option<Evenement> {
    let v: Value = serde_json::from_str(texte).ok()?;
    let s = |p: &str| v.pointer(p).and_then(Value::as_str);
    Some(match s("/metadata/message_type")? {
        "session_welcome" => Evenement::Bienvenue(
            s("/payload/session/id")?.to_string(),
            v.pointer("/payload/session/keepalive_timeout_seconds")
                .and_then(Value::as_u64)
                .unwrap_or(30),
        ),
        "session_reconnect" => {
            let url = s("/payload/session/reconnect_url")?;
            if !url.starts_with(HOTE_EVENTSUB) {
                return None;
            }
            Evenement::Reconnexion(url.to_string())
        }
        "notification" if s("/payload/subscription/type") == Some("channel.raid") => {
            let vers = s("/payload/event/to_broadcaster_user_login")?;
            crate::login::normalize(vers).filter(|l| l == vers)?;
            Evenement::Raid(
                vers.to_string(),
                s("/payload/event/to_broadcaster_user_name")
                    .unwrap_or(vers)
                    .to_string(),
                v.pointer("/payload/event/viewers")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
            )
        }
        _ => Evenement::Autre,
    })
}

/// Fin d'une connexion.
enum Fin {
    /// Arrêt demandé (chat fermé).
    Arret,
    /// Jeton refusé ou abonnement impossible : rien à réessayer.
    Refus,
    /// Connexion perdue : reprise après une pause, avec un nouvel abonnement.
    Coupure,
    /// Twitch donne une autre adresse : reprise tout de suite, abonnement gardé.
    Ailleurs(String),
}

/// Écoute le raid de `login` jusqu'à `stop` (bloquant : à lancer dans un thread). `notify` depuis ce thread. Jeton refusé : reprise dès
/// qu'il est renouvelé. Jeton retiré (déconnexion) : fin.
pub(super) fn ecouter(login: &str, jeton: &Jeton, stop: &AtomicBool, notify: &dyn Fn(ChatEvent)) {
    loop {
        let token = lire_jeton(jeton);
        if token.is_empty() || stop.load(Ordering::Relaxed) {
            return;
        }
        ecouter_avec(login, &token, stop, notify);
        while lire_jeton(jeton) == token {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}

fn ecouter_avec(login: &str, token: &str, stop: &AtomicBool, notify: &dyn Fn(ChatEvent)) {
    let agent = crate::net::agent_status(Duration::from_secs(10));
    let mut id: Option<String> = None;
    let mut url = WS_URL.to_string();
    let mut abonner = true;
    let mut pause = PAUSE;
    while !stop.load(Ordering::Relaxed) {
        let ouverte = Instant::now();
        let fin = match &id {
            Some(id) => session(&url, abonner, &agent, id, token, stop, notify),
            // Réseau absent à l'ouverture du chat : redemandé, comme après une coupure.
            None => match id_chaine(&agent, login, token) {
                Ok(i) => {
                    id = Some(i);
                    continue;
                }
                Err(fin) => fin,
            },
        };
        if ouverte.elapsed() > STABLE {
            pause = PAUSE;
        }
        match fin {
            Fin::Arret => return,
            Fin::Refus => {
                crate::logging::log("Raid : refusé par Twitch, raid non suivi");
                return;
            }
            Fin::Ailleurs(u) => {
                url = u;
                abonner = false;
            }
            Fin::Coupure => {
                let debut = Instant::now();
                while debut.elapsed() < pause {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
                pause = (pause * 2).min(Duration::from_secs(120));
                url = WS_URL.to_string();
                abonner = true;
            }
        }
    }
}

/// Identifiant Twitch de la chaîne (Helix `users`). `Err` : Twitch refuse, ou n'a pas répondu.
fn id_chaine(agent: &ureq::Agent, login: &str, token: &str) -> Result<String, Fin> {
    if crate::login::normalize(login).as_deref() != Some(login) {
        return Err(Fin::Refus);
    }
    let mut r = agent
        .get(&format!("{USERS_URL}{login}"))
        .header("Authorization", format!("Bearer {token}"))
        .header("Client-Id", crate::auth::client_id())
        .call()
        .map_err(|_| Fin::Coupure)?;
    match r.status().as_u16() {
        200 => {}
        s if crate::net::refus_definitif(s) => return Err(Fin::Refus),
        _ => return Err(Fin::Coupure),
    }
    let v: Value = r.body_mut().read_json().map_err(|_| Fin::Coupure)?;
    v.pointer("/data/0/id")
        .and_then(Value::as_str)
        .filter(|id| id.bytes().all(|b| b.is_ascii_digit()))
        .map(str::to_owned)
        .ok_or(Fin::Refus)
}

/// Une connexion : bienvenue, abonnement (si `abonner`), puis lecture jusqu'à la fin.
#[allow(clippy::too_many_arguments)]
fn session(
    url: &str,
    abonner: bool,
    agent: &ureq::Agent,
    id: &str,
    token: &str,
    stop: &AtomicBool,
    notify: &dyn Fn(ChatEvent),
) -> Fin {
    let Ok(mut ws) = crate::net::websocket(url, OUVERTURE) else {
        return Fin::Coupure;
    };
    if let MaybeTlsStream::Rustls(s) = ws.get_mut() {
        let _ = s
            .get_mut()
            .set_read_timeout(Some(Duration::from_millis(250)));
    }
    let mut garde = Duration::from_secs(40);
    let mut recu = Instant::now();
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = ws.close(None);
            return Fin::Arret;
        }
        // Ni message ni garde dans le délai : connexion perdue (Twitch : se reconnecter et se réabonner).
        if recu.elapsed() > garde {
            return Fin::Coupure;
        }
        let texte = match ws.read() {
            Ok(Message::Text(t)) => t,
            Ok(Message::Close(_)) => return Fin::Coupure,
            Ok(_) => continue,
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue
            }
            Err(_) => return Fin::Coupure,
        };
        recu = Instant::now();
        match lire(&texte) {
            Some(Evenement::Bienvenue(session_id, secondes)) => {
                garde = Duration::from_secs(secondes + 10);
                if abonner {
                    match abonner_raid(agent, id, token, &session_id) {
                        Ok(()) => {}
                        Err(fin) => return fin,
                    }
                }
            }
            Some(Evenement::Raid(vers, nom, spectateurs)) => notify(ChatEvent::RaidSortant {
                vers,
                nom,
                spectateurs,
            }),
            Some(Evenement::Reconnexion(u)) => return Fin::Ailleurs(u),
            Some(Evenement::Autre) | None => {}
        }
    }
}

/// Abonnement au raid qui part de la chaîne `id`, sur la session WebSocket `session_id`.
fn abonner_raid(agent: &ureq::Agent, id: &str, token: &str, session_id: &str) -> Result<(), Fin> {
    let corps = serde_json::json!({
        "type": "channel.raid",
        "version": "1",
        "condition": { "from_broadcaster_user_id": id },
        "transport": { "method": "websocket", "session_id": session_id },
    });
    let r = agent
        .post(SUBSCRIPTIONS_URL)
        .header("Authorization", format!("Bearer {token}"))
        .header("Client-Id", crate::auth::client_id())
        .send_json(&corps)
        .map_err(|_| Fin::Coupure)?;
    match r.status().as_u16() {
        200..=299 => Ok(()),
        400..=404 | 409 => Err(Fin::Refus),
        _ => Err(Fin::Coupure),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_d_eventsub() {
        assert_eq!(
            lire(
                r#"{"metadata":{"message_type":"session_welcome"},"payload":{"session":{"id":"AQoQ","keepalive_timeout_seconds":30}}}"#
            ),
            Some(Evenement::Bienvenue("AQoQ".into(), 30))
        );
        assert_eq!(
            lire(
                r#"{"metadata":{"message_type":"notification"},"payload":{"subscription":{"type":"channel.raid"},"event":{"to_broadcaster_user_login":"gotaga","to_broadcaster_user_name":"Gotaga","viewers":1234}}}"#
            ),
            Some(Evenement::Raid("gotaga".into(), "Gotaga".into(), 1234))
        );
        // Destination au nom invalide : ignorée.
        assert_eq!(
            lire(
                r#"{"metadata":{"message_type":"notification"},"payload":{"subscription":{"type":"channel.raid"},"event":{"to_broadcaster_user_login":"pas un nom!"}}}"#
            ),
            None
        );
        assert_eq!(
            lire(
                r#"{"metadata":{"message_type":"session_reconnect"},"payload":{"session":{"reconnect_url":"wss://eventsub.wss.twitch.tv/ws?id=x"}}}"#
            ),
            Some(Evenement::Reconnexion(
                "wss://eventsub.wss.twitch.tv/ws?id=x".into()
            ))
        );
        // Reconnexion vers un autre serveur : refusée.
        assert_eq!(
            lire(
                r#"{"metadata":{"message_type":"session_reconnect"},"payload":{"session":{"reconnect_url":"wss://exemple.com/ws"}}}"#
            ),
            None
        );
        assert_eq!(
            lire(r#"{"metadata":{"message_type":"session_keepalive"},"payload":{}}"#),
            Some(Evenement::Autre)
        );
        assert_eq!(lire("pas du json"), None);
    }
}
