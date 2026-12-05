//! Lancement et suivi de Streamlink en processus de fond invisible.
//! Streamlink expose le flux sur un serveur HTTP local (127.0.0.1), lu ensuite par libmpv.
#![cfg_attr(not(test), deny(clippy::indexing_slicing))] // données reçues du réseau : aucune indexation qui panique
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    /// Le serveur local répond : on peut ouvrir `http://127.0.0.1:<port>/`.
    Ready(u16),
    /// Streamlink signale une coupure du flux (`true`) ou sa reprise (`false`).
    Break(bool),
    /// Streamlink s'est arrêté ou n'a pas démarré à temps.
    Failed(StreamError),
}

#[derive(Debug, Clone, PartialEq)]
pub enum StreamError {
    Offline,
    Network,
    /// Aucune connexion Internet (sonde `net::internet_up` négative après l'échec du flux).
    NoInternet,
    Timeout,
    /// VOD réservée aux abonnés (« Manifest is restricted ») : illisible sans jeton du compte.
    SubsOnly,
    /// VOD supprimée ou introuvable.
    VodGone,
    Other(String),
}

impl StreamError {
    pub fn message(&self) -> String {
        match self {
            StreamError::SubsOnly => {
                crate::i18n::tr("Cette vidéo est réservée aux abonnés.").into()
            }
            StreamError::VodGone => crate::i18n::tr("Cette vidéo n'est plus disponible.").into(),
            StreamError::Offline => crate::i18n::tr("La chaîne est hors ligne.").into(),
            StreamError::Network => {
                crate::i18n::tr("Pas de connexion à Twitch. Vérifiez votre réseau.").into()
            }
            StreamError::NoInternet => crate::i18n::tr("Pas de connexion Internet.").into(),
            StreamError::Timeout => crate::i18n::tr("Le flux met trop de temps à démarrer.").into(),
            StreamError::Other(m) => {
                format!("{} {m}", crate::i18n::tr("Le flux s'est interrompu :"))
            }
        }
    }
}

/// Spécification de qualité Streamlink pour l'indice des réglages (0 à 3).
pub fn quality_spec(q: u8) -> &'static str {
    match q {
        1 => "720p60,720p,best",
        2 => "480p,best",
        3 => "audio_only,audio",
        4 => "1080p60,1080p,best",
        _ => "best",
    }
}

/// Arguments fixes de Streamlink. Port 0 : Streamlink ouvre lui-même un port libre et l'écrit dans sa sortie
/// (`server_port`), sans fenêtre entre le choix du port et son ouverture.
pub const STREAMLINK_ARGS: &[&str] = &[
    "--loglevel=info",
    "--stream-segment-threads=2",
    "--player-external-http",
    "--player-external-http-interface=127.0.0.1",
    "--player-external-http-port=0",
];

/// Arguments de Streamlink pour une chaîne. `codecs_avances` : annonce H.265 et AV1 à Twitch, qui propose alors les
/// flux en 1440p des chaînes diffusées avec ces codecs (sinon Twitch s'arrête au « source » en H.264).
pub fn build_args(
    login: &str,
    quality: u8,
    low_latency: bool,
    codecs_avances: bool,
) -> Vec<String> {
    let mut a: Vec<String> = STREAMLINK_ARGS.iter().map(|s| s.to_string()).collect();
    if low_latency {
        a.push("--twitch-low-latency".into());
    }
    if codecs_avances {
        a.push("--twitch-supported-codecs=h264,h265,av1".into());
    }
    a.push(format!("twitch.tv/{login}"));
    a.push(quality_spec(quality).into());
    a
}

/// Arguments de Streamlink pour obtenir l'adresse d'une VOD (HLS) ou d'un clip (mp4), lue ensuite directement par
/// libmpv (déplacement libre dans la vidéo). Pas de serveur local ni de jeton du compte. `target` : `Vod::target`.
pub fn build_vod_args(target: &str, quality: u8) -> Vec<String> {
    vec![
        "--loglevel=info".into(),
        "--stream-url".into(),
        target.to_string(),
        vod_quality_spec(quality).into(),
    ]
}

/// Qualité Streamlink pour une VOD ou un clip : leurs flux portent toujours la cadence (`480p30`, `720p60`), et un
/// clip n'a pas de flux audio seul (repli sur la plus petite vidéo plutôt qu'un faux « vidéo indisponible »).
pub fn vod_quality_spec(q: u8) -> &'static str {
    match q {
        1 => "720p60,720p30,720p,best",
        2 => "480p30,480p,best",
        3 => "audio_only,audio,worst",
        4 => "1080p60,1080p30,1080p,best",
        _ => "best",
    }
}

