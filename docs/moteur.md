# Ce que le moteur offre, écran par écran

Ce que chaque écran lit et appelle dans le moteur (`src/app/logique/`). À lire avant d'ajouter ou de refaire un écran.

## Où dessiner
- `src/app/interface/mod.rs` : `dessiner(ui, ctx)`. Un fichier par écran dans ce dossier (règles : `DESIGN.md`).
- À chaque image, `App::ui` (`src/app/mod.rs`) appelle `tick_all` (le moteur avance), `dessiner`, puis `apres_dessin`.
- L'interface lit les champs de `VelkaApp` et appelle ses méthodes. Elle ne lance ni fil ni requête elle-même.
- Tout est rebranché, sauf le didacticiel : ce qui l'attend porte `#[allow(dead_code)]`, un par un.
- Changer un réglage : écrire dans `self.settings.…`, l'enregistrement est automatique. Quelques réglages demandent aussi une
  action : voir « Réglages ».
- Textes : `crate::i18n::tr("…")`, les 25 langues sont toujours là.

## Déjà actif sans interface
Raccourcis clavier du lecteur, zoom (Ctrl +, −, 0), Précédent et Suivant de la souris, relevé des lives, notifications,
zone de notification, renouvellement du jeton, reprise après une coupure Internet, minuteur de veille, mises à jour
(recherche), nouvelle version de Streamlink reçue par manifeste signé (`logique/streamlink.rs`), réglages et position de la fenêtre enregistrés, ouverture par `velka <chaîne>`.

## Fenêtre et navigation
| Besoin | Données | Actions |
|---|---|---|
| Page affichée | `view`, `page_active()`, `overlay_base` (page sous les Réglages) | `aller(ctx, View::…)`, `go_back(ctx)` |
| Barre de titre | `interface/titre.rs` (`cadre::CADRE_SYSTEME` à `true` : celle du système) | `cadre::fenetre`, `resize_zone`, `maximized_inset` |
| Lives de la barre | `lives_barre()`, `lives_en_attente()` | `start_watch(ctx, chaîne)` |
| Recherche | `input` (texte saisi), `propositions()`, `spectateurs_de`, `hors_ligne`, `chaine_connue` | `choisir_recherche`, `retirer_de_l_historique` |
| Favoris | `settings.favorites`, `settings.notify_muets` | `basculer_favori(ctx, chaîne)`, `basculer_notification(chaîne)` |
| Multistream en fond | `multi_en_fond()`, `multi_nombre()` | `multi_toggle_all_sound()`, `multi_stop_all()` |
| Bandeau de mise à jour | `update_info`, `update_progress`, `update_error` | `start_update(ctx)` |
| Bandeau de soutien | `support_visible`, `soutien::SUPPORT_URL` | mettre `support_visible` à `false` |
| Photos et aperçus | `avatars.get(chaîne)`, `avatars.get_gris`, `thumbs.get(chaîne)`, `thumbs.vives` (lueur) | |

## Accueil
| Besoin | Données | Actions |
|---|---|---|
| Lives | `live_followed_infos()`, `live_favorites()` (`LiveInfo` : chaîne, spectateurs, jeu, titre, photo, aperçu) | `ouvrir_carte(ctx, chaîne)` (en grand ou en PiP selon le réglage) |
| Sans favori en direct | `live_populaires(ctx)`, `twitch_injoignable`, `lives_en_attente()` | `actualiser_lives()` |
| Filtre par jeu, tri | `games_of`, `home_game`, `settings.home_sort` | `choisir_jeu(…)` |

