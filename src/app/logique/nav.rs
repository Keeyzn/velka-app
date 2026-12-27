//! Navigation entre les pages (Précédent/Suivant) et curseur « main ».
use crate::app::*;

fn id_fleche() -> egui::Id {
    egui::Id::unique("garder_la_fleche")
}

/// Quelque chose se déplace à cette image : le curseur reste la flèche normale, sans main ni croix.
pub(in crate::app) fn garder_la_fleche(ctx: &egui::Context) {
    let passe = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(id_fleche(), passe));
}

fn fleche_gardee(ctx: &egui::Context) -> bool {
    let passe = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp(id_fleche())) == Some(passe)
}

impl VelkaApp {
    pub(in crate::app) fn nav_point(&self) -> Option<NavPoint> {
        match self.view {
            // Posés sur une page : ce n'est pas une étape.
            View::FirstRun | View::Settings => None,
            View::Home => Some(NavPoint::Home),
            View::Multi if self.multi_choix || self.multi_nombre() == 0 => {
                Some(NavPoint::MultiChoix)
            }
            View::Multi => Some(NavPoint::Multi),
            View::Vod => Some(NavPoint::Vod(self.vod_visite.clone())),
            View::Parcourir => {
                let ouverte = self.parcourir.categorie.clone();
                let ouverte = ouverte.map(|c| (c, self.parcourir.ouverture));
                Some(NavPoint::Parcourir(ouverte))
            }
            View::Planning => Some(NavPoint::Planning),
            View::Watch => self.watch.as_ref().map(|w| match &w.vod {
                Some(v) => NavPoint::VodLecture(v.id.clone()),
                None => NavPoint::Watch(w.login.clone()),
            }),
        }
    }

    /// VOD arrêtée : elle ne se rouvre pas par l'historique, ses étapes sont retirées (sans laisser deux fois la
    /// même page d'affilée), et la page actuelle devient « VOD » si c'était elle.
    pub(in crate::app) fn oublier_vod_lecture(&mut self) {
        let page = NavPoint::Vod(self.vod_visite.clone());
        self.oublier_pages(|p| matches!(p, NavPoint::VodLecture(_)), page);
    }

    /// Des pages qui n'existent plus sortent de l'historique ; si on y est, on est maintenant sur `a_la_place`.
    fn oublier_pages(&mut self, finie: fn(&NavPoint) -> bool, a_la_place: NavPoint) {
        if finie(&self.nav_cur) {
            self.nav_cur = a_la_place;
        }
        for pile in [&mut self.nav_back, &mut self.nav_fwd] {
            pile.retain(|p| !finie(p));
            pile.dedup();
            if pile.last() == Some(&self.nav_cur) {
                pile.pop();
            }
        }
    }

    /// La dernière page de l'historique (`arriere`), ou la suivante. Une étape qui ramènerait là où on est déjà (VOD arrêtée, chaîne qui
    /// n'existe plus…) est sautée : un pas change toujours de page. Faux s'il n'y en a plus.
    pub(in crate::app) fn nav_pas(&mut self, ctx: &egui::Context, arriere: bool) -> bool {
        loop {
            let pile = if arriere {
                &mut self.nav_back
            } else {
                &mut self.nav_fwd
            };
            let Some(cible) = pile.pop() else {
                return false;
            };
            if self.nav_vers(ctx, cible, arriere) {
                return true;
            }
        }
    }

    /// Va à `cible`, et note la page quittée de l'autre côté de l'historique. La page actuelle est celle où on est vraiment arrivé : la
    /// noter d'après `cible` faisait revenir sans fin au même endroit. Faux si on n'a pas bougé.
    pub(in crate::app) fn nav_vers(
        &mut self,
        ctx: &egui::Context,
        cible: NavPoint,
        arriere: bool,
    ) -> bool {
        let depart = self.nav_point();
        self.nav_goto(ctx, cible);
        let Some(ici) = self.nav_point() else {
            return true;
        };
        self.nav_cur = ici;
        if depart.as_ref() == Some(&self.nav_cur) {
            return false;
        }
        // Une VOD arrêtée en partant ne se rouvre pas.
        let encore = |p: &NavPoint| match p {
            NavPoint::VodLecture(id) => self.vod_ouverte() == Some(id.as_str()),
            _ => true,
        };
        if let Some(depart) = depart.filter(encore) {
            let pile = if arriere {
                &mut self.nav_fwd
            } else {
                &mut self.nav_back
            };
            pile.push(depart);
        }
        true
    }

