//! Accueil : les lives à montrer (chaînes suivies, favoris), leur tri et leurs jeux.
use crate::app::logique::annuler::Quoi;
use crate::app::{FollowsState, Msg, VelkaApp};
use crate::i18n::tr;
use crate::twitch::LiveStatus;
use eframe::egui;
use std::time::{Duration, Instant};

/// Âge auquel les lives populaires sont redemandés.
const POPULAIRES: Duration = Duration::from_secs(300);
/// L'icône « Actualiser » tourne au moins ce temps, et au plus.
const TOURNE_MIN: Duration = Duration::from_millis(600);
const TOURNE_MAX: Duration = Duration::from_secs(10);

#[derive(Clone)]
pub(in crate::app) struct LiveInfo {
    pub(in crate::app) login: String,
    pub(in crate::app) viewers: u64,
    pub(in crate::app) game: String,
    pub(in crate::app) title: String,
    pub(in crate::app) avatar: Option<egui::TextureId>,
    pub(in crate::app) thumb: Option<egui::TextureId>,
}

/// Trie les cards : le jeu choisi d'abord (s'il y en a un), puis spectateurs décroissants (0) ou croissants (1).
pub(in crate::app) fn sort_infos(v: &mut [LiveInfo], mode: u8, game: Option<&str>) {
    let chosen = |l: &LiveInfo| game.is_some_and(|g| l.game.eq_ignore_ascii_case(g));
    v.sort_by(|a, b| {
        (!chosen(a)).cmp(&!chosen(b)).then_with(|| {
            if mode == 1 {
                a.viewers.cmp(&b.viewers)
            } else {
                b.viewers.cmp(&a.viewers)
            }
        })
    });
}

/// Jeux en direct dans les listes, avec le nombre de chaînes : les plus représentés d'abord.
pub(in crate::app) fn games_of(lists: &[&[LiveInfo]]) -> Vec<(String, usize)> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for l in lists.iter().flat_map(|l| l.iter()) {
        if l.game.is_empty() {
            continue;
        }
        match counts
            .iter_mut()
            .find(|(g, _)| g.eq_ignore_ascii_case(&l.game))
        {
            Some((_, n)) => *n += 1,
            None => counts.push((l.game.clone(), 1)),
        }
    }
    counts.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
    });
    counts
}

impl VelkaApp {
    pub(in crate::app) fn live_followed_infos(&mut self) -> Vec<LiveInfo> {
        // Une chaîne suivie sur Twitch y reste même si elle est aussi en favori (comme dans la barre latérale).
        let logins = self.live_followed_with(self.settings.home_limit(), true);
        let mut v = self.live_infos(logins, true);
        sort_infos(&mut v, self.settings.home_sort, self.home_game.as_deref());
        v
    }

    pub(in crate::app) fn live_favorites(&mut self) -> Vec<LiveInfo> {
        let twitch = self.live_followed_with(self.settings.home_limit(), true);
        let logins: Vec<String> = self
            .settings
            .favorites
            .iter()
            .filter(|f| !twitch.contains(f))
            .cloned()
            .collect();
        let mut v = self.live_infos(logins, true);
        sort_infos(&mut v, self.settings.home_sort, self.home_game.as_deref());
        v
    }

