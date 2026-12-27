//! Messages des fils d'arrière-plan (flux, chat, réseau) et envoi dans le chat.
use crate::app::*;

impl VelkaApp {
    pub(in crate::app) fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            // Streamlink d'un live repris du multistream : désormais celui du lecteur.
            let msg = match msg {
                Msg::MultiStream(id, launch, ev) if self.multi_adopte == Some((id, launch)) => {
                    Msg::Stream(self.generation, ev)
                }
                m => m,
            };
            match msg {
                Msg::Progress(t, f, m) => self.set_tool(t, ToolStatus::Installing(f, m)),
                Msg::Done(t, Ok(p)) => {
                    // Le composant vient d'être installé : on ne le montre plus « à mettre à jour » en attendant le
                    // contrôle qui relira les versions sur le disque (fin de l'opération).
                    if let tools::ToolsCheck::Done(reports) = &mut self.tools_check {
                        if let Some(r) = reports.iter_mut().find(|r| r.tool == t) {
                            r.state = tools::UpdateState::UpToDate;
                            r.installed = Some(r.latest.clone());
                            r.path = Some(p.clone());
                        }
                    }
                    self.set_tool(t, ToolStatus::Ready);
                    self.maj_streamlink.essai = crate::streamlink_maj::a_l_essai();
                }
                Msg::Done(t, Err(e)) => {
                    self.installation.coupee = matches!(e, tools::Echec::Connexion(_));
                    self.tool_errors.push((t, e.to_string()));
                    self.set_tool(t, ToolStatus::Failed(e.into()));
                }
                Msg::Demande(cli) => self.demande = Some(cli),
                Msg::Finished => {
                    self.busy = false;
                    if crate::app::apercu_outils() {
                        continue; // aperçu : pas de relecture du disque ni de contrôle de versions
                    }
                    if self.view == View::FirstRun {
                        self.fin_de_l_installation();
                        continue;
                    }
                    // Un composant dont la mise à jour a échoué garde sa version précédente : on relit le disque.
                    self.redetect_tools();
                    // Après chaque mise à jour : on relit les versions réellement installées et on les compare.
                    self.tools_check = tools::ToolsCheck::Idle;
                    self.start_tools_check(ctx, true);
                }
                Msg::ToolsChecked(res) => self.on_tools_checked(ctx, res),
                Msg::StreamlinkPret(res) => self.on_streamlink_pret(res),
                Msg::StreamlinkCompare(oui) => self.on_streamlink_compare(ctx, oui),
                Msg::Diagnostic(text) => {
                    ctx.copy_text(text);
                    self.diag_copied = true;
                }
                Msg::TokenRefreshed(sent, res) => self.on_token_refreshed(sent, res),
                Msg::UpdateInfo(res) => {
                    self.update_inflight = false;
                    let manual = std::mem::take(&mut self.update_manual);
                    match res {
                        Ok(info) => {
                            self.update_info = info.or_else(crate::app::apercu_maj);
                            if manual {
                                self.update_check = maj::UpdateCheck::Done;
                            }
                        }
                        Err(e) => {
                            crate::logging::log(&format!("Recherche de mise à jour échouée : {e}"));
                            if manual {
                                self.update_check = maj::UpdateCheck::Failed(e);
                            }
                        }
                    }
                }
                Msg::UpdateProgress(f) => self.update_progress = Some(f),
                Msg::UpdateReady(Ok(path)) => match crate::update::apply(&path) {
                    Ok(()) => {
                        crate::logging::log("Mise à jour installée, redémarrage.");
                        self.quitting = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Err(e) => {
                        crate::logging::log(&format!("Mise à jour non appliquée : {e}"));
                        self.update_progress = None;
                        self.update_error = Some(e);
                    }
                },
                Msg::UpdateReady(Err(e)) => {
                    crate::logging::log(&format!("Mise à jour non téléchargée : {e}"));
                    self.update_progress = None;
                    self.update_error = Some(e);
                }
                // Compte changé, ou jeton renouvelé pendant la demande : elle ne vaut plus.
                Msg::Follows(jeton, _) if jeton != self.settings.oauth_token => {
                    self.follows_state = FollowsState::Idle;
                    self.follows_at = None;
                }
                Msg::Follows(_, res) => match res {
                    Ok(snap) => {
                        if let Some(names) = snap.names {
                            self.followed = names;
                            self.follows_names_at = Some(Instant::now());
                        }
                        // Une chaîne suivie qui n'est plus dans la liste des directs est hors ligne
                        // (les favoris ont leur propre rafraîchissement).
                        let ended: Vec<String> = self
                            .followed
                            .iter()
                            .filter(|l| {
                                !self.settings.favorites.contains(l)
                                    && !snap.live.iter().any(|(n, _)| n == *l)
                            })
                            .filter(|l| {
                                matches!(
                                    self.status_cache.get(*l).map(|(_, s)| s),
                                    Some(LiveStatus::Live { .. })
                                )
                            })
                            .cloned()
                            .collect();
                        for l in ended {
                            self.set_status(l, LiveStatus::Offline);
                        }
                        for (l, st) in snap.live {
                            // Chaîne suivie depuis Twitch après le dernier chargement de la liste complète (toutes les
                            // 10 minutes) : elle est en direct, donc forcément suivie, on l'ajoute tout de suite.
                            if !self.followed.contains(&l) {
                                self.followed.push(l.clone());
                            }
                            self.set_status(l, st);
                        }
                        self.follows_state = FollowsState::Ready;
                    }
                    Err(crate::follows::FollowsError::NeedsReconnect) => {
                        self.followed.clear();
                        self.follows_state = FollowsState::NeedsReconnect;
                    }
                    Err(crate::follows::FollowsError::Failed(m)) => {
                        crate::logging::log(&format!("Chaînes suivies : {m}"));
                        self.follows_state = FollowsState::Failed;
                    }
                    // Recul en cours (429) : la liste déjà affichée est gardée telle quelle.
                    Err(crate::follows::FollowsError::Paused) => {
                        self.follows_state = if self.followed.is_empty() {
                            FollowsState::Idle
                        } else {
                            FollowsState::Ready
                        };
                    }
                },
                Msg::SettingsInfo(cache, startup) => {
                    self.settings_info_inflight = false;
                    self.cache_size = Some(cache);
                    self.startup_on = Some(startup);
                }
                Msg::StartupSet(on, ok) => {
                    self.startup_busy = false;
                    self.startup_on = Some(if ok { on } else { !on });
                }
                Msg::CacheCleared => {
                    self.cache_clearing = false;
                    self.cache_size = None; // relue en arrière-plan par `settings_prepare`
                }
                Msg::Tailles(t) => self.on_tailles(t),
                Msg::GithubRepond(oui) => self.on_github_repond(ctx, oui),
                Msg::Categories(c) => {
                    self.parcourir.categories_en_cours = false;
                    // Échec d'un rechargement : la liste déjà affichée reste.
                    // Son heure change quand même : périmée, elle était redemandée à chaque image pendant toute la coupure.
                    self.parcourir.recevoir_categories(c, Instant::now());
                }
                Msg::LivesCategorie(jeu, toutes, v) => {
                    self.parcourir.lives_en_cours = false;
                    let maintenant = Instant::now();
                    let logins = v.map(|v| {
                        let logins = v.iter().map(|(l, _)| l.clone()).collect();
                        for (l, st) in v {
                            self.set_status(l, st);
                        }
                        logins
                    });
                    // Rechargement en échec : la liste déjà affichée reste.
                    let cle = (jeu, toutes);
                    let lives = &mut self.parcourir.lives;
                    let logins = logins.or_else(|| lives.get(&cle)?.1.clone());
                    lives.insert(cle, (maintenant, logins));
                }
                Msg::Rejeu(g, tour, offset, v) if g == self.generation => {
                    if let Some(r) = self.rejeu.as_mut() {
                        r.recevoir(tour, offset, v, Instant::now());
                    }
                }
                Msg::Rejeu(..) => {}
                Msg::Populaires(langue, v) => {
                    self.populaires_inflight = false;
                    // Sans favori, c'est la seule réponse de Twitch : elle dit aussi s'il est joignable.
                    self.twitch_injoignable = v.is_none();
                    let Some(v) = v else {
                        // Les anciens restent montrés ; redemandés dès que Twitch répond (`tick_injoignable`).
                        continue;
                    };
                    let maintenant = Instant::now();
                    let logins = v.iter().map(|(l, _)| l.clone()).collect();
                    for (l, st) in v {
                        self.set_status(l, st);
                    }
                    self.populaires = Some((maintenant, langue, logins));
                }
                Msg::TwitchRevenu(oui) => {
                    self.sonde_twitch.1 = false;
                    if oui && self.twitch_injoignable {
                        self.redemander_a_twitch(ctx);
                    }
                }
                Msg::MultiReseau(oui) => {
                    self.multi_sonde.1 = false;
                    if oui {
                        self.redemander_a_twitch(ctx);
                        for id in self.multi_coupes() {
                            self.multi_reessayer_seul(ctx, id);
                        }
                    }
                }
                Msg::Jeux(texte, liste) => self.jeux_cherches.recevoir(texte, liste),
                Msg::Recs(login, game, same_game, top) => {
                    self.recs_inflight = false;
                    self.recs = Some(RecsData {
                        login,
                        game,
                        same_game,
                        top,
                    });
                }
                Msg::Suggest(fragment, list, finie) => {
                    self.suggest_inflight = !finie;
                    if fragment == self.suggest_want {
                        self.suggestions = list;
                    }
                }
                Msg::Statuses(map) => {
                    self.status_inflight = false;
                    // Erreur réseau : tous les statuts reviennent inconnus (une liste vide = requête retenue par le
                    // recul après erreur, l'état ne change pas).
                    if !map.is_empty() {
                        self.twitch_injoignable = map.values().all(|s| *s == LiveStatus::Unknown);
                    }
                    for (l, st) in map {
                        self.set_status(l, st);
                    }
                }
                Msg::Status(g, st) if g == self.generation => {
                    let playing = self
                        .watch
                        .as_ref()
                        .is_some_and(|w| w.state == WatchState::Playing);
                    let error = status_error(&st, playing);
                    let remember = if st == LiveStatus::Missing {
                        None
                    } else {
                        self.watch.as_ref().map(|w| w.login.clone())
                    };
                    if let Some(w) = &mut self.watch {
                        w.status = Some(st);
                    }
                    if let Some(login) = remember {
                        self.remember_channel(&login);
                    }
                    // Streamlink est déjà lancé (`start_watch`) : arrêté si la chaîne est hors ligne ou introuvable.
                    if let Some(m) = error {
                        self.stop_stream();
                        self.set_state(WatchState::Error(m.into()));
                    }
                }
                Msg::Stream(g, ev) if g == self.generation => match ev {
                    StreamEvent::Ready(port) => {
                        self.apply_video_options();
                        self.apply_hwdec();
                        self.apply_audio_device();
                        if let Some(p) = &self.player {
                            p.set_volume(self.settings.volume);
                            let _ = p.set_property("mute", if self.muted { "yes" } else { "no" });
                            let _ =
                                p.set_property("af", audio_filter(self.settings.normalize_audio));
                            // Options globales qu'une VOD a pu changer avant : un live part toujours du bord et
                            // libère le lecteur à la fin du flux. Avant la faible latence, qui ajoute
                            // `fflags=+nobuffer` à `demuxer-lavf-o` : la remise à zéro l'effacerait.
                            let _ = p.set_property("start", "none");
                            let _ = p.set_property("keep-open", "no");
                            let _ = p.set_property("demuxer-lavf-o", "");
                            p.faible_latence(self.settings.low_latency);
                            p.set_cache(crate::mpv::CACHE_LIVE);
                            // mpv garde sa pause d'un flux à l'autre : sans cela, actualiser en pause laissait l'image figée.
                            p.set_pause(self.paused);
                            match p.load(&format!("http://127.0.0.1:{port}/")) {
                                Ok(()) => self.set_state(WatchState::Playing),
                                Err(e) => self.set_state(WatchState::Error(e)),
                            }
                        }
                    }
                    StreamEvent::Break(on) => {
                        if let Some(w) = &mut self.watch {
                            w.on_break = on;
                        }
                    }
                    StreamEvent::Failed(e) => {
                        let was_playing = self
                            .watch
                            .as_ref()
                            .is_some_and(|w| w.state == WatchState::Playing);
                        // Préparé avant le clic, il échoue avant sa première image : le live s'ouvre comme sans préparation.
                        let sans_image = self
                            .watch
                            .as_ref()
                            .is_some_and(|w| !was_playing || w.image_attendue.is_some());
                        if std::mem::take(&mut self.flux_prepare)
                            && sans_image
                            && self.stream.is_some()
                        {
                            crate::logging::log("Live préparé : échec, ouverture habituelle");
                            self.relaunch_stream(ctx, WatchState::Starting);
                            continue;
                        }
                        // Flux arrêté : relancé une fois. Le live est vraiment fini ? Streamlink le dit aussitôt.
                        let live = self.watch.as_ref().is_some_and(|w| w.vod.is_none());
                        if e == StreamError::Offline
                            && was_playing
                            && live
                            && crate::stream::relancer(self.relance_at, Instant::now())
                        {
                            crate::logging::log("Flux du live arrêté : relancé");
                            self.relance_at = Some(Instant::now());
                            self.relaunch_stream(ctx, WatchState::Refreshing);
                            continue;
                        }
                        self.stop_stream();
                        if let Some(login) = self.watch.as_ref().map(|w| w.login.clone()) {
                            self.comparer_streamlink(ctx, &login, self.settings.quality, &e);
                        }
                        let mut msg = e.message();
                        // Internet coupé pendant un live : message de coupure, pas celui de l'ouverture d'un live.
                        if e == StreamError::NoInternet && was_playing {
                            msg = crate::i18n::tr("La connexion Internet s'est coupée.").into();
                        }
                        self.set_state(WatchState::Error(msg));
                    }
                },
                Msg::NetProbe(g, up) => {
                    self.net_probe_busy = false;
                    let playing = self
                        .watch
                        .as_ref()
                        .is_some_and(|w| w.state == WatchState::Playing);
                    let lost = self.watch.as_ref().is_some_and(Watch::net_lost);
                    if g == self.generation && lost && up {
                        // Connexion revenue : le live se relance seul, comme avec « Réessayer ».
                        self.redemander_a_twitch(ctx);
                        self.net_probe_fails = 0;
                        // Sans rien déranger : l'erreur reste à l'écran jusqu'au flux, la page et le texte tapé aussi.
                        let raison = self.watch.as_ref().and_then(|w| match &w.state {
                            WatchState::Error(m) => Some(m.clone()),
                            _ => None,
                        });
                        let (vue, saisie) = (self.view, self.input.clone());
                        if self.watch.as_ref().is_some_and(|w| w.vod.is_some()) {
                            // VOD : relancée à la position enregistrée à la coupure, pas le direct de la chaîne.
                            crate::logging::log("Connexion Internet revenue : la VOD est relancée");
                            self.relaunch_stream(ctx, WatchState::Starting);
                        } else if let Some(login) = self.watch.as_ref().map(|w| w.login.clone()) {
                            crate::logging::log("Connexion Internet revenue : le live est relancé");
                            self.start_watch(ctx, login);
                        }
                        self.view = vue;
                        self.input = saisie;
                        if let Some(w) = self
                            .watch
                            .as_mut()
                            .filter(|w| !matches!(w.state, WatchState::Error(_)))
                        {
                            w.essai = raison;
                        }
                    } else if g != self.generation || !playing || up {
                        self.net_probe_fails = 0;
                    } else {
                        self.net_probe_fails += 1;
                        if self.net_probe_fails >= NET_PROBE_MAX_FAILS {
                            self.net_probe_fails = 0;
                            crate::logging::log("Connexion Internet coupée pendant le live");
                            self.save_vod_position();
                            self.stop_stream();
                            self.set_state(WatchState::Error(
                                crate::i18n::tr("La connexion Internet s'est coupée.").into(),
                            ));
                        }
                    }
                }
                Msg::Auth(ev) => match ev {
                    auth::AuthEvent::Code(d) => {
                        ctx.open_url(egui::OpenUrl::new_tab(d.verification_uri.clone()));
                        self.auth_code = Some(d);
                    }
                    auth::AuthEvent::Done { tokens, login } => {
                        self.settings.oauth_token = tokens.access_token;
                        self.settings.oauth_refresh = tokens.refresh_token;
                        self.settings.oauth_expires_at = tokens.expires_at;
                        self.settings.account_login = login;
                        self.follows_state = FollowsState::Idle;
                        self.follows_at = None;
                        self.follows_names_at = None;
                        self.auth_code = None;
                        self.auth_cancel = None;
                        self.auth_error = None;
                        // Compte récupéré : l'interface s'actualise tout de suite (statuts et chaînes suivies).
                        self.last_status_req = None;
                        ctx.request_repaint();
                        // Chat ouvert (live ou multistream) : relancé tout de suite avec le jeton, pour écrire sans
                        // quitter le live (ses messages et le brouillon sont gardés par `open_chat`).
                        if let Some(l) = self
                            .chat_ouvert
                            .clone()
                            .filter(|_| self.chat_client.is_some())
                        {
                            self.open_chat(ctx, &l);
                        }
                        // Connexion établie depuis les Réglages : ils se referment.
                        if self.view == View::Settings {
                            self.go_back(ctx);
                        }
                        let nom = &self.settings.account_login;
                        let t = format!("{} {nom}", crate::i18n::tr("Connecté en tant que"));
                        self.dire(&t);
                    }
                    auth::AuthEvent::Failed(m) => {
                        self.auth_code = None;
                        self.auth_cancel = None;
                        self.auth_error = Some(m);
                        self.auth_error_at = Some(Instant::now());
                    }
                },
                Msg::Chat(g, ev) if g == self.chat_epoch => match ev {
                    ChatEvent::State(s) => self.chat.conn = s,
                    ChatEvent::Auth(a) => self.chat.auth = a,
                    ChatEvent::FollowersOnly(on) => self.chat.followers_only = on,
                    ChatEvent::Exempt(e) => self.chat.exempt = e,
                    ChatEvent::Moi { color, badges } => {
                        self.chat.ma_couleur = color;
                        self.chat.mes_badges = badges;
                    }
                    ChatEvent::Suppression(s) => self.chat.supprimer(&s),
                    // Raid parti de la chaîne : annonce dans le chat, et « Suivre le raid » sur le lecteur.
                    ChatEvent::RaidSortant {
                        vers,
                        nom,
                        spectateurs,
                    } => {
                        let de = self.chat_ouvert.clone().unwrap_or_default();
                        let modele = if crate::i18n::un_seul(spectateurs) {
                            crate::i18n::tr("{de} part en raid chez {vers} avec {n} spectateur.")
                        } else {
                            crate::i18n::tr("{de} part en raid chez {vers} avec {n} spectateurs.")
                        };
                        let texte = modele
                            .replace("{de}", &de)
                            .replace("{vers}", &nom)
                            .replace("{n}", &crate::login::format_viewers(spectateurs));
                        self.chat.push(ChatMessage {
                            annonce: Some(texte),
                            ..Default::default()
                        });
                        self.chat.raid = Some((vers, nom, spectateurs));
                        self.chat_jump = true;
                    }
                    ChatEvent::Modes(m) => self.chat.modes(m),
                    ChatEvent::Refus(id, secondes) => {
                        if let AuthState::Authenticated(me) = self.chat.auth.clone() {
                            self.chat.refuser(&me, raison_du_refus(&id, secondes));
                            self.chat_jump = true;
                        }
                    }
                    ChatEvent::Message(m)
                        if m.annonce.is_some() && !self.settings.chat_annonces => {}
                    ChatEvent::Message(mut m) => {
                        let ignore =
                            crate::chat::parse::est_ignore(&self.settings.chat_ignores, &m.login);
                        if !ignore
                            && !(self.settings.chat_hide_bots
                                && crate::chat::parse::is_bot(&m.user))
                        {
                            if let (true, Some(x)) =
                                (self.settings.chat_third_party, &self.chat_extras)
                            {
                                crate::chat::extra::apply(&x.emotes, &mut m.segments);
                            }
                            m.highlight =
                                crate::chat::parse::contains_word(&self.settings.chat_words, &m);
                            m.time = crate::procs::local_hhmm();
                            self.chat.retenir_emotes(&m);
                            self.chat.push(m);
                        }
                    }
                },
                Msg::ChatExtras(e, x, complet) if e == self.chat_epoch => {
                    let x = std::sync::Arc::new(x);
                    let cle = self.extras_cle.take();
                    if !complet {
                        self.extras_reprise = Some(Instant::now() + EXTRAS_REPRISE);
                    } else if let Some(cle) = cle {
                        self.extras_cache.retain(|(c, _, _)| *c != cle);
                        self.extras_cache.push((cle, Instant::now(), x.clone()));
                        if self.extras_cache.len() > EXTRAS_GARDES {
                            self.extras_cache.remove(0);
                        }
                    }
                    // Un nouvel essai qui en rapporte moins n'efface pas ceux qu'on a.
                    let n = |x: &crate::chat::extra::ChatExtras| x.emotes.len() + x.badges.len();
                    if complet || self.chat_extras.as_ref().is_none_or(|a| n(&x) >= n(a)) {
                        self.chat_extras = Some(x);
                    }
                }
                Msg::AutourDuChat(e, x) if e == self.chat_epoch => self.recevoir_autour_du_chat(x),
                // Multistream : un live déjà retiré n'a plus de vignette, son message est ignoré.
                Msg::MultiStatus(id, st) => self.on_multi_status(ctx, id, st),
                Msg::MultiStream(id, launch, ev) => self.on_multi_stream(ctx, id, launch, ev),
                // Rechargement en échec : le planning déjà affiché reste.
                Msg::Planning(r) => {
                    self.planning_en_cours = false;
                    self.planning_echec = r.is_none();
                    if r.is_some() || !matches!(self.planning, Some(Some(_))) {
                        self.planning = Some(r);
                    }
                }
                // Réponse pour une autre période des clips (changée entre-temps) : ignorée.
                Msg::Vods(_, true, periode, _) if periode != self.vod_periode => {}
                Msg::Vods(login, clips, _, r) => {
                    match &r {
                        Some(twitch::Vods::ChaineInconnue) => {
                            self.vods_inconnues.insert(login.clone());
                        }
                        Some(_) => {
                            self.vods_inconnues.remove(&login);
                        }
                        None => {}
                    }
                    // Rechargement en échec : la liste déjà affichée reste.
                    let e = self.vods.entry((login, clips)).or_insert(None);
                    if r.is_some() || !matches!(e, Some(Some(_))) {
                        *e = Some(r.map(twitch::Vods::liste));
                    }
                }
                Msg::VodUrl(g, r) if g == self.generation => match r {
                    Ok(url) => {
                        self.apply_video_options();
                        self.apply_hwdec();
                        self.apply_audio_device();
                        let reprise = self.watch.as_mut().and_then(|w| w.reprise.take());
                        if let Some(p) = &self.player {
                            p.set_volume(self.settings.volume);
                            let _ = p.set_property("mute", if self.muted { "yes" } else { "no" });
                            let _ =
                                p.set_property("af", audio_filter(self.settings.normalize_audio));
                            p.faible_latence(false);
                            // Reprise au même instant après un changement de qualité ou une actualisation.
                            let debut = reprise.map_or("none".to_string(), |s| format!("{s:.1}"));
                            let _ = p.set_property("start", &debut);
                            // Fin de la vidéo : la dernière image reste, en pause (retour en arrière possible).
                            let _ = p.set_property("keep-open", "yes");
                            // VOD d'un live encore en cours (liste HLS sans fin) : départ au début, pas au bord.
                            let _ = p.set_property("demuxer-lavf-o", "live_start_index=0");
                            p.set_cache(crate::mpv::CACHE_VOD);
                            // mpv garde sa pause d'un flux à l'autre : sans cela, actualiser en pause laissait l'image figée.
                            p.set_pause(self.paused);
                            match p.load(&url) {
                                Ok(()) => self.set_state(WatchState::Playing),
                                Err(e) => self.set_state(WatchState::Error(e)),
                            }
                        }
                    }
                    Err(e) => {
                        self.stop_stream();
                        self.set_state(WatchState::Error(e.message()));
                    }
                },
                // Messages d'une session précédente : ignorés.
                Msg::Status(..)
                | Msg::Stream(..)
                | Msg::VodUrl(..)
                | Msg::Chat(..)
                | Msg::ChatExtras(..)
                | Msg::AutourDuChat(..) => {}
            }
        }
    }

    /// Chat en mode followers-only alors que le compte ne suit pas la chaîne : Twitch refuserait le message (il
    /// s'afficherait ici sans être publié). Faux si la liste des chaînes suivies n'est pas chargée (on ne sait pas).
    pub(in crate::app) fn followers_locked(&self) -> bool {
        if !self.chat.followers_only
            || self.chat.exempt
            || self.follows_state != FollowsState::Ready
        {
            return false;
        }
        let Some(login) = self.chat_login().map(str::to_lowercase) else {
            return false;
        };
        let own =
            matches!(&self.chat.auth, AuthState::Authenticated(me) if me.to_lowercase() == login);
        !own && !self.followed.iter().any(|f| f.to_lowercase() == login)
    }

    /// « Ignorer ce pseudo » : ses messages suivants ne s'affichent plus (ceux déjà là restent).
    pub(in crate::app) fn ignorer_pseudo(&mut self, login: &str) {
        crate::chat::parse::ajouter_ignore(&mut self.settings.chat_ignores, login);
    }

    /// Envoie un message dans le chat (jeton valide requis) et l'affiche tout de suite.
    pub(in crate::app) fn send_chat(&mut self, text: &str) {
        let AuthState::Authenticated(me) = self.chat.auth.clone() else {
            return;
        };
        if self.followers_locked() {
            return;
        }
        // Réponse : le message commence par « @pseudo », comme sur Twitch (visible aussi des autres applications).
        let reponse = self.chat_reply.take();
        let text = avec_mention(text, reponse.as_ref().map(|r| r.user.as_str()));
        let Some(clean) = crate::chat::client::sanitize_outgoing(&text) else {
            return;
        };
        if let Some(c) = &self.chat_client {
            c.send(&clean, reponse.as_ref().map(|r| r.id.as_str()));
            // Twitch ne renvoie pas nos propres messages : on les ajoute localement.
            // Affiché comme les autres le voient : notre couleur et nos badges (`USERSTATE`), liens, emotes Twitch déjà
            // vues dans ce chat et emotes 7TV, BTTV et FFZ.
            let mut segments = crate::chat::parse::build_segments(&clean, &[]);
            crate::chat::extra::apply(&self.chat.emotes_vues, &mut segments);
            if let (true, Some(x)) = (self.settings.chat_third_party, &self.chat_extras) {
                crate::chat::extra::apply(&x.emotes, &mut segments);
            }
            self.chat.push(ChatMessage {
                login: me.to_lowercase(),
                user: me,
                color: self.chat.ma_couleur,
                badges: self.chat.mes_badges.clone(),
                segments,
                is_reply: reponse.is_some(),
                time: crate::procs::local_hhmm(),
                ..Default::default()
            });
            self.chat_jump = true;
        }
    }
}

