//! Clé publique de publication : elle vérifie la signature de chaque mise à jour de l'application (manifeste
//! `velka-maj.json` des Releases GitHub). La clé privée correspondante n'est jamais dans le dépôt ni dans GitHub : le
//! mainteneur signe sur son PC avec `tools/sign-release`. Fichier vide ou invalide : rien n'est accepté.

pub fn public_key() -> [u8; 32] {
    commun::public_key_from_hex(include_str!("../assets/publication.pub")).unwrap_or([0; 32])
}

/// Clé publique post-quantique (ML-DSA-65) : seconde signature de chaque mise à jour, en plus d'Ed25519
/// (`assets/publication-pq.pub`, créée par `sign-release keygen-pq`). Fichier vide : pas encore de clé, rien n'est
/// vérifié en plus.
pub fn public_key_pq() -> Option<Vec<u8>> {
    commun::pq_public_key_from_hex(include_str!("../assets/publication-pq.pub"))
}

/// Seconde signature exigée depuis la 4.0.0 (la 3.2.0, signée avec les deux clés, a fait la transition) : une mise à jour
/// sans signature post-quantique valide est refusée. Chaque Release doit donc être signée avec les deux clés
/// (docs/RELEASE.md).
pub const PQ_REQUISE: bool = true;
