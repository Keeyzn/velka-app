# Velka — conventions d'interface et d'accessibilité

Charte « Pilule » : fond blanc, surfaces grises `#f3f3f3`, texte noir, accent de la **couleur choisie** (Réglages >
Apparence > Couleur ; par défaut « Neutre » = noir, blanc dans les thèmes sombres), rouge `#e5484d` pour le seul
point « en direct » ; cartes rayon 16 (images au format 16:9 ; dessous, photo de la chaîne ronde de 28 avec le point
« en direct », puis, à 12 à sa droite, nom, titre et « jeu ● spectateurs »), boutons, champs et pastilles en pilule ;
Geist pour le texte, Space Grotesk 500 pour les chiffres ; icônes Lucide (trait arrondi 1,75).
Interface **native egui** : WCAG 2.2 AA appliqué via WCAG2ICT, sans CSS ni ARIA.
- `src/ui/style.rs` : jetons (palettes Clair / Dark / Sombre et leurs variantes à contraste élevé, rayons, tailles,
  espacements de 4, polices, courbe et durées de mouvement).
- `src/ui/icones.rs` : icônes Lucide ; `src/ui/composants.rs` : boutons, pastilles, recherche, lignes de navigation,
  avatars, cartes, commandes sur la vidéo.
- `src/ui/theme.rs` : composants des Réglages, du didacticiel et des écrans secondaires (lignes de réglage,
  interrupteurs, segments, boutons à icône) ; ses couleurs (`t::TEXT()`…) viennent de `style.rs`.

## Couleurs
- Jamais de couleur codée en dur dans un écran : `style::palette()` (nouveaux écrans) ou `t::TEXT()`, `t::MUTED()`,
  `t::POSITIVE()`, `t::NEGATIVE()`, `t::ACCENT()`, `t::ON_ACCENT()`… (même source ; elles suivent le thème Dark / Sombre /
  Clair : « Dark » = noir, valeur 0 ; « Sombre » = bleu nuit, valeur 1). Survol = gris léger, jamais un remplissage
  d'accent ; élément choisi = pilule d'accent avec `ON_ACCENT` dessus.
- Texte : **4,5:1 minimum** sur `bg`, `surface-1` et `surface-2` dans les trois thèmes, verrouillé par le test
  `contrastes_du_texte_aa`. `FAINT` reste le niveau le plus discret, mais il est lisible (aides, listes vides, placeholders).
- Couleurs venues de l'extérieur (pseudos du chat) : passer par `t::readable_on(couleur, fond)`.
- Surcouches sur la vidéo : `t::DarkScope::enter(ui)` (toujours sombres, quel que soit le thème).
- Lisibilité des commandes sur la vidéo (lecteur, multistream, Focus) : dégradés noirs à courbe douce
  (`composants::degrade_video`, denses près du bord : lecteur 170 en haut et 210 en bas sur 110 / 150 px, vignettes
  160 / 210) ; icônes de `bouton_video` et curseur de volume avec une ombre portée légère (noir 110 / 70, 1 px).
- Bandeau vedette de l'accueil (fond aux couleurs du live) : texte **blanc plein** (nom, titre, jeu, spectateurs),
  toujours. Le fond est assombri d'un voile noir juste assez pour 4,5:1 sur son point le plus clair (au plus
  60 %, `ASSOMBRI_MAX`, qui suffit sur du blanc ; `home::assombrir`). Titre du live sur deux lignes au plus,
  coupé entre les mots ; « … » seulement s'il dépasse deux lignes.

| Élément (thème) | Avant | Après | Ratio avant → après (sur bg / s1 / s2) | Seuil |
|---|---|---|---|---|
| `FAINT` (Sombre) | 85,85,92 | 127,127,134 | 2,7 / 2,6 / 2,4 → 5,0 / 4,8 / 4,6 | 4,5:1 |
| `FAINT` (Dark) | 96,104,121 | 130,138,155 | 3,3 / 3,1 / 2,8 → 5,3 / 5,0 / 4,5 | 4,5:1 |
| `FAINT` (Clair) | 112,117,132 | 98,103,118 | 4,0 / 4,6 / 3,7 → 4,9 / 5,6 / 4,6 | 4,5:1 |
| `POSITIVE` (Clair) | 21,128,61 | 13,120,53 | 4,3 / 5,0 / 4,1 → 4,8 / 5,6 / 4,5 | 4,5:1 |
| Anneau de focus | (aucun) | variante lisible de l'accent (`t::ACCENT_TEXT()`) | ≥ 3:1 sur toutes les surfaces | 3:1 |

