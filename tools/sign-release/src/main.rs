//! Signature des mises à jour de Velka, sur le PC du mainteneur (jamais dans GitHub Actions).
//!
//!   cargo run -p sign-release -- keygen <chemin de la clé privée> [--remplacer]
//!     Crée une nouvelle paire Ed25519. La clé privée (graine hexadécimale) est écrite dans le fichier donné, qui doit
//!     être hors du dépôt et ne pas exister ; ses droits sont restreints à l'utilisateur. La clé publique remplace le
//!     contenu de `assets/publication.pub` (refusé si une clé y est déjà, sauf avec `--remplacer`).
//!
//!   cargo run -p sign-release -- keygen-pq <chemin de la clé privée post-quantique> [--remplacer]
//!     Même chose pour la seconde clé, post-quantique (ML-DSA-65, FIPS 204) : graine de 32 octets dans le fichier
//!     donné (hors du dépôt, nouveau, droits restreints), clé publique dans `assets/publication-pq.pub`. Rien de la clé
//!     privée n'est affiché ; seule l'empreinte de la clé publique l'est.
//!
//!   cargo run -p sign-release -- sign <vX.Y.Z>
//!     Télécharge les fichiers de la Release brouillon (outil `gh`, connecté avec votre compte), vérifie leurs SHA-256
//!     avec `SHA256SUMS.txt` et leur attestation de provenance (`gh attestation verify` : produits par
//!     `release.yml` pour cette étiquette), écrit `velka-maj.json` signé avec la clé privée dont le chemin est dans la variable
//!     d'environnement `VELKA_SIGNING_KEY_FILE`, affiche un résumé, demande confirmation, puis envoie ce fichier dans la
//!     même Release. La Release reste un brouillon : elle se publie à la main sur GitHub.
//!     Si `assets/publication-pq.pub` contient une clé, chaque fichier est aussi signé avec la clé post-quantique dont
//!     le chemin est dans `VELKA_SIGNING_KEY_PQ_FILE` (obligatoire alors : sans elle, rien n'est signé).
//!
//!   cargo run -p sign-release -- streamlink [windows=<étiquette>] [macos=<étiquette>] [linux=<étiquette>]
//!     Propose une autre version de Streamlink aux Velka déjà installés, sans nouvelle version de Velka
//!     (docs/STREAMLINK.md). Télécharge l'archive de chaque étiquette donnée, calcule son empreinte, garde les autres
//!     systèmes tels que publiés, signe avec les deux clés, demande confirmation, puis publie `velka-streamlink.json`.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
use ed25519_dalek::SigningKey;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Code de l'application : source unique du nom du dépôt et du nom du manifeste.
const UPDATE_RS: &str = include_str!("../../../src/update.rs");
/// Idem pour la Release et le nom du manifeste de Streamlink.
const STREAMLINK_RS: &str = include_str!("../../../src/streamlink_maj.rs");
/// Systèmes du manifeste de Streamlink : nom court, clé de `commun::outils`, fin du nom de l'archive.
const STREAMLINK: [(&str, &str, &str); 3] = [
    ("windows", commun::outils::STREAMLINK, "-x86_64.zip"),
    (
        "macos",
        commun::outils::STREAMLINK_MACOS,
        "-macos-arm64.zip",
    ),
    (
        "linux",
        commun::outils::STREAMLINK_LINUX,
        "-linux-x86_64.zip",
    ),
];
/// Fichiers de mise à jour de chaque plateforme, tels que produits par `.github/workflows/release.yml`.
const FILES: [(&str, &str); 3] = [
    ("windows", "velka.exe"),
    ("macos", "Velka-mac.zip"),
    ("linux", "Velka-x86_64.AppImage"),
];
/// Empreintes produites par le workflow.
const SUMS: &str = "SHA256SUMS.txt";
/// Variable d'environnement qui donne le chemin de la clé privée.
const KEY_ENV: &str = "VELKA_SIGNING_KEY_FILE";
/// Variable d'environnement qui donne le chemin de la clé privée post-quantique (ML-DSA-65).
const KEY_PQ_ENV: &str = "VELKA_SIGNING_KEY_PQ_FILE";

/// Valeur d'une constante `pub const NOM: &str = "…";` de `src/update.rs`.
fn const_str(src: &str, name: &str) -> Option<String> {
    let line = src.lines().find(|l| {
        l.trim_start()
            .starts_with(&format!("pub const {name}: &str = "))
    })?;
    let start = line.find('"')? + 1;
    let end = line.rfind('"')?;
    (end > start)
        .then(|| line.get(start..end).map(str::to_string))
        .flatten()
}

fn repo() -> Result<String, String> {
    const_str(UPDATE_RS, "GITHUB_REPO")
        .ok_or_else(|| "GITHUB_REPO introuvable dans src/update.rs".into())
}