    /// Lives populaires à montrer sur l'accueil quand aucun favori n'est en direct (réglage « Recommandations »), sans
    /// les favoris. Demandés à Twitch au premier besoin, puis toutes les 5 minutes.
    pub(in crate::app) fn live_populaires(&mut self, ctx: &egui::Context) -> Vec<LiveInfo> {
        if !self.settings.recommendations {
            return Vec::new();
        }
        self.demander_populaires(ctx);
        let logins: Vec<String> = self
            .populaires
            .as_ref()
            .map(|(_, _, v)| {
                v.iter()
                    .filter(|l| !self.settings.favorites.contains(l))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        self.live_infos(logins, true)
    }

    /// Demande les lives populaires s'ils manquent ou sont périmés.
    pub(in crate::app) fn demander_populaires(&mut self, ctx: &egui::Context) {
        // Injoignable : la sonde (`tick_injoignable`) redemande dès que Twitch répond.
        if self.settings.recommendations && !self.twitch_injoignable {
            self.lancer_populaires(ctx);
        }
    }

    pub(in crate::app) fn lancer_populaires(&mut self, ctx: &egui::Context) {
        if !self.settings.recommendations {
            return;
        }
        let code = crate::i18n::LANGUAGES
            .get(usize::from(self.settings.language))
            .map_or("en", |l| l.code);
        let langue = crate::twitch::langue_twitch(code);
        // Redemandés après 5 minutes, à un changement de langue, ou si leurs statuts ont disparu (remise à zéro).
        let perime = self.populaires.as_ref().is_none_or(|(t, l, v)| {
            t.elapsed() >= POPULAIRES
                || *l != langue
                || (!v.is_empty() && v.iter().all(|x| !self.status_cache.contains_key(x)))
        });
        if perime && !self.populaires_inflight {
            self.populaires_inflight = true;
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            crate::fils::lancer(move || {
                let v = crate::twitch::fetch_populaires(langue);
                let _ = tx.send(Msg::Populaires(langue, v));
                ctx.request_repaint();
            });
        }
    }

    /// `apercu` : demande aussi l'aperçu de chaque live (téléchargé, puis renouvelé toutes les 5 min) ; faux pour la
    /// barre latérale, qui n'affiche que des photos.
    pub(in crate::app) fn live_infos(
        &mut self,
        logins: Vec<String>,
        apercu: bool,
    ) -> Vec<LiveInfo> {
        let show_thumbs = apercu && self.settings.show_thumbnails;
        let (avatars, thumbs) = (&mut self.avatars, &mut self.thumbs);
        logins
            .iter()
            .filter_map(|l| match self.status_cache.get(l).map(|(_, s)| s) {
                Some(LiveStatus::Live {
                    viewers,
                    game,
                    title,
                    ..
                }) => Some(LiveInfo {
                    login: l.clone(),
                    viewers: *viewers,
                    game: game.clone(),
                    title: title.clone(),
                    avatar: avatars.get(l),
                    thumb: if show_thumbs { thumbs.get(l) } else { None },
                }),
                _ => None,
            })
            .collect()
    }
}

impl VelkaApp {
    /// Spectateurs d'une chaîne en direct (statut connu, sinon suggestion Twitch).
    pub(in crate::app) fn spectateurs_de(&self, login: &str) -> Option<u64> {
        match self.status_cache.get(login).map(|(_, s)| s) {
            Some(LiveStatus::Live { viewers, .. }) => Some(*viewers),
            _ => self
                .suggestions
                .iter()
                .find(|s| s.login == login)
                .and_then(|s| s.viewers),
        }
    }

    /// Abonnés d'une chaîne proposée par Twitch.
    pub(in crate::app) fn abonnes_de(&self, login: &str) -> Option<u64> {
        let s = self.suggestions.iter().find(|s| s.login == login)?;
        s.abonnes
    }

    /// Vrai si la chaîne est sûrement hors ligne : statut connu, sinon proposée par Twitch sans spectateurs.
    pub(in crate::app) fn hors_ligne(&self, login: &str) -> bool {
        match self.status_cache.get(login).map(|(_, s)| s) {
            Some(LiveStatus::Offline) => true,
            Some(LiveStatus::Live { .. }) => false,
            _ => self
                .suggestions
                .iter()
                .any(|s| s.login == login && s.viewers.is_none()),
        }
    }

    /// Lives de la barre latérale et de la colonne du lecteur : chaînes suivies sur Twitch en direct, puis favoris en
    /// direct, les plus regardés d'abord.
    pub(in crate::app) fn lives_barre(&mut self) -> Vec<LiveInfo> {
        let mut logins = self.live_followed_with(self.settings.sidebar_limit(), true);
        for f in &self.settings.favorites {
            if !logins.contains(f) {
                logins.push(f.clone());
            }
        }
        let mut v = self.live_infos(logins, false);
        v.sort_by_key(|l| std::cmp::Reverse(l.viewers));
        v
    }

    /// Propositions de la recherche, du nom le plus proche du texte au plus éloigné (`proximite`) : au plus 6 favoris et
    /// récents, et les chaînes proposées par Twitch. À égalité, les siennes d'abord, puis les plus regardées, puis les plus
    /// suivies. Le nom tapé est à la fin s'il n'y est pas déjà.
    pub(in crate::app) fn propositions(&self) -> Vec<String> {
        let texte = self.input.trim();
        let mut rows: Vec<String> = Vec::new();
        for l in self
            .settings
            .favorites
            .iter()
            .chain(self.history.items.iter())
        {
            // Une chaîne masquée n'apparaît plus tant qu'on ne tape pas son nom.
            let hidden = texte.is_empty() && self.settings.search_hidden.contains(l);
            if !rows.contains(l) && !hidden {
                rows.push(l.clone());
            }
        }
        rows.sort_by_key(|l| std::cmp::Reverse(self.spectateurs_de(l).unwrap_or(0)));
        if !texte.is_empty() {
            rows = crate::proximite::trouver(texte, rows);
        }
        rows.truncate(6);
        let siennes = rows.clone();
        for s in self.suggestions_pour(texte) {
            if !rows.contains(&s.login) {
                rows.push(s.login.clone());
            }
        }
        if !texte.is_empty() {
            rows = crate::proximite::classer(texte, rows, |l| {
                let sienne = siennes.iter().any(|s| s == l);
                std::cmp::Reverse((sienne, self.spectateurs_de(l), self.abonnes_de(l)))
            });
        }
        if let Some(t) = crate::login::normalize(&self.input) {
            if !rows.contains(&t) {
                rows.push(t);
            }
        }
        rows
    }

    /// Chaînes proposées par Twitch pour `texte` : celles de la saisie actuelle ; pendant la demande suivante, les
    /// précédentes qui ressemblent encore au texte (la liste ne se vide pas à chaque touche).
    pub(in crate::app) fn suggestions_pour<'a>(
        &'a self,
        texte: &'a str,
    ) -> impl Iterator<Item = &'a crate::twitch::Suggestion> + 'a {
        use crate::proximite::{proximite, Proximite};
        // `suggest_for` est le texte demandé : tant que la réponse n'est pas là, la liste est celle d'avant.
        let a_jour = self.suggest_for == self.suggest_want && !self.suggest_inflight;
        self.suggestions
            .iter()
            .filter(move |s| a_jour || proximite(texte, &s.login) != Proximite::Autre)
    }

    /// Vrai si la chaîne existe sûrement (proposée par Twitch, ou statut connu) : sa photo peut être affichée.
    pub(in crate::app) fn chaine_connue(&self, login: &str) -> bool {
        self.suggestions.iter().any(|s| s.login == login)
            || matches!(
                self.status_cache.get(login).map(|(_, s)| s),
                Some(LiveStatus::Live { .. } | LiveStatus::Offline)
            )
    }

    /// Chaîne choisie dans la recherche : le champ montre son nom complet et elle redevient visible.
    pub(in crate::app) fn choisir_recherche(&mut self, login: &str) {
        self.settings.search_hidden.retain(|h| h != login);
        self.input = login.to_string();
    }

    /// Retire une chaîne de l'historique ; un favori reste un favori.
    pub(in crate::app) fn retirer_de_l_historique(&mut self, login: &str) {
        self.history.remove(login);
        self.history.enregistrer();
    }

    pub(in crate::app) fn ajouter_favori(&mut self, ctx: &egui::Context, login: &str) {
        if !self.settings.favorites.iter().any(|f| f == login) {
            self.settings.favorites.push(login.to_string());
            self.settings.notify_autres.retain(|l| l != login);
            self.oublier_le_retrait(login);
            self.refresh_after_follow(ctx, login);
        }
    }

    /// Ajoute ou retire un favori ; vrai s'il est maintenant en favori.
    pub(in crate::app) fn basculer_favori(&mut self, ctx: &egui::Context, login: &str) -> bool {
        let ajoute = !self.settings.favorites.iter().any(|f| f == login);
        if ajoute {
            self.ajouter_favori(ctx, login);
            self.dire(tr("Ajouté aux favoris"));
        } else {
            self.retirer_favori(login);
        }
        ajoute
    }

    /// Les lives de l'accueil et de la barre ne sont pas encore connus (à montrer en attente, pas « Aucun live ») :
    /// chaînes suivies pas encore reçues, ou statuts des favoris pas encore lus.
    pub(in crate::app) fn lives_en_attente(&self) -> bool {
        (self.settings.show_follows
            && self.connected()
            && matches!(
                self.follows_state,
                FollowsState::Idle | FollowsState::Loading
            ))
            || (!self.settings.favorites.is_empty()
                && self
                    .settings
                    .favorites
                    .iter()
                    .all(|l| !self.status_cache.contains_key(l)))
    }

    /// Actualisation manuelle : le prochain passage redemande les statuts et les chaînes suivies, spectateurs compris.
    pub(in crate::app) fn actualiser_lives(&mut self) {
        self.actualise_a = Some(Instant::now());
        self.viewer_stamp.clear();
        if self.twitch_injoignable {
            self.sonder_twitch_maintenant();
        }
        if let Some((t, _, _)) = &mut self.populaires {
            // Périmés : redemandés, mais encore montrés en attendant.
            *t = t.checked_sub(POPULAIRES).unwrap_or(*t);
        }
        self.last_status_req = None;
        self.follows_at = None;
    }

    /// Une actualisation demandée est en cours.
    pub(in crate::app) fn actualise(&self) -> bool {
        let en_cours = self.status_inflight
            || self.populaires_inflight
            || self.follows_state == FollowsState::Loading;
        self.actualise_a
            .is_some_and(|t| t.elapsed() < TOURNE_MIN || (en_cours && t.elapsed() < TOURNE_MAX))
    }

    /// Les lives populaires ont été demandés, pas encore reçus.
    pub(in crate::app) fn populaires_en_attente(&self) -> bool {
        self.populaires.is_none() && self.populaires_inflight
    }

    /// Filtre par jeu de l'accueil (`None` : tous), retenu d'un lancement à l'autre si le réglage le demande.
    pub(in crate::app) fn choisir_jeu(&mut self, jeu: Option<String>) {
        self.home_game = jeu;
        self.retenir_jeu();
    }

    /// À appeler aussi quand « Se souvenir du jeu choisi » change.
    pub(in crate::app) fn retenir_jeu(&mut self) {
        self.settings.home_game = self
            .home_game
            .clone()
            .filter(|_| self.settings.remember_game)
            .unwrap_or_default();
    }

    /// Clic sur une carte de live : en grand, ou en PiP selon le réglage « Clic sur une carte ».
    pub(in crate::app) fn ouvrir_carte(&mut self, ctx: &egui::Context, login: String) {
        self.start_watch(ctx, login);
        if self.settings.card_click == 1 {
            self.pending_pip = true;
        }
    }

    /// Cette chaîne prévient quand elle passe en direct.
    pub(in crate::app) fn previent(&self, login: &str) -> bool {
        let s = &self.settings;
        let dans = |v: &[String]| v.iter().any(|l| l == login);
        let choisie = if dans(&s.favorites) {
            !dans(&s.notify_muets)
        } else {
            dans(&s.notify_autres)
        };
        s.notify_live && choisie
    }

    /// Cloche d'une chaîne : notification de live pour elle seulement, ou plus. Hors favoris, elle n'y est pas ajoutée.
    pub(in crate::app) fn basculer_notification(&mut self, login: &str) {
        // Notifications coupées : elles s'activent, pour cette chaîne et aucune autre.
        if !self.settings.notify_live {
            self.settings.notify_live = true;
            let autres = self.settings.favorites.iter().filter(|l| *l != login);
            self.settings.notify_muets = autres.cloned().collect();
            self.settings.notify_autres.clear();
            if !self.settings.favorites.iter().any(|l| l == login) {
                self.settings.notify_autres.push(login.to_string());
            }
            return;
        }
        let liste = if self.settings.favorites.iter().any(|l| l == login) {
            &mut self.settings.notify_muets
        } else {
            &mut self.settings.notify_autres
        };
        if let Some(i) = liste.iter().position(|l| l == login) {
            liste.remove(i);
        } else {
            liste.push(login.to_string());
        }
    }

    pub(in crate::app) fn retirer_favori(&mut self, login: &str) {
        let Some(rang) = self.settings.favorites.iter().position(|f| f == login) else {
            return;
        };
        let muet = self.settings.notify_muets.iter().any(|f| f == login);
        self.settings.favorites.remove(rang);
        self.settings.notify_muets.retain(|f| f != login);
        let quoi = Quoi::Favori {
            login: login.to_owned(),
            muet,
        };
        let t = tr("{nom} retiré des favoris").replace("{nom}", login);
        self.dire_retire(&t, quoi, rang);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(login: &str, viewers: u64, game: &str) -> LiveInfo {
        LiveInfo {
            login: login.into(),
            viewers,
            game: game.into(),
            title: String::new(),
            avatar: None,
            thumb: None,
        }
    }

    #[test]
    fn tri_des_lives() {
        let mut v = vec![
            info("a", 10, "Valorant"),
            info("b", 500, "GTA"),
            info("c", 50, "GTA"),
            info("d", 5, "Apex"),
        ];
        let names = |v: &[LiveInfo]| {
            v.iter()
                .map(|l| l.login.clone())
                .collect::<Vec<_>>()
                .join("")
        };
        sort_infos(&mut v, 0, None);
        assert_eq!(names(&v), "bcad");
        sort_infos(&mut v, 1, None);
        assert_eq!(names(&v), "dacb");
        // Le jeu choisi passe devant, puis l'ordre des spectateurs s'applique dans chaque groupe.
        sort_infos(&mut v, 0, Some("valorant"));
        assert_eq!(names(&v), "abcd");
        sort_infos(&mut v, 1, Some("GTA"));
        assert_eq!(names(&v), "cbda");
    }

    #[test]
    fn jeux_en_direct() {
        let a = vec![
            info("a", 1, "GTA"),
            info("b", 2, "Valorant"),
            info("x", 3, ""),
        ];
        let b = vec![info("c", 1, "gta"), info("d", 1, "Apex")];
        let g = games_of(&[&a, &b]);
        assert_eq!(
            g,
            vec![
                ("GTA".to_string(), 2),
                ("Apex".to_string(), 1),
                ("Valorant".to_string(), 1)
            ]
        );
    }
}