/// Adresse HLS écrite par `--stream-url` : dernière ligne en `https://`, sans espace.
pub fn vod_url(out: &str) -> Option<String> {
    out.lines()
        .map(str::trim)
        .rev()
        .find(|l| l.starts_with("https://"))
        .filter(|l| !l.chars().any(char::is_whitespace))
        .map(str::to_string)
}

/// Erreur d'une VOD d'après la sortie de Streamlink.
pub fn vod_failure(lines: &[String]) -> StreamError {
    let all = lines.join("\n").to_lowercase();
    if all.contains("restricted") || all.contains("subscriber") {
        StreamError::SubsOnly
    } else if all.contains("no playable streams") || all.contains("404") {
        StreamError::VodGone
    } else {
        classify_failure(lines)
    }
}

/// Lance Streamlink et attend l'adresse HLS de la VOD (bloquant : à appeler depuis un thread ; 20 s au plus).
/// `stop` passé à `true` : Streamlink est arrêté tout de suite.
pub fn resolve_vod(
    exe: &Path,
    args: &[String],
    stop: &std::sync::atomic::AtomicBool,
) -> Result<String, StreamError> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    crate::procs::die_with_parent(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| {
        StreamError::Other(format!(
            "{} {e}",
            crate::i18n::tr("Impossible de lancer Streamlink :")
        ))
    })?;
    crate::procs::attach(&child);
    let lire = |r: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut s = String::new();
            if let Some(mut r) = r {
                let _ = r.read_to_string(&mut s);
            }
            s
        })
    };
    let out = lire(child.stdout.take().map(|r| Box::new(r) as _));
    let err = lire(child.stderr.take().map(|r| Box::new(r) as _));
    let debut = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None)
                if debut.elapsed() < Duration::from_secs(20)
                    && !stop.load(std::sync::atomic::Ordering::Relaxed) =>
            {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(StreamError::Timeout);
            }
        }
    }
    let text = format!(
        "{}\n{}",
        out.join().unwrap_or_default(),
        err.join().unwrap_or_default()
    );
    vod_url(&text).ok_or_else(|| {
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        vod_failure(&lines)
    })
}

/// Port du serveur local annoncé par Streamlink (« [cli][info]  http://127.0.0.1:64050/ »). Seule l'adresse
/// 127.0.0.1 est acceptée.
pub fn server_port(line: &str) -> Option<u16> {
    let rest = line.split("http://127.0.0.1:").nth(1)?;
    let port = rest.split('/').next()?.trim().parse().ok()?;
    (port != 0).then_some(port)
}

/// Interprète une ligne de sortie de Streamlink.
pub fn classify_line(line: &str) -> Option<StreamEvent> {
    let l = line.to_lowercase();
    if l.contains("resuming stream output") {
        Some(StreamEvent::Break(false))
    } else if l.contains("advertisement") || l.contains("filtering out segments") {
        Some(StreamEvent::Break(true))
    } else {
        None
    }
}

/// Fin du live chez Twitch : avec `--player-external-http`, Streamlink ne quitte pas, il écrit « Stream ended ». La même
/// ligne suit « HTTP connection closed » quand c'est le lecteur qui se déconnecte : ce cas-là n'est pas une fin de live.
pub fn live_ended(prev: Option<&str>, line: &str) -> bool {
    line.to_lowercase().contains("stream ended")
        && !prev.is_some_and(|p| p.to_lowercase().contains("http connection closed"))
}

/// Déduit l'erreur à afficher depuis les dernières lignes de sortie.
pub fn classify_failure(lines: &[String]) -> StreamError {
    let all = lines.join("\n").to_lowercase();
    if all.contains("no playable streams") || all.contains("offline") {
        StreamError::Offline
    } else if all.contains("unable to open url")
        || all.contains("max retries")
        || all.contains("connection")
        || all.contains("name or service")
        || all.contains("getaddrinfo")
    {
        StreamError::Network
    } else {
        let last = lines.iter().rev().find(|l| !l.trim().is_empty());
        StreamError::Other(
            last.map(|l| l.trim().to_string())
                .unwrap_or_else(|| crate::i18n::tr("arrêt inattendu").into()),
        )
    }
}

pub struct Stream {
    child: Child,
    stopped: Arc<AtomicBool>,
    /// Mac : processus de garde qui tue Streamlink si Velka est arrêté de force (`procs::guard`).
    guard: Option<Child>,
}