## Lecteur
| Besoin | Données | Actions |
|---|---|---|
| Image | `player`, `video_ratio(ctx)`, `lecteur::fit_ratio(zone, format)` | `player.paint(ui, zone)` ; mettre `last_video_rect` à jour (curseur « main ») |
| État | `watch` : `state`, `image_attendue` (garder l'écran d'attente), `status`, `on_break`, `vod` | `reessayer`, `refresh_stream`, `stop_watch`, `go_back(ctx)` |
| Son | `settings.volume`, `muted`, `volume_toast` | `regler_volume(v)`, `change_volume(±)`, `toggle_mute()` |
| Lecture | `paused` | `toggle_pause()`, `changer_qualite(ctx, q)` (`QUALITIES`, `QUALITY_ORDER`) |
| Plein écran, PiP | `fullscreen`, `pip`, `pip_on_top` | `set_fullscreen(ctx, …)`, `toggle_pip(ctx)`, `basculer_punaise_pip(ctx)` |
| VOD et clips | `temps_vod()` (position, durée), `format_position` | `aller_a(secondes)` ; `settings.vod_vitesse` puis `appliquer_vitesse()` |
| Minuteur de veille | `sleep_deadline`, `sleep_labels()` | `settings.sleep_timer` puis `reset_sleep_timer()` |
| Divers | `dire(texte)` (message bref), `tech_info` et `tech_values()`, `controls_seen`, `couleurs_du_live(ctx)` (lueur) | `take_screenshot()` |
| Hors ligne | `recommendations(ctx, chaîne, jeu)` | `voir_vod_de(ctx, chaîne)` |
| Mini-lecteur | `mini_visible()`, `settings.mini_pos`, `settings.mini_width` | `restore_watch(ctx)`, `stop_watch(ctx)` |

## Chat (lecteur et multistream)
| Besoin | Données | Actions |
|---|---|---|
| Messages | `chat.messages` (`ChatMessage` : morceaux, badges, supprimé, annonce, mention…), `chat.conn` | |
| Emotes et badges | `emotes.get(id, heure)`, `chat_extras`, `couleurs::couleur_du_pseudo`, `couleurs::readable_on` | |
| Écrire | `chat.auth`, `followers_locked()`, `chat.lent`, `chat.abonnes`, `chat.emotes_seules` | `send_chat(texte)`, `start_login(ctx)` si non connecté |
| Champ | `chat_input`, `chat_reply` (`saisie::Reponse`) | `saisie::Completion::suivante` (touche Tab) |
| Liens, pseudos | `saisie::domaine`, `saisie::de_confiance` (sinon demander confirmation) | `ignorer_pseudo(login)` |
| Raid | `chat.raid` | `suivre_raid(ctx)`, ou mettre `chat.raid` à `None` |
| Place | `settings.chat_visible`, `chat_left`, `chat_width`, `chat_jump` (revenir en bas) | |

## Multistream
| Besoin | Données | Actions |
|---|---|---|
| Lives | `multi` (`Slot` : chaîne, `state`, `player`, `volume`, `ratio`, `image_attendue`) | `multi_add(ctx, chaîne)`, `multi_remove(id)`, `multi_stop_all()` |
| Ajouter | la recherche (`input`, `propositions()`), `multi_suggestions(max)` | |
| Son | `multi_audio`, `multi_audio_at` | `multi_choisir(id)`, `multi_listen(id)`, `multi_mute(id)`, `multi_set_volume(id, v)` (% du général), `multi_regler_general(v)` |
| Disposition | `settings.multi_focus`, `multi_solo` | `multi_disposition(focus)`, `multi_echanger(a, b)`, `multi_plein_ecran(ctx, …)` |
| Qualité | `settings.multi_quality` | `changer_qualite_multi(ctx, q)` |
| Chat | `multi_chat`, `settings.multi_chat`, `settings.multi_chat_son` | `multi_chat_choisir(ctx, chaîne)` |
| Groupes | `settings.multi_groupes`, `groupe_affiche`, `groupe_enregistrable` | `enregistrer_groupe(nom)`, `lancer_groupe(ctx, i)`, `retirer_groupe(i)` |

