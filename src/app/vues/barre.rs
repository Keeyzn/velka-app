//! Barre latérale (accueil, multi-stream, réglages) et fine colonne (lecteur, ou barre réduite) du style « Pilule ».
use crate::app::{VelkaApp, View};
use crate::ui::composants as c;
use crate::ui::icones::Icone;
use crate::ui::style::{self, Graisse};
use eframe::egui::{self, pos2, vec2, CornerRadius, Rect, Sense, Stroke};

/// Largeur de la colonne fine.
pub(in crate::app) const LARGEUR_COLONNE: f32 = 64.0;

/// Largeur minimale de la barre.
pub(in crate::app) const LARGEUR_MIN_BARRE: f32 = 165.0;

/// Largeur de la barre : 17,25 % de la fenêtre, entre 165 et 240 points.
pub(in crate::app) fn largeur_barre(fenetre: f32) -> f32 {
    (fenetre * 0.1725).clamp(LARGEUR_MIN_BARRE, 240.0)
}

/// Action demandée depuis la barre ou la colonne, appliquée après le dessin.
enum Action {
    Regarder(String),
    Aller(View),
    Reglages,
    ReduireBarre,
    OuvrirBarre,
    AjouterFavori(String),
    RetirerFavori(String),
    RetirerHistorique(String),
    /// Multistream en fond : couper ou rétablir le son de tous les lives.
    MultiSon,
    /// Multistream en fond : tout arrêter.
    MultiArreter,
}

impl VelkaApp {
    fn appliquer(&mut self, ctx: &egui::Context, a: Action) {
        match a {
            Action::Regarder(l) => self.start_watch(ctx, l),
            Action::Aller(v) => {
                if self.view == View::Watch {
                    self.minimize_watch(ctx, v);
                } else {
                    self.view = v;
                }
                self.prev_view = View::Home;
            }
            Action::Reglages => self.view = View::Settings,
            Action::ReduireBarre => {
                if self.view == View::Watch {
                    self.barre_lecteur = false;
                } else {
                    self.settings.sidebar_collapsed = true;
                    self.side_force = false;
                }
            }
            Action::OuvrirBarre => {
                if self.view == View::Watch {
                    self.barre_lecteur = true;
                } else {
                    self.settings.sidebar_collapsed = false;
                    self.side_force = true;
                }
            }
            Action::AjouterFavori(l) => self.ajouter_favori(ctx, &l),
            Action::RetirerFavori(l) => self.retirer_favori(&l),
            Action::RetirerHistorique(l) => self.retirer_de_l_historique(&l),
            Action::MultiSon => self.multi_toggle_all_sound(),
            Action::MultiArreter => self.multi_stop_all(),
        }
    }

    /// Le multistream joue (au moins le son) pendant qu'on est sur une autre page, ou il est mis de côté (live ouvert
    /// seul) et sera relancé au retour sur sa page.
    fn multi_en_fond(&self) -> bool {
        (!self.multi.is_empty() || !self.multi_saved.is_empty())
            && self.page_active() != View::Multi
    }

    /// Nombre de lives du multistream, en cours ou mis de côté.
    fn multi_nombre(&self) -> usize {
        if self.multi.is_empty() {
            self.multi_saved.len()
        } else {
            self.multi.len()
        }
    }

