//! Nouvelle version de Streamlink sans nouvelle version de Velka (docs/STREAMLINK.md). Un manifeste, signé par les deux
//! clés de publication, désigne l'archive à installer : étiquette, nom exact et empreinte SHA-256. Il ne donne aucune
//! adresse, l'archive vient toujours du dépôt inscrit dans `commun::outils`.
//!
//! Déroulement : manifeste reçu et vérifié, archive préparée à part (`pret-streamlink`), essai de démarrage, échange quand
//! aucun live ne tourne, puis version à l'essai jusqu'à la première image. L'ancienne version (`old-streamlink`) est
//! gardée tout ce temps, et reprise si elle ouvre un live que la nouvelle ne sait pas ouvrir.
#![cfg_attr(not(test), deny(clippy::indexing_slicing))] // données reçues du réseau, aucune indexation qui panique
use crate::stream;
use crate::tools::{self, Tool};
use commun::outils::Pinned;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Release à part de `Keeyzn/velka-app`, toujours une pré-version : jamais « la dernière Release », que lit `update.rs`.
/// Lus aussi par `tools/sign-release`.
pub const RELEASE: &str = "composants";
pub const MANIFESTE: &str = "velka-streamlink.json";

const PRET: &str = "pret-streamlink";
const ANCIENNE: &str = "old-streamlink";

/// Clés publiques de l'éditeur (Ed25519, ML-DSA-65).
struct Cles([u8; 32], Vec<u8>);

fn cles() -> Cles {
    Cles(
        crate::publication::public_key(),
        crate::publication::public_key_pq().unwrap_or_default(),
    )
}

fn copie_locale(root: &Path) -> PathBuf {
    root.join(MANIFESTE)
}

/// Étiquette de la version qui n'a pas marché sur ce PC : plus installée d'elle-même.
fn fichier_refus(root: &Path) -> PathBuf {
    root.join("streamlink-refuse.txt")
}

fn lire(octets: &[u8], cles: &Cles) -> Result<Option<(u32, Pinned)>, String> {
    let v = serde_json::from_slice(octets).map_err(|e| format!("manifeste illisible : {e}"))?;
    commun::outils::entree_signee(&v, Tool::Streamlink.key(), &cles.0, &cles.1)
}

/// Dernier manifeste reçu, signatures vérifiées à chaque lecture.
fn recu(root: &Path, cles: &Cles) -> Option<(u32, Pinned)> {
    lire(&fs::read(copie_locale(root)).ok()?, cles)
        .ok()
        .flatten()
}

/// Version désignée par le dernier manifeste reçu, s'il est plus récent que les versions inscrites dans Velka.
pub fn designee() -> Option<Pinned> {
    designee_dans(&tools::tools_dir(), &cles())
}

fn designee_dans(root: &Path, cles: &Cles) -> Option<Pinned> {
    recu(root, cles)
        .filter(|(serie, _)| *serie > commun::outils::SERIE)
        .map(|(_, p)| p)
}

/// Relève le manifeste publié (réseau). En cas d'échec, le dernier manifeste reçu reste valable.
pub fn rafraichir() {
    let url = format!(
        "https://github.com/{}/releases/download/{RELEASE}/{MANIFESTE}",
        crate::update::GITHUB_REPO
    );
    if let Err(e) = rafraichir_depuis(&url, &tools::tools_dir(), &cles()) {
        crate::logging::log(&format!("Manifeste de Streamlink : {e}"));
    }
}

fn rafraichir_depuis(url: &str, root: &Path, cles: &Cles) -> Result<(), String> {
    let mut resp = crate::net::agent_status(Duration::from_secs(15))
        .get(url)
        .call()
        .map_err(|e| format!("réseau : {e}"))?;
    match resp.status().as_u16() {
        200 => {}
        404 => return Ok(()), // aucun manifeste publié
        code => return Err(format!("GitHub : statut {code}")),
    }
    let octets = resp
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_vec()
        .map_err(|e| format!("lecture : {e}"))?;
    let Some((serie, _)) = lire(&octets, cles)? else {
        return Ok(()); // rien pour ce système
    };
    // Un ancien manifeste resservi, même bien signé, ne remplace jamais un plus récent.
    if recu(root, cles).is_some_and(|(connue, _)| connue > serie) {
        return Err(format!("numéro {serie} plus ancien que le dernier reçu"));
    }
    crate::config::write_atomic(&copie_locale(root), &octets).map_err(|e| e.to_string())
}