    /// VOD ou clip ouvert dans le lecteur, en grand ou en mini-lecteur.
    pub(in crate::app) fn vod_ouverte(&self) -> Option<&str> {
        let v = self.watch.as_ref()?.vod.as_ref()?;
        Some(v.id.as_str())
    }

    fn nav_goto(&mut self, ctx: &egui::Context, target: NavPoint) {
        self.nav_cur = target.clone();
        let target_choix = target == NavPoint::MultiChoix;
        let view = match target {
            NavPoint::Home => View::Home,
            NavPoint::Multi | NavPoint::MultiChoix => {
                self.multi_choix = target_choix;
                View::Multi
            }
            NavPoint::Vod(visite) => {
                match visite {
                    Some(l) => self.visiter_les_vod(l),
                    None => self.quitter_la_visite(),
                }
                View::Vod
            }
            NavPoint::Parcourir(ouverte) => {
                // Le numéro rend aussi la hauteur où on l'a laissée.
                if let Some((_, n)) = &ouverte {
                    self.parcourir.ouverture = *n;
                }
                self.parcourir.categorie = ouverte.map(|(c, _)| c);
                View::Parcourir
            }
            NavPoint::Planning => View::Planning,
            NavPoint::Watch(login) => return self.start_watch(ctx, login),
            // Suivant depuis la page VOD : la VOD réduite reprend en grand, comme un clic sur sa carte.
            NavPoint::VodLecture(id) => {
                if self.vod_ouverte() == Some(id.as_str()) {
                    if self.view != View::Watch {
                        self.restore_watch(ctx);
                    }
                    return;
                }
                self.nav_cur = NavPoint::Vod(self.vod_visite.clone());
                View::Vod
            }
        };
        if self.view == View::Watch && self.watch.is_some() {
            self.minimize_watch(ctx, view);
        } else {
            self.view = view;
        }
    }

    /// Enregistre chaque changement de page, et réagit aux boutons Précédent / Suivant de la souris
    /// (ou Alt + flèche gauche / droite), comme dans un navigateur.
    pub(in crate::app) fn tick_nav(&mut self, ctx: &egui::Context) {
        // Dernière page hors du lecteur : arrêter le live y revient (`page_retour`).
        if matches!(
            self.view,
            View::Home | View::Multi | View::Vod | View::Parcourir | View::Planning
        ) {
            self.prev_view = self.view;
        }
        // Plus aucun live : il ne reste que la page où on les choisit.
        if self.multi_nombre() == 0 {
            self.oublier_pages(|p| *p == NavPoint::Multi, NavPoint::MultiChoix);
        }
        if let Some(now) = self.nav_point() {
            if now != self.nav_cur {
                let old = std::mem::replace(&mut self.nav_cur, now);
                self.nav_back.push(old);
                if self.nav_back.len() > NAV_MAX {
                    self.nav_back.remove(0);
                }
                self.nav_fwd.clear();
            }
        }
        if self.view == View::FirstRun {
            return;
        }
        let (back, forward) = if !self.settings.mouse_nav {
            (false, false)
        } else {
            ctx.input(|i| {
                let alt = i.modifiers.alt;
                (
                    i.pointer.button_pressed(egui::PointerButton::Extra1)
                        || (alt && i.key_pressed(egui::Key::ArrowLeft)),
                    i.pointer.button_pressed(egui::PointerButton::Extra2)
                        || (alt && i.key_pressed(egui::Key::ArrowRight)),
                )
            })
        };
        let agrandi = self.fullscreen || self.pip;
        if back && !self.sortir_du_plein(ctx) {
            self.go_back(ctx);
        } else if forward && !agrandi && self.view != View::Settings {
            self.nav_pas(ctx, false);
        }
    }

    /// Retour et Échap sortent d'abord du plein écran ou du PiP. Faux si on n'y est pas.
    pub(in crate::app) fn sortir_du_plein(&mut self, ctx: &egui::Context) -> bool {
        if self.fullscreen {
            self.multi_solo = None;
            self.set_fullscreen(ctx, false);
        } else if self.pip {
            self.exit_pip(ctx);
        } else {
            return false;
        }
        true
    }

    /// Change de page. Un live en cours continue dans le mini-lecteur (ou s'arrête, selon le réglage) ; les Réglages
    /// s'ouvrent par-dessus la page (`overlay_base`).
    pub(in crate::app) fn aller(&mut self, ctx: &egui::Context, page: View) {
        match page {
            View::Multi => self.multi_choix = false,
            // Le menu ramène à la chaîne qu'on y avait choisie.
            View::Vod => self.quitter_la_visite(),
            _ => {}
        }
        if self.view == View::Watch && page != View::Settings {
            self.minimize_watch(ctx, page);
        } else {
            self.view = page;
        }
    }