    /// Multistream hors de sa page : carte sous la ligne « Multistream » avec les chaînes, qui a le son (ou « Pause »
    /// s'il est mis de côté), et les boutons : revenir au multistream, couper le son (s'il joue), tout arrêter. Contour
    /// rouge discret : quelque chose joue ou attend.
    fn multi_en_fond_ui(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let tr = crate::i18n::tr;
        let p = style::palette();
        let suspendu = self.multi.is_empty();
        let logins: Vec<String> = if suspendu {
            self.multi_saved.clone()
        } else {
            self.multi.iter().map(|s| s.login.clone()).collect()
        };
        let son: Vec<&str> = self
            .multi
            .iter()
            .filter(|s| self.multi_audio.contains(&s.id))
            .map(|s| s.login.as_str())
            .collect();
        let legende = match son.as_slice() {
            _ if suspendu => tr("Pause").to_string(),
            [] => tr("Son coupé").to_string(),
            [un] => (*un).to_string(),
            [un, reste @ ..] => format!("{un} +{}", reste.len()),
        };
        let muet = son.is_empty();
        ui.add_space(style::espace(1));
        egui::Frame::NONE
            .fill(p.surface)
            .stroke(Stroke::new(1.0, p.live.gamma_multiply(0.45)))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                // Chaînes et son (le retour à la page est le bouton dessous).
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
                let mut x = r.left() + 11.0;
                for l in logins.iter().take(4) {
                    let a = Rect::from_center_size(pos2(x, r.center().y), vec2(22.0, 22.0));
                    ui.painter().circle_filled(a.center(), 12.5, p.surface);
                    c::avatar(
                        ui.painter(),
                        a,
                        self.avatars.get(l),
                        l.chars().next().unwrap_or('?'),
                        false,
                        false,
                    );
                    x += 15.0;
                }
                let x_texte = x + style::espace(1);
                let icone =
                    Rect::from_center_size(pos2(x_texte + 7.0, r.center().y), vec2(14.0, 14.0));
                crate::ui::icones::dessiner(
                    ui.painter(),
                    icone,
                    match (suspendu, muet) {
                        (true, _) => Icone::Pause,
                        (false, true) => Icone::Muet,
                        (false, false) => Icone::Volume,
                    },
                    p.discret,
                );
                ui.painter().with_clip_rect(r).text(
                    pos2(icone.right() + 4.0, r.center().y),
                    egui::Align2::LEFT_CENTER,
                    legende,
                    style::police(style::T_PETIT, Graisse::Normal),
                    p.discret,
                );
                ui.add_space(style::espace(1));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = style::espace(1);
                    // « Revenir au Multistream » à gauche (texte s'il y a la place), petits boutons à droite.
                    let petits = if suspendu { 1.0 } else { 2.0 };
                    let retour = tr("Revenir au Multistream");
                    let besoin = c::bouton_outil_largeur(ui, retour)
                        + petits * (style::espace(9) + style::espace(1));
                    let icone_seule = ui.available_width() < besoin;
                    if c::bouton_outil(ui, Icone::Grille, retour, icone_seule, false).clicked() {
                        actions.push(Action::Aller(View::Multi));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if c::bouton_icone(ui, Icone::Arreter, tr("Tout arrêter"), true).clicked()
                        {
                            actions.push(Action::MultiArreter);
                        }
                        // Mis de côté : rien ne joue, pas de son à couper.
                        if !suspendu {
                            let (icone, texte) = if muet {
                                (Icone::Volume, tr("Réactiver le son"))
                            } else {
                                (Icone::Muet, tr("Couper tous les sons"))
                            };
                            if c::bouton_icone(ui, icone, texte, true).clicked() {
                                actions.push(Action::MultiSon);
                            }
                        }
                    });
                });
            });
    }

    /// Page active de la navigation (sous l'overlay des Réglages, la page d'où on vient).
    fn page_active(&self) -> View {
        if self.view == View::Settings {
            self.overlay_base
        } else {
            self.view
        }
    }

    /// Barre latérale complète : « Velka », recherche, Accueil, Multistream, lives en direct, Réglages en bas.
    pub(in crate::app) fn barre_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let tr = crate::i18n::tr;
        let p = style::palette();
        let mut actions: Vec<Action> = Vec::new();

        ui.horizontal(|ui| {
            ui.add_space(style::espace(2));
            ui.label(
                egui::RichText::new("Velka")
                    .font(style::police(style::T_TITRE, Graisse::Gras))
                    .color(p.texte),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if c::bouton_icone(
                    ui,
                    Icone::BarreLaterale,
                    tr("Réduire la barre latérale"),
                    true,
                )
                .clicked()
                {
                    actions.push(Action::ReduireBarre);
                }
            });
        });
        ui.add_space(style::espace(4));
        self.recherche_ui(ui, ctx, &mut actions);
        ui.add_space(style::espace(4));

        let page = self.page_active();
        if c::ligne_nav(ui, Icone::Maison, tr("Accueil"), page == View::Home, None).clicked() {
            actions.push(Action::Aller(View::Home));
        }
        let n = self.multi_nombre();
        if c::ligne_nav(
            ui,
            Icone::Grille,
            tr("Multistream"),
            page == View::Multi,
            (n > 0).then_some(n),
        )
        .clicked()
        {
            actions.push(Action::Aller(View::Multi));
        }
        if self.multi_en_fond() {
            self.multi_en_fond_ui(ui, &mut actions);
        }
        if c::ligne_nav(ui, Icone::TvLecture, tr("VOD"), page == View::Vod, None).clicked() {
            actions.push(Action::Aller(View::Vod));
        }

        egui::Panel::bottom("barre_bas")
            .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                left: 0,
                right: 0,
                top: 8,
                bottom: 0,
            }))
            .show_separator_line(false)
            .show(ui, |ui| {
                if c::ligne_nav(
                    ui,
                    Icone::Reglages,
                    tr("Réglages"),
                    self.view == View::Settings,
                    None,
                )
                .clicked()
                {
                    actions.push(Action::Reglages);
                }
            });

        ui.add_space(style::espace(1));
        c::titre_section(ui, tr("En direct"));
        if self.settings.show_follows
            && self.connected()
            && self.follows_state == crate::app::FollowsState::NeedsReconnect
        {
            ui.label(
                egui::RichText::new(tr(
                    "Reconnectez-vous dans Réglages pour afficher vos chaînes suivies sur Twitch.",
                ))
                .font(style::police(style::T_PETIT, Graisse::Normal))
                .color(p.discret),
            );
        }
        let lives = self.lives_barre();
        let en_cours = self.watching_login().map(str::to_owned);
        let chargement = lives.is_empty()
            && ((self.settings.show_follows
                && self.connected()
                && matches!(
                    self.follows_state,
                    crate::app::FollowsState::Idle | crate::app::FollowsState::Loading
                ))
                || self
                    .settings
                    .favorites
                    .iter()
                    .any(|l| !self.status_cache.contains_key(l)));
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                crate::ui::theme::follow_keyboard_focus(ui);
                if chargement {
                    for _ in 0..4 {
                        let (r, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), style::espace(11)),
                            Sense::hover(),
                        );
                        let a = Rect::from_center_size(
                            pos2(r.left() + 22.0, r.center().y),
                            vec2(28.0, 28.0),
                        );
                        ui.painter().circle_filled(a.center(), 14.0, p.trait_);
                        // Nom puis jeu, à la place qu'ils auront dans `ligne_chaine`.
                        let x = a.right() + style::espace(3);
                        for (cy, w, h) in [(-8.0, 0.45, 10.0), (8.0, 0.3, 8.0)] {
                            ui.painter().rect_filled(
                                Rect::from_center_size(
                                    pos2(x + r.width() * w / 2.0, r.center().y + cy),
                                    vec2(r.width() * w, h),
                                ),
                                CornerRadius::same(style::R_PILULE),
                                p.trait_,
                            );
                        }
                    }
                    return;
                }
                // Une seule ligne est un arrêt de Tab ; les flèches haut et bas passent d'une ligne à l'autre.
                let dernier = lives.len().saturating_sub(1);
                let actif = self.side_rove.min(dernier);
                for (i, l) in lives.iter().enumerate() {
                    let sense = if i == actif {
                        Sense::click()
                    } else {
                        Sense::CLICK
                    };
                    let resp = c::ligne_chaine(
                        ui,
                        self.avatars.get(&l.login),
                        &l.login,
                        &l.game,
                        true,
                        en_cours.as_deref() == Some(l.login.as_str()),
                        sense,
                        style::T_TEXTE,
                    );
                    if self.side_focus_to == Some(i) {
                        self.side_focus_to = None;
                        resp.request_focus();
                        ui.scroll_to_rect(resp.rect, None);
                    }
                    if resp.has_focus() {
                        self.side_rove = i;
                        ui.memory_mut(|m| {
                            m.set_focus_lock_filter(
                                resp.id,
                                egui::EventFilter {
                                    vertical_arrows: true,
                                    ..Default::default()
                                },
                            )
                        });
                        let (bas, haut) = ctx.input_mut(|inp| {
                            (
                                inp.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                                inp.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                            )
                        });
                        let cible = if bas {
                            (i + 1).min(dernier)
                        } else if haut {
                            i.saturating_sub(1)
                        } else {
                            i
                        };
                        if cible != i {
                            self.side_rove = cible;
                            self.side_focus_to = Some(cible);
                            ctx.request_repaint();
                        }
                    }
                    if resp.clicked() {
                        actions.push(Action::Regarder(l.login.clone()));
                    }
                    let favori = self.settings.favorites.contains(&l.login);
                    resp.context_menu(|ui| {
                        if favori {
                            if ui.button(tr("Retirer des favoris")).clicked() {
                                actions.push(Action::RetirerFavori(l.login.clone()));
                                ui.close();
                            }
                        } else if ui.button(tr("Ajouter aux favoris")).clicked() {
                            actions.push(Action::AjouterFavori(l.login.clone()));
                            ui.close();
                        }
                    });
                }
            });

        for a in actions {
            self.appliquer(ctx, a);
        }
    }

    /// Recherche de la barre : champ, puis menu des propositions sous le champ (Ctrl K pour y aller).
    fn recherche_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let tr = crate::i18n::tr;
        let p = style::palette();
        let id = egui::Id::unique("channel_search");
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K))
            | std::mem::take(&mut self.focus_search)
        {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        let mut texte = std::mem::take(&mut self.input);
        let champ = c::champ_recherche(ui, &mut texte, tr("Rechercher"), id);
        self.input = texte;
        let focus = champ.has_focus();
        let lignes = self.propositions();
        if focus && !lignes.is_empty() {
            let (bas, haut) = ctx.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                )
            });
            let dernier = lignes.len() - 1;
            if bas {
                self.palette_sel = Some(self.palette_sel.map_or(0, |s| (s + 1).min(dernier)));
            }
            if haut {
                self.palette_sel = Some(self.palette_sel.map_or(dernier, |s| s.saturating_sub(1)));
            }
        }
        if focus && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        let mut choisi: Option<String> = None;
        if champ.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            choisi = self
                .palette_sel
                .and_then(|i| lignes.get(i).cloned())
                .or_else(|| crate::login::normalize(&self.input));
        }
        if !focus && !self.palette_hover {
            self.palette_sel = None;
        }
        // Voile sombre sur toute la fenêtre pendant la recherche, sauf le champ (le menu est au-dessus). Il bloque les
        // clics vers la page du dessous ; un clic dessus ferme la recherche (le champ perd le focus).
        let k = ctx.animate_bool_with_time(
            egui::Id::unique("search_veil_anim"),
            focus || self.palette_hover,
            crate::ui::theme::anim_secs(ctx, 0.15),
        );
        if k > 0.0 {
            let ecran = ctx.content_rect();
            // `champ` n'est que la zone de texte : la pilule commence 36 px avant (loupe et marges de
            // `composants::champ_recherche`) et finit `espace(4)` après.
            let trou = Rect::from_min_max(
                pos2(champ.rect.left() - 36.0, champ.rect.top()),
                pos2(champ.rect.right() + style::espace(4), champ.rect.bottom()),
            );
            let voile = egui::Color32::from_black_alpha((140.0 * k) as u8);
            // Voile = trait très épais tout autour de la pilule : egui lisse son bord intérieur, qui épouse les coins
            // arrondis sans liseré clair. Il chevauche d'1 px le contour (noir sur noir, invisible).
            let epais = ecran.size().length() + 100.0;
            let forme = egui::epaint::RectShape::stroke(
                trou.shrink(1.0),
                CornerRadius::same(style::R_PILULE),
                Stroke::new(epais, voile),
                egui::StrokeKind::Outside,
            );
            let bandes = [
                Rect::from_min_max(ecran.min, pos2(ecran.max.x, trou.top())),
                Rect::from_min_max(pos2(ecran.min.x, trou.bottom()), ecran.max),
                Rect::from_min_max(pos2(ecran.min.x, trou.top()), trou.left_bottom()),
                Rect::from_min_max(trou.right_top(), pos2(ecran.max.x, trou.bottom())),
            ];
            egui::Area::new(egui::Id::unique("search_veil"))
                .order(egui::Order::Middle)
                .fixed_pos(ecran.min)
                .interactable(true)
                .show(ctx, |ui| {
                    for (i, b) in bandes.into_iter().enumerate() {
                        ui.interact(b, egui::Id::unique(("search_veil", i)), Sense::click());
                    }
                    ui.painter().with_clip_rect(ecran).add(forme);
                });
        }
        if (focus || self.palette_hover) && !lignes.is_empty() {
            let vide = self.input.trim().is_empty();
            let largeur = champ.rect.width().max(260.0);
            let zone = egui::Area::new(egui::Id::unique("search_palette"))
                .fixed_pos(pos2(champ.rect.left() - 36.0, champ.rect.bottom() + 6.0))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(p.fond)
                        .stroke(Stroke::new(1.0, p.trait_))
                        .corner_radius(CornerRadius::same(style::R_CARTE))
                        .inner_margin(style::espace(2))
                        .show(ui, |ui| {
                            ui.set_width(largeur);
                            ui.add_space(style::espace(1));
                            ui.horizontal(|ui| {
                                ui.add_space(style::espace(2));
                                ui.label(
                                    egui::RichText::new(if vide {
                                        tr("Récents")
                                    } else {
                                        tr("Résultats")
                                    })
                                    .font(style::police(style::T_PETIT, Graisse::Moyen))
                                    .color(p.discret),
                                );
                            });
                            for (i, l) in lignes.iter().enumerate() {
                                let (r, resp) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), style::espace(10)),
                                    Sense::click(),
                                );
                                resp.widget_info(|| {
                                    egui::WidgetInfo::labeled(egui::Role::Button, true, l.as_str())
                                });
                                if self.palette_sel == Some(i) || resp.hovered() {
                                    ui.painter().rect_filled(
                                        r,
                                        CornerRadius::same(style::R_PILULE),
                                        style::survol(false),
                                    );
                                }
                                let photo = if self.chaine_connue(l) {
                                    self.avatars.get(l)
                                } else {
                                    None
                                };
                                let a = Rect::from_center_size(
                                    pos2(r.left() + 20.0, r.center().y),
                                    vec2(24.0, 24.0),
                                );
                                let vues = self.spectateurs_de(l);
                                c::avatar(
                                    ui.painter(),
                                    a,
                                    photo,
                                    l.chars().next().unwrap_or('?'),
                                    vues.is_some(),
                                    false,
                                );
                                let historique = self.history.items.contains(l)
                                    || self.settings.favorites.contains(l);
                                let droite = if historique {
                                    r.right() - 32.0
                                } else {
                                    r.right() - 12.0
                                };
                                // À droite : spectateurs (en direct) ou « Hors ligne ».
                                let etat = match vues {
                                    Some(v) => Some(ui.painter().layout_no_wrap(
                                        crate::login::format_viewers(v),
                                        style::chiffres(style::T_PETIT),
                                        p.discret,
                                    )),
                                    None if self.hors_ligne(l) => {
                                        Some(ui.painter().layout_no_wrap(
                                            tr("Hors ligne").to_string(),
                                            style::police(style::T_PETIT, Graisse::Normal),
                                            p.discret,
                                        ))
                                    }
                                    None => None,
                                };
                                let place = etat.as_ref().map_or(0.0, |g| g.size().x + 8.0);
                                let nom = c::une_ligne(
                                    ui.painter(),
                                    l,
                                    style::police(style::T_TEXTE, Graisse::Moyen),
                                    p.texte,
                                    (droite - place.max(56.0) - (a.right() + 12.0)).max(20.0),
                                );
                                ui.painter().galley(
                                    pos2(a.right() + 12.0, r.center().y - nom.size().y / 2.0),
                                    nom,
                                    p.texte,
                                );
                                if let Some(g) = etat {
                                    ui.painter().galley(
                                        pos2(droite - g.size().x, r.center().y - g.size().y / 2.0),
                                        g,
                                        p.discret,
                                    );
                                }
                                // Petite croix : retire la chaîne de l'historique.
                                let mut sur_croix = false;
                                if historique {
                                    let cr = Rect::from_center_size(
                                        pos2(r.right() - 16.0, r.center().y),
                                        vec2(24.0, 24.0),
                                    );
                                    let cresp = ui.interact(
                                        cr,
                                        egui::Id::unique(("palette_del", l)),
                                        Sense::click(),
                                    );
                                    sur_croix = cresp.hovered() || cresp.has_focus();
                                    cresp.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::Button,
                                            true,
                                            tr("Retirer de l'historique"),
                                        )
                                    });
                                    if cresp.hovered() {
                                        ui.painter().circle_filled(
                                            cr.center(),
                                            11.0,
                                            style::survol(true),
                                        );
                                    }
                                    let k = cr.center();
                                    let t = Stroke::new(
                                        1.5,
                                        if cresp.hovered() { p.texte } else { p.discret },
                                    );
                                    ui.painter().line_segment(
                                        [k + vec2(-3.5, -3.5), k + vec2(3.5, 3.5)],
                                        t,
                                    );
                                    ui.painter().line_segment(
                                        [k + vec2(-3.5, 3.5), k + vec2(3.5, -3.5)],
                                        t,
                                    );
                                    if cresp.on_hover_text(tr("Retirer de l'historique")).clicked()
                                    {
                                        actions.push(Action::RetirerHistorique(l.clone()));
                                    }
                                }
                                if resp.clicked() && !sur_croix {
                                    choisi = Some(l.clone());
                                }
                            }
                        });
                });
            self.palette_hover = ctx
                .input(|i| i.pointer.hover_pos())
                .is_some_and(|pt| zone.response.rect.contains(pt));
        } else {
            self.palette_hover = false;
        }
        if let Some(l) = choisi {
            self.choisir_recherche(&l);
            actions.push(Action::Regarder(l));
        }
    }

    /// Fine colonne : rouvrir la barre, accueil, multi-stream, VOD, lives en direct (anneau sur celui qu'on regarde),
    /// réglages en bas.
    pub(in crate::app) fn colonne_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let tr = crate::i18n::tr;
        let p = style::palette();
        let mut actions: Vec<Action> = Vec::new();
        // Ctrl K depuis le lecteur : retour à l'accueil, curseur dans la recherche.
        if self.view == View::Watch
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K))
        {
            self.focus_search = true;
            actions.push(Action::Aller(View::Home));
        }
        let en_fond = if self.multi_en_fond() {
            self.multi_nombre()
        } else {
            0
        };
        let centre = |ui: &mut egui::Ui, f: &mut dyn FnMut(&mut egui::Ui)| {
            ui.vertical_centered(|ui| f(ui));
        };
        // Page courante marquée comme dans la barre ouverte (pastille d'accent).
        let page = self.page_active();
        centre(ui, &mut |ui| {
            if c::bouton_icone(
                ui,
                Icone::BarreLaterale,
                tr("Agrandir la barre latérale"),
                true,
            )
            .clicked()
            {
                actions.push(Action::OuvrirBarre);
            }
            ui.add_space(style::espace(1));
            if c::bouton_icone_actif(ui, Icone::Maison, tr("Accueil"), page == View::Home).clicked()
            {
                actions.push(Action::Aller(View::Home));
            }
            // Même ordre que la barre ouverte : Multistream et VOD sous l'Accueil, Réglages seuls en bas.
            ui.add_space(style::espace(1));
            let multi =
                c::bouton_icone_actif(ui, Icone::Grille, tr("Multistream"), page == View::Multi);
            // Multistream qui joue ailleurs : anneau rouge et nombre de lives sur l'icône.
            if en_fond > 0 {
                let r = multi.rect;
                ui.painter()
                    .circle_stroke(r.center(), r.width() / 2.0, Stroke::new(1.5, p.live));
                let pastille = pos2(r.right() - 4.0, r.top() + 4.0);
                ui.painter().circle_filled(pastille, 7.0, p.live);
                ui.painter().text(
                    pastille,
                    egui::Align2::CENTER_CENTER,
                    en_fond.to_string(),
                    style::chiffres(10.0),
                    egui::Color32::WHITE,
                );
            }
            if multi.clicked() {
                actions.push(Action::Aller(View::Multi));
            }
            ui.add_space(style::espace(1));
            if c::bouton_icone_actif(ui, Icone::TvLecture, tr("VOD"), page == View::Vod).clicked() {
                actions.push(Action::Aller(View::Vod));
            }
        });
        egui::Panel::bottom("colonne_bas")
            .frame(egui::Frame::NONE)
            .show_separator_line(false)
            .show(ui, |ui| {
                centre(ui, &mut |ui| {
                    if c::bouton_icone_actif(
                        ui,
                        Icone::Reglages,
                        tr("Réglages"),
                        self.view == View::Settings,
                    )
                    .clicked()
                    {
                        actions.push(Action::Reglages);
                    }
                });
            });
        ui.add_space(style::espace(3));
        let lives = self.lives_barre();
        let en_cours = self.watching_login().map(str::to_owned);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                for l in &lives {
                    ui.vertical_centered(|ui| {
                        let (r, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
                        resp.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, true, l.login.as_str())
                        });
                        if resp.hovered() {
                            ui.painter()
                                .circle_filled(r.center(), 22.0, style::survol(true));
                        }
                        let actif = en_cours.as_deref() == Some(l.login.as_str());
                        c::avatar(
                            ui.painter(),
                            Rect::from_center_size(r.center(), vec2(30.0, 30.0)),
                            self.avatars.get(&l.login),
                            l.login.chars().next().unwrap_or('?'),
                            true,
                            actif,
                        );
                        if resp.has_focus() && crate::ui::theme::focus_visible() {
                            ui.painter()
                                .circle_stroke(r.center(), 23.0, Stroke::new(2.0, p.texte));
                        }
                        let bulle = if l.game.is_empty() {
                            l.login.clone()
                        } else {
                            format!("{} · {}", l.login, l.game)
                        };
                        if resp.on_hover_text(bulle).clicked() && !actif {
                            actions.push(Action::Regarder(l.login.clone()));
                        }
                    });
                }
            });
        for a in actions {
            self.appliquer(ctx, a);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn largeur_de_la_barre() {
        assert!((super::largeur_barre(1200.0) - 207.0).abs() < 0.01);
        assert_eq!(super::largeur_barre(700.0), 165.0);
        assert_eq!(super::largeur_barre(2560.0), 240.0);
    }
}