/// Réponse à `user` : le message commence par « @user » (ajouté s'il n'y est pas déjà). Le premier mot doit être
/// exactement la mention, sans tenir compte des majuscules (« @Bobby » n'est pas une mention de « Bob »).
fn avec_mention(text: &str, user: Option<&str>) -> String {
    let Some(u) = user else {
        return text.to_string();
    };
    let premier = text.split_whitespace().next().unwrap_or("");
    if premier
        .strip_prefix('@')
        .is_some_and(|m| m.eq_ignore_ascii_case(u))
    {
        text.to_string()
    } else {
        format!("@{u} {}", text.trim_start())
    }
}

/// Phrase affichée sous notre message refusé par Twitch (`msg-id` du `NOTICE`).
fn raison_du_refus(id: &str, secondes: Option<u32>) -> String {
    use crate::i18n::tr;
    let t = match id {
        "msg_slowmode" => match secondes {
            Some(n) => {
                return tr("Message non envoyé : mode lent, vous pourrez écrire dans {n} s.")
                    .replace("{n}", &n.to_string())
            }
            None => tr("Message non envoyé : mode lent, attendez avant d'écrire à nouveau."),
        },
        "msg_duplicate" => tr("Message non envoyé : identique à votre message précédent."),
        "msg_r9k" => {
            tr("Message non envoyé : ce chat refuse les messages déjà écrits par quelqu'un.")
        }
        "msg_subsonly" => tr("Message non envoyé : chat réservé aux abonnés."),
        "msg_emoteonly" => tr("Message non envoyé : chat réservé aux emotes."),
        "msg_followersonly" | "msg_followersonly_followed" | "msg_followersonly_zero" => {
            tr("Message non envoyé : chat réservé aux followers.")
        }
        "msg_timedout" => tr("Message non envoyé : vous êtes exclu temporairement de ce chat."),
        "msg_banned" => tr("Message non envoyé : vous êtes banni de ce chat."),
        "msg_ratelimit" => tr("Message non envoyé : trop de messages, patientez un peu."),
        "msg_requires_verified_phone_number" | "msg_verified_email" => {
            tr("Message non envoyé : ce chat demande un compte vérifié (téléphone ou e-mail).")
        }
        "msg_rejected" | "msg_rejected_mandatory" => {
            tr("Message non envoyé : retenu par la modération automatique.")
        }
        _ => tr("Message non envoyé : refusé par Twitch."),
    };
    t.to_string()
}

