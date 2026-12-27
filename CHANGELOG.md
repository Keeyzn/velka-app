# Changements

Changements visibles de chaque version publiée. Notes complètes (français et anglais) et fichiers à télécharger :
[Releases](https://github.com/Keeyzn/velka-app/releases).

## 4.0.0 (27/12/2026)

Interface entièrement refaite. Compte, favoris, historique et réglages sont gardés.

**Nouvelle interface**
- Tous les écrans ont été redessinés : le live prend plus de place et les boutons s'effacent quand vous regardez.
- Les contrôles du lecteur se masquent plus vite.
- Un écran d'installation vous accueille au premier lancement.
- La recherche s'ouvre au milieu de l'écran, sur toutes les pages (Ctrl + K). Elle trouve les chaînes et les jeux. Les noms qui commencent par ce que vous tapez passent en premier.
- Les Réglages s'ouvrent dans une fenêtre, par-dessus le live qui continue.
- Mini-lecteur : agrandir, mettre en pause et fermer se font directement sur l'image.

**Deux nouvelles pages**
- **Parcourir** : les catégories les plus regardées et leurs lives, dans votre langue ou dans toutes.
- **Planning** : les lives prévus cette semaine par vos chaînes, avec le temps restant avant le prochain. Une cloche vous prévient quand la chaîne passe en direct.

**VOD et clips**
- Une vidéo reprend là où vous l'aviez laissée, même après avoir fermé Velka.
- Le chat d'origine défile avec la vidéo.
- Vitesse de lecture de 0,5× à 2×.
- Les temps forts et les vidéos importées sont là aussi. Les clips se trient par période : 24 h, 7 jours, 30 jours ou tout.

**Multistream**
- Le chat s'affiche à côté des lives et peut suivre celui que vous écoutez.
- Enregistrez un groupe de chaînes et relancez-le d'un clic.
- Le volume choisi pour une chaîne est retenu.
- Pour commencer, cochez les lives à regarder ensemble.
- En fond, un mini-écran dans le menu de gauche montre les lives : un clic pour y revenir, une croix pour tout arrêter.

**Chat**
- Clic droit sur un pseudo : répondre, ouvrir sa chaîne, copier son nom ou l'ignorer.
- La touche Tab complète les emotes et les @pseudos. Un bouton ouvre la liste des emotes.
- Le chat s'arrête de défiler quand la souris est dessus.
- Un message refusé est expliqué (mode lent, réservé aux abonnés…). Un message supprimé par la modération est signalé.
- Les abonnements, les annonces et les raids s'affichent, avec un bouton pour suivre le raid.
- Le message épinglé d'une chaîne s'affiche, et « Rediffusion » apparaît sous la vidéo quand le live en est une.
- Des lignes grises patientent pendant le chargement du chat.
- Velka demande confirmation avant d'ouvrir un lien qui sort de Twitch.

**Améliorations**
- Plus fluide pendant les lives.
- Les lives s'ouvrent plus vite, pour un peu plus de mémoire. Ce réglage, dans Lecture vidéo, est activé par défaut.
- Après une coupure d'Internet, les lives du multistream repartent tout seuls.
- Streamlink, l'outil qui ouvre les lives, peut être mis à jour sans attendre une nouvelle version de Velka.
- Accueil : des lives populaires sont proposés quand aucun de vos favoris n'est en direct.
- Notifications : une cloche par chaîne, pour choisir celles qui vous préviennent.
- Linux : la carte graphique décode la vidéo quand elle le permet, et un clic sur une notification ouvre la chaîne.
- Traductions corrigées dans 24 langues.

**Corrections**
- Choisir 480p, 720p ou 1080p pouvait lancer la meilleure qualité à la place.
- « Réinitialiser » déconnecte vraiment le compte.
- L'historique et les réglages ne sont plus perdus si un autre programme bloque leur fichier au démarrage.
- Linux : les VOD et les clips fonctionnent. Si Velka est déjà installé, mettez à jour libmpv dans Réglages > Avancé et Système.
- Titres et chat : retirer un emoji ne colle plus les mots.
- Windows : Velka peut de nouveau s'installer sur un ordinateur neuf.
- Corrections aussi pour la fermeture quand Velka est réduite, la mémoire utilisée par les emotes du chat et les lives au ralenti sur un ordinateur sans sortie audio.
- Mises à jour : la seconde signature, post-quantique (ML-DSA-65), est désormais exigée.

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