    /// Page affichée (sous les Réglages, celle d'où on vient).
    pub(in crate::app) fn page_active(&self) -> View {
        match self.view {
            // Le live s'est arrêté pendant qu'ils étaient ouverts (minuteur de veille).
            View::Settings if self.overlay_base == View::Watch && self.watch.is_none() => {
                self.prev_view
            }
            View::Settings => self.overlay_base,
            page => page,
        }
    }

    /// Le mini-lecteur est à montrer : un live est ouvert mais on est sur une autre page. Il continue sous les Réglages.
    pub(in crate::app) fn mini_visible(&self) -> bool {
        self.watch.is_some()
            && matches!(
                self.page_active(),
                View::Home | View::Multi | View::Vod | View::Parcourir | View::Planning
            )
    }

    /// Quitte la page du lecteur sans arrêter le live. Un live interrompu, ou le mini-lecteur désactivé : il s'arrête.
    pub(in crate::app) fn minimize_watch(&mut self, ctx: &egui::Context, to: View) {
        let Some(w) = &self.watch else {
            return;
        };
        if matches!(w.state, WatchState::Error(_)) || !self.settings.mini_player {
            self.stop_watch(ctx);
        } else {
            self.leave_immersive(ctx);
        }
        self.view = to;
    }

    /// Rouvre en grand le live du mini-lecteur.
    pub(in crate::app) fn restore_watch(&mut self, _ctx: &egui::Context) {
        if self.watch.is_some() {
            self.controls_seen = Instant::now();
            self.view = View::Watch;
        }
    }

    /// Le multistream joue pendant qu'on est sur une autre page, ou il est mis de côté et sera relancé au retour.
    pub(in crate::app) fn multi_en_fond(&self) -> bool {
        self.multi_nombre() > 0 && !self.lives_du_multi_affiches()
    }

    /// La page Multistream est ouverte, sur ses lives et non sur leur choix.
    pub(in crate::app) fn lives_du_multi_affiches(&self) -> bool {
        self.page_active() == View::Multi && !self.multi_choix
    }

    /// Nombre de lives du multistream, en cours ou mis de côté.
    pub(in crate::app) fn multi_nombre(&self) -> usize {
        if self.multi.is_empty() {
            self.multi_saved.len()
        } else {
            self.multi.len()
        }
    }

    /// Main pointée sur tout élément cliquable (sauf la vidéo elle-même et les champs de saisie,
    /// qui gardent leur curseur).
    pub(in crate::app) fn update_cursor(&self, ctx: &egui::Context) {
        if !self.settings.hand_cursor || fleche_gardee(ctx) {
            return;
        }
        if ctx.output(|o| o.cursor_icon) != egui::CursorIcon::Default {
            return;
        }
        let video = self.last_video_rect.shrink(2.0);
        let hovered = ctx.interaction_snapshot(|s| s.hovered.clone());
        let clickable = ctx.viewport(|vp| {
            hovered.iter().any(|id| {
                vp.this_pass.widgets.get(*id).is_some_and(|w| {
                    w.sense.senses_click()
                        && !(self.view == View::Watch
                            && video.is_positive()
                            && w.rect.contains_rect(video))
                })
            })
        });
        if clickable {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
}

impl VelkaApp {
    /// « Dernières VOD » de l'écran « Hors ligne » : le live s'arrête et la page VOD s'ouvre sur cette chaîne, même
    /// hors des favoris. Retour ramène d'où on vient.
    pub(in crate::app) fn voir_vod_de(&mut self, ctx: &egui::Context, login: &str) {
        self.stop_watch(ctx);
        self.visiter_les_vod(login.to_string());
        self.vod_clips = false;
        self.view = View::Vod;
    }

    fn visiter_les_vod(&mut self, login: String) {
        let avant = (self.vod_chaine.take(), self.vod_clips);
        self.vod_avant.get_or_insert(avant);
        self.vod_chaine = Some(login.clone());
        self.vod_visite = Some(login);
    }

    fn quitter_la_visite(&mut self) {
        self.vod_visite = None;
        if let Some((chaine, clips)) = self.vod_avant.take() {
            self.vod_chaine = chaine;
            self.vod_clips = clips;
        }
    }

    /// Autre chaîne choisie sur la page « VOD » : on reste sur la même page, ce n'est pas une étape de plus.
    pub(in crate::app) fn choisir_chaine_vod(&mut self, login: String) {
        if self.vod_visite.is_some() {
            self.vod_visite = Some(login.clone());
            self.nav_cur = NavPoint::Vod(self.vod_visite.clone());
        }
        self.vod_chaine = Some(login);
    }
}