Exceptions assumées : bordures hairline (décoratives, la charte le veut ; les contrôles se repèrent par leur fond, leur
texte et leur position) ; texte des contrôles désactivés (exempté par WCAG 1.4.3).

## Lecteur
- Vidéo à angles droits, au format du live (lecteur, plein écran, multistream, mini-lecteur).
- Commandes posées sur l'image, qui s'effacent (`composants::bouton_video`, icônes Lucide) : en haut Retour, Arrêter
  (mini-lecteur), Actualiser ; en bas à gauche pause, son, volume, %, « ● En direct » ; à droite qualité, options,
  PiP (« Fenêtre flottante (PiP) »), chat, plein écran. Petite vidéo : la barre du bas retire, une à une, le curseur
  de volume (sous 400 points), le PiP (300), le chat ouvert (250, il se replie depuis son en-tête) et la qualité (210) ;
  lecture, son, options et plein écran restent (`BARRE_SANS_*` de `watch.rs`).
- Sous la vidéo, carte grise rayon 16 (`MARGE_INFO` 16) : nom 20 gras, titre, « jeu ● spectateurs · depuis … » sur la
  ligne de base du nom (`composants::ligne_de_base`) ; à droite, pilule « ★ Favori » (`composants::bouton_bascule`) :
  étoile en contour au repos, pleine sur fond d'accent quand la chaîne est en favori ; au clic l'étoile grossit puis
  revient (0,35 s, sauf mouvements réduits) et un message bref dit « Ajouté aux favoris » ou « Retiré des favoris ».
  Chat fermé : la carte tient sur une ligne (`INFO_HEIGHT_COMPACTE`), nom puis « jeu ● spectateurs », et la vidéo
  prend la hauteur gagnée.
- Chat dans une carte grise rayon 16 : en-tête « Chat du live » (14 gras), puis « Changer le côté du chat » et
  « Replier le chat » (`composants::bouton_icone`) ; champ « Envoyer un message » en pilule. Connecté, un clic sur
  un pseudo (main au survol, infobulle « Répondre ») prépare une réponse : « Réponse à @pseudo » au-dessus du champ,
  ✕ ou Échap pour l'annuler ; le message part avec `reply-parent-msg-id` et commence par « @pseudo ».
- Overlays (Réglages, présentation, redémarrage) : couche modale ; ni clic, ni molette, ni raccourci n'atteint le
  lecteur dessous. La molette ne règle le volume que si la vidéo ou ses barres de contrôles sont sous le pointeur
  (pas un menu, ni le chat du plein écran). Aucun sous-titre (`sid=no`).
- Un seul écran d'attente partout (`watch::paint_chargement`) : aperçu du live flou et assombri, photo de la chaîne
  avec un anneau de couleur qui tourne, nom et état (connexion, qualité, actualisation). État durable (audio seul,
  erreur du mini-lecteur ou du multistream) : sans anneau ni délai (`Chargement::attente` faux). L'écran reste
  jusqu'à la première image (`vo-configured`), en audio seul ou au plus 10 s. Vidéo rétablie après une coupure
  (fenêtre réduite plus de 3 s, page quittée plus de 60 s) : même écran, état « connexion », jusqu'à sa première image
  (`Player::image_complete`, 4 s au plus), jamais l'image figée d'avant ni une image incomplète.
- Mini-lecteur : même écran d'attente, `bouton_video` sur disque sombre.
- Chaîne hors ligne (`watch::hors_ligne_ui`, pas en PiP) : état neutre, pas une erreur en rouge. Aperçu flou assombri,
  photo de la chaîne en gris (`Avatars::get_gris`) dans un anneau en pointillés à l'arrêt, pastille « Hors ligne » à
  cheval sur l'anneau, nom 20 gras, « Revenez plus tard, ou regardez une autre chaîne en direct. », Retour / Réessayer
  centrés, puis « Chaînes recommandées » en vignettes (aperçu 16:9, pastille sombre « ● En direct » (point rouge, texte blanc), nom, « jeu ● spectateurs »),
  3 par ligne (2 si étroit), autant de lignes que la hauteur le permet. Autres erreurs : carte d'erreur inchangée.
  Pas de barres de commandes du lecteur sur cet écran. Zone vidéo de moins de 260 points de haut (petite fenêtre,
  grand zoom) : ni photo ni phrase, seulement la pastille, le nom et les boutons. Dans la carte d'infos, « Hors ligne »
  n'apparaît que s'il tient avant « Favori ».

