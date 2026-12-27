# Velka : conventions d'interface

L'accueil dans son cadre sert de référence aux autres écrans. Ce que le moteur offre : [docs/moteur.md](docs/moteur.md).

## Où est quoi (`src/app/interface/`)
| Fichier | Rôle |
|---|---|
| `style.rs` | Jetons : couleurs des thèmes, niveaux de texte, espaces, coins, tailles, durées, voiles |
| `composants/` | Un composant par rôle : `texte`, `etats` (survol, focus, infobulle), `boutons`, `curseurs`, `images`, `carte`, `listes` (menus, question), `navigation`, `reglages` (panneau, lignes, interrupteur, listes), `fenetre` |
| `icones.rs` | Icônes Lucide, dessinées en traits |
| `barre.rs`, `titre.rs` | Menu de gauche, avec la recherche ; boutons de la fenêtre |
| `fond.rs` | Multistream en fond, dans le menu de gauche |
| `recherche.rs` | Recherche au milieu de l'écran, depuis toutes les pages : chaînes et catégories ; ajout d'une chaîne au multistream |
| `brefs.rs` | Messages brefs de toutes les pages |
| `vedette.rs` | Page qui commence par une image en grand : défilement, live en vedette, cartes. Sert à l'accueil et à Parcourir |
| `accueil.rs` | Accueil |
| `parcourir.rs` | Parcourir : catégories, et lives d'une catégorie |
| `vod.rs` | VOD : vidéos et clips d'une chaîne, en liste |
| `planning.rs` | Planning : prochain live en grand, lives de la semaine jour par jour |
| `mini.rs` | Mini-lecteur : la carte posée sur la page |
| `lecteur/` | Lecteur : disposition (`mod`), `video`, `commandes`, `options`, `infos`, `arret` (hors ligne, erreur) |
| `chat/` | Chat, sans lien avec l'écran qui le montre : `messages`, `attente`, `epingle`, `saisie` |
| `multi/` | Multistream : disposition (`mod`, calculs dans `places`, glissements dans `passage`), `vignettes`, `barre`, `groupes`, et la page sans live (`choisir`) |
| `reglages/` | Réglages, fenêtre au centre : la fenêtre et la recherche (`mod`), où est chaque ligne et ce qu'elle fait (`lignes`), thèmes, compte, composants, mises à jour (`blocs`), `listes` |
| `installation.rs` | Premier lancement : installation des composants |

## Règle : rien en dur
Un écran n'écrit ni couleur, ni police, ni mesure. Il prend un jeton, un composant, ou une constante nommée en tête de son
fichier. Les tests `aucune_valeur_en_dur_dans_un_ecran` et `couleurs_du_theme_seulement` (`mod.rs`) et `clippy.toml` le
vérifient. Nouvel écran : l'ajouter à la liste du test. Jeton manquant : l'ajouter à `style.rs`, avec son rôle.

## Texte : cinq niveaux (`Texte`), police Inter
| Niveau | Taille, graisse | Pour |
|---|---|---|
| `Vedette` | 32, semi-gras | Titre du live en grand : un seul par écran |
| `Section` | 20, semi-gras | Titre d'une partie de la page |
| `Fort` | 14, semi-gras | Ce qu'on lit en premier : titre d'une carte, nom d'une chaîne, bouton |
| `Corps` | 14, normal | Pages du menu, filtres, phrases |
| `Second` | 13, normal, gris | Ce qui accompagne : nom sous un titre, jeu, spectateurs |

Deux informations sur la même ligne sont séparées par un espace de 16, jamais par une virgule (`cote_a_cote`). Quand la place manque, le nom d'une chaîne reste
entier et son jeu se coupe ; un nombre de spectateurs reste entier (`Garder`).
Dans un élément, un seul `Fort`, puis du `Second` dessous (`deux_lignes`). Un texte coupé finit par « … » et se lit entier en
infobulle.
Choisir ne change ni la taille ni la graisse d'un texte (page, section, filtre, chaîne cochée, thème) : c'est son fond, sa coche ou son contour qui
le dit.

## Couleurs
Trois thèmes (noir, bleu nuit, clair), contraste élevé, neuf couleurs au choix ou neutre. La couleur choisie ne sert qu'au
bouton principal et au filtre actif. Le rouge ne sert qu'au point « en direct », à la croix de la fenêtre
survolée, au fond d'un message retiré par la modération et à l'icône du son coupé (`coupe`, 3:1 sur chaque surface et sur une image).
Contrastes testés : texte 7:1, texte gris 4,5:1 sur chaque surface.

## Mesures
- Espaces sur une grille de 4 (`E4` à `E24`, et `E10` entre une icône et son texte), marge de page 28. Plus d'espace entre
  deux groupes que dans un groupe.
