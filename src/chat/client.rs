//! Connexion IRC Twitch en WebSocket, dans un thread dédié, avec reconnexion automatique.
//! Lecture anonyme par défaut ; avec un jeton valide (droit `chat:edit`), on peut écrire.
use super::parse::{
    parse_badges, parse_color, parse_line, to_chat_message, to_modes, to_refus, to_suppression,
    ChatMessage, Modes, Suppression,
};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::Message;

const URL: &str = "wss://irc-ws.chat.twitch.tv:443";
/// Délai de chaque étape de l'ouverture d'une connexion.
pub(super) const OUVERTURE: Duration = Duration::from_secs(10);
/// Twitch n'a pas pu dire si le jeton est bon : on lit sans compte, et on redemande après ce temps.
const REDEMANDER: Duration = Duration::from_secs(60);
/// Longueur maximale d'un message Twitch.
pub const MAX_LEN: usize = 500;

#[derive(Debug, Clone, PartialEq)]
pub enum ConnState {
    Connecting,
    Connected,
    /// Reconnexion prévue dans N secondes.
    Reconnecting(u64),
}

#[derive(Debug, Clone, PartialEq)]
pub enum AuthState {
    /// Lecture seule, sans compte.
    Anonymous,
    /// Connecté en tant que ce pseudo : l'envoi est possible.
    Authenticated(String),
    /// Jeton refusé ou sans droit d'écriture (message en français).
    Invalid(String),
}

pub enum ChatEvent {
    State(ConnState),
    Auth(AuthState),
    Message(ChatMessage),
    /// Mode « followers-only » de la chaîne (`ROOMSTATE`) : vrai quand il est actif (valeur 0 ou plus, -1 = désactivé).
    FollowersOnly(bool),
    /// Notre compte a-t-il un badge qui dispense du mode followers-only (`USERSTATE`) : modérateur, VIP, diffuseur, abonné, équipe Twitch.
    Exempt(bool),
    /// Notre couleur et nos badges dans ce chat (`USERSTATE`), pour afficher nos messages comme les autres les voient.
    Moi {
        color: Option<(u8, u8, u8)>,
        badges: Vec<String>,
    },
    /// Message ou messages retirés par la modération.
    Suppression(Suppression),
    /// Modes du chat (`ROOMSTATE`) : mode lent, abonnés seulement, emotes seulement.
    Modes(Modes),
    /// Notre dernier message est refusé par Twitch (`msg-id` du `NOTICE`, délai du mode lent s'il est donné).
    Refus(String, Option<u32>),
    /// La chaîne part en raid (EventSub, compte connecté) : destination (login, nom affiché), spectateurs envoyés.
    RaidSortant {
        vers: String,
        nom: String,
        spectateurs: u64,
    },
}