fn etiquette(dossier: &Path) -> Option<String> {
    fs::read_to_string(dossier.join(tools::VERSION_FILE))
        .ok()
        .map(|t| t.trim().to_string())
}

fn refuser(root: &Path, tag: &str) {
    let _ = fs::write(fichier_refus(root), tag);
}

/// Faut-il installer `tag` sans rien demander ? Seulement à la place d'un Streamlink posé par Velka, d'une autre version,
/// et si `tag` n'a pas déjà échoué sur ce PC.
fn a_installer(root: &Path, exe: Option<&Path>, tag: &str) -> bool {
    let installe = root.join("streamlink");
    exe.is_some_and(|p| p.starts_with(&installe))
        && etiquette(&installe).is_some_and(|t| t != tag)
        && !fs::read_to_string(fichier_refus(root)).is_ok_and(|t| t.trim() == tag)
}

/// Relève le manifeste puis prépare la version désignée à côté de celle qui sert (réseau, long : hors du fil
/// d'interface). `custom` : chemin personnalisé des Réglages. `true` : une version attend `mettre_en_service`.
pub fn preparer(custom: &str) -> Result<bool, String> {
    rafraichir();
    let exe = tools::detect(Tool::Streamlink, custom);
    preparer_dans(&tools::tools_dir(), exe.as_deref(), &cles())
}

fn preparer_dans(root: &Path, exe: Option<&Path>, cles: &Cles) -> Result<bool, String> {
    let pret = root.join(PRET);
    let Some(p) = designee_dans(root, cles).filter(|p| a_installer(root, exe, &p.tag)) else {
        let _ = fs::remove_dir_all(&pret);
        return Ok(false);
    };
    if etiquette(&pret).as_deref() == Some(p.tag.as_str()) {
        return Ok(true); // préparée avant la fermeture précédente
    }
    let _ = fs::remove_dir_all(&pret);
    let neuf =
        tools::preparer(Tool::Streamlink, &p, root, PRET, &|_, _| {}).map_err(String::from)?;
    let fini = repond(&neuf)
        .inspect_err(|_| refuser(root, &p.tag))
        .and_then(|()| fs::rename(&neuf, &pret).map_err(|e| e.to_string()));
    if fini.is_err() {
        let _ = fs::remove_dir_all(&neuf);
    }
    fini.map(|()| true)
}

/// Le Streamlink du dossier `dossier` démarre, connaît Twitch et accepte toutes les options que Velka lui donne. Sans
/// réseau, une seconde environ.
pub fn repond(dossier: &Path) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let exe = tools::trouver(Tool::Streamlink, dossier).ok_or("Streamlink introuvable")?;
    let mut args = stream::build_args("twitch", 0, true, true);
    args.truncate(args.len().saturating_sub(2)); // sans l'adresse ni la qualité
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .args(["--can-handle-url", "twitch.tv/twitch"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    crate::procs::die_with_parent(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    crate::procs::attach(&child);
    let debut = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Ok(s),
            // Large : premier lancement d'un fichier neuf, que l'antivirus examine.
            Ok(None) if debut.elapsed() < Duration::from_secs(60) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Ok(None) => break Err("Streamlink ne répond pas".to_string()),
            Err(e) => break Err(e.to_string()),
        }
    };
    crate::procs::detach(&child);
    if status.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    match status? {
        s if s.success() => Ok(()),
        s => Err(format!("Streamlink : {s}")),
    }
}

/// Met en place la version préparée : deux renommages, à appeler quand aucun Streamlink ne tourne. En cas d'échec, la
/// version en place reste et la version préparée attend le prochain essai.
pub fn mettre_en_service() -> Result<(), String> {
    mettre_en_service_dans(&tools::tools_dir())
}