## Multistream en fond
- Lives du multistream qui jouent pendant qu'on est sur une autre page (accueil, VOD) : carte sous la ligne
  « Multistream » de la barre (`barre::multi_en_fond_ui`) : fond `surface`, contour `live` à 45 %, rayon 14.
  Ligne 1 : avatars des chaînes (4 au plus, chevauchés de 15) puis icône du son et chaîne qui l'a (« xqc », « xqc +1 »
  ou « Son coupé ») ; ligne d'information seule, pas cliquable. Ligne 2 : bouton « Revenir au Multistream »
  (`bouton_outil`, `Icone::Grille`, icône seule si la place manque) à gauche ; à droite couper / réactiver le son
  (`multi_toggle_all_sound`) et « Tout arrêter » (`multi_stop_all`). Pas de vidéo.
- Multistream mis de côté (live ouvert seul depuis la barre) : la carte reste, avec les chaînes mises de côté et
  « Pause » (`Icone::Pause`) en ligne 1, sans le bouton du son ; « Revenir au Multistream » les relance.
- Live du multistream ouvert seul depuis la barre : son lecteur et son Streamlink passent au lecteur principal
  (`reprendre_vignette`), sans écran de connexion ; il garde la qualité du multistream jusqu'à une relance.
- Barre repliée : l'icône Multistream porte un anneau `live` et une pastille rouge avec le nombre de lives.

## VOD
- Ligne « VOD » (`Icone::TvLecture`, « tv-minimal-play » de Lucide) sous Multistream dans la barre latérale, et dans la barre repliée
  sous Accueil et Multistream, dans le même ordre que la barre ouverte (Réglages seuls en bas). La barre garde son
  état (ouverte ou repliée) en arrivant sur la page.
- Barre repliée : l'icône de la page courante (Accueil, Multistream, VOD, Réglages) est sur un disque d'accent
  (`composants::bouton_icone_actif`), comme la ligne active de la barre ouverte.
- Chargement de la liste : cartes grises comme l'accueil (`home::carte_attente`), même grille, autant de lignes
  que la zone visible en contient. Ouverture : écran d'attente du lecteur
  avec « Chargement de la VOD en cours » ou « Chargement du clip en cours » au lieu de « Connexion en cours ».
- Page (`vues/vod.rs`) : titre « VOD » suivi du choix « Vidéos | Clips » (`segmented_outil`). Vidéos = 30 derniers
  lives archivés ; Clips = 30 clips les plus vus des 30 derniers jours.
- Champ « Rechercher une chaîne » (`champ_recherche`) en haut de la colonne, à la hauteur de la première ligne de
  cartes : il filtre la colonne et ajoute la chaîne tapée si c'est un nom Twitch valide hors liste (après 250 ms sans
  frappe, ou tout de suite avec Entrée) ; Entrée choisit la première. Liste d'une chaîne redemandée après 10 min
  (l'ancienne reste affichée pendant le rechargement).
- Colonne de 220 à gauche (favoris puis chaînes suivies, `ligne_chaine`, nom en 16, chaîne choisie sur fond gris), grille de
  `carte` à droite, comme l'accueil (au moins 260 de large, `horizontal_wrapped`, les cartes suivent la largeur pendant
  le glissement de la barre) ; 3 par ligne au plus une fois la barre ouverte à mi-chemin. Vignettes en 640×360
  au plus, 6 téléchargements à la fois : titre à la
  place du nom, sur deux lignes au plus (coupé entre les mots, « … »), date relative (« Aujourd'hui », « Hier », « Il y a 3 jours ») dessous ; pastilles sombres sur
  l'image : durée en bas à droite, « Abonnés » en haut à gauche pour une VOD réservée aux abonnés (illisible : le
  jeton du compte n'est jamais donné à Streamlink). Carte de la VOD en cours de lecture (lecteur réduit par
  « Retour ») : contour vert 2 px (`theme::POSITIVE`) à 2 px de l'image.
