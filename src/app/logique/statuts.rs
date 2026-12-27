//! Statuts des chaînes (en direct, spectateurs), suggestions de recherche et notifications.
use crate::app::*;

/// Intervalle minimal quand la fenêtre est réduite ou qu'une autre application est au premier plan.
const BACKGROUND_INTERVAL: Duration = Duration::from_secs(120);
/// Intervalle minimal quand l'application est au premier plan mais sans action depuis `IDLE_AFTER`.
const IDLE_INTERVAL: Duration = Duration::from_secs(60);
const IDLE_AFTER: Duration = Duration::from_secs(180);

/// Attente avant la première actualisation des statuts. Ouverture par l'utilisateur : aucune (l'accueil se remplit
/// dès la réponse ; mesuré le 18/12/2026 : 3,5 s en médiane avant, de 1,2 à 4,9 s selon le tirage). Relance
/// automatique (`--wait-pid` : mise à jour, redémarrage), seul cas où beaucoup de clients peuvent repartir en même
/// temps : 0 à 4 s au hasard, pour qu'ils ne tapent pas Twitch ensemble.
pub(in crate::app) fn first_status_delay(relaunched: bool) -> Duration {
    if relaunched {
        crate::net::random_delay(Duration::from_secs(4))
    } else {
        Duration::ZERO
    }
}

/// Intervalle effectif d'actualisation : le réglage choisi quand on utilise l'application, au moins
/// 60 s au repos, au moins 120 s en arrière-plan ou fenêtre réduite. `None` (actualisation manuelle) reste `None`.
pub(in crate::app) fn effective_interval(
    base: Option<Duration>,
    focused: bool,
    minimized: bool,
    idle: Duration,
) -> Option<Duration> {
    let base = base?;
    Some(if minimized || !focused {
        base.max(BACKGROUND_INTERVAL)
    } else if idle >= IDLE_AFTER {
        base.max(IDLE_INTERVAL)
    } else {
        base
    })
}

/// Demander les statuts maintenant ? `saisie` : un nom tapé attend le sien. En plein recul (`permis` faux), Twitch n'est pas interrogé et la
/// réponse, vide, revient aussitôt : redemander pour la saisie tournait sans fin, à chaque image.
fn a_demander(periodique: bool, saisie: bool, permis: bool) -> bool {
    periodique || (saisie && permis)
}

/// La chaîne était hors ligne, et la voilà en direct. Entre les deux, une réponse manquante (coupure, réveil du PC) ne compte pas.
fn passe_en_direct(hors_ligne: &mut HashSet<String>, login: &str, st: &LiveStatus) -> bool {
    match st {
        LiveStatus::Offline => {
            hors_ligne.insert(login.to_owned());
            false
        }
        LiveStatus::Live { .. } => hors_ligne.remove(login),
        LiveStatus::Unknown | LiveStatus::Missing => false,
    }
}

impl VelkaApp {
    /// Intervalle d'actualisation pour l'état actuel de la fenêtre.
    pub(in crate::app) fn poll_interval(&self, ctx: &egui::Context) -> Option<Duration> {
        let (focused, minimized) = ctx.input(|i| {
            (
                i.viewport().focused.unwrap_or(true),
                i.viewport().minimized.unwrap_or(false),
            )
        });
        // Pendant un live, au moins une minute : le lecteur passe avant.
        let lecteur = self.view == View::Watch;
        effective_interval(
            self.settings.refresh_interval(),
            focused,
            minimized,
            self.last_activity.elapsed(),
        )
        .map(|iv| if lecteur { iv.max(IDLE_INTERVAL) } else { iv })
    }

    /// Validation du jeton Twitch au plus une fois par heure, quelle que soit la vue (exigence Twitch).
    pub(in crate::app) fn tick_identity(&mut self) {
        if !self.connected()
            || !self.token_usable()
            || self
                .identity_at
                .is_some_and(|t| t.elapsed() < Duration::from_secs(3600))
        {
            return;
        }
        self.identity_at = Some(Instant::now());
        let token = self.settings.oauth_token.clone();
        if !crate::auth::identity_due(&token) {
            return;
        }
        crate::fils::lancer(move || {
            if crate::auth::cached_identity(&token).is_none() {
                crate::logging::log("Compte Twitch : validation horaire du jeton impossible");
            }
        });
    }