/// Lignes IRC de l'essai des événements du chat (`VELKA_ESSAI_CHAT=1`, version de développement) : abonnement,
/// réabonnement avec message, abonnements offerts, raid entrant, annonce, message supprimé, compte exclu, refus d'envoi
/// (mode lent), modes du chat, puis retour aux modes normaux.
#[cfg(debug_assertions)]
pub fn lignes_essai(canal: &str) -> Vec<String> {
    let c = canal;
    vec![
        format!(
            r"@badges=subscriber/0;color=#8A2BE2;display-name=NouvelAbonne;id=essai1;login=nouvelabonne;msg-id=sub;msg-param-sub-plan=1000;system-msg=NouvelAbonne\ss'est\sabonné\savec\sle\sniveau\s1. :tmi.twitch.tv USERNOTICE #{c}"
        ),
        format!(
            r"@color=#1E90FF;display-name=Fidele;id=essai2;login=fidele;msg-id=resub;msg-param-cumulative-months=14;system-msg=Fidele\ss'est\sabonné\spour\s14\smois\s! :tmi.twitch.tv USERNOTICE #{c} :Quatorze mois déjà, merci pour les lives !"
        ),
        format!(
            r"@color=#FF7F50;display-name=Genereux;id=essai3;login=genereux;msg-id=submysterygift;msg-param-mass-gift-count=5;system-msg=Genereux\soffre\s5\sabonnements\sà\sla\scommunauté\s! :tmi.twitch.tv USERNOTICE #{c}"
        ),
        format!(
            r"@color=#FF7F50;display-name=Genereux;id=essai4;login=genereux;msg-id=subgift;msg-param-recipient-display-name=Chanceux;system-msg=Genereux\soffre\sun\sabonnement\sà\sChanceux\s! :tmi.twitch.tv USERNOTICE #{c}"
        ),
        format!(
            r"@color=#9ACD32;display-name=GrosStreamer;id=essai5;login=grosstreamer;msg-id=raid;msg-param-displayName=GrosStreamer;msg-param-viewerCount=1234;system-msg=1234\sspectateurs\sarrivent\sde\sGrosStreamer\s! :tmi.twitch.tv USERNOTICE #{c}"
        ),
        format!(
            r"@badges=moderator/1;color=#00FF7F;display-name=Moderateur;id=essai6;login=moderateur;msg-id=announcement;msg-param-color=PRIMARY;system-msg= :tmi.twitch.tv USERNOTICE #{c} :Le tournoi commence dans 10 minutes !"
        ),
        format!(
            r"@color=#DAA520;display-name=Insolent;id=essai7;login=insolent :insolent!insolent@insolent.tmi.twitch.tv PRIVMSG #{c} :ce message va être supprimé par la modération"
        ),
        format!(
            r"@login=insolent;target-msg-id=essai7 :tmi.twitch.tv CLEARMSG #{c} :ce message va être supprimé par la modération"
        ),
        format!(
            r"@color=#B22222;display-name=Spammeur;id=essai9;login=spammeur :spammeur!spammeur@spammeur.tmi.twitch.tv PRIVMSG #{c} :achetez des abonnés pas chers"
        ),
        format!(r"@ban-duration=600 :tmi.twitch.tv CLEARCHAT #{c} :spammeur"),
        format!(
            r"@msg-id=msg_slowmode :tmi.twitch.tv NOTICE #{c} :This room is in slow mode and you are sending messages too quickly. You will be able to talk again in 27 seconds."
        ),
        format!(
            r"@emote-only=0;followers-only=10;r9k=0;slow=30;subs-only=1 :tmi.twitch.tv ROOMSTATE #{c}"
        ),
        format!(
            r"@emote-only=0;followers-only=-1;r9k=0;slow=0;subs-only=0 :tmi.twitch.tv ROOMSTATE #{c}"
        ),
    ]
}

/// Événement du chat d'une ligne de l'essai (même lecture que la vraie connexion).
#[cfg(debug_assertions)]
fn evenement_essai(ligne: &str) -> Option<ChatEvent> {
    let m = parse_line(ligne)?;
    match m.command.as_str() {
        "NOTICE" => to_refus(&m).map(|(id, s)| ChatEvent::Refus(id, s)),
        "ROOMSTATE" => to_modes(&m).map(ChatEvent::Modes),
        "CLEARMSG" | "CLEARCHAT" => to_suppression(&m).map(ChatEvent::Suppression),
        _ => to_chat_message(&m, None).map(ChatEvent::Message),
    }
}

/// Rejoue `lignes_essai` dans le chat de `canal`, une ligne toutes les 2 s (version de développement seulement).
#[cfg(debug_assertions)]
pub fn essai_evenements(canal: &str, notify: impl Fn(ChatEvent) + Send + 'static) {
    let lignes = lignes_essai(canal);
    crate::fils::lancer(move || {
        for l in lignes {
            std::thread::sleep(Duration::from_secs(2));
            if let Some(ev) = evenement_essai(&l) {
                notify(ev);
            }
        }
    });
}

/// Valeur de l'étiquette `followers-only` d'un `ROOMSTATE` : actif si 0 (tous les followers) ou plus (minutes).
pub fn followers_only_from_tag(v: &str) -> Option<bool> {
    v.trim().parse::<i64>().ok().map(|n| n >= 0)
}