fn manifest_name() -> Result<String, String> {
    const_str(UPDATE_RS, "MANIFEST_ASSET")
        .ok_or_else(|| "MANIFEST_ASSET introuvable dans src/update.rs".into())
}

/// Racine du dépôt (dossier de l'espace de travail Cargo).
fn repo_root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.parent()
        .and_then(Path::parent)
        .map_or_else(|| here.to_path_buf(), Path::to_path_buf)
}

fn publication_pub() -> PathBuf {
    repo_root().join("assets").join("publication.pub")
}

fn publication_pq_pub() -> PathBuf {
    repo_root().join("assets").join("publication-pq.pub")
}

/// Le dossier `dir` (déjà résolu) est-il dans le dépôt de Velka, ou dans n'importe quel dépôt Git ?
fn inside_repository(dir: &Path, root: &Path) -> bool {
    if dir.starts_with(root) {
        return true;
    }
    dir.ancestors().any(|a| a.join(".git").exists())
}

fn valid_tag(tag: &str) -> Option<String> {
    let v = tag.strip_prefix('v')?;
    let parts: Vec<&str> = v.split('.').collect();
    (parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.parse::<u32>().is_ok()))
    .then(|| v.to_string())
}

/// Lit `SHA256SUMS.txt` (format de `sha256sum` : « empreinte  nom » ou « empreinte *nom »).
fn parse_sums(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (sha, name) = line
            .split_once(char::is_whitespace)
            .ok_or(format!("ligne illisible : {line}"))?;
        let name = name.trim().trim_start_matches('*');
        let sha = sha.to_ascii_lowercase();
        if sha.len() != 64
            || !sha.bytes().all(|b| b.is_ascii_hexdigit())
            || name.is_empty()
            || name.contains(['/', '\\'])
        {
            return Err(format!("ligne invalide : {line}"));
        }
        if out.iter().any(|(_, n)| n == name) {
            return Err(format!("fichier en double : {name}"));
        }
        out.push((sha, name.to_string()));
    }
    Ok(out)
}

fn sha256_hex(data: &[u8]) -> String {
    commun::to_hex(&Sha256::digest(data))
}

/// Entrée signée du manifeste pour un fichier. `sig` : lue par Velka 3.0.0 et avant (version, empreinte, taille).
/// `sig2` : lue depuis la 3.0.1, liée aussi à la plateforme et au nom du fichier. `sigpq` : même texte que `sig2`,
/// signé avec la clé post-quantique (graine `pq`), lue depuis la 3.2.0.
fn entry(
    sk: &SigningKey,
    pq: Option<&[u8; 32]>,
    version: &str,
    platform: &str,
    name: &str,
    data: &[u8],
) -> serde_json::Value {
    let sha = sha256_hex(data);
    let size = data.len() as u64;
    let sig = commun::publication_sign(
        sk,
        commun::Publication::MiseAJour,
        &commun::update_text(version, &sha, size),
    );
    let sig2 = commun::publication_sign(
        sk,
        commun::Publication::MiseAJourCiblee,
        &commun::update_target_text(version, platform, name, &sha, size),
    );
    let mut e =
        serde_json::json!({ "asset": name, "size": size, "sha256": sha, "sig": sig, "sig2": sig2 });
    if let Some(seed) = pq {
        e["sigpq"] = commun::publication_pq_sign(
            seed,
            commun::Publication::MiseAJourCiblee,
            &commun::update_target_text(version, platform, name, &sha, size),
        )
        .into();
    }
    e
}

/// Clé post-quantique pour signer : graine et clé publique attendue (celle de `assets/publication-pq.pub`).
type PqKey = ([u8; 32], Vec<u8>);

/// Manifeste complet, chaque signature revérifiée avec la clé publique de l'application (et la clé post-quantique).
fn build_manifest(
    sk: &SigningKey,
    public: &[u8; 32],
    pq: Option<&PqKey>,
    version: &str,
    files: &[(&str, &str, Vec<u8>)],
) -> Result<serde_json::Value, String> {
    let mut m = serde_json::json!({ "version": version });
    for (platform, name, data) in files {
        let e = entry(sk, pq.map(|(seed, _)| seed), version, platform, name, data);
        let sha = e["sha256"].as_str().unwrap_or_default();
        let size = data.len() as u64;
        let ok = commun::publication_verify(
            public,
            commun::Publication::MiseAJour,
            &commun::update_text(version, sha, size),
            e["sig"].as_str().unwrap_or_default(),
        ) && commun::publication_verify(
            public,
            commun::Publication::MiseAJourCiblee,
            &commun::update_target_text(version, platform, name, sha, size),
            e["sig2"].as_str().unwrap_or_default(),
        );
        if !ok {
            return Err(format!("signature de {name} refusée par la clé publique"));
        }
        if let Some((_, pq_public)) = pq {
            let ok = commun::publication_pq_verify(
                pq_public,
                commun::Publication::MiseAJourCiblee,
                &commun::update_target_text(version, platform, name, sha, size),
                e["sigpq"].as_str().unwrap_or_default(),
            );
            if !ok {
                return Err(format!(
                    "signature post-quantique de {name} refusée par la clé publique"
                ));
            }
        }
        m[*platform] = e;
    }
    Ok(m)
}

