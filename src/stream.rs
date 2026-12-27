//! Lancement et suivi de Streamlink en processus de fond invisible.
//! Streamlink expose le flux sur un serveur HTTP local (127.0.0.1), lu ensuite par libmpv.
#![cfg_attr(not(test), deny(clippy::indexing_slicing))] // données reçues du réseau : aucune indexation qui panique
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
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

/// Un flux arrêté tout seul est relancé, une fois au plus par ce délai : au-delà, l'erreur se montre.
pub const DELAI_RELANCE: Duration = Duration::from_secs(60);

/// Le flux d'un live en lecture s'est arrêté : le relancer ? `derniere` : la relance d'avant.
pub fn relancer(derniere: Option<Instant>, now: Instant) -> bool {
    derniere.is_none_or(|t| now.saturating_duration_since(t) >= DELAI_RELANCE)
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
/// Twitch nomme ses flux avec ou sans la cadence (`480p`, `480p30`) : les deux, sinon le choix retombait sur `best`.
pub fn quality_spec(q: u8) -> &'static str {
    match q {
        1 => "720p60,720p,720p30,best",
        2 => "480p,480p30,best",
        3 => "audio_only,audio",
        4 => "1080p60,1080p,1080p30,best",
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

/// Sortie de Streamlink en minuscules, sans ses adresses : un nom de chaîne, un numéro de vidéo ou un paramètre
/// (`restricted_bitrates`, dans toute adresse de VOD) ne doit pas passer pour la cause de l'échec.
fn sans_adresses(lines: &[String]) -> String {
    let all = lines.join("\n").to_lowercase();
    all.lines()
        .map(|l| {
            let mots = l.split_whitespace().filter(|m| !m.contains('/'));
            mots.collect::<Vec<_>>().join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Erreur d'une VOD d'après la sortie de Streamlink.
pub fn vod_failure(lines: &[String]) -> StreamError {
    let all = sans_adresses(lines);
    if all.contains("unable to open url") && !all.contains("404 client error") {
        StreamError::Network
    } else if all.contains("manifest is restricted") || all.contains("subscriber") {
        StreamError::SubsOnly
    } else if all.contains("no playable streams") || all.contains("404 client error") {
        StreamError::VodGone
    } else {
        classify_failure(lines)
    }
}

/// Une vidéo réservée aux abonnés le reste ; toute autre panne sans Internet est une coupure de connexion. `internet` :
/// `net::internet_up` ; `existe` : Twitch connaît toujours cette vidéo (tous deux bloquants). Serveur des vidéos injoignable, Streamlink
/// dit la même chose que pour une vidéo supprimée.
pub fn vod_ou_coupure(
    err: StreamError,
    internet: impl FnOnce() -> bool,
    existe: impl FnOnce() -> bool,
) -> StreamError {
    if err != StreamError::SubsOnly && !internet() {
        return StreamError::NoInternet;
    }
    if err == StreamError::VodGone && existe() {
        return StreamError::Network;
    }
    err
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
        let (tx, rx) = std::sync::mpsc::channel();
        crate::fils::lancer(move || {
            let mut s = String::new();
            if let Some(mut r) = r {
                let _ = r.read_to_string(&mut s);
            }
            tx.send(s)
        });
        rx
    };
    let out = lire(child.stdout.take().map(|r| Box::new(r) as _));
    let err = lire(child.stderr.take().map(|r| Box::new(r) as _));
    let debut = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                crate::procs::detach(&child);
                break;
            }
            Ok(None)
                if debut.elapsed() < Duration::from_secs(20)
                    && !stop.load(std::sync::atomic::Ordering::Relaxed) =>
            {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                crate::procs::detach(&child);
                let _ = child.kill();
                let _ = child.wait();
                return Err(StreamError::Timeout);
            }
        }
    }
    let text = format!(
        "{}\n{}",
        out.recv().unwrap_or_default(),
        err.recv().unwrap_or_default()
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
/// Streamlink l'écrit aussi quand Twitch n'envoie plus de segment pendant quelques secondes : le live peut continuer.
pub fn live_ended(prev: Option<&str>, line: &str) -> bool {
    line.to_lowercase().contains("stream ended")
        && !prev.is_some_and(|p| p.to_lowercase().contains("http connection closed"))
}

/// Déduit l'erreur à afficher depuis les dernières lignes de sortie.
pub fn classify_failure(lines: &[String]) -> StreamError {
    let all = sans_adresses(lines);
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
        // Seulement une ligne d'erreur : la dernière ligne d'information ne dit rien de la panne.
        let grave = |l: &&String| {
            ["error", "critical"]
                .iter()
                .any(|m| l.to_lowercase().contains(m))
        };
        let last = lines.iter().rev().find(grave);
        StreamError::Other(
            last.map(|l| l.trim().to_string())
                .unwrap_or_else(|| crate::i18n::tr("arrêt inattendu").into()),
        )
    }
}

/// Streamlink démarré d'avance : tout est chargé (0,6 s), puis il attend ses arguments sur son entrée, une ligne de JSON. Ensuite, c'est
/// `streamlink` lui-même, inchangé. Entrée fermée sans rien dire : Velka est parti, il s'arrête aussi.
const EN_ATTENTE: &str = "
import sys, os, json
pkgs = os.path.join(sys.argv[1], 'pkgs')
if os.path.isdir(pkgs):
    import site
    sys.path.insert(0, pkgs)
    site.addsitedir(pkgs)
    os.environ['PATH'] += os.pathsep + os.path.dirname(sys.executable)
from streamlink_cli.main import main
try:
    import streamlink.plugins.twitch, streamlink.webbrowser, trio
except ImportError:
    pass
ligne = sys.stdin.readline()
if not ligne:
    sys.exit(0)
sys.stdin = open(os.devnull)
sys.argv = ['streamlink'] + json.loads(ligne)
sys.exit(main())
";

/// Un Streamlink démarré d'avance n'a rien écrit ce temps après avoir reçu ses arguments (30 ms d'habitude) : il est bloqué.
const MUET: Duration = Duration::from_secs(3);
/// Temps laissé à Streamlink pour annoncer son port.
const DEMARRAGE: Duration = Duration::from_secs(15);

/// Python livré avec Streamlink et dossier du tout, d'après son lanceur (`bin/streamlink`). `None` : autre installation.
fn python_de(exe: &Path) -> Option<(PathBuf, PathBuf)> {
    let racine = exe.parent()?.parent()?;
    let python = if cfg!(windows) {
        racine.join("Python").join("python.exe")
    } else {
        racine.join("python").join("bin").join("python3")
    };
    python.is_file().then(|| (python, racine.to_owned()))
}

/// Ce qui attend ses arguments (`python_de`), ou le lanceur habituel avec les siens.
fn commande(exe: &Path, avance: Option<&(PathBuf, PathBuf)>, args: &[String]) -> Command {
    let mut cmd = match avance {
        Some((python, racine)) => {
            let mut c = Command::new(python);
            if !cfg!(windows) {
                c.arg("-I"); // comme son lanceur ; sous Windows, `python3xx._pth` isole déjà
            }
            c.args(["-c", EN_ATTENTE]).arg(racine);
            c.stdin(Stdio::piped());
            c
        }
        None => {
            let mut c = Command::new(exe);
            c.args(args).stdin(Stdio::null());
            c
        }
    };
    // Streamlink écrit son journal et ses erreurs sur la sortie standard, pas sur stderr.
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    crate::procs::die_with_parent(&mut cmd);
    cmd
}

type Notifier = Box<dyn Fn(StreamEvent) + Send + Sync>;

/// Où vont les événements : gardés tant que personne n'écoute (flux préparé avant le clic).
enum Suite {
    Gardes(Vec<StreamEvent>),
    Remis(Notifier),
}

/// Ce qu'on demande à un Streamlink démarré d'avance.
#[derive(Default)]
struct Ordre {
    args: Option<Vec<String>>,
    entree: Option<ChildStdin>,
    /// Il s'est arrêté sans qu'on lui demande rien.
    mort: bool,
}

impl Ordre {
    /// Envoie les arguments dès que les deux sont là. Une écriture ratée se voit à sa fin, sans rien écrire.
    fn envoyer(&mut self) {
        let Some(args) = &self.args else { return };
        if let Some(mut entree) = self.entree.take() {
            let mut ligne = serde_json::to_string(args).unwrap_or_default();
            ligne.push('\n');
            let _ = entree.write_all(ligne.as_bytes());
        }
    }
}

/// Partagé entre le flux et ses fils.
struct Commun {
    stopped: AtomicBool,
    /// Démarrage tranché (port annoncé, échec ou délai dépassé) : un seul de ces événements est envoyé.
    settled: AtomicBool,
    /// Le processus a écrit au moins une ligne.
    parle: AtomicBool,
    suite: Mutex<Suite>,
    ordre: Mutex<Ordre>,
    /// Vide tant que le processus démarre, et une fois arrêté.
    lance: Mutex<Option<Lance>>,
}

fn verrou<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Commun {
    fn dire(&self, ev: StreamEvent) {
        match &mut *verrou(&self.suite) {
            Suite::Gardes(v) => v.push(ev),
            Suite::Remis(f) => f(ev),
        }
    }

    fn arrete(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }
}

pub struct Stream {
    commun: Arc<Commun>,
    exe: PathBuf,
    /// Démarré avant de connaître la chaîne (`en_attente`).
    avance: bool,
}

struct Lance {
    child: Child,
    /// Mac : processus de garde qui tue Streamlink si Velka est arrêté de force (`procs::guard`).
    guard: Option<Child>,
    /// Démarré d'avance (`EN_ATTENTE`).
    avance: bool,
}

impl Lance {
    fn arreter(mut self) {
        // La garde d'abord : une fois Streamlink attendu, son numéro peut resservir à un autre processus.
        if let Some(mut g) = self.guard.take() {
            let _ = g.kill();
            let _ = g.wait();
        }
        crate::procs::detach(&self.child);
        let _ = self.child.kill();
        // Sa fin est attendue à part : l'appelant est souvent le fil qui dessine.
        crate::fils::lancer(move || {
            let _ = self.child.wait();
        });
    }
}

impl Stream {
    /// Comme `ouvrir`, puis `brancher`.
    #[cfg(test)]
    pub fn start(
        exe: &Path,
        args: &[String],
        notify: impl Fn(StreamEvent) + Send + Sync + 'static,
    ) -> Stream {
        let s = Self::ouvrir(exe, args);
        s.brancher(notify);
        s
    }

    /// Démarre Streamlink, sans attendre : selon l'antivirus, créer le processus prend de 2 à 130 ms, trop pour le fil qui dessine. Les
    /// événements, dont un démarrage impossible, sont gardés jusqu'à `brancher`.
    pub fn ouvrir(exe: &Path, args: &[String]) -> Stream {
        let s = Self::neuf(exe, None);
        s.lancer(args);
        s
    }

    /// Streamlink démarré d'avance : il attend `lancer`. S'il échoue pour une raison à lui, le lanceur habituel prend la suite.
    /// `None` : pas celui que Velka installe, ou système qui n'en a pas.
    pub fn en_attente(exe: &Path) -> Option<Stream> {
        Some(Self::neuf(exe, Some(python_de(exe)?)))
    }

    fn neuf(exe: &Path, avance: Option<(PathBuf, PathBuf)>) -> Stream {
        let s = Stream {
            commun: Arc::new(Commun {
                stopped: AtomicBool::new(false),
                settled: AtomicBool::new(false),
                parle: AtomicBool::new(false),
                suite: Mutex::new(Suite::Gardes(Vec::new())),
                ordre: Mutex::default(),
                lance: Mutex::new(None),
            }),
            exe: exe.to_owned(),
            avance: avance.is_some(),
        };
        if avance.is_some() {
            let (c, exe) = (s.commun.clone(), s.exe.clone());
            crate::fils::lancer(move || c.suivre(&exe, avance));
        }
        s
    }

    /// Ouvre la chaîne : `args` viennent de `build_args`. Faux : ce Streamlink d'avance s'est déjà arrêté, il en faut un autre.
    pub fn lancer(&self, args: &[String]) -> bool {
        {
            let mut o = verrou(&self.commun.ordre);
            if o.mort {
                return false;
            }
            o.args = Some(args.to_vec());
            if o.entree.is_some() {
                o.envoyer();
            }
        }
        if !self.avance {
            let (c, exe) = (self.commun.clone(), self.exe.clone());
            crate::fils::lancer(move || c.suivre(&exe, None));
        }
        let c = self.commun.clone();
        crate::fils::lancer(move || c.surveiller());
        true
    }

    /// Les événements vont à `notify`, ceux d'avant compris.
    pub fn brancher(&self, notify: impl Fn(StreamEvent) + Send + Sync + 'static) {
        let mut suite = verrou(&self.commun.suite);
        if let Suite::Gardes(v) = &mut *suite {
            for ev in v.drain(..) {
                notify(ev);
            }
        }
        *suite = Suite::Remis(Box::new(notify));
    }

    /// Lanceur d'où il vient.
    pub fn exe(&self) -> &Path {
        &self.exe
    }

    /// Démarré d'avance, il s'est arrêté avant de servir.
    pub fn mort(&self) -> bool {
        verrou(&self.commun.ordre).mort
    }

    /// Préparé avant le clic, il a déjà échoué.
    pub fn echoue(&self) -> bool {
        matches!(&*verrou(&self.commun.suite), Suite::Gardes(v) if v.iter().any(|e| matches!(e, StreamEvent::Failed(_))))
    }

    pub fn stop(&mut self) {
        self.commun.stopped.store(true, Ordering::SeqCst);
        let lance = verrou(&self.commun.lance).take();
        if let Some(l) = lance {
            l.arreter();
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Un Streamlink d'avance qui échoue ainsi l'aurait fait aussi avec son lanceur : rien à recommencer.
fn echec_sur(e: &StreamError) -> bool {
    matches!(e, StreamError::Offline | StreamError::Network)
}

impl Commun {
    /// Lance Streamlink et le lit jusqu'à sa fin, dans le même fil : sous Linux, il s'arrête avec le fil qui l'a lancé
    /// (`procs::die_with_parent`). Celui démarré d'avance (`avance`) laisse sa place au lanceur habituel s'il échoue.
    fn suivre(&self, exe: &Path, mut avance: Option<(PathBuf, PathBuf)>) {
        loop {
            let args = verrou(&self.ordre).args.clone().unwrap_or_default();
            let fin = self.une_fois(commande(exe, avance.as_ref(), &args), avance.is_some());
            if self.arrete() {
                return;
            }
            let Some(err) = fin else { return };
            if avance.is_some() && !self.settled.load(Ordering::Relaxed) && !echec_sur(&err) {
                let mut o = verrou(&self.ordre);
                crate::logging::log("Streamlink démarré d'avance : arrêté, reprise habituelle");
                if o.args.is_none() {
                    o.mort = true;
                    return;
                }
                avance = None;
                continue;
            }
            self.settled.store(true, Ordering::Relaxed);
            // Une chaîne hors ligne reste hors ligne ; toute autre panne sans Internet est une coupure de connexion.
            let coupure = err != StreamError::Offline && !crate::net::internet_up();
            return self.dire(StreamEvent::Failed(if coupure {
                StreamError::NoInternet
            } else {
                err
            }));
        }
    }

    /// Un processus, de son lancement à sa fin. `None` : arrêté, ou fin du live déjà dite.
    fn une_fois(&self, mut cmd: Command, avance: bool) -> Option<StreamError> {
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let quoi = crate::i18n::tr("Impossible de lancer Streamlink :");
                return Some(StreamError::Other(format!("{quoi} {e}")));
            }
        };
        crate::procs::attach(&child);
        let guard = crate::procs::guard(&child);
        let (out, entree) = (child.stdout.take(), child.stdin.take());
        let l = Lance {
            child,
            guard,
            avance,
        };
        {
            let mut place = verrou(&self.lance);
            // Arrêté pendant qu'il démarrait.
            if self.arrete() {
                drop(place);
                l.arreter();
                return None;
            }
            *place = Some(l);
        }
        if let Some(e) = entree {
            let mut o = verrou(&self.ordre);
            o.entree = Some(e);
            o.envoyer();
        }
        let mut tail: Vec<String> = Vec::new();
        // Fin du live déjà signalée : pas de second message quand Streamlink est ensuite arrêté.
        let mut ended = false;
        for line in BufReader::new(out?).lines().map_while(Result::ok) {
            self.parle.store(true, Ordering::Relaxed);
            crate::logging::log(&format!("streamlink: {line}"));
            if let Some(port) = server_port(&line) {
                if !self.settled.swap(true, Ordering::Relaxed) && !self.arrete() {
                    self.dire(StreamEvent::Ready(port));
                }
            }
            if let Some(ev) = classify_line(&line) {
                self.dire(ev);
            }
            if !ended && !self.arrete() && live_ended(tail.last().map(String::as_str), &line) {
                ended = true;
                // Flux coupé sans Internet : coupure de connexion, pas fin du live.
                self.dire(StreamEvent::Failed(if crate::net::internet_up() {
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
        (!ended && !self.arrete()).then(|| classify_failure(&tail))
    }

    /// Démarrage trop long : échec annoncé. Streamlink d'avance muet : arrêté, `suivre` passe au lanceur habituel.
    fn surveiller(&self) {
        let start = Instant::now();
        while start.elapsed() < DEMARRAGE {
            if self.arrete() || self.settled.load(Ordering::Relaxed) {
                return;
            }
            if start.elapsed() >= MUET && !self.parle.load(Ordering::Relaxed) {
                let muet = {
                    let mut place = verrou(&self.lance);
                    place.take_if(|l| l.avance)
                };
                if let Some(l) = muet {
                    l.arreter();
                }
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        if !self.settled.swap(true, Ordering::Relaxed) && !self.arrete() {
            let err = if crate::net::internet_up() {
                StreamError::Timeout
            } else {
                StreamError::NoInternet
            };
            self.dire(StreamEvent::Failed(err));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ce programme de test, lancé comme le lanceur habituel : il annonce le port 5.
    #[test]
    fn faux_lanceur() {
        println!("\n[cli][info]  http://127.0.0.1:5/");
    }

    fn lanceur() -> (PathBuf, Vec<String>) {
        let args = ["stream::tests::faux_lanceur", "--exact", "--nocapture"];
        let exe = std::env::current_exe().unwrap();
        (exe, args.map(String::from).to_vec())
    }

    fn ecouter(s: &Stream) -> std::sync::mpsc::Receiver<StreamEvent> {
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        s.brancher(move |ev| {
            let _ = tx.lock().unwrap().send(ev);
        });
        rx
    }

    fn attendre(quoi: &str, vrai: impl Fn() -> bool) {
        let t = Instant::now();
        while !vrai() {
            assert!(t.elapsed() < Duration::from_secs(20), "{quoi}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Le programme de test refuse les options de Python : un Streamlink d'avance qui ne démarre pas.
    fn casse() -> Option<(PathBuf, PathBuf)> {
        let exe = std::env::current_exe().unwrap();
        Some((exe.clone(), exe))
    }

    #[test]
    fn avance_cassee_le_lanceur_prend_la_suite() {
        let (exe, args) = lanceur();
        let s = Stream::neuf(&exe, casse());
        assert!(s.lancer(&args));
        let ev = ecouter(&s).recv_timeout(Duration::from_secs(20)).unwrap();
        assert_eq!(ev, StreamEvent::Ready(5));
        // Arrêté avant de servir : il le dit, et ne prend plus d'ordre.
        let s = Stream::neuf(&exe, casse());
        attendre("mort", || s.mort());
        assert!(!s.lancer(&args));
    }

    #[test]
    fn evenements_gardes_avant_le_clic() {
        let (exe, args) = lanceur();
        let s = Stream::ouvrir(&exe, &args);
        attendre(
            "port annoncé",
            || matches!(&*verrou(&s.commun.suite), Suite::Gardes(v) if !v.is_empty()),
        );
        if let Suite::Gardes(v) = &*verrou(&s.commun.suite) {
            // Le faux lanceur s'arrête aussitôt après : sa fin peut suivre.
            assert_eq!(v.first(), Some(&StreamEvent::Ready(5)));
        }
        assert_eq!(ecouter(&s).try_recv(), Ok(StreamEvent::Ready(5)));
        let s = Stream::ouvrir(Path::new("velka-aucun-programme"), &[]);
        attendre("échec", || s.echoue());
    }

    /// Avec le vrai Python de Streamlink (`VELKA_ESSAI_PYTHON`) et un faux `streamlink_cli`. À lancer à la main :
    /// `cargo test vrai_python -- --ignored`.
    #[test]
    #[ignore]
    fn vrai_python() {
        let python = PathBuf::from(std::env::var_os("VELKA_ESSAI_PYTHON").unwrap());
        let dir = crate::testutil::TempDir::new("sl-avance");
        let (exe, args) = lanceur();
        let neuf = |main: &str| {
            let cli = dir.path().join("pkgs").join("streamlink_cli");
            std::fs::create_dir_all(&cli).unwrap();
            std::fs::write(cli.join("__init__.py"), "").unwrap();
            // Taille à chaque fois différente : pas de version compilée d'avant.
            std::fs::write(cli.join("main.py"), main).unwrap();
            let _ = std::fs::remove_dir_all(cli.join("__pycache__"));
            Stream::neuf(&exe, Some((python.clone(), dir.path().to_owned())))
        };
        let pret = |s: &Stream| attendre("prêt", || verrou(&s.commun.ordre).entree.is_some());
        let premier = |s: &Stream| ecouter(s).recv_timeout(Duration::from_secs(20)).unwrap();
        // Tout va bien : il reçoit ses arguments tels quels, et le lanceur ne sert pas.
        let s = neuf("import sys\ndef main():\n  print(f'http://127.0.0.1:{len(sys.argv)}7/', sys.argv[1] == '\u{e9} \"x', flush=True)\n  sys.stdin.read()\n  import time; time.sleep(60)");
        pret(&s);
        std::thread::sleep(Duration::from_millis(700));
        assert!(!s.mort(), "il attend");
        assert!(s.lancer(&["é \"x".into(), "b".into()]));
        assert_eq!(premier(&s), StreamEvent::Ready(37));
        // Chaîne hors ligne : c'est la réponse, pas une panne.
        let s = neuf("def main():\n  print('error: No playable streams found on this URL', flush=True); return 1");
        assert!(s.lancer(&args));
        assert_eq!(premier(&s), StreamEvent::Failed(StreamError::Offline));
        // Plantage, puis silence.
        let s = neuf("def main():\n  raise RuntimeError");
        assert!(s.lancer(&args));
        assert_eq!(premier(&s), StreamEvent::Ready(5));
        let s = neuf("def main():\n  import time; time.sleep(600)");
        pret(&s);
        let t = Instant::now();
        assert!(s.lancer(&args));
        assert_eq!(premier(&s), StreamEvent::Ready(5));
        assert!(t.elapsed() >= MUET && t.elapsed() < MUET * 3);
        // Entrée fermée sans un mot (Velka arrêté de force) : il s'arrête.
        let s = neuf("def main():\n  pass");
        pret(&s);
        verrou(&s.commun.ordre).entree = None;
        attendre("arrêté", || s.mort());
    }

    /// Le démarrage se fait à part : un Streamlink impossible à lancer se dit par un événement.
    #[test]
    fn lancement_impossible() {
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        let _s = Stream::start(Path::new("velka-aucun-programme"), &[], move |ev| {
            let _ = tx.lock().unwrap().send(ev);
        });
        let ev = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(matches!(ev, StreamEvent::Failed(StreamError::Other(_))));
    }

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
        assert_eq!(a[a.len() - 1], "720p60,720p,720p30,best");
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

    /// Une coupure n'est jamais prise pour une vidéo réservée ou supprimée, quoi que contiennent les adresses.
    #[test]
    fn coupure_pendant_une_vod() {
        let coupure = |adresse: &str, cause: &str| {
            vod_failure(&[
                format!("[cli][info] Found matching plugin twitch for URL {adresse}"),
                format!("error: Unable to open URL: {adresse}?nauth={{%22restricted_bitrates%22:[]}}&sig=404 ({cause})"),
            ])
        };
        let vod = "https://usher.ttvnw.net/vod/v2/2404404.m3u8";
        for cause in [
            "HTTPSConnectionPool(host='usher.ttvnw.net', port=443): Max retries exceeded with url: /vod/v2/2404404.m3u8?a=restricted_bitrates (Caused by NameResolutionError())",
            "('Connection aborted.', ConnectionResetError(10054))",
            "503 Server Error: Service Unavailable for url: https://usher.ttvnw.net/vod/v2/2404404.m3u8",
        ] {
            assert_eq!(coupure(vod, cause), StreamError::Network, "{cause}");
        }
        let absente = "404 Client Error: Not Found for url: https://gql.twitch.tv/gql";
        assert_eq!(coupure(vod, absente), StreamError::VodGone);
        // Une chaîne dont le nom contient « offline ».
        let live = [
            "[cli][info] Found matching plugin twitch for URL twitch.tv/offlinetv".to_owned(),
            "error: Unable to open URL: https://gql.twitch.tv/gql (timeout)".to_owned(),
        ];
        assert_eq!(classify_failure(&live), StreamError::Network);
        // Sans Internet, « introuvable » ne dit rien de la vidéo ; « réservée » vient de Twitch.
        let sans = |e| vod_ou_coupure(e, || false, || true);
        assert_eq!(sans(StreamError::VodGone), StreamError::NoInternet);
        assert_eq!(sans(StreamError::Timeout), StreamError::NoInternet);
        assert_eq!(sans(StreamError::SubsOnly), StreamError::SubsOnly);
        let avec = |e, existe| vod_ou_coupure(e, || true, || existe);
        assert_eq!(avec(StreamError::VodGone, false), StreamError::VodGone);
        // Le serveur des vidéos seul ne répond pas.
        assert_eq!(avec(StreamError::VodGone, true), StreamError::Network);
        assert_eq!(avec(StreamError::SubsOnly, true), StreamError::SubsOnly);
        assert_eq!(avec(StreamError::Timeout, true), StreamError::Timeout);
    }

    #[test]
    fn relance_limitee_et_message_utile() {
        let t = Instant::now();
        assert!(relancer(None, t));
        assert!(!relancer(Some(t), t + Duration::from_secs(20)));
        assert!(relancer(Some(t), t + DELAI_RELANCE));
        let info = "[plugins.twitch][info] Low latency streaming (HLS live edge: 2)".to_string();
        assert_eq!(
            classify_failure(&[info]),
            StreamError::Other(crate::i18n::tr("arrêt inattendu").into())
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
        });
        let ev = rx.recv_timeout(Duration::from_secs(25));
        println!("{target}: {ev:?}");
        s.stop();
    }
}