/// Message qui arrête le live en cours de lancement d'après la réponse de Twitch, ou `None`. Un live qui joue déjà
/// n'est pas arrêté par « hors ligne » : Twitch annonce parfois encore hors ligne un live qui vient de commencer.
fn status_error(st: &LiveStatus, playing: bool) -> Option<&'static str> {
    match st {
        LiveStatus::Missing => Some(crate::i18n::tr("Cette chaîne n'existe pas.")),
        LiveStatus::Offline if !playing => Some(crate::i18n::tr("La chaîne est hors ligne.")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mention_de_la_reponse() {
        assert_eq!(avec_mention("salut", None), "salut");
        assert_eq!(avec_mention("salut", Some("Bob")), "@Bob salut");
        assert_eq!(avec_mention("  salut", Some("Bob")), "@Bob salut");
        assert_eq!(
            avec_mention("@Bob salut", Some("Bob")),
            "@Bob salut",
            "pas deux fois"
        );
        assert_eq!(avec_mention(" @Bob salut", Some("Bob")), " @Bob salut");
        assert_eq!(
            avec_mention("@bob salut", Some("Bob")),
            "@bob salut",
            "majuscules ignorées"
        );
        assert_eq!(
            avec_mention("@Bobby salut", Some("Bob")),
            "@Bob @Bobby salut"
        );
        assert_eq!(avec_mention("@Bob", Some("Bob")), "@Bob");
        assert_eq!(avec_mention("", Some("Bob")), "@Bob ");
    }

    #[test]
    fn statut_qui_arrete_le_lancement() {
        assert!(status_error(&LiveStatus::Missing, false).is_some());
        assert!(status_error(&LiveStatus::Missing, true).is_some());
        assert!(status_error(&LiveStatus::Offline, false).is_some());
        assert!(
            status_error(&LiveStatus::Offline, true).is_none(),
            "un live qui joue continue"
        );
        assert!(status_error(&LiveStatus::Unknown, false).is_none());
    }
}