impl Stream {
    /// Démarre Streamlink ; les événements sont remis à `notify` depuis des threads de fond.
    pub fn start(
        exe: &Path,
        args: &[String],
        notify: impl Fn(StreamEvent) + Send + Sync + 'static,
    ) -> Result<Stream, String> {
        let mut cmd = Command::new(exe);
        // Streamlink écrit son journal et ses erreurs sur la sortie standard, pas sur stderr.
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        crate::procs::die_with_parent(&mut cmd);
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                return Err(format!(
                    "{} {e}",
                    crate::i18n::tr("Impossible de lancer Streamlink :")
                ));
            }
        };
        crate::procs::attach(&child);
        let guard = crate::procs::guard(&child);

        let notify = Arc::new(notify);
        let stopped = Arc::new(AtomicBool::new(false));
        // Démarrage tranché (port annoncé, échec ou délai dépassé) : un seul de ces événements est envoyé.
        let settled = Arc::new(AtomicBool::new(false));

        if let Some(out) = child.stdout.take() {
            let (n, st, se) = (notify.clone(), stopped.clone(), settled.clone());
            std::thread::spawn(move || {
                let mut tail: Vec<String> = Vec::new();
                // Fin du live déjà signalée : pas de second message quand Streamlink est ensuite arrêté.
                let mut ended = false;
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    crate::logging::log(&format!("streamlink: {line}"));
                    if let Some(port) = server_port(&line) {
                        if !se.swap(true, Ordering::Relaxed) && !st.load(Ordering::Relaxed) {
                            n(StreamEvent::Ready(port));
                        }
                    }
                    if let Some(ev) = classify_line(&line) {
                        n(ev);
                    }
                    if !ended
                        && !st.load(Ordering::Relaxed)
                        && live_ended(tail.last().map(String::as_str), &line)
                    {
                        ended = true;
                        // Flux coupé sans Internet : coupure de connexion, pas fin du live.
                        n(StreamEvent::Failed(if crate::net::internet_up() {
                            StreamError::Offline
                        } else {
                            StreamError::NoInternet
                        }));
                    }
                    tail.push(line);
                    if tail.len() > 8 {
                        tail.remove(0);
                    }
                }
                se.store(true, Ordering::Relaxed);
                if !ended && !st.load(Ordering::Relaxed) {
                    let mut err = classify_failure(&tail);
                    // Une chaîne hors ligne reste hors ligne ; toute autre panne sans Internet est une coupure de connexion.
                    if err != StreamError::Offline && !crate::net::internet_up() {
                        err = StreamError::NoInternet;
                    }
                    n(StreamEvent::Failed(err));
                }
            });
        }

        let (n, st) = (notify, stopped.clone());
        std::thread::spawn(move || {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(15) {
                if st.load(Ordering::Relaxed) || settled.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            if !settled.swap(true, Ordering::Relaxed) && !st.load(Ordering::Relaxed) {
                let err = if crate::net::internet_up() {
                    StreamError::Timeout
                } else {
                    StreamError::NoInternet
                };
                n(StreamEvent::Failed(err));
            }
        });

        Ok(Stream {
            child,
            stopped,
            guard,
        })
    }

    pub fn stop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        // La garde d'abord : une fois Streamlink attendu, son numéro peut resservir à un autre processus.
        if let Some(mut g) = self.guard.take() {
            let _ = g.kill();
            let _ = g.wait();
        }
        crate::procs::detach(&self.child);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments() {
        let a = build_args("xqc", 1, true, false);
        assert_eq!(
            a[..STREAMLINK_ARGS.len()],
            STREAMLINK_ARGS
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()[..]
        );
        assert!(a.contains(&"--player-external-http-port=0".to_string()));
        assert!(a.contains(&"--twitch-low-latency".to_string()));
        assert!(!a
            .iter()
            .any(|x| x.contains("Authorization") || x == "--config"));
        assert_eq!(a[a.len() - 2], "twitch.tv/xqc");
        assert_eq!(a[a.len() - 1], "720p60,720p,best");
        assert!(!a.iter().any(|x| x.starts_with("--twitch-supported-codecs")));
        let b = build_args("xqc", 0, false, true);
        assert!(!b.contains(&"--twitch-low-latency".to_string()));
        assert!(b.contains(&"--twitch-supported-codecs=h264,h265,av1".to_string()));
        assert_eq!(b[b.len() - 1], "best");
    }

    #[test]
    fn arguments_vod() {
        let a = build_vod_args("twitch.tv/videos/2948350880", 1);
        assert!(a.contains(&"--stream-url".to_string()));
        assert!(a.contains(&"twitch.tv/videos/2948350880".to_string()));
        assert_eq!(
            a.last().map(String::as_str),
            Some("720p60,720p30,720p,best")
        );
        // Noms réels des flux d'une VOD : `480p30`, pas `480p` (sinon Streamlink prend la meilleure qualité).
        assert!(build_vod_args("x", 2)
            .last()
            .unwrap()
            .starts_with("480p30,"));
        // Clip en « Audio seulement » : repli sur une vidéo au lieu d'un échec.
        assert!(build_vod_args("x", 3).last().unwrap().ends_with(",worst"));
        assert!(!a.iter().any(|x| x.starts_with("--player-external-http")));
        assert!(!a
            .iter()
            .any(|x| x.contains("Authorization") || x == "--config"));
    }

    #[test]
    fn adresse_vod() {
        let out = "[cli][warning] quelque chose\nhttps://d2vi6trrdongqn.cloudfront.net/x/chunked/index-dvr.m3u8\n";
        assert_eq!(
            vod_url(out).as_deref(),
            Some("https://d2vi6trrdongqn.cloudfront.net/x/chunked/index-dvr.m3u8")
        );
        assert_eq!(
            vod_url("error: No playable streams found on this URL: twitch.tv/videos/1"),
            None
        );
        assert_eq!(vod_url("https://a b"), None);
        assert_eq!(
            vod_failure(&[
                "[plugins.twitch][error] Manifest is restricted".into(),
                "error: No playable streams found on this URL".into()
            ]),
            StreamError::SubsOnly
        );
        assert_eq!(
            vod_failure(&["error: No playable streams found on this URL".into()]),
            StreamError::VodGone
        );
    }

    #[test]
    fn lignes_et_erreurs() {
        assert_eq!(
            classify_line("[stream.hls][info] Filtering out segments and pausing stream output"),
            Some(StreamEvent::Break(true))
        );
        assert_eq!(
            classify_line("[stream.hls][info] Resuming stream output"),
            Some(StreamEvent::Break(false))
        );
        assert_eq!(classify_line("autre chose"), None);
        assert_eq!(
            classify_failure(&["error: No playable streams found on this URL".into()]),
            StreamError::Offline
        );
        assert_eq!(
            classify_failure(&["error: Unable to open URL: Max retries exceeded".into()]),
            StreamError::Network
        );
    }

    #[test]
    fn fin_du_live() {
        assert!(live_ended(
            Some("[stream.hls][info] Stopping worker thread"),
            "[cli][info] Stream ended"
        ));
        assert!(live_ended(None, "[cli][info] Stream ended"));
        // Lecteur déconnecté (arrêt par Velka) : pas une fin de live.
        assert!(!live_ended(
            Some("[cli][info] HTTP connection closed"),
            "[cli][info] Stream ended"
        ));
        assert!(!live_ended(None, "[cli][info] Opening stream: best (hls)"));
    }

    #[test]
    fn port_du_serveur() {
        assert_eq!(
            server_port("[cli][info]  http://127.0.0.1:64050/"),
            Some(64050)
        );
        assert_eq!(
            server_port("[cli][info] Starting server, access with one of:"),
            None
        );
        assert_eq!(server_port("[cli][info]  http://192.168.1.5:64050/"), None);
        assert_eq!(server_port("[cli][info]  http://127.0.0.1:0/"), None);
        assert_eq!(server_port("[cli][info]  http://127.0.0.1:99999/"), None);
    }
}

#[cfg(test)]
mod reseau {
    use super::*;
    use crate::tools::{detect, Tool};
    use crate::twitch::{fetch_status, LiveStatus};

    /// Test manuel : `cargo test reseau -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn statut_et_streamlink() {
        let logins: Vec<String> = ["xqc", "zzzz_inexistante_999"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let st = fetch_status(&logins);
        println!("{st:?}");
        let live = logins
            .iter()
            .find(|l| matches!(st[*l], LiveStatus::Live { .. }));
        let exe = detect(Tool::Streamlink, "").expect("streamlink absent");
        // `VELKA_TEST_CHAINE=<login>` : essayer une chaîne précise (en direct ou non).
        let target = std::env::var("VELKA_TEST_CHAINE")
            .ok()
            .or_else(|| live.cloned())
            .unwrap_or_else(|| "xqc".into());
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        let mut s = Stream::start(&exe, &build_args(&target, 0, true, false), move |ev| {
            let _ = tx.lock().unwrap().send(ev);
        })
        .unwrap();
        let ev = rx.recv_timeout(Duration::from_secs(25));
        println!("{target}: {ev:?}");
        s.stop();
    }
}
