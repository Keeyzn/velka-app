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
        let mut v = self.live_infos(logins);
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
        let mut v = self.live_infos(logins);
        sort_infos(&mut v, self.settings.home_sort, self.home_game.as_deref());
        v
    }

    pub(in crate::app) fn live_infos(&mut self, logins: Vec<String>) -> Vec<LiveInfo> {
        let show_thumbs = self.settings.show_thumbnails;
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
