# Publier une version

0. Une seule fois : `cargo run -p sign-release -- keygen <chemin hors du dépôt>`, puis commiter `assets/publication.pub`
   et sauvegarder la clé privée à 2 endroits hors de GitHub. La perdre empêche toute mise à jour future.
   Seconde clé, post-quantique (ML-DSA-65), une seule fois aussi : `cargo run -p sign-release -- keygen-pq <autre chemin
   hors du dépôt>`, puis commiter `assets/publication-pq.pub` et sauvegarder cette clé privée comme la première.
   Depuis la 4.0.0, `PQ_REQUISE` est à `true` (`src/publication.rs`) : une mise à jour sans signature post-quantique
   valide est refusée. Les deux clés sont donc obligatoires pour signer.
1. Relire `.cargo/audit.toml` : retirer les exceptions marquées « à retirer » pour cette version (en corrigeant leur
   cause). Streamlink changé par manifeste depuis la dernière version : reprendre ses versions dans `PINNED` et son
   numéro dans `SERIE` (docs/STREAMLINK.md). Changer `version` dans `Cargo.toml`, ajouter la version en tête de `CHANGELOG.md`, puis commiter.
2. `git tag vX.Y.Z` puis `git push origin vX.Y.Z` (cette étiquette seule : `--tags` enverrait aussi les étiquettes
   locales).
3. Attendre la fin du workflow « Compilation » (onglet Actions) : il crée une Release brouillon avec les fichiers et
   `SHA256SUMS.txt`.
4. Signer : définir `VELKA_SIGNING_KEY_FILE` (chemin de la clé privée) et
   `VELKA_SIGNING_KEY_PQ_FILE` (chemin de la clé post-quantique), puis `cargo run -p sign-release -- sign vX.Y.Z`
   (vérifie les empreintes et l'attestation de provenance de chaque fichier, ajoute `velka-maj.json` à la Release
   après confirmation ; outil `gh` connecté). Une Release compilée avant l'ajout des attestations (3.0.0 et avant)
   ne peut plus être signée par cet outil.
5. Publier la Release brouillon à la main sur GitHub.
6. Site (`site/`) qui montre cette version : le pousser sur `main` seulement maintenant. `site.yml` le publie dès
   qu'il arrive sur `main`, et ses liens « Download » mènent à la dernière Release publiée.

Workflow raté pour une étiquette : supprimer la Release brouillon créée (s'il y en a une), corriger, puis recréer
l'étiquette.
