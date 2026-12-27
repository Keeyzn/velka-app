# Changer de version de Streamlink sans publier Velka

Quand Twitch change quelque chose, Streamlink sort en général une correction en quelques jours. Un fichier signé,
`velka-streamlink.json`, dit alors aux Velka installés quelle version prendre. Versions de Velka concernées : celles qui
contiennent `src/streamlink_maj.rs`. Les plus anciennes attendent une nouvelle version de Velka, comme avant.

## Ce qui se passe chez l'utilisateur
1. Au démarrage puis toutes les 6 heures, Velka relève le fichier (si « Vérification des mises à jour » est activé).
2. La nouvelle version est téléchargée en arrière-plan, à côté de celle qui sert. Empreinte vérifiée, puis essai : elle
   démarre, connaît Twitch et accepte les options de Velka.
3. Elle prend la place de l'ancienne dès qu'aucun live ni VOD n'est ouvert. Un live en erreur est alors relancé seul.
4. L'ancienne est gardée jusqu'à la première image d'un live. Si un live ne s'ouvre pas avant, Velka l'essaie avec
   l'ancienne : si elle seule y arrive, elle revient et la nouvelle n'est plus installée d'elle-même sur ce PC.

Téléchargement raté : l'ancienne continue de servir, nouvel essai une heure plus tard ou au prochain démarrage. Un
Streamlink installé par l'utilisateur (chemin personnalisé, `PATH`, `Program Files`) n'est jamais remplacé ainsi.

## Le jour où il faut changer de version
1. Archives :
   - Windows : rien à fabriquer, prendre l'étiquette sur https://github.com/streamlink/windows-builds/releases.
   - Mac et Linux : dans `velka-composants-mac` et `velka-composants-linux`, changer `SL_VERSION` dans
     `.github/workflows/fabrication.yml`, puis lancer « Fabrication » (onglet Actions). L'étiquette est la date du jour.
2. Essayer l'archive : l'extraire, donner son `streamlink` dans Réglages > Chemins personnalisés, ouvrir un live et une VOD.
   Le live doit s'ouvrir sans la ligne « Streamlink démarré d'avance : arrêté » dans le journal : Velka garde un Streamlink déjà chargé
   (`Stream::en_attente`), qui s'appuie sur `streamlink_cli.main`. Si elle y est, les lives s'ouvrent quand même, 0,5 s plus tard.
3. Définir `VELKA_SIGNING_KEY_FILE` et `VELKA_SIGNING_KEY_PQ_FILE` (voir RELEASE.md), puis :
   `cargo run -p sign-release -- streamlink windows=8.7.0-1 macos=2026-12-30 linux=2026-12-30`
   Un système absent de la commande garde sa version : Windows peut partir d'abord, Mac et Linux ensuite.
4. Relire le résumé et taper « oui ». Le fichier part dans la Release « Composants » du dépôt, une pré-version à garder
   telle quelle : la publier comme dernière Release couperait les mises à jour de Velka.

Revenir en arrière pour tout le monde : même commande avec l'ancienne étiquette.

À la version suivante de Velka : reprendre ces versions dans `PINNED` (`crates/commun/src/outils.rs`) et mettre dans `SERIE` le
numéro du dernier manifeste publié (affiché par la commande). Ne jamais mettre un numéro plus grand.

## Sécurité
- Deux signatures exigées, Ed25519 et ML-DSA-65, par les clés de publication, dans un domaine à part : une signature de
  mise à jour de Velka ne vaut pas pour un composant, ni l'inverse.
- Signés : numéro du manifeste, système, étiquette, nom de l'archive et empreinte SHA-256. Le fichier ne contient aucune
  adresse ; le dépôt de chaque système est inscrit dans Velka.
- Un manifeste plus ancien que le dernier reçu est refusé, même bien signé. La copie locale est revérifiée à chaque lecture.
- Seul Streamlink peut être désigné. libmpv, chargée dans Velka, ne change qu'avec une version de Velka.
- La commande vérifie l'attestation GitHub de l'archive Windows. Celles de `velka-composants-*` n'en ont pas : leur
  empreinte est celle de l'archive téléchargée au moment de signer.