    /// Enregistre un statut. L'apparition ou la fin d'un direct est prise en compte tout de suite ;
    /// le nombre de spectateurs d'un live déjà affiché n'est renouvelé qu'une fois par minute.
    pub(in crate::app) fn set_status(&mut self, login: String, mut st: LiveStatus) {
        let now = Instant::now();
        // Une chaîne choisie (`previent`) qui passe de « hors ligne » à « en direct » : notification (jamais au premier relevé).
        if passe_en_direct(&mut self.vues_hors_ligne, &login, &st)
            && self.previent(&login)
            && self.watching_login() != Some(login.as_str())
            && !self
                .multi
                .iter()
                .any(|s| s.login == login && s.erreur().is_none())
        {
            if let LiveStatus::Live { game, title, .. } = &st {
                let head = format!("{} {}", login, crate::i18n::tr("est en direct"));
                let body = match (game.is_empty(), title.is_empty()) {
                    (false, false) => format!("{game} · {title}"),
                    (false, true) => game.clone(),
                    (true, false) => title.clone(),
                    (true, true) => String::new(),
                };
                crate::procs::notify(&head, &body, &login);
            }
        }
        if let LiveStatus::Live { viewers, .. } = &mut st {
            let old = match self.status_cache.get(&login) {
                Some((_, LiveStatus::Live { viewers: v, .. })) => Some(*v),
                _ => None,
            };
            match (old, self.viewer_stamp.get(&login)) {
                (Some(v), Some(t)) if t.elapsed() < VIEWERS_REFRESH => *viewers = v,
                _ => {
                    self.viewer_stamp.insert(login.clone(), now);
                }
            }
        }
        // Live ouvert pendant une coupure : ses informations arrivent maintenant.
        if let Some(w) = self.watch.as_mut().filter(|w| w.login == login) {
            let inconnu = matches!(w.status, None | Some(LiveStatus::Unknown));
            if inconnu && w.vod.is_none() && matches!(st, LiveStatus::Live { .. }) {
                w.status = Some(st.clone());
            }
        }
        self.status_cache.insert(login, (now, st));
    }

    /// Chaîne ouverte dans le lecteur (en grand ou en mini-lecteur).
    pub(in crate::app) fn watching_login(&self) -> Option<&str> {
        self.watch.as_ref().map(|w| w.login.as_str())
    }

    /// Notifications actives et actualisation manuelle : relevé des chaînes qui préviennent, une fois par minute, accueil compris. Sinon
    /// `tick_status` les relève déjà ; ce relevé-ci passait avant lui et les chaînes récentes n'étaient plus jamais actualisées.
    pub(in crate::app) fn tick_notify_poll(&mut self, ctx: &egui::Context) {
        const CHAQUE: Duration = Duration::from_secs(60);
        if !self.settings.notify_live
            || self.settings.refresh_interval().is_some()
            || self.status_inflight
        {
            return;
        }
        if self.last_status_req.is_none_or(|t| t.elapsed() >= CHAQUE) {
            let s = &self.settings;
            let chaines = s.favorites.iter().chain(&s.notify_autres);
            let chaines = chaines.cloned().collect();
            self.request_statuses(ctx, chaines);
        }
    }