- Lecteur d'une VOD ou d'un clip = lecteur du direct, avec : barre de progression (`composants::barre_progression`, piste 4 px,
  6 px et poignée au survol, temps visé en bulle, flèches gauche / droite ±10 s au focus) juste au-dessus de la barre
  du bas ; « temps écoulé / durée » à la place de « ● En direct » ; ni bouton ni panneau de chat (carte d'infos sur
  une ligne : nom, puis « date · titre ») ; « Retour » et « Arrêter » ramènent à la page VOD (bouton Précédent de la souris = « Retour » ; Suivant
  rouvre la VOD réduite). Fin de la vidéo : dernière image en
  pause, « Lecture » repart du début. Coupure Internet : la VOD reprend à la même position au retour de la connexion.
  Lueur autour du lecteur : couleurs de la vignette de la VOD.

## Clavier et focus
- Tab / Maj+Tab parcourt tout ; Espace ou Entrée active. Un clic place aussi le focus (`t::focus_follows_click`,
  sauf sur la page du lecteur où Espace et les flèches sont des raccourcis) : Tab repart de l'élément cliqué.
- L'anneau ne s'affiche qu'après une touche de navigation, pas après un clic (`t::track_focus_modality`,
  appelé au début de chaque image).
- Tout composant dessiné à la main avec `Sense::click()` appelle **`t::focus_ring(ui, &resp, rect, rayon)`** et nomme
  l'élément avec `resp.widget_info(...)` (bouton, case, curseur). Les boutons egui standard ont déjà leur indicateur.
- Infobulles (`t::show_tip`) : s'ouvrent aussi au focus clavier, au-dessus du composant.
- **Défilement automatique au clavier** : toute zone défilante appelle `t::follow_keyboard_focus(ui)` au début de son contenu (Réglages, accueil, barre latérale) ; quand le focus change après une touche de navigation, la zone défile pour montrer l'élément (egui ne le fait pas seul). Pas d'effet après un clic. Toute nouvelle `ScrollArea` verticale doit l'appeler.
- Réglages = fenêtre **modale** pour le clavier : `Memory::set_modal_layer` (le voile est la couche la plus basse autorisée) ; Tab ne sort jamais vers la page du dessous, et à l'ouverture le focus est placé sur le champ de recherche (`settings_focus_frames`, appliqué après `focus_follows_click`). Le voile se clique mais n'est pas un arrêt de Tab (`Sense::CLICK`).
- Curseurs (`volume_slider`, `value_slider`) : flèches gauche / droite = un pas, Origine / Fin = bornes.
- Multistream : le bouton plein écran d'une vignette ne met que ce live en plein écran (les autres continuent sans
  être dessinés) ; le bouton « Plein écran » de l'en-tête et la touche « Plein écran » du lecteur y mettent toute la
  grille. Échap en sort (sauf pendant un glisser-déposer). Changer de page, retirer le dernier live ou le live affiché
  seul le quitte. Disposition « Grille » ou « Focus » (contrôle segmenté de l'en-tête, réglage `multi_focus`) : en
  Focus, le premier live en grand, les autres en colonne à droite ; un clic sur une vignette lui donne le son et la
  met en grand (échange avec le premier). En-tête : champ (Entrée ou clic dans la liste pour ajouter, pas de bouton
  « Ajouter »), qualité, Grille / Focus (`t::segmented_outil`), puis à droite Plein écran, son et Tout arrêter
  (`composants::bouton_outil`) : tout en pilules grises sans contour de 36 points ; les trois actions passent en
  icônes seules quand leur texte ne tient plus. Titre « Multistream » et phrase sur la même ligne de base
  (`composants::ligne_de_base`). Sous l'en-tête, « Récent en direct » : pastilles des chaînes en direct (favoris,
  récents, puis chaînes suivies) avec leur photo et le point rouge « en direct » (`composants::pastille_chaine`). Une
  chaîne ajoutée au multistream entre dans les récents, comme un live ouvert seul. Contrôles d'une vignette au survol (dégradés sombres) :
  retrait en haut à droite ; en bas, comme le lecteur, son et volume à gauche, nom et plein écran à droite. Le nom est
  suivi du nombre de spectateurs (chiffres, blanc à 75 %), renouvelé avec les statuts des récents.
- Lecteurs du multistream créés avec `video-timing-offset=0` (`multi_options`) : sinon chaque rendu attend jusqu'à
  50 ms l'heure de son image, et les 4 rendus enchaînés donnaient vidéo au ralenti, son décalé, redimensionnement saccadé.