/// Les badges d'un `USERSTATE` dispensent-ils du mode followers-only ?
pub fn exempt_from_badges(badges: &str) -> bool {
    badges.split(',').any(|b| {
        let set = b.split('/').next().unwrap_or("");
        // VIP : confirmé par l'aide Twitch ; modérateur et diffuseur : constaté. Abonnés (et fondateurs) : non confirmé par
        // la documentation, mais on les laisse écrire plutôt que de bloquer à tort ; Twitch refuse lui-même si besoin.
        matches!(
            set,
            "moderator"
                | "vip"
                | "broadcaster"
                | "subscriber"
                | "founder"
                | "staff"
                | "admin"
                | "global_mod"
        )
    })
}

/// Jeton du compte, vide sans compte. Renouvelé pendant que le chat est ouvert, il sert à la connexion suivante.
pub(super) type Jeton = Mutex<String>;

pub(super) fn lire_jeton(j: &Jeton) -> String {
    j.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub struct ChatClient {
    stop: Arc<AtomicBool>,
    jeton: Arc<Jeton>,
    /// Messages à envoyer : (tags IRC, vides sauf pour une réponse ; texte).
    out: Sender<(String, String)>,
}

impl ChatClient {
    /// `token` vide = lecture anonyme. `notify` est appelé depuis les threads réseau. Compte connecté : le raid qui
    /// part de la chaîne est aussi écouté (`raid::ecouter`), arrêté avec le chat.
    pub fn start(
        login: &str,
        token: &str,
        notify: impl Fn(ChatEvent) + Send + Sync + 'static,
    ) -> ChatClient {
        let stop = Arc::new(AtomicBool::new(false));
        let (out, out_rx) = channel();
        let notify = Arc::new(notify);
        let jeton = Arc::new(Mutex::new(clean_token(token)));
        let (flag, login) = (stop.clone(), login.to_string());
        if !lire_jeton(&jeton).is_empty() {
            let (flag, login, jeton, notify) =
                (flag.clone(), login.clone(), jeton.clone(), notify.clone());
            crate::fils::lancer(move || super::raid::ecouter(&login, &jeton, &flag, &*notify));
        }
        let j = jeton.clone();
        crate::fils::lancer(move || run(&login, &j, &flag, &out_rx, &*notify));
        ChatClient { stop, jeton, out }
    }

    /// Jeton renouvelé : un chat déjà connecté continue et s'en servira à la prochaine connexion ; un chat resté sans compte le reprend
    /// tout de suite. Vide (déconnexion) : le chat repasse en lecture seule.
    pub fn changer_jeton(&self, token: &str) {
        *self.jeton.lock().unwrap_or_else(|e| e.into_inner()) = clean_token(token);
    }

    /// Envoie un message (ignoré si le texte est vide ; sans effet en lecture anonyme). `reponse` : identifiant du
    /// message auquel il répond.
    pub fn send(&self, text: &str, reponse: Option<&str>) {
        if let Some(t) = sanitize_outgoing(text) {
            let _ = self.out.send((reply_tags(reponse), t));
        }
    }
}

impl Drop for ChatClient {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Retire les espaces et le préfixe `oauth:` éventuel.
pub fn clean_token(t: &str) -> String {
    let t = t.trim();
    t.strip_prefix("oauth:").unwrap_or(t).trim().to_string()
}

/// Tags IRC d'une réponse (`@reply-parent-msg-id=<id> `), vides sinon. L'identifiant vient du réseau : seuls les
/// caractères d'un UUID Twitch passent (rien qui puisse fermer le tag ou ajouter une commande).
pub fn reply_tags(reponse: Option<&str>) -> String {
    match reponse {
        Some(id)
            if !id.is_empty()
                && id.len() <= 64
                && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') =>
        {
            format!("@reply-parent-msg-id={id} ")
        }
        _ => String::new(),
    }
}

/// Nettoie un message sortant : une seule ligne, 500 caractères au plus, jamais vide.
pub fn sanitize_outgoing(text: &str) -> Option<String> {
    let one_line: String = text
        .chars()
        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
        .collect();
    let t: String = one_line.trim().chars().take(MAX_LEN).collect();
    (!t.is_empty()).then_some(t)
}

/// Lit la réponse de validation : `(pseudo, a le droit chat:edit)`.
pub fn parse_validate(v: &Value) -> Option<(String, bool)> {
    let login = v.get("login")?.as_str()?.to_string();
    let can_chat = v
        .get("scopes")
        .and_then(Value::as_array)
        .is_some_and(|s| s.iter().any(|x| x.as_str() == Some("chat:edit")));
    Some((login, can_chat))
}

enum Resolved {
    Ok(String),
    Invalid(String),
    /// Réseau indisponible : on réessaiera à la prochaine connexion.
    Unreachable,
}

fn resolve(token: &str) -> Resolved {
    let agent = crate::net::agent_status(Duration::from_secs(8));
    let resp = agent
        .get(crate::auth::VALIDATE_URL)
        .header("Authorization", format!("OAuth {token}"))
        .call();
    match resp {
        Err(_) => Resolved::Unreachable,
        Ok(mut r) if r.status().is_success() => match r
            .body_mut()
            .read_json::<Value>()
            .ok()
            .as_ref()
            .and_then(parse_validate)
        {
            Some((login, true)) => Resolved::Ok(login),
            Some((_, false)) => Resolved::Invalid(
                crate::i18n::tr("Ce jeton n'a pas le droit d'écrire dans le chat (chat:edit).")
                    .into(),
            ),
            None => Resolved::Invalid(
                crate::i18n::tr("Réponse de Twitch inattendue pour ce jeton.").into(),
            ),
        },
        Ok(r) if jeton_refuse(r.status().as_u16()) => Resolved::Invalid(
            crate::i18n::tr("Jeton refusé par Twitch (expiré ou invalide).").into(),
        ),
        // Twitch débordé ou en panne : le jeton n'y est pour rien.
        Ok(_) => Resolved::Unreachable,
    }
}

/// Seules ces réponses disent que le jeton n'est plus bon.
fn jeton_refuse(statut: u16) -> bool {
    matches!(statut, 400 | 401 | 403)
}

/// La session en cours est à refaire : compte déconnecté, ou jeton nouveau alors qu'on lit sans compte.
fn a_reprendre(servi: &str, actuel: &str, authentifie: bool) -> bool {
    servi != actuel && (!authentifie || actuel.is_empty())
}

fn sleep_unless_stopped(stop: &AtomicBool, secs: u64) {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end && !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn run(
    login: &str,
    jeton: &Jeton,
    stop: &AtomicBool,
    out: &Receiver<(String, String)>,
    notify: &dyn Fn(ChatEvent),
) {
    let mut delay = 1u64;
    let mut first = true;
    // `None` : pas encore résolu ; `Some(None)` : lecture anonyme ; `Some(Some(pseudo))` : authentifié.
    let mut identity: Option<Option<String>> = None;
    let mut servi: Option<String> = None;
    while !stop.load(Ordering::Relaxed) {
        let token = lire_jeton(jeton);
        if servi.as_ref() != Some(&token) {
            identity = token.is_empty().then_some(None);
            if token.is_empty() {
                notify(ChatEvent::Auth(AuthState::Anonymous));
            }
            servi = Some(token.clone());
            delay = 1;
        }
        notify(ChatEvent::State(if first {
            ConnState::Connecting
        } else {
            ConnState::Reconnecting(0)
        }));
        first = false;
        if identity.is_none() {
            match resolve(&token) {
                Resolved::Ok(nick) => {
                    notify(ChatEvent::Auth(AuthState::Authenticated(nick.clone())));
                    identity = Some(Some(nick));
                }
                Resolved::Invalid(msg) => {
                    notify(ChatEvent::Auth(AuthState::Invalid(msg)));
                    identity = Some(None);
                }
                Resolved::Unreachable => {} // lecture anonyme cette fois-ci, nouvel essai ensuite
            }
        }
        let nick = identity.clone().flatten();
        let started = Instant::now();
        let (authentifie, inconnu) = (nick.is_some(), identity.is_none());
        let reprendre = || {
            (inconnu && started.elapsed() > REDEMANDER)
                || a_reprendre(&token, &lire_jeton(jeton), authentifie)
        };
        match session(
            login,
            nick.as_deref().map(|n| (n, token.as_str())),
            stop,
            &reprendre,
            out,
            notify,
        ) {
            Ok(()) => {}
            Err(SessionError::AuthFailed) => {
                notify(ChatEvent::Auth(AuthState::Invalid(
                    crate::i18n::tr("Connexion refusée avec ce jeton.").into(),
                )));
                identity = Some(None);
            }
            Err(SessionError::Other(e)) => crate::logging::log(&format!("Chat : {e}")),
        }
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if started.elapsed() > Duration::from_secs(30) {
            delay = 1; // la connexion était stable : on repart de zéro
        }
        notify(ChatEvent::State(ConnState::Reconnecting(delay)));
        sleep_unless_stopped(stop, delay);
        delay = (delay * 2).min(30);
    }
}

enum SessionError {
    AuthFailed,
    Other(String),
}

fn set_read_timeout(ws: &mut Ws) {
    let t = Some(Duration::from_millis(250));
    match ws.get_mut() {
        MaybeTlsStream::Plain(s) => {
            let _ = s.set_read_timeout(t);
        }
        MaybeTlsStream::Rustls(s) => {
            let _ = s.get_mut().set_read_timeout(t);
        }
        _ => {}
    }
}

use crate::net::Ws;

fn send(ws: &mut Ws, s: String) -> Result<(), SessionError> {
    ws.send(Message::text(s))
        .map_err(|e| SessionError::Other(format!("envoi impossible : {e}")))
}

fn session(
    login: &str,
    auth: Option<(&str, &str)>,
    stop: &AtomicBool,
    reprendre: &dyn Fn() -> bool,
    out: &Receiver<(String, String)>,
    notify: &dyn Fn(ChatEvent),
) -> Result<(), SessionError> {
    let ws = crate::net::websocket(URL, OUVERTURE)
        .map_err(|e| SessionError::Other(format!("connexion impossible : {e}")))?;
    session_on(ws, login, auth, stop, reprendre, out, notify, SONDE)
}

/// Connexion morte sans avoir été fermée (veille, changement de réseau) : après `apres` sans rien recevoir, ou au
/// retour d'une veille (heure qui saute de plus de 30 s), le client envoie un PING ; sans réponse sous `delai`, la
/// session se termine pour être reprise. Avant : 6 min de silence attendues (Twitch envoie un PING environ toutes les
/// 5 minutes), chat figé pendant ce temps après une veille.
#[derive(Clone, Copy)]
struct Sonde {
    apres: Duration,
    delai: Duration,
}

const SONDE: Sonde = Sonde {
    apres: Duration::from_secs(60),
    delai: Duration::from_secs(10),
};

/// Session sur une connexion déjà ouverte, jusqu'à `stop` ou tant que `reprendre` est faux ; `sonde` à part pour les essais.
#[allow(clippy::too_many_arguments)]
fn session_on(
    mut ws: Ws,
    login: &str,
    auth: Option<(&str, &str)>,
    stop: &AtomicBool,
    reprendre: &dyn Fn() -> bool,
    out: &Receiver<(String, String)>,
    notify: &dyn Fn(ChatEvent),
    sonde: Sonde,
) -> Result<(), SessionError> {
    set_read_timeout(&mut ws);
    let nano = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    send(&mut ws, "CAP REQ :twitch.tv/tags twitch.tv/commands".into())?;
    // Le jeton n'est jamais journalisé.
    match auth {
        Some((nick, token)) => {
            send(&mut ws, format!("PASS oauth:{token}"))?;
            send(&mut ws, format!("NICK {nick}"))?;
        }
        None => {
            send(&mut ws, "PASS SCHMOOZE".into())?;
            send(&mut ws, format!("NICK justinfan{}", 10_000 + nano % 80_000))?;
        }
    }
    send(&mut ws, format!("JOIN #{login}"))?;
    let my_login = auth.map(|(n, _)| n);
    let mut last_rx = Instant::now();
    // PING envoyé par le client, sans réponse encore ; heure murale du tour précédent (elle compte aussi la veille).
    let mut ping_at: Option<Instant> = None;
    let mut vu = std::time::SystemTime::now();

    while !stop.load(Ordering::Relaxed) && !reprendre() {
        while let Ok((tags, text)) = out.try_recv() {
            if auth.is_some() {
                send(&mut ws, format!("{tags}PRIVMSG #{login} :{text}"))?;
            }
        }
        let now = std::time::SystemTime::now();
        let reveil = now
            .duration_since(vu)
            .is_ok_and(|d| d > Duration::from_secs(30));
        vu = now;
        if ping_at.is_none() && (reveil || last_rx.elapsed() > sonde.apres) {
            send(&mut ws, "PING :tmi.twitch.tv".into())?;
            ping_at = Some(Instant::now());
        }
        let read = ws.read();
        if read.is_ok() {
            last_rx = Instant::now();
            ping_at = None;
        }
        match read {
            Ok(Message::Text(t)) => {
                for line in t.lines() {
                    let Some(m) = parse_line(line) else { continue };
                    match m.command.as_str() {
                        "PING" => {
                            let arg = m.params.first().cloned().unwrap_or_default();
                            send(&mut ws, format!("PONG :{arg}"))?;
                        }
                        "001" => notify(ChatEvent::State(ConnState::Connected)),
                        "RECONNECT" => return Ok(()),
                        "NOTICE"
                            if m.params
                                .last()
                                .is_some_and(|p| p.contains("authentication failed")) =>
                        {
                            return Err(SessionError::AuthFailed);
                        }
                        "NOTICE" => {
                            if let Some((id, secondes)) = to_refus(&m) {
                                notify(ChatEvent::Refus(id, secondes));
                            }
                        }
                        "ROOMSTATE" => {
                            if let Some(on) = m
                                .tags
                                .get("followers-only")
                                .and_then(|v| followers_only_from_tag(v))
                            {
                                notify(ChatEvent::FollowersOnly(on));
                            }
                            if let Some(modes) = to_modes(&m) {
                                notify(ChatEvent::Modes(modes));
                            }
                        }
                        "USERSTATE" => {
                            if let Some(b) = m.tags.get("badges") {
                                notify(ChatEvent::Exempt(exempt_from_badges(b)));
                                notify(ChatEvent::Moi {
                                    color: m.tags.get("color").and_then(|c| parse_color(c)),
                                    badges: parse_badges(b),
                                });
                            }
                        }
                        "CLEARMSG" | "CLEARCHAT" => {
                            if let Some(s) = to_suppression(&m) {
                                notify(ChatEvent::Suppression(s));
                            }
                        }
                        "PRIVMSG" | "USERNOTICE" => {
                            if let Some(c) = to_chat_message(&m, my_login) {
                                notify(ChatEvent::Message(c));
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ok(Message::Close(_)) => return Ok(()),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if let Some(t) = ping_at.filter(|t| t.elapsed() > sonde.delai) {
                    return Err(SessionError::Other(format!(
                        "aucune réponse {} s après un PING, reprise",
                        t.elapsed().as_secs()
                    )));
                }
            }
            Err(e) => return Err(SessionError::Other(format!("connexion perdue : {e}"))),
        }
    }
    let _ = ws.close(None);
    Ok(())
}

#[allow(clippy::disallowed_methods)] // fils des essais
#[cfg(test)]
mod tests {
    #[test]
    fn essai_des_evenements_complet() {
        let lignes = lignes_essai("essai");
        assert!(lignes.len() >= 12);
        for l in &lignes {
            assert!(evenement_essai(l).is_some(), "ligne sans événement : {l}");
        }
    }
    use super::*;
    use serde_json::json;

    /// Serveur WebSocket local : lit les commandes d'ouverture, envoie un PING toutes les `ping` (jamais si `None`),
    /// répond PONG aux PING du client si `pong`, sans jamais fermer la connexion pendant `duree`.
    fn serveur(
        ping: Option<Duration>,
        pong: bool,
        duree: Duration,
    ) -> (std::net::SocketAddr, std::thread::JoinHandle<()>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let h = std::thread::spawn(move || {
            let (tcp, _) = l.accept().unwrap();
            tcp.set_read_timeout(Some(Duration::from_millis(50)))
                .unwrap();
            let mut ws = tungstenite::accept(tcp).unwrap();
            let debut = Instant::now();
            let mut dernier = Instant::now();
            while debut.elapsed() < duree {
                if let Ok(Message::Text(t)) = ws.read() {
                    if pong
                        && t.starts_with("PING")
                        && ws.send(Message::text("PONG :tmi.twitch.tv")).is_err()
                    {
                        return;
                    }
                }
                if ping.is_some_and(|p| dernier.elapsed() >= p) {
                    dernier = Instant::now();
                    if ws.send(Message::text("PING :tmi.twitch.tv")).is_err() {
                        return;
                    }
                }
            }
        });
        (addr, h)
    }

    fn client(addr: std::net::SocketAddr) -> Ws {
        let tcp = std::net::TcpStream::connect(addr).unwrap();
        tungstenite::client(format!("ws://{addr}/"), MaybeTlsStream::Plain(tcp))
            .unwrap()
            .0
    }

    const SONDE_ESSAI: Sonde = Sonde {
        apres: Duration::from_millis(800),
        delai: Duration::from_millis(800),
    };

    #[test]
    fn connexion_muette_reprise() {
        // Serveur qui ne dit rien et ne répond pas au PING : reprise après `apres` + `delai`.
        let (addr, h) = serveur(None, false, Duration::from_secs(4));
        let (stop, (_tx, rx)) = (AtomicBool::new(false), channel::<(String, String)>());
        let debut = Instant::now();
        let non = || false;
        let r = session_on(
            client(addr),
            "x",
            None,
            &stop,
            &non,
            &rx,
            &|_| {},
            SONDE_ESSAI,
        );
        assert!(
            matches!(r, Err(SessionError::Other(_))),
            "session muette terminée"
        );
        assert!(
            debut.elapsed() < Duration::from_secs(3),
            "{:?}",
            debut.elapsed()
        );
        h.join().unwrap();
    }

    #[test]
    fn connexion_vivante_gardee() {
        // PING plus fréquents que le silence maximal : la session dure jusqu'à l'arrêt demandé.
        let (addr, h) = serveur(
            Some(Duration::from_millis(300)),
            false,
            Duration::from_secs(4),
        );
        let (stop, (_tx, rx)) = (AtomicBool::new(false), channel::<(String, String)>());
        let r = std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(2500));
                stop.store(true, Ordering::Relaxed);
            });
            session_on(
                client(addr),
                "x",
                None,
                &stop,
                &|| false,
                &rx,
                &|_| {},
                SONDE_ESSAI,
            )
        });
        assert!(r.is_ok(), "pas de reprise tant que le serveur parle");
        h.join().unwrap();
    }

    #[test]
    fn chat_calme_garde_par_la_sonde() {
        // Aucun message pendant 3 s, mais le serveur répond aux PING du client : la session tient.
        let (addr, h) = serveur(None, true, Duration::from_secs(4));
        let (stop, (_tx, rx)) = (AtomicBool::new(false), channel::<(String, String)>());
        let r = std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(3000));
                stop.store(true, Ordering::Relaxed);
            });
            session_on(
                client(addr),
                "x",
                None,
                &stop,
                &|| false,
                &rx,
                &|_| {},
                SONDE_ESSAI,
            )
        });
        assert!(r.is_ok(), "réponse au PING : connexion gardée");
        h.join().unwrap();
    }

    #[test]
    fn jeton_renouvele_ou_retire() {
        assert!(!a_reprendre("a", "a", false), "rien de neuf");
        assert!(
            a_reprendre("vieux", "neuf", false),
            "lecture seule : reprise"
        );
        assert!(
            !a_reprendre("vieux", "neuf", true),
            "connecté : on ne coupe pas"
        );
        assert!(a_reprendre("a", "", true), "déconnexion");
        assert!(jeton_refuse(401) && !jeton_refuse(429) && !jeton_refuse(503));
    }

    /// Un jeton nouveau pendant une session sans compte y met fin tout de suite, connexion saine comprise.
    #[test]
    fn session_sans_compte_reprise_avec_le_nouveau_jeton() {
        let (addr, h) = serveur(
            Some(Duration::from_millis(100)),
            true,
            Duration::from_secs(2),
        );
        let (stop, (_tx, rx)) = (AtomicBool::new(false), channel::<(String, String)>());
        let jeton: Jeton = Mutex::new("vieux".into());
        let reprendre = || a_reprendre("vieux", &lire_jeton(&jeton), false);
        let t = Instant::now();
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                *jeton.lock().unwrap() = "neuf".into();
            });
            let ws = client(addr);
            let r = session_on(ws, "x", None, &stop, &reprendre, &rx, &|_| {}, SONDE_ESSAI);
            assert!(r.is_ok());
        });
        assert!(
            t.elapsed() < Duration::from_millis(1500),
            "{:?}",
            t.elapsed()
        );
        h.join().unwrap();
    }

    /// Essai réel (réseau), sans compte : `cargo test chat_reel -- --ignored`.
    #[test]
    #[ignore]
    fn chat_reel() {
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let _c = ChatClient::start("twitch", "", move |ev| {
            let _ = tx.lock().unwrap().send(ev);
        });
        let fin = Instant::now() + Duration::from_secs(20);
        let connecte = std::iter::from_fn(|| {
            rx.recv_timeout(fin.saturating_duration_since(Instant::now()))
                .ok()
        })
        .any(|ev| matches!(ev, ChatEvent::State(ConnState::Connected)));
        assert!(connecte);
    }

    #[test]
    fn jeton_nettoye() {
        assert_eq!(clean_token("  oauth:abc123 "), "abc123");
        assert_eq!(clean_token("abc123"), "abc123");
        assert_eq!(clean_token("   "), "");
    }

    #[test]
    fn messages_sortants() {
        assert_eq!(
            sanitize_outgoing("  salut\nça va  ").as_deref(),
            Some("salut ça va")
        );
        assert_eq!(sanitize_outgoing("   \n "), None);
        assert_eq!(
            sanitize_outgoing(&"a".repeat(900)).map(|s| s.len()),
            Some(MAX_LEN)
        );
        assert_eq!(
            reply_tags(Some("b34ccfc7-4977-403a-8a94-33c6bac34fb8")),
            "@reply-parent-msg-id=b34ccfc7-4977-403a-8a94-33c6bac34fb8 "
        );
        assert_eq!(reply_tags(Some("x y PRIVMSG")), "");
        assert_eq!(reply_tags(Some("a;b")), "");
        assert_eq!(reply_tags(Some("")), "");
        assert_eq!(reply_tags(None), "");
    }

    #[test]
    fn mode_followers_only() {
        assert_eq!(followers_only_from_tag("-1"), Some(false));
        assert_eq!(followers_only_from_tag("0"), Some(true));
        assert_eq!(followers_only_from_tag("30"), Some(true));
        assert_eq!(followers_only_from_tag("abc"), None);
        assert!(exempt_from_badges("moderator/1,subscriber/12"));
        assert!(exempt_from_badges("broadcaster/1"));
        assert!(exempt_from_badges("vip/1"));
        assert!(exempt_from_badges("subscriber/3,premium/1"));
        assert!(exempt_from_badges("founder/0"));
        assert!(!exempt_from_badges("premium/1,turbo/1"));
        assert!(!exempt_from_badges(""));
    }

    #[test]
    fn validation() {
        let ok = json!({"login": "moi", "scopes": ["chat:read", "chat:edit"]});
        assert_eq!(parse_validate(&ok), Some(("moi".into(), true)));
        let lecture = json!({"login": "moi", "scopes": ["chat:read"]});
        assert_eq!(parse_validate(&lecture), Some(("moi".into(), false)));
        assert_eq!(parse_validate(&json!({"status": 401})), None);
    }
}