    /// Twitch injoignable : on regarde souvent s'il répond de nouveau, sans attendre la fin du recul des requêtes.
    pub(in crate::app) fn tick_injoignable(&mut self, ctx: &egui::Context) {
        const PAS: Duration = Duration::from_secs(5);
        let (prochaine, en_cours) = self.sonde_twitch;
        if !self.twitch_injoignable {
            self.sonde_twitch.0 = None;
            return;
        }
        if en_cours {
            return;
        }
        let maintenant = Instant::now();
        let prochaine = *self
            .sonde_twitch
            .0
            .insert(prochaine.unwrap_or(maintenant + PAS));
        if maintenant < prochaine {
            ctx.request_repaint_after(prochaine - maintenant);
            return;
        }
        self.sonde_twitch = (Some(maintenant + PAS), true);
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || {
            let _ = tx.send(Msg::TwitchRevenu(crate::net::internet_up()));
            ctx.request_repaint();
        });
    }

    /// « Réessayer » : la sonde part tout de suite.
    pub(in crate::app) fn sonder_twitch_maintenant(&mut self) {
        self.sonde_twitch.0 = Some(Instant::now());
    }

    /// Tout ce qui a échoué pendant la coupure est redemandé.
    pub(in crate::app) fn redemander_a_twitch(&mut self, ctx: &egui::Context) {
        crate::net::reprendre(crate::net::Service::Gql);
        self.last_status_req = None;
        self.follows_at = None;
        self.avatars.redemander(Duration::ZERO);
        if self.planning_echec {
            self.planning_at = None;
        }
        if matches!(self.parcourir.categories, Some((_, None))) {
            self.parcourir.categories = None;
        }
        self.parcourir.lives.retain(|_, (_, l)| l.is_some());
        for (cle, liste) in &self.vods {
            if matches!(liste, Some(None)) {
                self.vods_at.remove(cle);
            }
        }
        self.lancer_populaires(ctx);
    }

    /// Demande les chaînes qui commencent comme la saisie, `SUGGEST_DEBOUNCE` après la dernière touche.
    pub(in crate::app) fn tick_suggest(&mut self, ctx: &egui::Context) {
        let source = if self.startup_editing {
            &self.startup_draft
        } else {
            &self.input
        };
        let fragment = twitch::suggest_fragment(source).unwrap_or_default();
        let now = Instant::now();
        if fragment != self.suggest_want {
            self.suggest_want = fragment.clone();
            self.suggest_want_at = now;
        }
        if fragment.is_empty() {
            self.suggestions.clear();
            self.suggest_for.clear();
            return;
        }
        if fragment == self.suggest_for || self.suggest_inflight {
            return;
        }
        let wait = SUGGEST_DEBOUNCE.saturating_sub(now.duration_since(self.suggest_want_at));
        if !wait.is_zero() {
            ctx.request_repaint_after(wait);
            return;
        }
        self.suggest_for = fragment.clone();
        self.suggest_inflight = true;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || {
            let envoyer = |liste, finie| {
                let _ = tx.send(Msg::Suggest(fragment.clone(), liste, finie));
                ctx.request_repaint();
            };
            let liste = twitch::fetch_suggestions(&fragment, |l| envoyer(l, false));
            envoyer(liste, true);
        });
    }

    pub(in crate::app) fn request_statuses(&mut self, ctx: &egui::Context, logins: Vec<String>) {
        if self.status_inflight || logins.is_empty() {
            return;
        }
        self.status_inflight = true;
        self.last_status_req = Some(Instant::now());
        self.poll_jitter = self
            .settings
            .refresh_interval()
            .map_or(Duration::ZERO, |iv| crate::net::random_delay(iv / 10));
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || {
            let _ = tx.send(Msg::Statuses(twitch::fetch_status(&logins)));
            ctx.request_repaint();
        });
    }

    /// Une chaîne vient d'être suivie : son statut est demandé tout de suite (sans décaler l'actualisation périodique).
    pub(in crate::app) fn refresh_after_follow(&mut self, ctx: &egui::Context, login: &str) {
        if self.status_inflight {
            // Une requête est en cours : la suivante (immédiate) redemandera tout, y compris cette chaîne.
            self.last_status_req = None;
            return;
        }
        let previous = self.last_status_req;
        self.request_statuses(ctx, vec![login.to_string()]);
        self.last_status_req = previous;
    }

    /// Vérification différée de la saisie, cache de 25 s, rafraîchissement toutes les 60 s.
    pub(in crate::app) fn tick_status(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if self.input != self.last_input {
            self.last_input = self.input.clone();
            self.input_changed = now;
        }
        let typed = crate::login::normalize(&self.input);
        let mut wanted: Vec<String> = Vec::new();
        for l in self
            .settings
            .favorites
            .iter()
            .chain(&self.settings.notify_autres)
            .chain(self.history.items.iter())
        {
            if !wanted.contains(l) {
                wanted.push(l.clone());
            }
        }
        if let Some(t) = &typed {
            if !wanted.contains(t) {
                wanted.push(t.clone());
            }
        }
        // Live ouvert dont on ne sait encore rien.
        let sans_infos =
            |w: &&Watch| w.vod.is_none() && matches!(w.status, None | Some(LiveStatus::Unknown));
        if let Some(w) = self.watch.as_ref().filter(sans_infos) {
            if !wanted.contains(&w.login) {
                wanted.push(w.login.clone());
            }
        }
        // Lives proposés par la recherche : leur titre et leur jeu.
        let mut proposes = false;
        for s in self.suggestions.iter().filter(|s| s.viewers.is_some()) {
            if !self.status_cache.contains_key(&s.login) && !wanted.contains(&s.login) {
                wanted.push(s.login.clone());
                proposes = true;
            }
        }
        let since_input = now.duration_since(self.input_changed);
        let debounced = since_input >= DEBOUNCE;
        let typed_stale = typed
            .as_ref()
            .map(|t| {
                self.status_cache
                    .get(t)
                    .map(|(at, _)| at.elapsed() > CACHE_TTL)
                    .unwrap_or(true)
            })
            .unwrap_or(false)
            || proposes;
        let since_req = self.last_status_req.map(|t| now.duration_since(t));
        let interval = self.poll_interval(ctx).map(|iv| iv + self.poll_jitter);
        let started = now >= self.status_start;
        let periodic = match interval {
            Some(iv) => since_req.map(|d| d >= iv).unwrap_or(started),
            None => since_req.is_none() && started, // actualisation manuelle : seulement la première fois
        };
        if !started && since_req.is_none() {
            ctx.request_repaint_after(self.status_start - now);
        }

        let permis = crate::net::allowed(crate::net::Service::Gql);
        if a_demander(periodic, typed_stale && debounced, permis) && !self.status_inflight {
            self.request_statuses(ctx, wanted);
        } else if typed_stale && !debounced {
            ctx.request_repaint_after(DEBOUNCE - since_input);
        } else if typed_stale && !permis {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        if let (Some(d), Some(iv)) = (since_req, interval) {
            ctx.request_repaint_after(iv.saturating_sub(d).max(Duration::from_millis(200)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S20: Option<Duration> = Some(Duration::from_secs(20));

    #[test]
    fn premiere_actualisation_sans_attente_a_l_ouverture() {
        assert_eq!(first_status_delay(false), Duration::ZERO);
        for _ in 0..50 {
            assert!(first_status_delay(true) <= Duration::from_secs(4));
        }
    }

    #[test]
    fn pas_de_demande_en_boucle_pendant_un_recul() {
        assert!(!a_demander(false, true, false));
        assert!(a_demander(false, true, true));
        assert!(
            a_demander(true, false, false),
            "la périodique suit son rythme"
        );
        assert!(!a_demander(false, false, true));
    }

    #[test]
    fn previent_malgre_une_coupure() {
        let mut vues = HashSet::new();
        let live = LiveStatus::Live {
            viewers: 1,
            game: String::new(),
            title: String::new(),
            started_at: None,
        };
        let mut va = |st: &LiveStatus| passe_en_direct(&mut vues, "a", st);
        assert!(!va(&live), "déjà en direct au premier relevé");
        assert!(!va(&LiveStatus::Offline));
        assert!(!va(&LiveStatus::Unknown), "coupure");
        assert!(va(&live));
        assert!(!va(&LiveStatus::Unknown));
        assert!(!va(&live), "une seule fois");
    }

    #[test]
    fn intervalle_adaptatif() {
        let actif = Duration::from_secs(5);
        let repos = Duration::from_secs(600);
        assert_eq!(
            effective_interval(S20, true, false, actif),
            S20,
            "réglage respecté pendant l'utilisation"
        );
        assert_eq!(
            effective_interval(S20, true, false, repos),
            Some(IDLE_INTERVAL)
        );
        assert_eq!(
            effective_interval(S20, false, false, actif),
            Some(BACKGROUND_INTERVAL),
            "autre fenêtre devant"
        );
        assert_eq!(
            effective_interval(S20, true, true, actif),
            Some(BACKGROUND_INTERVAL),
            "fenêtre réduite"
        );
        let m5 = Some(Duration::from_secs(300));
        assert_eq!(
            effective_interval(m5, false, true, repos),
            m5,
            "un intervalle plus long n'est jamais raccourci"
        );
        assert_eq!(effective_interval(None, true, false, actif), None, "manuel");
    }

    /// Requêtes par minute vers Twitch d'un client resté sur l'accueil (cas mesuré : 15 favoris =
    /// 2 requêtes GraphQL, 1 requête Helix pour les suivis, réglage 20 s). Avant : validation du jeton à chaque
    /// actualisation, 20 s fixes = 12 req/min (mesuré). Après : validation horaire, 60 s au repos, 120 s en arrière-plan.
    #[test]
    fn volume_au_repos_sur_l_accueil() {
        let per_min = |iv: Duration, validate_each: bool| {
            let per_cycle = 3.0 + if validate_each { 1.0 } else { 0.0 };
            60.0 / iv.as_secs_f64() * per_cycle + if validate_each { 0.0 } else { 1.0 / 60.0 }
        };
        assert_eq!(
            per_min(Duration::from_secs(20), true),
            12.0,
            "avant (mesure)"
        );
        let repos = effective_interval(S20, true, false, Duration::from_secs(600)).unwrap();
        let fond = effective_interval(S20, false, false, Duration::ZERO).unwrap();
        let actif = effective_interval(S20, true, false, Duration::ZERO).unwrap();
        assert!(
            per_min(repos, false) < 3.1,
            "au repos : {}",
            per_min(repos, false)
        );
        assert!(
            per_min(fond, false) < 1.6,
            "en arrière-plan : {}",
            per_min(fond, false)
        );
        assert!(
            per_min(actif, false) < 9.1,
            "en utilisation : {}",
            per_min(actif, false)
        );
    }
}