- Live retiré du multistream : son lecteur est arrêté tout de suite et détruit une seconde plus tard
  (`DELAI_DESTRUCTION`) ; détruit aussitôt, il figeait l'interface 226 ms (mesuré le 02/12/2026).
- Multistream « Remplir la fenêtre » (bouton `Icone::Agrandir` à côté de « Plein écran ») : grille ou Focus sur toute
  la fenêtre, qui reste une fenêtre normale ; barre de titre gardée, barre latérale, barre du haut et en-tête de la
  page masqués, marge de 8 px. Retour par le bouton `Icone::Reduire` d'une vignette (au survol) ou Échap. Le plein
  écran entré depuis ce mode y revient en sortant. Quitté en changeant de page ou sans plus aucun live.
- Lueur du lecteur (réglage « Lueur du lecteur » : Aucune par défaut, Statique, Vidéo ; page du lecteur, Réglages ouverts
  par-dessus compris, hors plein écran et PiP) : deux grandes taches de lumière douces (rayon 62 % de la diagonale,
  en haut à gauche et en bas à droite) aux deux couleurs vives du live (`thumbs::vives`, ravivées), peintes sur le fond
  de la fenêtre sous tout le reste (`watch::paint_lueur`) ; force 0,5 en sombre, 0,75 en Clair, fondu de 0,4 s.
  Les remplissages de la barre latérale, du chat, de la carte d'infos, des champs et des boutons au repos passent par
  `style::film` (opacité 78 % en sombre, 55 % en Clair) : la lueur se voit au travers, texte, icônes, contours et photos restent opaques.
  Statique : couleurs de l'aperçu du live (renouvelé toutes les 5 minutes). Vidéo : couleurs de l'image, 4 mesures par
  seconde au plus (`mpv::echantillonner` : réduction à 32 × 18 sur la carte graphique, copie dans un PBO lue à la
  mesure suivante, jamais d'attente du GPU) ; luminosité qui suit la scène ; les couleurs glissent (0,6 s). Aperçu en
  attendant la première mesure, en audio seul et pendant la connexion.
- Live terminé par le streamer (grille ou Focus) : sa vignette se ferme seule, sans message (« Stream ended » de
  Streamlink, `stream::live_ended` ; sans Internet, message de coupure à la place).
- Recherche de la barre : à droite de chaque ligne, les spectateurs (chaîne en direct, avatar à point rouge) ou
  « Hors ligne » en texte discret (statut connu ou chaîne proposée par Twitch sans spectateurs) ; le nom se raccourcit
  pour laisser la place. Pendant la recherche (champ actif ou menu survolé), voile noir à 55 % (fondu de 0,15 s) sur
  toute la fenêtre sauf le champ ; le menu passe au-dessus. Le voile bloque les clics vers la page, un clic dessus
  ferme la recherche.
- Contrôles segmentés dans une ligne alignée à droite : mesurés puis dessinés de gauche à droite (ordre de Tab = ordre visuel).
- Pastille d'aide « ? » des réglages : 12 points entre la fin du libellé et le cercle (`theme::AIDE_ECART` = 20, fin du
  texte → centre du cercle de rayon 8) ; le libellé est mesuré à la taille où il est dessiné (14,5).

## Mouvement, échelle, tailles
- Animations : `t::anim_secs` (0 si le réglage « Animations » est coupé ou si Windows désactive les animations).
- Bouton de tri de l'accueil (`composants::bouton_icone_bascule`) : au changement de sens, l'ancienne icône
  s'efface en glissant de 6 vers le haut pendant que la nouvelle arrive du bas (`style::DUREE`) ; fondu seul si les
  déplacements sont réduits.
- Lives de la barre latérale relevés sur toutes les pages (lecteur : au plus une fois par minute) ; un changement de
  page relance la vérification si le dernier relevé a plus de 5 s. Suggestions de recherche après 100 ms sans frappe ;
  pendant la demande, les suggestions précédentes qui contiennent encore le texte restent affichées.
- Agrandissement : Ctrl + / Ctrl − / Ctrl 0 (zoom egui) ou Réglages > Apparence > « Taille de l'interface »
  (80 à 150 %, `ui_zoom`, mémorisé ; Ctrl +/− met aussi le réglage à jour). Le curseur applique la taille au relâchement
  (au clavier : tout de suite). Les listes se réorganisent.
