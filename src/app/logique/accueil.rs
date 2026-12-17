//! Accueil : les lives à montrer (chaînes suivies, favoris), leur tri et leurs jeux.
use crate::app::VelkaApp;
use crate::twitch::LiveStatus;
use eframe::egui;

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

    /// Propositions de la recherche, au plus 6 + suggestions : favoris et récents qui correspondent (en direct
    /// d'abord), puis les chaînes proposées par Twitch, puis le nom tapé s'il est valide.
    pub(in crate::app) fn propositions(&self) -> Vec<String> {
        let needle = self
            .input
            .trim()
            .trim_start_matches(['@', '#'])
            .to_lowercase();
        let mut rows: Vec<String> = Vec::new();
        for l in self
            .settings
            .favorites
            .iter()
            .chain(self.history.items.iter())
        {
            // Une chaîne masquée n'apparaît plus tant qu'on ne tape pas son nom.
            let hidden = needle.is_empty() && self.settings.search_hidden.contains(l);
            if !rows.contains(l) && !hidden && (needle.is_empty() || l.contains(&needle)) {
                rows.push(l.clone());
            }
        }
        rows.sort_by_key(|l| std::cmp::Reverse(self.spectateurs_de(l).unwrap_or(0)));
        rows.truncate(6);
        for s in self.suggestions_pour(&needle).take(6) {
            if !rows.contains(&s.login) {
                rows.push(s.login.clone());
            }
        }
        if let Some(t) = crate::login::normalize(&self.input) {
            if !rows.contains(&t) {
                rows.push(t);
            }
        }
        rows
    }

    /// Chaînes proposées par Twitch pour `needle` : celles de la saisie actuelle ; pendant la demande suivante, les
    /// précédentes qui contiennent encore le texte (la liste ne se vide pas à chaque touche).
    pub(in crate::app) fn suggestions_pour<'a>(
        &'a self,
        needle: &'a str,
    ) -> impl Iterator<Item = &'a crate::twitch::Suggestion> + 'a {
        let a_jour = self.suggest_for == self.suggest_want;
        self.suggestions
            .iter()
            .filter(move |s| a_jour || s.login.contains(needle))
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

    /// Retire une chaîne de l'historique (un favori est seulement masqué de la recherche).
    pub(in crate::app) fn retirer_de_l_historique(&mut self, login: &str) {
        if self.settings.favorites.iter().any(|f| f == login)
            && !self.settings.search_hidden.iter().any(|h| h == login)
        {
            self.settings.search_hidden.push(login.to_string());
        }
        self.history.remove(login);
        if let Err(e) = self.history.save() {
            crate::logging::log(&format!("Historique non enregistré : {e}"));
        }
    }

    pub(in crate::app) fn ajouter_favori(&mut self, ctx: &egui::Context, login: &str) {
        if !self.settings.favorites.iter().any(|f| f == login) {
            self.settings.favorites.push(login.to_string());
            self.refresh_after_follow(ctx, login);
        }
    }

    pub(in crate::app) fn retirer_favori(&mut self, login: &str) {
        self.settings.favorites.retain(|f| f != login);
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