fn gh(args: &[&str]) -> Result<String, String> {
    let out = Command::new("gh")
        .args(args)
        .output()
        .map_err(|e| format!("outil gh introuvable ({e}) : installez GitHub CLI"))?;
    if !out.status.success() {
        return Err(format!(
            "gh {} : {}",
            args.first().unwrap_or(&""),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Le fichier sort bien de `release.yml` de ce dépôt, pour cette étiquette, sur un runner de GitHub (attestation
/// de provenance Sigstore créée par le workflow) : un fichier remplacé à la main dans la Release est refusé.
fn verify_attestation(file: &Path, repo: &str, tag: &str) -> Result<(), String> {
    gh(&[
        "attestation",
        "verify",
        &file.to_string_lossy(),
        "--repo",
        repo,
        "--signer-workflow",
        &format!("{repo}/.github/workflows/release.yml"),
        "--source-ref",
        &format!("refs/tags/{tag}"),
        "--deny-self-hosted-runners",
    ])
    .map(|_| ())
    .map_err(|e| {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        format!("{name} : attestation de provenance absente ou refusée ({e}) : rien n'est signé")
    })
}

/// Restreint les droits du fichier de clé à l'utilisateur courant.
fn restrict(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        let user = std::env::var("USERNAME").map_err(|_| "variable USERNAME absente")?;
        let who = match std::env::var("USERDOMAIN") {
            Ok(d) if !d.is_empty() => format!("{d}\\{user}"),
            _ => user,
        };
        let ok = Command::new("icacls")
            .arg(path)
            .args(["/inheritance:r", "/grant:r", &format!("{who}:(R,W)")])
            .output()
            .is_ok_and(|o| o.status.success());
        if !ok {
            return Err("droits du fichier non restreints (icacls a échoué)".into());
        }
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Chemin de la future clé privée : absolu, dossier existant, hors de tout dépôt Git.
fn private_key_target(target: &str) -> Result<PathBuf, String> {
    let target = std::path::absolute(target).map_err(|e| format!("chemin invalide : {e}"))?;
    let parent = target.parent().ok_or("chemin invalide")?;
    let parent = parent
        .canonicalize()
        .map_err(|e| format!("dossier introuvable : {e}"))?;
    let root = repo_root().canonicalize().map_err(|e| e.to_string())?;
    if inside_repository(&parent, &root) {
        return Err(
            "refusé : ce chemin est dans un dépôt Git. Choisissez un dossier hors du dépôt.".into(),
        );
    }
    Ok(target)
}

/// Écrit une graine (hexadécimal) dans un fichier nouveau, droits restreints à l'utilisateur.
fn write_private_key(target: &Path, seed: &[u8; 32]) -> Result<(), String> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options.open(target).map_err(|e| {
        format!("écriture de la clé privée impossible (le fichier existe déjà ?) : {e}")
    })?;
    f.write_all(format!("{}\n", commun::to_hex(seed)).as_bytes())
        .map_err(|e| e.to_string())?;
    drop(f);
    if let Err(e) = restrict(target) {
        eprintln!("ATTENTION : {e}. Restreignez les droits du fichier à la main.");
    }
    Ok(())
}

/// Seconde clé de publication, post-quantique (ML-DSA-65) : graine écrite dans `target`, clé publique dans
/// `assets/publication-pq.pub`. Rien de la clé privée n'est affiché.
fn keygen_pq(target: &str, replace: bool) -> Result<(), String> {
    let target = private_key_target(target)?;
    let pub_path = publication_pq_pub();
    let current = std::fs::read_to_string(&pub_path).unwrap_or_default();
    if commun::pq_public_key_from_hex(&current).is_some() && !replace {
        return Err("assets/publication-pq.pub contient déjà une clé : les versions qui l'embarquent refuseraient les \
                    mises à jour signées avec une nouvelle clé. Ajoutez --remplacer seulement si c'est voulu."
            .into());
    }
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| format!("générateur aléatoire indisponible : {e}"))?;
    write_private_key(&target, &seed)?;
    let public = commun::pq_public_from_seed(&seed);
    seed.fill(0);
    std::fs::write(&pub_path, format!("{}\n", commun::to_hex(&public)))
        .map_err(|e| format!("écriture de assets/publication-pq.pub impossible : {e}"))?;
    println!("Nouvelle clé post-quantique (ML-DSA-65) créée.");
    println!("  Clé privée : {}", target.display());
    println!(
        "  Clé publique : assets/publication-pq.pub (empreinte SHA-256 {})",
        sha256_hex(&public).get(..16).unwrap_or_default()
    );
    println!("À faire : sauvegarder la clé privée à deux endroits hors de GitHub, puis commiter assets/publication-pq.pub.");
    println!("Signer ensuite avec VELKA_SIGNING_KEY_PQ_FILE en plus de VELKA_SIGNING_KEY_FILE (docs/RELEASE.md).");
    Ok(())
}

fn keygen(target: &str, replace: bool) -> Result<(), String> {
    let target = private_key_target(target)?;
    let pub_path = publication_pub();
    let current = std::fs::read_to_string(&pub_path).unwrap_or_default();
    if commun::public_key_from_hex(&current).is_some() && !replace {
        return Err("assets/publication.pub contient déjà une clé : les installations existantes ne vérifieraient plus les \
                    mises à jour signées avec une nouvelle clé. Ajoutez --remplacer seulement si c'est voulu."
            .into());
    }
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| format!("générateur aléatoire indisponible : {e}"))?;
    let sk = SigningKey::from_bytes(&seed);
    write_private_key(&target, &seed)?;
    let public = commun::to_hex(&sk.verifying_key().to_bytes());
    std::fs::write(&pub_path, format!("{public}\n"))
        .map_err(|e| format!("écriture de assets/publication.pub impossible : {e}"))?;
    println!("Nouvelle paire de clés créée.");
    println!("  Clé privée : {}", target.display());
    println!("  Clé publique (assets/publication.pub) : {public}");
    println!("À faire : sauvegarder la clé privée à deux endroits hors de GitHub, puis commiter assets/publication.pub.");
    println!("Sans cette clé privée, plus aucune mise à jour ne pourra être signée pour les installations existantes.");
    Ok(())
}

fn load_key() -> Result<(SigningKey, [u8; 32]), String> {
    let path = std::env::var(KEY_ENV)
        .map_err(|_| format!("variable {KEY_ENV} absente (chemin du fichier de clé privée)"))?;
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("lecture de la clé privée impossible : {e}"))?;
    let sk = commun::signing_key_from_hex(&text)
        .ok_or("clé privée invalide (64 caractères hexadécimaux attendus)")?;
    let expected = std::fs::read_to_string(publication_pub()).unwrap_or_default();
    let expected = commun::public_key_from_hex(&expected)
        .ok_or("assets/publication.pub est vide ou invalide : lancez d'abord « keygen »")?;
    if sk.verifying_key().to_bytes() != expected {
        return Err(
            "la clé privée ne correspond pas à assets/publication.pub : rien n'est signé".into(),
        );
    }
    Ok((sk, expected))
}

/// Clé post-quantique pour signer, si l'application en a une (`assets/publication-pq.pub`) : sa clé privée est alors
/// obligatoire et doit correspondre. `None` : pas encore de clé post-quantique, signature Ed25519 seule.
fn load_key_pq() -> Result<Option<PqKey>, String> {
    let expected = std::fs::read_to_string(publication_pq_pub()).unwrap_or_default();
    let Some(expected) = commun::pq_public_key_from_hex(&expected) else {
        return Ok(None);
    };
    let path = std::env::var(KEY_PQ_ENV).map_err(|_| {
        format!(
            "variable {KEY_PQ_ENV} absente : assets/publication-pq.pub contient une clé, la signature post-quantique \
             est obligatoire"
        )
    })?;
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("lecture de la clé privée post-quantique impossible : {e}"))?;
    let seed = commun::from_hex(&text)
        .and_then(|b| <[u8; 32]>::try_from(b).ok())
        .ok_or("clé privée post-quantique invalide (64 caractères hexadécimaux attendus)")?;
    if commun::pq_public_from_seed(&seed) != expected {
        return Err(
            "la clé privée post-quantique ne correspond pas à assets/publication-pq.pub : rien n'est signé"
                .into(),
        );
    }
    Ok(Some((seed, expected)))
}

fn sign(tag: &str) -> Result<(), String> {
    let version = valid_tag(tag).ok_or("étiquette invalide (attendu : vX.Y.Z)")?;
    let (sk, public) = load_key()?;
    let pq = load_key_pq()?;
    let repo = repo()?;
    let manifest = manifest_name()?;

    let view = gh(&[
        "release",
        "view",
        tag,
        "--repo",
        &repo,
        "--json",
        "isDraft,isPrerelease,assets",
    ])?;
    let view: serde_json::Value =
        serde_json::from_str(&view).map_err(|e| format!("réponse de gh illisible : {e}"))?;
    if view["isDraft"].as_bool() != Some(true) {
        return Err(format!(
            "la Release {tag} n'est pas un brouillon : rien n'est fait"
        ));
    }

    let dir = std::env::temp_dir().join(format!("velka-sign-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let result = (|| {
        let dir_s = dir.to_string_lossy().into_owned();
        let mut args = vec![
            "release",
            "download",
            tag,
            "--repo",
            &repo,
            "--dir",
            &dir_s,
            "--pattern",
            SUMS,
        ];
        for (_, name) in &FILES {
            args.extend(["--pattern", name]);
        }
        gh(&args)?;
        let sums = parse_sums(
            &std::fs::read_to_string(dir.join(SUMS)).map_err(|e| format!("{SUMS} absent : {e}"))?,
        )?;
        for (sha, name) in &sums {
            if FILES.iter().all(|(_, n)| n != name) {
                continue; // autres fichiers de la Release (installateur, .dmg) : vérifiés par le workflow, pas signés ici
            }
            let data = std::fs::read(dir.join(name)).map_err(|e| format!("{name} absent : {e}"))?;
            if sha256_hex(&data) != *sha {
                return Err(format!(
                    "{name} : empreinte différente de {SUMS} : rien n'est signé"
                ));
            }
            verify_attestation(&dir.join(name), &repo, tag)?;
        }
        let mut files = Vec::new();
        for (platform, name) in FILES {
            if sums.iter().all(|(_, n)| n != name) {
                return Err(format!("{name} absent de {SUMS}"));
            }
            files.push((
                platform,
                name,
                std::fs::read(dir.join(name)).map_err(|e| e.to_string())?,
            ));
        }
        let m = build_manifest(&sk, &public, pq.as_ref(), &version, &files)?;
        let out = dir.join(&manifest);
        std::fs::write(
            &out,
            serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;

        println!("Release {tag} ({repo}), brouillon. Fichiers vérifiés et signés :");
        println!(
            "  Signatures : {}",
            if pq.is_some() {
                "Ed25519 et ML-DSA-65 (post-quantique)"
            } else {
                "Ed25519 seule (aucune clé dans assets/publication-pq.pub)"
            }
        );
        for (platform, name, data) in &files {
            println!(
                "  {platform:8} {name:24} {:>12} octets  {}",
                data.len(),
                sha256_hex(data)
            );
        }
        print!("Envoyer {manifest} dans cette Release brouillon ? Tapez « oui » pour confirmer : ");
        std::io::stdout().flush().map_err(|e| e.to_string())?;
        let mut answer = String::new();
        std::io::stdin()
            .read_line(&mut answer)
            .map_err(|e| e.to_string())?;
        if answer.trim() != "oui" {
            println!("Annulé : rien n'a été envoyé.");
            return Ok(());
        }
        gh(&[
            "release",
            "upload",
            tag,
            &out.to_string_lossy(),
            "--repo",
            &repo,
            "--clobber",
        ])?;
        println!(
            "{manifest} envoyé. La Release reste un brouillon : publiez-la à la main sur GitHub."
        );
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

/// Étiquettes demandées : `windows=8.7.0-1`… Chaque système une fois au plus, au moins un.
fn etiquettes_demandees(args: &[&str]) -> Result<Vec<(usize, String)>, String> {
    let mut out: Vec<(usize, String)> = Vec::new();
    for a in args {
        let (nom, tag) = a
            .split_once('=')
            .filter(|(_, tag)| !tag.is_empty() && !tag.starts_with('-'))
            .ok_or(format!("argument invalide : {a}"))?;
        let i = STREAMLINK
            .iter()
            .position(|(n, _, _)| *n == nom)
            .filter(|i| out.iter().all(|(j, _)| j != i))
            .ok_or(format!("système inconnu ou en double : {nom}"))?;
        out.push((i, tag.to_string()));
    }
    if out.is_empty() {
        return Err("donnez au moins un système, par exemple windows=8.7.0-1".into());
    }
    Ok(out)
}

/// Manifeste de Streamlink : `nouvelles` remplace les entrées de `publie` (déjà vérifié), les autres sont reprises.
/// Tout est signé de nouveau sous le numéro suivant, puis relu comme le fera l'application.
fn manifeste_streamlink(
    sk: &SigningKey,
    public: &[u8; 32],
    pq: &PqKey,
    publie: Option<&serde_json::Value>,
    nouvelles: &[commun::outils::Pinned],
) -> Result<serde_json::Value, String> {
    let mut serie = commun::outils::SERIE;
    let mut entrees = Vec::new();
    for (_, outil, _) in STREAMLINK {
        let ancienne = match publie {
            Some(m) => commun::outils::entree_signee(m, outil, public, &pq.1)?,
            None => None,
        };
        if let Some((n, _)) = &ancienne {
            serie = serie.max(*n);
        }
        let nouvelle = nouvelles.iter().find(|p| p.outil == outil).cloned();
        entrees.extend(nouvelle.or(ancienne.map(|(_, p)| p)));
    }
    serie += 1;
    let mut m = serde_json::json!({ "serie": serie });
    for p in &entrees {
        let (texte, usage) = (
            commun::outils::texte_signe(serie, p),
            commun::Publication::Composant,
        );
        m[&p.outil] = serde_json::json!({
            "tag": p.tag, "asset": p.asset, "sha256": p.sha256,
            "sig": commun::publication_sign(sk, usage, &texte),
            "sigpq": commun::publication_pq_sign(&pq.0, usage, &texte),
        });
        if commun::outils::entree_signee(&m, &p.outil, public, &pq.1)? != Some((serie, p.clone())) {
            return Err(format!("{} : relecture du manifeste différente", p.outil));
        }
    }
    Ok(m)
}

/// Télécharge l'archive de Streamlink d'une étiquette et calcule son empreinte.
fn archive_streamlink(i: usize, tag: &str, dir: &Path) -> Result<commun::outils::Pinned, String> {
    let (nom, outil, fin) = STREAMLINK.get(i).ok_or("système inconnu")?;
    let depot = commun::outils::repo(outil).ok_or("dépôt inconnu")?;
    let dir = dir.join(nom);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    gh(&[
        "release",
        "download",
        tag,
        "--repo",
        depot,
        "--dir",
        &dir.to_string_lossy(),
        "--pattern",
        &format!("streamlink-*{fin}"),
    ])?;
    let fichiers: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .collect();
    let [fichier] = fichiers.as_slice() else {
        return Err(format!(
            "{depot} {tag} : une archive attendue, {} trouvée(s)",
            fichiers.len()
        ));
    };
    // Releases de Streamlink pour Windows : figées et attestées par GitHub. Celles de velka-composants-* ne le sont pas.
    if *outil == commun::outils::STREAMLINK {
        gh(&[
            "release",
            "verify-asset",
            tag,
            &fichier.to_string_lossy(),
            "--repo",
            depot,
        ])
        .map_err(|e| format!("attestation refusée ({e}) : rien n'est signé"))?;
    }
    let data = std::fs::read(fichier).map_err(|e| e.to_string())?;
    let asset = fichier.file_name().unwrap_or_default().to_string_lossy();
    println!(
        "  {nom:8} {asset}  {} octets  {}",
        data.len(),
        sha256_hex(&data)
    );
    Ok(commun::outils::Pinned {
        outil: outil.to_string(),
        tag: tag.into(),
        asset: asset.into_owned(),
        sha256: sha256_hex(&data),
    })
}

fn streamlink(args: &[&str]) -> Result<(), String> {
    let demandees = etiquettes_demandees(args)?;
    let (sk, public) = load_key()?;
    let pq = load_key_pq()?.ok_or("assets/publication-pq.pub est vide : rien n'est signé")?;
    let repo = repo()?;
    let release = const_str(STREAMLINK_RS, "RELEASE").ok_or("RELEASE introuvable")?;
    let nom = const_str(STREAMLINK_RS, "MANIFESTE").ok_or("MANIFESTE introuvable")?;
    let dir = std::env::temp_dir().join(format!("velka-streamlink-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let result = (|| {
        let fichier = dir.join(&nom);
        // Seule l'absence de la Release autorise à repartir de zéro : toute autre erreur (réseau) arrête tout, sinon le
        // numéro repartirait à 1 et les Velka installés ignoreraient le manifeste.
        let existe = match gh(&["release", "view", &release, "--repo", &repo]) {
            Ok(_) => true,
            Err(e) if e.contains("release not found") => false,
            Err(e) => return Err(e),
        };
        let publie: Option<serde_json::Value> = if existe {
            gh(&[
                "release",
                "download",
                &release,
                "--repo",
                &repo,
                "--dir",
                &dir.to_string_lossy(),
                "--pattern",
                &nom,
            ])?;
            let t = std::fs::read_to_string(&fichier).map_err(|e| e.to_string())?;
            Some(
                serde_json::from_str(&t)
                    .map_err(|e| format!("manifeste publié illisible : {e}"))?,
            )
        } else {
            None
        };
        println!("Archives de Streamlink :");
        let nouvelles = demandees
            .iter()
            .map(|(i, tag)| archive_streamlink(*i, tag, &dir))
            .collect::<Result<Vec<_>, _>>()?;
        let m = manifeste_streamlink(&sk, &public, &pq, publie.as_ref(), &nouvelles)?;
        std::fs::write(
            &fichier,
            serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        println!("Manifeste n° {}, signé par les deux clés :", m["serie"]);
        for (n, outil, _) in STREAMLINK {
            println!(
                "  {n:8} {}",
                m[outil]["tag"]
                    .as_str()
                    .unwrap_or("inchangé (version inscrite dans Velka)")
            );
        }
        print!(
            "Tous les Velka installés vont recevoir ces versions. Tapez « oui » pour publier : "
        );
        std::io::stdout().flush().map_err(|e| e.to_string())?;
        let mut answer = String::new();
        std::io::stdin()
            .read_line(&mut answer)
            .map_err(|e| e.to_string())?;
        if answer.trim() != "oui" {
            println!("Annulé : rien n'a été publié.");
            return Ok(());
        }
        let fichier = fichier.to_string_lossy();
        if existe {
            gh(&[
                "release",
                "upload",
                &release,
                &fichier,
                "--repo",
                &repo,
                "--clobber",
            ])?;
        } else {
            // Pré-version : jamais « la dernière Release », que lisent les mises à jour de Velka.
            gh(&[
                "release",
                "create",
                &release,
                &fichier,
                "--repo",
                &repo,
                "--prerelease",
                "--latest=false",
                "--title",
                "Composants",
                "--notes",
                "Version de Streamlink proposée aux Velka installés. Rien à télécharger ici.",
            ])?;
        }
        println!("Publié.");
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["keygen", path] => keygen(path, false),
        ["keygen", path, "--remplacer"] => keygen(path, true),
        ["keygen-pq", path] => keygen_pq(path, false),
        ["keygen-pq", path, "--remplacer"] => keygen_pq(path, true),
        ["sign", tag] => sign(tag),
        ["streamlink", ref reste @ ..] => streamlink(reste),
        _ => Err("utilisation : sign-release keygen <chemin hors du dépôt> [--remplacer] | sign-release keygen-pq \
                  <chemin hors du dépôt> [--remplacer] | sign-release sign <vX.Y.Z> | sign-release streamlink \
                  [windows=<étiquette>] [macos=<étiquette>] [linux=<étiquette>]"
            .into()),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("sign-release : {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constantes_lues_dans_le_code_de_l_application() {
        assert_eq!(repo().unwrap(), "Keeyzn/velka-app");
        assert_eq!(manifest_name().unwrap(), "velka-maj.json");
        assert_eq!(
            const_str("pub const X: &str = \"a\";", "X").as_deref(),
            Some("a")
        );
        assert_eq!(const_str("pub const Y: &str = \"a\";", "X"), None);
    }

    #[test]
    fn manifeste_de_streamlink() {
        use commun::outils::{entree_signee, Pinned, SERIE};
        assert_eq!(
            const_str(STREAMLINK_RS, "RELEASE").as_deref(),
            Some("composants")
        );
        assert_eq!(
            const_str(STREAMLINK_RS, "MANIFESTE").as_deref(),
            Some("velka-streamlink.json")
        );
        assert_eq!(
            etiquettes_demandees(&["linux=2026-12-30", "windows=8.7.0-1"]).unwrap(),
            vec![(2, "2026-12-30".into()), (0, "8.7.0-1".into())]
        );
        for faux in [
            &[][..],
            &["windows"],
            &["windows="],
            &["windows=--x"],
            &["bsd=1"],
            &["linux=1", "linux=2"],
        ] {
            assert!(etiquettes_demandees(faux).is_err(), "{faux:?}");
        }
        let sk = SigningKey::from_bytes(&[5; 32]);
        let pk = sk.verifying_key().to_bytes();
        let pq: PqKey = ([8; 32], commun::pq_public_from_seed(&[8; 32]));
        let p = |outil: &str, tag: &str| Pinned {
            outil: outil.into(),
            tag: tag.into(),
            asset: format!("streamlink-{tag}.zip"),
            sha256: "ab".repeat(32),
        };
        let (win, linux) = (STREAMLINK[0].1, STREAMLINK[2].1);
        let un = manifeste_streamlink(&sk, &pk, &pq, None, &[p(win, "8.7.0-1")]).unwrap();
        assert_eq!(
            entree_signee(&un, win, &pk, &pq.1),
            Ok(Some((SERIE + 1, p(win, "8.7.0-1"))))
        );
        assert_eq!(entree_signee(&un, linux, &pk, &pq.1), Ok(None));
        // Linux plus tard : Windows est repris tel quel, sous le nouveau numéro.
        let deux =
            manifeste_streamlink(&sk, &pk, &pq, Some(&un), &[p(linux, "2026-12-30")]).unwrap();
        for q in [p(win, "8.7.0-1"), p(linux, "2026-12-30")] {
            let lu = entree_signee(&deux, &q.outil, &pk, &pq.1);
            assert_eq!(lu, Ok(Some((SERIE + 2, q))));
        }
        // Manifeste publié modifié par quelqu'un d'autre : rien n'est repris ni signé.
        let mut faux = un.clone();
        faux[win]["tag"] = "9.9.9-1".into();
        assert!(manifeste_streamlink(&sk, &pk, &pq, Some(&faux), &[p(linux, "x")]).is_err());
    }

    #[test]
    fn etiquettes() {
        assert_eq!(valid_tag("v1.2.3").as_deref(), Some("1.2.3"));
        assert!(valid_tag("1.2.3").is_none());
        assert!(valid_tag("v1.2").is_none());
        assert!(valid_tag("v1.2.x").is_none());
        assert!(valid_tag("v1..3").is_none());
    }

    #[test]
    fn empreintes() {
        let a = "ab".repeat(32);
        let b = "CD".repeat(32);
        let s = parse_sums(&format!("{a}  velka.exe\n{b} *Velka-mac.zip\n\n")).unwrap();
        assert_eq!(
            s,
            vec![
                (a.clone(), "velka.exe".to_string()),
                (b.to_lowercase(), "Velka-mac.zip".to_string())
            ]
        );
        assert!(parse_sums(&format!("{a}  ../x")).is_err(), "chemin refusé");
        assert!(parse_sums("abc  velka.exe").is_err(), "empreinte courte");
        assert!(parse_sums(&format!("{a}  a\n{a}  a")).is_err(), "doublon");
    }

    #[test]
    fn cle_privee_jamais_dans_un_depot() {
        let root = repo_root().canonicalize().unwrap();
        assert!(inside_repository(&root, &root));
        assert!(inside_repository(&root.join("assets"), &root));
        let tmp = std::env::temp_dir().join(format!("velka-sign-test-{}", std::process::id()));
        let depot = tmp.join("autre-depot");
        std::fs::create_dir_all(depot.join(".git")).unwrap();
        std::fs::create_dir_all(depot.join("cles")).unwrap();
        assert!(
            inside_repository(&depot.join("cles"), &root),
            "dossier d'un autre dépôt Git"
        );
        let libre = tmp.join("hors-depot");
        std::fs::create_dir_all(&libre).unwrap();
        let libre = libre.canonicalize().unwrap();
        // Le dossier temporaire du système n'est normalement pas dans un dépôt Git.
        if !libre.ancestors().any(|a| a.join(".git").exists()) {
            assert!(!inside_repository(&libre, &root));
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Le manifeste signé est accepté par la clé publique correspondante, refusé par une autre.
    #[test]
    fn manifeste_signe_verifiable() {
        let sk = SigningKey::from_bytes(&[5; 32]);
        let pk = sk.verifying_key().to_bytes();
        let files = vec![
            ("windows", "velka.exe", b"exe".to_vec()),
            ("linux", "Velka-x86_64.AppImage", b"app".to_vec()),
        ];
        let m = build_manifest(&sk, &pk, None, "1.2.3", &files).unwrap();
        assert!(
            m["windows"].get("sigpq").is_none(),
            "sans clé post-quantique : pas de sigpq"
        );
        assert_eq!(m["version"], "1.2.3");
        let e = &m["windows"];
        assert_eq!(
            (e["asset"].as_str(), e["size"].as_u64()),
            (Some("velka.exe"), Some(3))
        );
        let text = commun::update_text("1.2.3", e["sha256"].as_str().unwrap(), 3);
        assert!(commun::publication_verify(
            &pk,
            commun::Publication::MiseAJour,
            &text,
            e["sig"].as_str().unwrap()
        ));
        let cible = |plat: &str, asset: &str| {
            commun::update_target_text("1.2.3", plat, asset, e["sha256"].as_str().unwrap(), 3)
        };
        let sig2 = e["sig2"].as_str().unwrap();
        assert!(commun::publication_verify(
            &pk,
            commun::Publication::MiseAJourCiblee,
            &cible("windows", "velka.exe"),
            sig2
        ));
        assert!(
            !commun::publication_verify(
                &pk,
                commun::Publication::MiseAJourCiblee,
                &cible("linux", "velka.exe"),
                sig2
            ),
            "sig2 liée à la plateforme"
        );
        let autre = SigningKey::from_bytes(&[6; 32]).verifying_key().to_bytes();
        assert!(
            build_manifest(&sk, &autre, None, "1.2.3", &files).is_err(),
            "clé publique différente : refusé"
        );
    }

    /// Avec la clé post-quantique : chaque fichier porte aussi `sigpq`, vérifiable avec la clé publique PQ et liée à la
    /// plateforme ; une clé publique PQ qui ne correspond pas : rien n'est signé.
    #[test]
    fn manifeste_signe_post_quantique() {
        let sk = SigningKey::from_bytes(&[5; 32]);
        let pk = sk.verifying_key().to_bytes();
        let pq: PqKey = ([8; 32], commun::pq_public_from_seed(&[8; 32]));
        let files = vec![("windows", "velka.exe", b"exe".to_vec())];
        let m = build_manifest(&sk, &pk, Some(&pq), "1.2.3", &files).unwrap();
        let e = &m["windows"];
        let cible = |plat: &str| {
            commun::update_target_text("1.2.3", plat, "velka.exe", e["sha256"].as_str().unwrap(), 3)
        };
        let sigpq = e["sigpq"].as_str().unwrap();
        let k = commun::Publication::MiseAJourCiblee;
        assert!(commun::publication_pq_verify(
            &pq.1,
            k,
            &cible("windows"),
            sigpq
        ));
        assert!(!commun::publication_pq_verify(
            &pq.1,
            k,
            &cible("linux"),
            sigpq
        ));
        assert!(
            e["sig2"].as_str().is_some(),
            "Ed25519 toujours là (hybride)"
        );
        let faux: PqKey = ([8; 32], commun::pq_public_from_seed(&[9; 32]));
        assert!(build_manifest(&sk, &pk, Some(&faux), "1.2.3", &files).is_err());
    }
}