- **Contraste élevé** (`high_contrast` : 0 Automatique = suit le thème de contraste de Windows, 1 Activé, 2 Désactivé) :
  palettes `*_CONTRASTE` de `style.rs` (mêmes fonds, texte discret ≥ 7:1, traits ≥ 3:1 ; test `contrastes_du_theme_clair`)
  et, pour les messages positifs / négatifs et les bordures de l'ancien code, les palettes `*_HC` de `theme.rs`.
- **Focus clavier renforcé** (`focus_strong`) : anneau de `t::focus_width()` (3,5 px au lieu de 2), double contour,
  visible dès qu'un élément a le focus (même après un clic). Tout anneau dessiné à la main utilise `t::focus_width()`.
- `app::apply_access` applique contraste, focus et zoom (démarrage, Réglages, réinitialisation).
- Couleur (`settings.couleur`, 0 = Neutre, 1 à 9 = `style::COULEURS`) : chaque couleur a une teinte foncée pour le
  Clair (texte blanc dessus) et une claire pour les sombres ; elle colore aussi légèrement fond, surfaces et traits
  (`style::teinter_avec`, sauf en contraste élevé), le texte discret et le point « en direct » restant lisibles (test
  `couleurs_lisibles`). Défaut : Neutre (`style::COULEUR_DEFAUT` = 0), pour une nouvelle installation comme pour un
  `settings.json` d'avant la 3.0, dont l'ancien accent (`palette`, `accent_custom`, `accent_boost`) est ignoré (test
  `ancienne_couleur_d_accent_ignoree`).
- Gabarits : tailles 12 / 14 / 20 / 28, grille de 4 (`style::espace`) ; lignes de réglage 38 px (50 avec précision)
  (`ROW_H`, `ROW_H_HINT` de `theme.rs`).

## Fenêtre, thème et langues
- Fenêtre sans bordure Windows : barre de titre de 36 px dessinée par l'app (boutons 46 × 36, survol gris, Fermer rouge
  `#C42B1C` comme Windows 11), bords redimensionnables, coins arrondis par Windows 11.
- Thème « Système » : suit Windows (clair → Clair, sombre → Dark), choisi par défaut à la première installation.
- Premier lancement : logo, texte et cartes des composants dans une zone qui défile ; « Tout installer » reste visible
  juste en dessous, même sur un portable 1366 × 768 à 125 % ou au zoom de 150 % (`first_run::ZONE_BOUTON`).
- Didacticiel : carte centrée sous la barre de titre (jamais par-dessus) ; le contenu de chaque étape défile dans la
  carte quand la place manque, « Retour » et « Suivant » restent fixes en bas.
- Réglages : panneau centré sur un voile noir, menu gris de 236 px à gauche (« Réglages », recherche en pilule
  `composants::champ_recherche`, sections en `composants::ligne_nav` avec icônes Lucide), contenu à droite, croix
  (`composants::bouton_icone`) ; Échap ferme. Fenêtre étroite : barre d'icônes (`composants::bouton_icone_actif`).
  En-tête : le titre seul (pas de phrase dessous).
- Langue : cadre des listes (fond de la page, contour fin, rayon 16) avec un champ « Filtrer les langues » puis la liste
  des 25 langues qui défile (cinq lignes et demie visibles, ouverte sur la langue choisie) ; lignes en pilule de 40 px :
  nom dans la langue (14 demi-gras) puis nom traduit (12 discret) sur la même ligne de base ; langue choisie sur fond
  gris avec une coche à droite ; pas de drapeaux. Chinois, japonais et coréen utilisent les polices « UI » de Windows.

## Lecteur d'écran
- Fonction `accesskit` d'eframe activée (Narrateur, NVDA via UI Automation ; environ +0,3 Mo sur l'exe).
- Composants maison nommés avec `resp.widget_info(...)`. Champs dont l'indication est dessinée à la main (recherche
  `composants::champ_recherche`, champ du chat) : l'indication devient leur nom (`accesskit_node_builder` +
  `set_label`, test `champ_recherche_nomme_pour_le_lecteur_d_ecran`).
- Dans `control_row`, segments et curseurs prennent le libellé de la ligne (« Qualité par défaut : 720p », boutons radio).
- Vérifié par UI Automation (liste des éléments exposés) ; pas encore essayé à l'oreille avec Narrateur.