fn mettre_en_service_dans(root: &Path) -> Result<(), String> {
    let pret = root.join(PRET);
    let tag = etiquette(&pret);
    if tag.is_none() || tag == etiquette(&root.join("streamlink")) {
        // Déjà installée entre-temps par le bouton des Réglages.
        let _ = fs::remove_dir_all(&pret);
        return Ok(());
    }
    let tag = tag.unwrap_or_default();
    tools::mettre_en_place(Tool::Streamlink, root, &pret)?;
    crate::logging::log(&format!("Streamlink {tag} installé, à l'essai"));
    Ok(())
}

/// Une version vient d'être installée et n'a pas encore montré d'image.
pub fn a_l_essai() -> bool {
    tools::tools_dir().join(ANCIENNE).is_dir()
}

/// Première image d'un live : la version en place est bonne, l'ancienne est supprimée.
pub fn confirmer() {
    crate::fils::lancer(|| confirmer_dans(&tools::tools_dir()));
}

fn confirmer_dans(root: &Path) {
    // Renommée d'abord : une suppression interrompue ne laisse pas une ancienne version incomplète à reprendre.
    let rebut = root.join("rebut-streamlink");
    let _ = fs::remove_dir_all(&rebut);
    if fs::rename(root.join(ANCIENNE), &rebut).is_ok() {
        let _ = fs::remove_dir_all(&rebut);
        crate::logging::log("Streamlink : nouvelle version confirmée, ancienne supprimée");
    }
}

/// Un live n'a pas pu s'ouvrir pendant l'essai : l'ancienne version y arrive-t-elle, elle ? `args` : ceux du live. La
/// nouvelle est relancée avant et après, pour ne pas la condamner sur une coupure passagère ni sur une panne de Twitch
/// (l'ancienne échoue alors aussi). Bloquant, une minute au plus.
pub fn ancienne_meilleure(args: &[String]) -> bool {
    let root = tools::tools_dir();
    let ouvre = |dossier: &str| {
        tools::trouver(Tool::Streamlink, &root.join(dossier)).is_some_and(|exe| {
            let mut a = vec!["--stream-url".to_string()];
            a.extend_from_slice(args);
            stream::resolve_vod(&exe, &a, &std::sync::atomic::AtomicBool::new(false)).is_ok()
        })
    };
    comparer(|| ouvre("streamlink"), || ouvre(ANCIENNE))
}

fn comparer(nouvelle: impl Fn() -> bool, ancienne: impl Fn() -> bool) -> bool {
    !nouvelle() && ancienne() && !nouvelle()
}

/// Reprend l'ancienne version ; la nouvelle n'est plus installée d'elle-même sur ce PC.
pub fn revenir() -> Result<(), String> {
    revenir_dans(&tools::tools_dir())
}

