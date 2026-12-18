# Changements

Changements visibles de chaque version publiée. Notes complètes (français et anglais) et fichiers à télécharger :
[Releases](https://github.com/Keeyzn/velka-app/releases).

## 3.2.0 (18/12/2026)

**Sécurité**
- Mises à jour : seconde signature, post-quantique (ML-DSA-65), en plus d'Ed25519.
- Connexion au compte et emotes externes : deux cas de données anormales mieux traités (tests de résistance ajoutés).

**Améliorations**
- Démarrage : accueil rempli en 0,7 s au lieu de 3,5 s (mesuré avec 35 favoris) ; un live s'ouvre un peu plus vite.
- Live : après une coupure ou une mise en veille, retour au direct au lieu de rester en retard ; une coupure
  d'Internet est annoncée en une dizaine de secondes au lieu d'environ 90.
- Chat : reprise en une minute environ après une mise en veille, au lieu de six.
- Lecteur : environ 190 Mo de mémoire en moins par live ; vidéo cachée ou fenêtre réduite : la vidéo s'arrête et le
  son continue, le processeur se repose.
- macOS : capot fermé ou écran en veille, l'application ne dessine plus pour personne (environ 15 fois moins de
  processeur sur un live ; le son continue).
- Application plus légère (langues compressées) ; barre latérale et cache d'images plus sobres.

**Corrections**
- Lisibilité : textes, pastilles et pseudos lisibles sur tous les fonds (contraste), lecteur d'écran mieux renseigné.
- Petits écrans : premier lancement, didacticiel, écran « Hors ligne » et barre du lecteur ne débordent plus.
- Windows : un gel possible de l'application (recherche de sa propre fenêtre) supprimé.
- Écran « Hors ligne » et audio seul : le processeur ne tourne plus pour rien (plus d'un cœur sur l'écran « Hors
  ligne » en 3.1.2).

## 3.1.2 (11/12/2026)

**Sécurité**
- serde_json 1.0.157 : corrige RUSTSEC-2026-0649 et RUSTSEC-2026-0650.
- Dépendances à jour (eframe 0.38, chacha20poly1305 0.11, sha2 0.11, serde 1.0.230), sans changement visible.

## 3.1.1 (07/12/2026)

**Améliorations**
- Chat : environ 10 fois moins de calcul à chaque image sur un chat chargé.
- VOD : « Arrêter » ramène à la page VOD, sur la chaîne ouverte.
- VOD : la VOD en cours est entourée de vert ; les boutons Précédent et Suivant de la souris reviennent à la page VOD
  et rouvrent la vidéo.
- VOD : titres sur deux lignes ; la recherche ne bouge plus entre les pages VOD et Multistream.

**Corrections**
- Chat : « Revenir en bas » et l'envoi d'un message sur un live très actif ne vident plus le chat une seconde, ne le
  décrochent plus du bas et ne bloquent plus la molette.

## 3.1.0 (05/12/2026)

**Nouveautés**
- Onglet VOD : anciens lives et clips des chaînes suivies, recherche de chaîne, barre de progression. Les VOD
  réservées aux abonnés ne sont pas lisibles.
- Multistream en fond, contrôlé depuis la barre latérale ; un live du multistream passe au lecteur principal sans
  reconnexion.
- Chat : répondre à un message.
- Lecteur : ajout aux favoris, écran « Hors ligne » qui propose d'autres chaînes en direct.
- Barre latérale : lives à jour sur toutes les pages.
- Option « Codecs avancés (jusqu'à 1440p) » : H.265 et AV1 (désactivée par défaut).
- À propos : « Signaler un bug » ; soutien par Buy Me a Coffee.

**Corrections**
- Multistream : ralenti corrigé.
- Composants : téléchargement coupé seulement après 60 s sans données.
- macOS : Streamlink s'arrête aussi quand Velka est arrêté de force.

## 3.0.2 (04/12/2026)

**Linux**
- L'AppImage démarre dès glibc 2.35 (Ubuntu 22.04, Linux Mint 21). Les 3.0.0 et 3.0.1 demandaient glibc 2.43 :
  une 3.0.1 qui ne s'ouvre pas doit être retéléchargée.
- Les mises à jour Linux sont essayées avant de remplacer l'appli ; une version qui ne démarre pas est refusée.

**Corrections**
- Chat : reconnexion automatique après une mise en veille ou un changement de réseau.
- Multistream : changer la qualité ne ferme plus une vignette par erreur.
- Linux et macOS : Streamlink s'arrête avec Velka, même après un plantage.
- Réglages : un enregistrement raté est réessayé.
- Rapport de plantage : il ne plante plus lui-même sur certains caractères.

## 3.0.1 (03/12/2026)

**Nouveautés**
- Multistream « Remplir la fenêtre » : grille ou Focus sur toute la fenêtre, sans plein écran.
- Lueur du lecteur (désactivée par défaut) : lumière aux couleurs du live derrière le lecteur.
- Recherche : chaînes hors ligne indiquées ; la page s'assombrit pendant la recherche.
- Multistream : un live terminé se ferme seul ; les chaînes ajoutées entrent dans les récents.

**Corrections**
- Petits écrans (1366 × 768) : la fenêtre tient dans l'écran.
- Linux et macOS : chinois, japonais et coréen affichés ; symboles des titres sur les 3 systèmes.
- Nouveau logo dans l'installateur Windows.

**Sécurité**
- Signature des mises à jour liée au système et au nom du fichier ; provenance des fichiers vérifiée avant signature.
- libmpv : scripts et liens externes désactivés ; taille des images reçues bornée.
- Streamlink choisit son port local ; Velka utilise sa propre copie en priorité.
- macOS : clé des secrets ajoutée au Trousseau sans ligne de commande ; mise à jour préparée dans un dossier privé.
- ed25519-dalek 3 (RUSTSEC-2026-0620).
- Linux : `libsecret-tools` permet de ranger les jetons dans le trousseau du bureau.

## 3.0.0 (02/12/2026)

**Nouvelle interface, refaite de zéro**
- Accueil : un live à la une, puis les chaînes en direct en cartes, avec des pastilles de jeux pour filtrer.
- Barre latérale : recherche, accueil, multistream, lives et réglages ; colonne d'avatars pendant la lecture.
- Lecteur : commandes qui s'effacent, infos du live sous la vidéo, chat déplaçable ou repliable.
- Multistream : disposition Grille ou Focus, plein écran pour un live ou toute la grille.
- Réglages : panneau par-dessus l'écran en cours, avec recherche.
- Apparence : thèmes Clair, Dark, Sombre ou système, contraste élevé, 10 couleurs.

**Ce qui change à la mise à jour**
- La couleur d'accent personnalisée et « Améliorer le contraste » sont remplacées par 10 couleurs (départ sur « Neutre »).
- « Lecteur au format de la vidéo » est toujours actif ; l'option disparaît.
- Multistream : Entrée ou un clic dans la liste ajoutent la chaîne (plus de bouton « Ajouter »).
- Les autres réglages sont gardés.

**Corrections**
- Plus de vidéo figée au démarrage d'un live.
- Aperçus des chaînes hors ligne libérés de la mémoire.
- Retirer un live du multistream ne fige plus l'interface.

## 2.0.0 (26/11/2026)

Première version libre et gratuite (GPL-3.0-or-later) : vidéo et chat dans une seule fenêtre, multistream (jusqu'à
4 lives), mini-lecteur, favoris et notifications, émotes Twitch/7TV/BTTV/FFZ, 25 langues.