## Parcourir, Planning, VOD
| Page | À appeler à chaque image | Données | Actions |
|---|---|---|---|
| Parcourir | `demander_categories(ctx)`, `demander_lives_categorie(ctx, jeu, toutes)` | `parcourir.categories`, `parcourir.lives` puis `live_infos` | `parcourir.categorie`, `parcourir.toutes_langues` |
| Planning | `demander_planning(ctx, chaînes, false)` | `planning`, `planning::par_jour` (jours, dates et heures locales), `planning::prochain` (compte à rebours) | `demander_planning(…, true)` pour réessayer |
| VOD et clips | `vods_a_jour(ctx, chaîne, clips)` | `chaines_vod`, `filtrer_chaines`, `vods`, `clips_perimes`, `vods_inconnues`, `reprises.position(id)`, `date_vod` | `start_vod(ctx, chaîne, vod)`, `changer_periode_clips(n)` |

Dans ces trois pages, `None` veut dire « en chargement » et une liste absente dans la réponse veut dire « erreur ».

## Réglages
Sections et recherche : `recherche::SETTINGS_TABS`, `recherche::search(texte)`. Explication d'une ligne : `help::lookup(libellé)`.
Tous les champs, avec leur sens et leur valeur de départ : `Settings` dans `src/config.rs`.

| Réglage | Action à appeler (sinon, écrire la valeur suffit) |
|---|---|
| Langue, thème | `changer_langue(i)` ; `settings.theme` puis `apply_access(ctx, &settings)` |
| Animations, vitesse de défilement | `apply_animations` ; `apply_scroll_speed` |
| Qualité, décodage matériel, faible latence | `changer_qualite`, `changer_decodage`, `changer_latence` |
| Netteté, agrandissement ; volume stable | `apply_video_options()` ; `apply_audio_filter()` |
| Volume maximum, périphérique de sortie | `changer_volume_max`, `changer_peripherique_audio` (`audio_devices`, `audio_dev_lost` ; `audio_dev_voulus` tant que leur liste est ouverte) |
| Dossier des captures | `check_screenshot_dir(ctx)` à chaque image, `browse_screenshot_dir()`, `ouvrir_dossier_captures()` |
| Compte Twitch | `connected()`, `auth_code` (code à saisir), `login_notice(ctx)`, `start_login`, `cancel_login`, `logout` |
| Démarrage avec Windows | `settings_prepare(ctx)`, `startup_on`, `regler_demarrage(ctx, on)` |
| Chaîne au démarrage | `startup_draft`, `startup_editing`, `choisir_chaine_au_demarrage(saisie)` |
| Se souvenir du jeu ; historique | `retenir_jeu()` ; `effacer_historique()` |
| Notifications | `notification_de_test()` |
| Raccourcis | `SHORTCUTS`, `shortcut_key(action)`, `key_label`, `affecter_raccourci`, `effacer_raccourci` |
| Composants | `tools_check`, `rows`, `maj_streamlink.essai` (nouvelle version de Streamlink pas encore confirmée), `start_tools_check`, `start_tools_update`, `mettre_a_jour_outil(ctx, outil)`, `restart_to_update_tools`, `chemins_changes()` |
| Système | `cache_size`, `vider_cache(ctx)`, `copier_diagnostic(ctx)`, `copier_rapport_de_plantage(ctx)`, `ouvrir_dossier_donnees()` |
| Zone sensible (demander confirmation) | `restart_app(ctx)`, `reset_all(ctx)`, `uninstall(ctx)` |
| À propos | `update::current()`, `request_update_check(ctx, true)`, `update_check`, `reglages::LGPL_SOURCES_URL` |

## Premier lancement et didacticiel
- Composants à installer : page `View::FirstRun`, `etape_de_l_installation()` (départ, en cours, échec, finie), `reste_a_telecharger()`,
  `start_install(ctx)` ; `tick_installation` demande les tailles, reprend après une coupure et ouvre l'accueil.
- Didacticiel : `onboarding_active()` (y passer `DESSINE` à `true`), puis `settings.onboarding_done = true`.
- Redémarrage en cours : `restarting` (l'attente est à montrer, la fermeture est automatique).

## À refaire avec l'interface
Ce qui était du dessin ou du geste n'est pas dans le moteur. Il reste la disposition des vignettes du multistream.