fn revenir_dans(root: &Path) -> Result<(), String> {
    let (actuelle, ancienne) = (root.join("streamlink"), root.join(ANCIENNE));
    let rebut = root.join("rebut-streamlink");
    let _ = fs::remove_dir_all(&rebut);
    let tag = etiquette(&actuelle).unwrap_or_default();
    fs::rename(&actuelle, &rebut).map_err(|e| e.to_string())?;
    if let Err(e) = fs::rename(&ancienne, &actuelle) {
        let _ = fs::rename(&rebut, &actuelle);
        return Err(e.to_string());
    }
    refuser(root, &tag);
    crate::fils::lancer(move || fs::remove_dir_all(rebut));
    crate::logging::log(&format!(
        "Streamlink {tag} n'ouvre pas les lives sur ce PC : retour à la version précédente"
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;
    use commun::Publication::Composant;

    fn cles_d_essai() -> Cles {
        let sk = ed25519_dalek::SigningKey::from_bytes(&[3; 32]);
        Cles(
            sk.verifying_key().to_bytes(),
            commun::pq_public_from_seed(&[4; 32]),
        )
    }

    fn manifeste(serie: u32, tag: &str, asset: &str, sha256: &str) -> Vec<u8> {
        let outil = Tool::Streamlink.key();
        let p = Pinned {
            outil: outil.into(),
            tag: tag.into(),
            asset: asset.into(),
            sha256: sha256.into(),
        };
        let t = commun::outils::texte_signe(serie, &p);
        let sk = ed25519_dalek::SigningKey::from_bytes(&[3; 32]);
        serde_json::json!({ "serie": serie, outil: {
            "tag": tag, "asset": asset, "sha256": sha256,
            "sig": commun::publication_sign(&sk, Composant, &t),
            "sigpq": commun::publication_pq_sign(&[4; 32], Composant, &t),
        }})
        .to_string()
        .into_bytes()
    }

    fn version(root: &Path, dossier: &str, tag: &str) {
        let bin = root.join(dossier).join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join(Tool::Streamlink.file_name()), tag).unwrap();
        fs::write(root.join(dossier).join(tools::VERSION_FILE), tag).unwrap();
    }

    fn en_place(root: &Path) -> Option<String> {
        etiquette(&root.join("streamlink"))
    }

    #[test]
    fn manifeste_releve_et_garde() {
        let dir = TempDir::new("sl-manifeste");
        let (root, cles) = (dir.path(), cles_d_essai());
        let m = |serie, tag: &str| manifeste(serie, tag, "streamlink-x.zip", &"ab".repeat(32));
        let releve = |statut: u16, corps: Vec<u8>| {
            let url = crate::update::tests::serve(vec![(statut, corps)]);
            rafraichir_depuis(&url, root, &cles)
        };
        let designee = || designee_dans(root, &cles).map(|p| p.tag);
        assert!(releve(404, Vec::new()).is_ok(), "rien de publié");
        assert_eq!(designee(), None);
        assert!(releve(200, m(2, "8.7.0-1")).is_ok());
        assert_eq!(designee().as_deref(), Some("8.7.0-1"));
        // Panne, réponse abîmée, faux manifeste ou ancien manifeste resservi : le dernier bon reste.
        assert!(releve(500, Vec::new()).is_err());
        assert!(releve(200, b"<html>".to_vec()).is_err());
        assert!(releve(200, m(1, "8.6.3-1")).is_err());
        let faux = String::from_utf8(m(3, "9.0.0-1"))
            .unwrap()
            .replace("9.0.0-1", "9.0.0-2");
        assert!(releve(200, faux.into_bytes()).is_err());
        assert_eq!(designee().as_deref(), Some("8.7.0-1"));
        // Retrait : un manifeste plus récent peut désigner une version plus ancienne.
        assert!(releve(200, m(4, "8.6.3-1")).is_ok());
        assert_eq!(designee().as_deref(), Some("8.6.3-1"));
        // Copie locale modifiée : ignorée.
        fs::write(copie_locale(root), b"{}").unwrap();
        assert_eq!(designee(), None);
    }

    #[test]
    fn installee_seule_seulement_a_la_place_de_la_notre() {
        let dir = TempDir::new("sl-auto");
        let root = dir.path();
        version(root, "streamlink", "8.6.3-1");
        let exe = tools::trouver(Tool::Streamlink, &root.join("streamlink"));
        assert!(a_installer(root, exe.as_deref(), "8.7.0-1"));
        assert!(!a_installer(root, exe.as_deref(), "8.6.3-1"), "déjà là");
        assert!(!a_installer(root, None, "8.7.0-1"), "pas installé");
        let ailleurs = root.join("autre").join("streamlink.exe");
        assert!(
            !a_installer(root, Some(&ailleurs), "8.7.0-1"),
            "chemin personnalisé"
        );
        refuser(root, "8.7.0-1");
        assert!(
            !a_installer(root, exe.as_deref(), "8.7.0-1"),
            "déjà refusée"
        );
        assert!(a_installer(root, exe.as_deref(), "8.7.1-1"), "la suivante");
    }

    #[test]
    fn essai_confirme_ou_annule() {
        let dir = TempDir::new("sl-essai");
        let root = dir.path();
        version(root, "streamlink", "1");
        version(root, PRET, "2");
        mettre_en_service_dans(root).unwrap();
        assert_eq!(en_place(root).as_deref(), Some("2"));
        assert_eq!(etiquette(&root.join(ANCIENNE)).as_deref(), Some("1"));
        assert!(!root.join(PRET).exists());
        // Une autre version arrive avant la confirmation : la version sûre reste la 1.
        version(root, PRET, "3");
        mettre_en_service_dans(root).unwrap();
        assert_eq!(en_place(root).as_deref(), Some("3"));
        assert_eq!(etiquette(&root.join(ANCIENNE)).as_deref(), Some("1"));
        revenir_dans(root).unwrap();
        assert_eq!(en_place(root).as_deref(), Some("1"));
        assert!(!root.join(ANCIENNE).exists());
        let exe = tools::trouver(Tool::Streamlink, &root.join("streamlink"));
        assert!(!a_installer(root, exe.as_deref(), "3"), "plus réinstallée");
        // Version confirmée : l'ancienne disparaît, et il n'y a plus rien à reprendre.
        version(root, PRET, "4");
        mettre_en_service_dans(root).unwrap();
        confirmer_dans(root);
        assert!(!root.join(ANCIENNE).exists());
        assert!(revenir_dans(root).is_err());
        assert_eq!(en_place(root).as_deref(), Some("4"), "rien de perdu");
        // Préparée puis installée par le bouton des Réglages : rien à échanger.
        version(root, PRET, "4");
        mettre_en_service_dans(root).unwrap();
        assert!(!root.join(PRET).exists() && !root.join(ANCIENNE).exists());
    }

    /// Fichier encore ouvert (Windows) : la version en place reste, la version préparée attend.
    #[cfg(windows)]
    #[test]
    fn mise_en_place_remise_si_un_fichier_sert() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = TempDir::new("sl-verrou");
        let root = dir.path();
        version(root, "streamlink", "1");
        version(root, PRET, "2");
        let exe = tools::trouver(Tool::Streamlink, &root.join("streamlink")).unwrap();
        let ouvert = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(exe)
            .unwrap();
        assert!(mettre_en_service_dans(root).is_err());
        assert_eq!(en_place(root).as_deref(), Some("1"));
        assert_eq!(etiquette(&root.join(PRET)).as_deref(), Some("2"));
        drop(ouvert);
        mettre_en_service_dans(root).unwrap();
        assert_eq!(en_place(root).as_deref(), Some("2"));
    }

    #[test]
    fn retour_seulement_si_l_ancienne_fait_mieux() {
        assert!(comparer(|| false, || true));
        assert!(!comparer(|| false, || false), "panne de Twitch");
        assert!(!comparer(|| true, || true), "coupure passagère");
        let n = std::cell::Cell::new(0);
        let revenue = || n.replace(n.get() + 1) > 0;
        assert!(!comparer(revenue, || true), "la nouvelle marche ensuite");
    }

    /// De bout en bout, vraie archive de Streamlink et manifeste signé par des clés d'essai, dans un dossier temporaire :
    /// `cargo test manifeste_reel -- --ignored --nocapture`.
    #[test]
    #[ignore = "réseau réel : télécharge Streamlink deux fois"]
    fn manifeste_reel() {
        let dir = TempDir::new("sl-reel");
        let (root, cles) = (dir.path(), cles_d_essai());
        version(root, "streamlink", "ancienne");
        let p = commun::outils::pinned(Tool::Streamlink.key()).unwrap();
        let (tag, asset, sha) = (p.tag.as_str(), p.asset.as_str(), p.sha256.as_str());
        let exe = tools::trouver(Tool::Streamlink, &root.join("streamlink"));
        // Mauvaise empreinte, même signée : refusée, rien ne reste.
        fs::write(
            copie_locale(root),
            manifeste(1, tag, asset, &"ab".repeat(32)),
        )
        .unwrap();
        let r = preparer_dans(root, exe.as_deref(), &cles);
        println!("mauvaise empreinte : {r:?}");
        assert!(r.is_err());
        assert!(!root.join(PRET).exists());
        assert_eq!(en_place(root).as_deref(), Some("ancienne"));
        fs::write(copie_locale(root), manifeste(2, tag, asset, sha)).unwrap();
        assert_eq!(preparer_dans(root, exe.as_deref(), &cles), Ok(true));
        mettre_en_service_dans(root).unwrap();
        assert_eq!(en_place(root).as_deref(), Some(tag));
        assert_eq!(repond(&root.join("streamlink")), Ok(()));
    }
}