- Coins : image 14 (4 en tout petit, `R_MINI`), ligne 12, liste flottante 18, page 26 ; boutons, filtres et pastilles en pilule. Les champs d’une ligne (recherche du menu et des Réglages, des chaînes, des
  langues) ont les coins d’une ligne.
- Lignes : 36, 44 (`H_LIGNE` : une chaîne, un titre collé en haut) ou 60 (`H_LIGNE_HAUTE` : deux textes, la tête d'une fenêtre).
- Icônes : 18, ou 16 dans une pastille et au bout d'une ligne ; 24 seulement à la place d'une image absente. Un seul trait (`TRAIT_ICONE`),
  quelle que soit la taille. `icones.rs` les centre d'après leur dessin ; un décalage voulu ne se met que là (`centrer`).
- Bouton avec icône : autant de vide à gauche du dessin qu'à droite du texte.
- Interrupteur : un seul dessin (`peindre_bascule`, 42 × 24), dans un menu comme dans les Réglages.
- Boutons 36 de haut, 40 sur une image, 44 seul au milieu d'un écran qui n'a que lui (`Role::Grand`). Un seul bouton principal par groupe.

## Éléments voisins
Un élément se juge avec ses voisins, dans tous leurs états à la fois (choisi, survolé, appuyé, menu ouvert).
- Deux fonds arrondis ne se touchent jamais : `ENTRE_LIGNES` (4) entre deux lignes d'un menu ou d'une liste, 8 entre deux boutons. Un menu
  s'ouvre à 8 de ce qui l'a ouvert, et de la barre qui porte ce bouton.
- Survolée, une ligne est plus légère que la ligne ouverte (`SURVOLEE`) ; appuyée, à pleine force. Une seule ligne ou carte désignée à la fois.
- Ce qui a ouvert un menu reste allumé tant qu'il est là. L'infobulle d'une colonne d'icônes est à droite (`aide_a_cote`).
- Même action, même icône : arrêter est un carré, la croix ferme ou retire, et arrête sur une image réduite (mini-lecteur, mini-écran du multistream). Un réglage activé ou non est un interrupteur, une coche dit un choix parmi
  plusieurs.
- Le son : un seul bouton partout (`bouton_du_son`, `son_a_cote`). L'icône montre l'état, jamais ce que fera le clic : la croix, en rouge, quand il est coupé ou à
  zéro, d'où que vienne le zéro (curseur, molette, clavier). Le remettre après un zéro rend le volume d'avant (`AvantZero`).
- Barre de défilement : `DEFILEMENT` (8), la même largeur au repos et sous la souris, grise ; dans un panneau à coins ronds, elle s'arrête avant
  l'arrondi (`defilement_dans`).
- Ce qui défile s'efface au bord (`fondre_les_bords`) au lieu d'être coupé net.

## Messages et retours
- Un geste a toujours une réponse. Un échec dit pourquoi, propose de réessayer, et repart seul quand la cause a disparu ; « vide » et « erreur » ne se
  confondent jamais. Une action impossible est grisée, pas muette.
- Les messages brefs (`brefs.rs`) sont au-dessus de tout, en haut au milieu. Un titre est écrit là : ils passent en bas au milieu. Jamais sur un titre,
  sur aucune page (`couverts`) ; ils ne changent de place que pour ça. Réglages ouverts : un seul à la fois, dans la bande au-dessus de leur fenêtre.
- Ce qu'on retire (favori, groupe) se rend : « Annuler » pendant 7 s, plus longtemps sous la souris (`dire_retire`).
- Rien ne change de place sous la souris : un live retiré des favoris reste en grand jusqu'à ce qu'on quitte la page.
- Les mêmes touches font la même chose partout : M coupe le son de ce qui joue, Échap revient en arrière. Un bouton qui a le focus du clavier ne
  garde que les siennes (Espace, Entrée, Tab, flèches) ; un champ de texte les garde toutes.
- « Entrée » dans la recherche ouvre le premier résultat, toujours visible sans défiler : la chaîne de ce nom exact si on la connaît (favori, récente, en
  direct), puis la catégorie, un favori qui commence ainsi (sauf si la chaîne exacte, proposée par Twitch, a plus d'abonnés que lui), la chaîne
  exacte même inconnue (sauf si Twitch ne la propose pas et qu'une autre continue ce nom, ou y ressemble à une faute près : « jlremmy » ouvre
  jlremy ; elle vient alors juste après), et le nom le plus proche. Une catégorie qui commence par le texte passe devant les chaînes qui le
  contiennent seulement ; si c'est par un mot entier, aussi devant une chaîne inconnue et hors ligne. À nom aussi proche, un live passe devant une
  chaîne hors ligne, sauf si elle a cinquante fois plus d'abonnés. Pressée trop tôt, elle attend les réponses.
- Chercher une chaîne donne le même ordre partout (`proximite.rs` : recherche, ajout au multistream, VOD, chaîne du démarrage) : le nom exact, ceux qui
  commencent par le texte, ceux qui le contiennent, ceux à une ou deux fautes près. Espaces et « _ » ne comptent pas, un zéro vaut un « o ». À égalité, les siennes puis les plus
  regardées, puis les plus suivies. Une chaîne sans rapport n'est montrée que si rien ne ressemble au texte.
- Pendant une coupure, l'erreur reste à l'écran pendant les nouveaux essais (`essai`) : la page ne clignote pas. Une demande qui a échoué ne repart
  jamais à l'image suivante : une sonde, toutes les 5 à 15 s.
- Un live qu'on arrête à la place de l'utilisateur se dit (« {nom} arrêté »), ou mieux, il est gardé (retour au multistream).

## Fenêtre
Les bords qui redimensionnent sont posés au-dessus de tout (`cadre::redimensionner_aux_bords`) : un écran peut mettre une barre
de défilement ou un bouton contre le bord sans qu'il réagisse. Test : `redimensionner_ne_fait_pas_defiler`.

Réduire, agrandir, fermer : dans le coin, sur un voile noir léger qui se fond dans l'image (`voile_de_coin`), jamais sur une forme visible.
Traits blancs à 3:1 au moins, même sur du blanc. Pas d'image (chargement, aperçus coupés) : pas de voile (`titre::Dessous`). Sur la page, le voile a sa couleur : on ne le voit que quand quelque chose défile dessous. Le contenu d'une page commence
à 28 du haut ; à droite, il laisse leur place libre. Le haut de la page déplace la fenêtre là où rien ne se clique.

Mac : les boutons ronds du système sont en haut à gauche (`titre::BOUTONS_DU_MAC`). Le menu leur laisse sa tête, et réduit, il est assez
large pour les contenir ; sur les vidéos du multistream, ils ont le même voile. Ce qui est à leur droite (Retour du multistream, boutons du PiP) part de
`titre::apres_les_boutons_du_mac` : le système ne les agrandit pas avec l'interface, ils prennent plus de place à 80 %. Contrôle en image depuis Windows : `BANC_MAC=1`.

## Ce qui est posé dessus
Rien ne traverse : ni clic, ni survol, ni curseur, ni sélection de texte, ni glisser, ni molette.
- Tout ce qui se clique prend `Sense::click_and_drag()`, jamais `Sense::click()` : egui donnerait le glisser, et le curseur de texte, à ce qui est
  derrière. Un panneau prend d'abord toute sa surface (`interact` avec clic et glisser) ; une fenêtre au centre a son voile, qui les prend aussi.
- « La souris est dessus » se demande à egui (`rect_contains_pointer`), pas à la position seule.
- Un bouton rond est un cercle sur des pixels entiers, et son icône prend le milieu de ce cercle (`rond`, `icone_du_rond`). Jamais un carré en `R_PILULE` : à
  110 %, epaint y laisse un trait clair.
- Tests : `icone_au_milieu_du_rond`, `rien_ne_traverse_ce_qui_est_pose_dessus` (y ajouter tout nouveau composant), `aucune_valeur_en_dur_dans_un_ecran` (refuse `Sense::click()`).

Ce qu'on déplace garde la flèche normale : ni main, ni croix. C'est la carte qui montre la prise, par une ombre plus profonde (`souleve`,
`ombre_portee`), et elle glisse à sa place une fois lâchée. L'image garde sa taille : libmpv saccaderait.

## Menu de gauche
- Son bouton est toujours visible, sans survol, sur toutes les pages qui ont le menu : ouvert, à droite de sa tête ; réduit, à la place du logo. C'est
  le même bouton aux deux places : il suit le bord du menu qui glisse, et garde le focus du clavier.
- Il glisse (`GLISSEMENT`) quand on le demande, jamais quand on change de page ou que la fenêtre rétrécit. Son contenu, déjà à sa taille, se découvre :
  aucune icône, photo ni page ne change de hauteur d'un coup.
- Lecteur, ou fenêtre de moins de 860 points : il est réduit, et s'ouvre par-dessus la page assombrie, qui garde sa place. Un choix, un clic à côté
  ou Échap le referme.
- Multistream en fond : ses chaînes, celle qu'on entend avec l'icône du son, puis un mini-écran 16:9 avec leurs aperçus (pas la vidéo), rangés comme en Grille.
  Un clic dessus ramène aux lives ; la croix arrête tout ; en bas, le volume général, qui garde la part de chaque live. Pas encore d'aperçu : la
  photo de la chaîne. Lives mis de côté : « Pause » à la place du volume. Fenêtre basse : les noms partent, puis il se tasse ; rien ne passe sous Réglages.
  Menu réduit : le son et la croix.

## Mouvement
Une seule courbe pour toute l'appli : elle part vite, puis ralentit (`style::courbe`). Quatre durées, et pas d'autre :
| Jeton | Durée | Sert à |
|---|---|---|
| `SURVOL` | 0,12 s | ce qui répond à la souris : survol, interrupteur, hauteur qui suit son contenu |
| `OUVERTURE` | 0,2 s | ce qui apparaît : fenêtre, menu, commandes de la vidéo, message |
| `FERMETURE` | 0,13 s | ce qui s'en va, toujours plus vite que ce qui arrive |
| `GLISSEMENT` | 0,22 s | ce qui change de place : lives, mini-lecteur, défilement d'un bouton |

- Un écran passe par `style::anime`, `ouvre`, `suit` ou `pas`, jamais par les animations d'egui (un test le vérifie). Changer d'avis en
  route ne fait pas de saut : le mouvement repart d'où il est.
- La même chose à 60 et à 360 images par seconde.
- Image d'une carte agrandie de 3 % au plus. Rien au clavier, rien en boucle, rien si les animations sont coupées.
- Animations réduites : rien ne se déplace (menu de gauche, mini-lecteur, lives, pastille d'un choix : `duree_d_un_choix`) ; seuls restent les
  fondus et les survols.
- Jamais de travail long sur le fil qui dessine (fichier, processus, lecteur vidéo) : un lecteur est créé d'avance, au calme
  (`logique/reserve.rs`), le reste dans `fils`.

## Chargements
Un seul comportement (`composants/chargement.rs`), pour tout ce qui se fait attendre.
- La barre part dès le début, avance à vitesse égale pendant la durée habituelle (`Rythme`, mesurée), puis ralentit sans s'arrêter ni reculer, et sans
  dire « fini ». Quand c'est là, elle file au bout pendant que l'attente s'efface par-dessus le contenu : il ne l'attend jamais.
- Rien avant 0,2 s : un chargement presque instantané ne fait rien clignoter. Un échec l'enlève et laisse la place à son message.
- Une vraie étape connue la fait avancer (`flux_recu`) ; un téléchargement montre son vrai avancement (`avancement_reel`), sans à-coups.
- Un seul indicateur par attente. Là où la place du contenu est connue, des formes grises, qui se remplissent comme la barre (`formes`,
  `page_en_route`) ; sinon la barre, sous sa phrase (`attente_ecrite`), au bout d'une ligne de réglage (`progression`) ou sous le champ de recherche.
- Pas de barre pour ce qui dépend de l'utilisateur (accord sur Twitch), ni pour un compte à rebours. « Actualiser » garde son icône qui tourne.
- Animations coupées : elle avance par paliers, sans fondu.

## Page sans contenu
Son message et son bouton sont au milieu de la place qui reste à l'écran, lignes centrées (`message`), sans jamais faire défiler la page.

## Retour
Le bouton Retour, Échap et le bouton Précédent de la souris font la même chose, sur tous les écrans : la page réellement d'avant, telle qu'elle
était (`go_back`), jamais une page fixe. Un nouvel écran s'ajoute à `NavPoint`. Les Réglages, posés sur une page, se ferment.
En plein écran et en PiP, tous les trois en sortent d'abord. Le
multistream a deux étapes : ses lives, et la page où on les choisit ; on y revient avec ses lives en fond, cochés.

## Installation (premier lancement)
- Au milieu : le logo, un titre, une phrase, un seul bouton avec la taille à télécharger. Rien d'autre à choisir.
- La barre prend la place exacte du bouton (`grande_barre`) et montre le vrai avancement : chaque composant compte pour son poids. D'une étape à
  l'autre, le logo, le titre et le bouton ne changent pas de place ; elle reste au moins 0,7 s, pour qu'un échec immédiat se voie.
- Échec : « Connexion impossible » si le réseau manque, et l'installation repart seule quand il revient ; sinon « Installation impossible » et pourquoi.
  Un composant déjà installé est gardé, même après une fermeture : seul le reste est téléchargé, et la taille annoncée le dit.
- « Détails » : les composants et où ils vont, dessous, sans rien déplacer si la place suffit.
- Entrée appuie sur le bouton, sans passer par Tab. À la fin, « C'est prêt » 1,2 s, puis l'accueil.

## Accueil
- Le live le plus regardé en grand, jusqu'en haut de la fenêtre ; les autres en cartes : image, spectateurs dessus à droite,
  puis photo, titre, et nom et jeu en gris.
- En grand : photo, nom, jeu et boutons ont une place fixe ; le titre est au-dessus et grandit vers le haut. D'un live à l'autre, rien ne saute.
- Trois colonnes dans la fenêtre par défaut, plus dans une grande. Menu réduit à ses icônes sous 860 points.
- États : en attente (formes grises), rien en direct (lives populaires), Twitch injoignable (« Réessayer »), sans aperçus.

## Parcourir
- La catégorie la plus regardée en grand, sur l'image de son premier live ; les dix suivantes en une rangée qui va jusqu'aux bords de la page ;
  les autres en grille. La rangée et la grille ont les mêmes colonnes (`colonnes_de_jaquettes`).
- Jaquettes 3:4 entières, jamais recadrées. Rien n'est écrit dessus : le nom et les spectateurs sont dessous.
- La rangée avance d'une vue par ses deux boutons, éteints au bout, par Maj et la molette, ou avec Tab. La molette seule fait défiler la page.
- Une catégorie ouverte est l'accueil, sans le nom du jeu sur les cartes. Retour et son nom restent en haut ; ils prennent la couleur de la
  page dès que le texte de l'image arrive dessous. Rouverte, elle repart du haut ; au retour d'un live, elle est où on l'a laissée.
- Changer de langue garde la liste et l'image jusqu'à l'arrivée des autres. Sans live, la catégorie elle-même est en grand : même hauteur.
- Précédent et Suivant de la souris passent par la catégorie. « Parcourir » dans le menu ramène à toutes.

## Groupes de boutons
- Retour est toujours le premier, tout à gauche ; puis l'action la plus utile, en `Principal`, puis les autres. Chaîne hors ligne : Retour,
  Dernières VOD, Réessayer, favori, chat. Erreur : Retour, Réessayer, chat.

- Deux actions sur une page vide (`message_a_choix`) : la plus utile d'abord, en `Principal` ; l'une sous l'autre si la place manque.

## Listes longues
Tout n'est pas montré d'un coup : 30 de plus chaque fois qu'on arrive à une hauteur d'écran de la fin (`montrer_la_suite`), sans bouton ni saut. Les
images ne sont demandées que pour ce qui est montré.

## Planning
- Ligne du haut fixe, 64 : le titre, puis un filtre par jour qui a au moins un live (`filtres`). Le filtre choisi est celui du jour en haut de la
  page. Un clic y monte le jour demandé, le dernier aussi : la page garde assez de place dessous. La molette pendant le trajet reprend la main.
- `filtres` (accueil, Planning) : ceux qui ne tiennent pas vont dans « … », dans leur ordre ; celui qui est choisi reste visible,
  et s'il n'y a pas la place même pour lui, « … » prend sa couleur.
- Prochain live : panneau de 212 (164 sous 700 de large), sur les couleurs floues de la photo de la chaîne, sous `VOILE_COULEURS` : le texte s'y lit
  même si la photo est blanche. Compte à rebours à la minute ; au-delà d'un jour, « Prochain live » et le jour à côté de l'heure.
- Cloche, sur le panneau et au bout de chaque ligne, favori ou non (`notify_autres`) : bouton blanc « Me prévenir », ou sombre, cloche pleine, « Notification activée ».
  Même largeur dans les deux états. Panneau de moins de 800 : cloche seule, ronde. Notifications coupées dans les Réglages : elle les active, pour cette chaîne et aucune autre.
- Nom du jour, 44 : collé sous la ligne du haut tant que ses lives défilent, poussé par le suivant, sur la couleur de la page. Rien ne se clique à
  travers lui.
- Un live, 60 : heure, photo, titre, puis chaîne et jeu. Sans titre, le nom de la chaîne prend sa place. Clic (et sur le panneau) : ouvre la chaîne ;
  Retour ramène au même endroit. Pas encore en direct : le chat est fermé pour cette fois, sans changer son réglage. Clic droit : menu de la chaîne.
- Un échec est redemandé après 10 s, ou dès que Twitch répond. Messages brefs : sous la ligne du haut, les jours restent libres, ou en bas.
- Dates dans l'ordre de la langue : modèles traduits (« {semaine} {jour} {mois} »), jamais assemblés dans le code.

## VOD
- Ligne du haut fixe, 72 : le bouton de la chaîne (photo de 32, nom en `Section`, flèche) et, contre lui, « Vidéos | Clips »
  (`segments` : choix unique dans une seule pilule), puis, à 24 d'eux, la période des clips : tout est groupé à gauche. Elle passe dessous,
  à gauche, quand le nom de la chaîne ne tiendrait plus en entier.
- Menu de la chaîne, 280 : le champ, déjà actif, puis les chaînes (`chaine_de_menu`), la choisie cochée. Flèches, Entrée, Échap. N'importe quelle
  chaîne s'y tape. Sans aucune chaîne, le bouton devient « Rechercher une chaîne ».
- Vidéos : « Cette semaine » puis « Avant ». Clips : « Les plus vus », dans l'ordre de Twitch. 100 au plus, d'un coup : Twitch refuse
  la suite. La liste prend toute la page ; dès que deux lignes de 800 tiennent, elles sont côte à côte.
- Venu d'ailleurs (« Dernières VOD ») : Retour en premier, à gauche, et Échap ; le menu ramène à la chaîne qu'on y avait choisie.
- Une ligne : image de 224 (168 sous 700 de large), titre sur deux lignes, date, une précision, et l'action à droite (masquée en étroit). Toute la
  ligne se clique ; un seul arrêt de Tab.
- Commencée : `avancement` en bas de l'image, « Il reste… », « Reprendre ». En lecture : image entourée, « En lecture », « Revenir », sans relancer.
- Réservée aux abonnés : image assombrie, cadenas, pas d'action, ne se clique pas.
- Autre période : les anciens clips restent, estompés, sans se cliquer, jusqu'aux nouveaux.

## Lecteur
- Menu réduit à ses icônes, la chaîne regardée entourée. Vidéo à son format, coins droits (un arrondi couperait l'image) ; dessous, le titre, la chaîne, puis ce
  qu'on peut en faire. Chat dans un panneau à côté, à droite ou à gauche.
- Une bande de 44 en haut, sans fond : les boutons de la fenêtre à droite, à personne d'autre. La vidéo et le chat commencent dessous, à la même hauteur.
- L'image d'un live va jusqu'au bord de sa place, sur des pixels entiers (`fit_ratio`, partout où une vidéo est dessinée) : un écart de format de moins
  de 1 % l'étire, plutôt que de laisser un filet sombre. Un autre format (4:3) garde ses bandes.
- La carte sous la vidéo (`infos.rs`) : une seule ligne de 64, pour laisser la place à l'image. Photo, titre en texte normal et dessous la chaîne puis son
  jeu ; un trait ; spectateurs après le point rouge, et dessous la durée après une horloge ; favori, multistream, capture. Aucun bouton plein.
  Quand la place manque, le favori ne garde que son cœur, puis les spectateurs se comptent en milliers (« 18,4 k »), puis ils vont au bout de la ligne de
  la chaîne, sans la durée : le titre garde au moins 220. Un titre plus long se coupe, jamais les boutons. Carte de moins
  de 448 : les chiffres et les boutons passent sous le titre. Tout ce qui est coupé ou raccourci est entier en infobulle.
  Un live qui en repasse un ancien : « Rediffusion » dans une pastille après la chaîne, toujours entière, le jeu se coupe avant elle. Twitch ne le dit pas :
  c'est le titre, une étiquette que le titre ou le nom de la chaîne confirme, ou le message épinglé, carte fermée ou non (`rediffusion.rs`). Dans le doute, rien.
  Sa hauteur ne dépend que de sa largeur : la vidéo ne bouge pas quand le texte arrive, et mettre en favori ne déplace rien d'autre.
- Sous la ligne de la chaîne, au moins 28 jusqu'au bas de la fenêtre, chat ouvert ou fermé.
- Lueur (réglage) : les couleurs du live en fond de tout l'écran, menu et chat compris, plus forte près de la vidéo
  (`style::Lueur`). Sa force baisse toute seule pour que les textes restent lisibles ; coupée en contraste élevé.
- L'écart entre la vidéo et le chat se tire. Sous 240 points, le chat se ferme si on insiste, et se rouvre à sa largeur.
- Commandes sur l'image (`Role::Image`), effacées au bout du délai choisi (1,5 s d'origine), fondu compris, comptées du dernier mouvement sur l'image :
  pareil seul, en multistream et en plein écran. Elles restent tant qu'un menu est ouvert ou qu'un bouton de souris est tenu. Petite vidéo : elles partent une à une, dans l'ordre de
  `ce_qui_tient`. La qualité est la première ligne des options, avec sa valeur, et ouvre sa liste à la même place.
- Options : le minuteur en cours remplace le titre de ses choix, et sa durée personnalisée se règle au-dessus d'eux : en choisir un ne les fait
  pas bouger.
- Plein écran : la vidéo seule, le chat posé dessus sur un verre sombre (`style::verre`), toujours en thème noir.
- Attente : l'aperçu du live assombri, la photo, et une barre qui avance de moins en moins vite, jamais en boucle.

## Recherche au centre
- Première ligne du menu (sa loupe s'il est réduit) ou Ctrl K, sur toutes les pages : aucune barre en haut. La page s'assombrit (0,6), le panneau (780 de large au plus) arrive un peu au-dessus du
  milieu en 0,2 s, et repart en 0,13 s. Sa hauteur suit les résultats.
- Champ vide : ses chaînes en direct en cartes, puis les récentes. Texte tapé : les lives trouvés en cartes, les autres en lignes.
- Une seule carte entourée : celle désignée au clavier, ou par la souris quand elle bouge. Tab va d'une carte à l'autre, les flèches de rangée en rangée, Entrée ouvre, Échap ou un clic à côté ferme. Le texte reste au
  champ, et n'est effacé qu'une fois la fenêtre refermée.

## Réglages
- Une fenêtre de 920 × 660 au plus, au milieu, à 24 des bords, sur la page assombrie (0,6) qui continue dessous : live, chat, mini-lecteur
  (`page_active`). Même arrivée que la recherche. Les boutons de la fenêtre de Velka restent au-dessus et servent toujours ; dans une petite
  fenêtre, elle commence sous eux.
- Fermer : la croix, un clic à côté, Précédent, ou Échap, qui ferme d'abord une liste, puis vide la recherche, puis annule une question. Pendant la
  saisie d'un raccourci, un clic à côté annule la saisie seulement. Ctrl K : son champ. M coupe toujours le son.
- À gauche, 232 : le champ et les sections. Sous 720 de large : un bouton avec la section ouvre leur liste, une loupe ouvre le champ.
- Une ligne (`ligne_de_reglage`), 60 au moins : nom, précision en gris, « i » pour l'explication (survol, clavier ou clic), commande à droite, ou
  dessous si elle ne tient pas. Interrupteur ou action : toute la ligne se clique. Choix : une pilule jusqu'à quatre valeurs, une liste au-delà.
- Sur un panneau, les boutons sont en `Role::Panneau`, les choix en `Role::ChoixPanneau` : ils s'en détachent en clair comme en sombre.
- Le titre d'un groupe n'est pas écrit s'il répète la section, juste au-dessus, ou sa seule ligne.
- Ce qui se fait sans rien montrer (copier, vider) se dit trois secondes à la place de la précision. Ce qui efface pose une question à la place
  de la ligne, « Annuler » d'abord.
- Une ligne qui dépend d'une autre n'apparaît qu'avec elle ; la recherche mène alors à l'autre (`ligne_ou_parent`).
- Nouveau réglage : son nom dans `lignes::GROUPES` et dans `SEARCH_INDEX`, puis sa valeur dans `bascule_de`, `choix_de` ou `curseur_de`. Les tests de
  `lignes.rs` vérifient qu'il se trouve et qu'il est traduit.
- Compte : « Connexion à Twitch… » dès le clic, puis le code, ou pourquoi ça a échoué.

## Mini-lecteur
- Une carte posée sur la page, jamais sur le menu : la vidéo, puis la photo, le titre, la chaîne, le jeu et le son, toujours visibles. Un clic
  l'ouvre. Sur l'image, sous la souris, en pause ou tant que rien ne joue : agrandir en haut à gauche (puis taille d'origine si elle a changé),
  pause au milieu, la croix en haut à droite, qui arrête le live. Sans rond au repos (`ImageVoilee`) : un voile noir léger les rend lisibles.
- On la porte aussi en partant d'un de ses boutons.
- Portée, elle finit contre un bord. Tirée par les bords tournés vers la page ; au-delà de 85 % de la page, elle redevient le
  lecteur. Le passage de l'un à l'autre glisse (rien si les animations sont réduites).
- Une page qui défile laisse sa place en bas (`reserve_du_mini`).

## Multistream
- En haut, une bande de 52 : Retour dans le coin, à 12 du haut comme de la gauche (sur Mac, bande de 44, il s'aligne sur les boutons de la fenêtre), les boutons de la fenêtre à droite, jamais un live dessous. Elle disparaît en plein écran.
- Sous elle, les lives remplissent la fenêtre, coins droits, toujours en thème noir. Grille : tous à la même taille ; chat ouvert, ils
  laissent la place de la barre en bas.
- Focus : le grand à gauche, les petits empilés à côté, environ deux fois moins larges, le tout au milieu de la hauteur et au-dessus de la barre. À trois
  lives, la pile et son espace ont la hauteur du grand. Chat ouvert : une colonne à droite, de haut en bas, à sa largeur choisie, la même à deux, trois et quatre
  lives. Chat fermé : la même chose en plus grand. Le vide autour est rempli par la lueur (`places.rs`).
- D'une disposition à l'autre, lives et chat glissent ensemble (`GLISSEMENT`, `passage.rs`). Un live qui en croiserait un autre, ou qui arrive, est
  déjà à sa place dessous. Fenêtre redimensionnée ou animations coupées : tout est tout de suite à sa place.
- Entre deux lives, le même espace partout : `ENTRE` (8). Les lives sont toujours au milieu de la place qu'il y a, en hauteur au-dessus de la barre et
  en largeur, chat ouvert ou fermé, quel que soit leur nombre.
- Live en erreur : son message ne passe jamais sous la croix ; « Hors ligne » suffit sur une petite image, et la croix descend à côté de Réessayer si
  elle ne tient pas en haut.
- Lueur (même réglage que le lecteur) derrière les lives, la barre et le chat : en Focus, le grand ; en Grille, le dernier qu'on a choisi d'écouter,
  sinon celui du chat. Les couleurs glissent toujours, d'un live à l'autre aussi (`glisser_les_couleurs`). Une seule vidéo est analysée à la fois.
- Barre en bas au milieu : les lives, ajouter, son, disposition, chat, plein écran, menu (qualité, groupes, tout arrêter). Quand la
  place manque, partent les photos, puis le volume, puis la disposition, qui passe dans le menu (`ce_qui_tient`).
- Deux volumes : le général, dans la barre, et celui de chaque live, en % du général, retenu par chaîne (`multi_volumes`).
- Un live regardé seul en plein écran n'a rien sur son image : son volume et son nom sont dans la barre, avant « Général ».
- Sur chaque live, le son à gauche, comme dans le lecteur, et le nom à droite, en bas, au-dessus de la barre pour ceux du bas ; sous la souris, son volume, plein écran et
  retirer. Tout s'efface avec la souris. Une erreur garde ses commandes.
- En Grille seulement, entouré de blanc cerné de noir : le live qu'on entend, tant que les commandes sont là et 3 s après un changement.
- Un live se porte sur un autre pour échanger leurs places ; Échap annule. L'image garde sa taille pendant le geste, et glisse à sa
  place ensuite : libmpv saccade quand la taille change.
- Le chat est à côté des lives, qui se partagent le reste : aucun n'est caché. Un live en erreur propose Réessayer et Retirer, et laisse
  le son à un autre. Sans live : une page avec ses chaînes en direct à cocher, et les groupes.

## Chat
- En-tête, partout le même : « Chat ». Il s'ouvre et se ferme par un seul bouton, dans la barre de commandes, blanc quand il est ouvert (`bouton_du_chat`), ou par C. Changer de côté est dans les options du lecteur. Un réglage activé ou non se
  montre par un interrupteur (`interrupteur`), jamais par la seule couleur d'un bouton.
- Pseudo en `Fort` dans sa couleur Twitch, rendue lisible (4,6:1) sur son fond ; texte en `Corps`, à la taille choisie.
- Mis en avant (on me cite ou me répond, mot suivi, annonce) : un fond arrondi. Retiré : fond rouge, texte lisible.
- Remonté : un bouton rond, flèche vers le bas, de la couleur du menu de gauche, au milieu en bas (`Role::Flottant`). Cliqué, le chat suit de nouveau
  les messages, même si la souris reste où était le bouton.
- Croix de la carte épinglée et punaise de l'en-tête : à la même distance du haut et du bord droit.
- Message épinglé (`chat/epingle.rs`) : une carte en haut du chat, sur le fond des messages mis en avant. Qui l'a épinglé, puis deux lignes au plus ; plus
  long, une flèche le déplie par-dessus les messages, jusqu'à 0,6 du chat, puis il défile. Fermé par sa croix, une punaise reste au bout de l'en-tête, et
  le message épinglé suivant se montre. Rien ne bouge dessous : ce que la carte prend ou rend, le défilement le compense dans la même image. Écrit par
  quelqu'un d'autre : son pseudo devant. Il vient de l'API du site, sans compte (`logique/epingle.rs`) ; trois échecs de suite, rien ne s'affiche.
- Sans message (`chat/attente.rs`) : des lignes grises aux places des premiers messages, comme sur les pages, gardées une fois connecté et jusqu'au
  premier message, qui ne les attend pas et prend la place de la première ; les autres s'effacent. Après 3 s sans message, une phrase au milieu dit pourquoi :
  « Connexion au chat… » avec la barre, ou « En attente de messages… ». Un échec se dit tout de suite. Tout est peint sous les messages : rien ne bouge.
- Le chat s'arrête sous le pointeur, et revient en bas quand il s'en va, sauf si on a remonté à la molette.
- Seuls les messages visibles sont dessinés (`Places`). Toute nouvelle option qui change leur taille s'ajoute à `Cle`.
