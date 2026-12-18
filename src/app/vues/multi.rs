//! Multistream : jusqu'à 4 lives en même temps sur une seule page, chacun avec son lecteur (libmpv) et son Streamlink.
//! Un seul live a le son à la fois (clic sur une vignette pour l'écouter) ; les autres sont muets.
use crate::app::logique::multi::*;
use crate::app::*;
use crate::ui::composants as c;
use crate::ui::icones::Icone;
use crate::ui::style;
use crate::ui::theme as t;
use eframe::egui::{Color32, CornerRadius, Pos2, Rect, RichText, Sense, Vec2};

/// Écart entre deux vignettes (points).
const TILE_GAP: f32 = 12.0;
/// Vignettes à angles droits, comme la vidéo du lecteur.
const TILE_RADIUS: u8 = 0;
/// Durée d'affichage d'un message sous le champ (chaîne déjà affichée, maximum atteint).
const MSG_SHOWN: Duration = Duration::from_secs(4);
/// Chaînes en direct proposées sous le champ, au plus.
const QUICK_MAX: usize = 10;
/// Durée d'affichage du contour d'accent après un changement de son, puis durée de son fondu.
const OUTLINE_SHOWN: f32 = 5.0;
const OUTLINE_FADE: f32 = 0.4;
/// Hauteur des boutons de la barre d'une vignette.
const TILE_BTN: f32 = style::espace(9);
/// Largeur du curseur de volume d'une vignette (masqué si la vignette est trop étroite).
const TILE_SLIDER_W: f32 = 90.0;
/// Déplacement du pointeur (points), bouton maintenu sur un live, au-delà duquel le live s'attrape (en deçà, le
/// relâchement est un clic : il donne le son).
const DRAG_SLOP: f32 = 6.0;
/// Décalage du poing dessiné par rapport au point du pointeur : le curseur habituel (main qui pointe) a son point au
/// bout du doigt, en haut de l'icône ; le poing, centré sur sa paume, paraissait sinon remonter au moment d'attraper.
const FIST_OFFSET: Vec2 = Vec2::new(3.0, 8.0);
/// Durée pendant laquelle les vignettes glissent vers leur nouvelle place après un échange.
const SWAP_GLIDE: Duration = Duration::from_millis(700);

/// Action demandée depuis une vignette (appliquée après le dessin).
enum TileAction {
    Remove,
    /// Donne le son à ce live (en plus d'un autre si le réglage le permet).
    Listen,
    /// Clic sur la vignette : lui donne le son et, en disposition « Focus », la met en grand.
    Choisir,
    /// Coupe le son de ce live.
    Mute,
    Volume(u8),
    /// Entre dans le plein écran (toute la grille) ou en sort.
    PleinEcran,
    /// Quitte le mode « Remplir la fenêtre ».
    QuitterFenetre,
}

/// Rectangles des vignettes pour `n` lives dans `area` : 1 = toute la place ; 2 = côte à côte (l'un sous l'autre si la
/// zone est haute) ; 3 ou 4 = grille 2 x 2 (avec 3, le dernier est centré sur sa ligne). Toutes les vignettes ont la
/// même taille, au format 16:9, et l'ensemble est centré dans la zone.
pub(in crate::app) fn tile_rects(area: Rect, n: usize) -> Vec<Rect> {
    let (cols, rows): (usize, usize) = match n {
        0 => return Vec::new(),
        1 => (1, 1),
        2 if area.width() >= area.height() * 1.2 => (2, 1),
        2 => (1, 2),
        _ => (2, 2),
    };
    let (cf, rf) = (cols as f32, rows as f32);
    let cell = Vec2::new(
        ((area.width() - TILE_GAP * (cf - 1.0)) / cf).max(1.0),
        ((area.height() - TILE_GAP * (rf - 1.0)) / rf).max(1.0),
    );
    let ratio = 16.0 / 9.0;
    let size = if cell.x / cell.y > ratio {
        Vec2::new(cell.y * ratio, cell.y)
    } else {
        Vec2::new(cell.x, cell.x / ratio)
    };
    let total = Vec2::new(
        size.x * cf + TILE_GAP * (cf - 1.0),
        size.y * rf + TILE_GAP * (rf - 1.0),
    );
    let origin = area.center() - total / 2.0;
    (0..n.min(cols * rows))
        .map(|i| {
            let (c, r) = (i % cols, i / cols);
            // Ligne incomplète (3 lives) : ses vignettes sont centrées.
            let on_row = (n - r * cols).min(cols);
            let shift = (cols - on_row) as f32 * (size.x + TILE_GAP) / 2.0;
            let min = origin
                + Vec2::new(
                    shift + c as f32 * (size.x + TILE_GAP),
                    r as f32 * (size.y + TILE_GAP),
                );
            Rect::from_min_size(min.round(), size)
        })
        .collect()
}

/// Disposition « Focus » : le premier live en grand à gauche, les autres en colonne à droite (taille fixe d'un tiers de
/// colonne, centrés en hauteur). Toutes les vignettes au format 16:9, l'ensemble centré dans la zone.
pub(in crate::app) fn focus_rects(area: Rect, n: usize) -> Vec<Rect> {
    if n < 2 {
        return tile_rects(area, n);
    }
    let ratio = 16.0 / 9.0;
    // Colonne : trois places, quel que soit le nombre de lives (taille stable quand on en ajoute un).
    let side_w = ((area.width() - TILE_GAP) / 3.0)
        .min((area.height() - TILE_GAP * 2.0) / 3.0 * ratio)
        .max(1.0);
    let side = Vec2::new(side_w, side_w / ratio);
    let room = Vec2::new((area.width() - TILE_GAP - side_w).max(1.0), area.height());
    let main = if room.x / room.y > ratio {
        Vec2::new(room.y * ratio, room.y)
    } else {
        Vec2::new(room.x, room.x / ratio)
    };
    let left = area.center().x - (main.x + TILE_GAP + side.x) / 2.0;
    let mut out = vec![Rect::from_min_size(
        Pos2::new(left, area.center().y - main.y / 2.0).round(),
        main,
    )];
    let k = (n - 1).min(3) as f32;
    let top = area.center().y - (side.y * k + TILE_GAP * (k - 1.0)) / 2.0;
    for i in 0..(n - 1).min(3) {
        let min = Pos2::new(
            left + main.x + TILE_GAP,
            top + i as f32 * (side.y + TILE_GAP),
        );
        out.push(Rect::from_min_size(min.round(), side));
    }
    out
}

/// Place affichée d'une vignette. Juste après un échange (`gliding`), elle glisse de sa place précédente vers la
/// nouvelle ; sinon (et animations coupées, ou taille changée : fenêtre, live ajouté ou retiré) elle y est directement.
fn glide(ctx: &egui::Context, id: u64, target: Rect, gliding: bool) -> Rect {
    let key = egui::Id::unique(("multi_glide", id));
    let prev: Option<Rect> = ctx.data(|d| d.get_temp(key));
    let shown = match prev {
        Some(p)
            if gliding
                && t::moves(ctx)
                && (p.size() - target.size()).length() < 0.5
                && p.min.distance(target.min) > 0.5 =>
        {
            let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
            let k = 1.0 - (-dt * 14.0).exp();
            ctx.request_repaint();
            Rect::from_min_size(p.min + (target.min - p.min) * k, target.size())
        }
        _ => target,
    };
    ctx.data_mut(|d| d.insert_temp(key, shown));
    shown
}

/// Rectangle calé sur les pixels de l'écran : coin sur un pixel, taille en pixels entiers. Sans cela, pendant un
/// glissement (et avec une taille d'interface de 110 %), la taille en pixels de la vidéo varie d'un pixel d'une image à
/// l'autre selon la position (arrondis), et libmpv recalcule ses filtres à chaque variation : petites saccades.
fn snap(r: Rect, ppp: f32) -> Rect {
    if ppp <= 0.0 {
        return r;
    }
    let min = (r.min.to_vec2() * ppp).round() / ppp;
    let size = (r.size() * ppp).floor() / ppp;
    Rect::from_min_size(min.to_pos2(), size)
}

/// Vignette visée pendant un déplacement : celle sous le pointeur, autre que le live tenu.
fn drop_target(tiles: &[(u64, Rect)], held: u64, pointer: Pos2) -> Option<(u64, Rect)> {
    tiles
        .iter()
        .copied()
        .find(|(id, r)| *id != held && r.contains(pointer))
}

impl VelkaApp {
    /// Page « Multistream » : champ pour ajouter une chaîne (avec autocomplétion Twitch), qualité des lives, chaînes en
    /// direct proposées, puis les vignettes.
    pub(in crate::app) fn multi_main(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let tr = crate::i18n::tr;
        // Relance des lives mis de côté seulement si la page est toujours celle affichée : un live ouvert depuis la barre
        // latérale pendant cette image a déjà changé de page (sinon il serait aussitôt arrêté par la relance).
        let on_page = self.view == View::Multi
            || (self.view == View::Settings && self.overlay_base == View::Multi);
        if on_page {
            self.multi_resume_step(ctx);
        }
        // Réglage « Cumuler le son » coupé : seul le dernier live choisi garde le son.
        if !self.settings.multi_mix_sounds && self.multi_audio.len() > 1 {
            let last = self.multi_audio.split_off(self.multi_audio.len() - 1);
            self.multi_audio = last;
            self.multi_apply_sounds();
        }
        self.multi_read_ratios();
        let mut add: Option<String> = None;
        let mut stop_all = false;
        let mut quality_changed = false;
        let mut toggle_sound = false;
        let mut plein_tout = false;
        let mut fenetre = false;
        let full = self.multi.len() >= MULTI_MAX;

        // Plein écran ou « Remplir la fenêtre » : la grille seule, sans en-tête ni commandes.
        if !self.fullscreen && !self.multi_fenetre {
            // Titre et phrase sur la même ligne de base (le bas des lettres au même niveau).
            let titre = ui.painter().layout_no_wrap(
                tr("Multistream").to_owned(),
                style::police(style::T_GRAND, style::Graisse::Gras),
                t::TEXT(),
            );
            let (ligne, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), titre.size().y),
                Sense::hover(),
            );
            let base = ligne.top() + c::ligne_de_base(&titre);
            let x = ligne.left() + titre.size().x + t::SP_M;
            let phrase = c::une_ligne(
                ui.painter(),
                tr("Regardez jusqu'à 4 lives en même temps."),
                style::police(style::T_TEXTE, style::Graisse::Normal),
                t::MUTED(),
                (ligne.right() - x).max(0.0),
            );
            let y = base - c::ligne_de_base(&phrase);
            ui.painter().galley(ligne.min, titre, t::TEXT());
            ui.painter().galley(Pos2::new(x, y), phrase, t::MUTED());
            ui.add_space(t::SP_M);

            // Champ (Entrée ou un clic dans la liste ajoutent le live), qualité, disposition ; actions à droite. Tout en
            // pilules grises de 36 points, comme la liste de qualité.
            let field_id = egui::Id::unique("multi_input");
            let mut field = Rect::NOTHING;
            let mut focused = false;
            let mut enter = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = t::SP_S;
                let champ = ui.allocate_ui(Vec2::new(280.0, style::espace(9)), |ui| {
                    ui.add_enabled_ui(!full, |ui| {
                        c::champ_recherche(
                            ui,
                            &mut self.multi_input,
                            tr("Ajouter une chaîne"),
                            field_id,
                        )
                    })
                    .inner
                });
                let edit = champ.inner;
                field = champ.response.rect;
                focused = edit.has_focus();
                enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                quality_changed = crate::app::vues::settings::quality_dropdown_min(
                    ui,
                    &mut self.settings.multi_quality,
                    style::espace(9),
                    0.0,
                );
                if !self.multi.is_empty() {
                    // Disposition : grille (tous à la même taille) ou focus (un live en grand).
                    let mut v = u8::from(self.settings.multi_focus);
                    if t::segmented_outil(ui, &mut v, &[tr("Grille"), tr("Focus")]) {
                        self.settings.multi_focus = v == 1;
                    }
                    // De droite à gauche : « Tout arrêter » au bord. Pas la place pour les trois avec leur texte :
                    // icônes seules (nom en infobulle).
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let son = if self.multi_audio.is_empty() {
                            (Icone::Volume, tr("Réactiver le son"))
                        } else {
                            (Icone::Muet, tr("Couper tous les sons"))
                        };
                        // Tous les lives en plein écran (le bouton d'une vignette ne met que ce live).
                        let boutons = [
                            (Icone::Arreter, tr("Tout arrêter")),
                            son,
                            (Icone::PleinEcran, tr("Plein écran")),
                            (Icone::Agrandir, tr("Remplir la fenêtre")),
                        ];
                        let besoin: f32 = boutons
                            .iter()
                            .map(|(_, texte)| c::bouton_outil_largeur(ui, texte))
                            .sum::<f32>()
                            + t::SP_S * 2.0
                            + t::SP_M;
                        let icones_seules = ui.available_width() < besoin;
                        for (n, (icone, texte)) in boutons.into_iter().enumerate() {
                            if c::bouton_outil(ui, icone, texte, icones_seules, n == 0).clicked() {
                                match n {
                                    0 => stop_all = true,
                                    1 => toggle_sound = true,
                                    2 => plein_tout = true,
                                    _ => fenetre = true,
                                }
                            }
                        }
                    });
                }
            });
            // Autocomplétion : liste sous le champ (flèches haut / bas, Entrée, clic).
            let (selected, clicked) = self.multi_dropdown(ctx, field, focused || enter);
            if enter {
                if let Some(l) = selected.or_else(|| crate::login::normalize(&self.multi_input)) {
                    add = Some(l);
                    // Entrée : le curseur reste dans le champ pour enchaîner les chaînes.
                    ctx.memory_mut(|m| m.request_focus(field_id));
                }
            } else if clicked.is_some() {
                add = clicked;
            }

            // Message bref (chaîne déjà affichée, maximum atteint).
            if let Some((at, msg)) = self.multi_msg {
                if at.elapsed() < MSG_SHOWN {
                    ui.add_space(t::SP_XS);
                    ui.label(
                        RichText::new(tr(msg))
                            .font(style::police(style::T_PETIT, style::Graisse::Normal))
                            .color(t::MUTED()),
                    );
                    ctx.request_repaint_after(MSG_SHOWN.saturating_sub(at.elapsed()));
                } else {
                    self.multi_msg = None;
                }
            }

            // Chaînes en direct (favoris, récents, puis chaînes suivies) pas encore affichées : un clic les ajoute.
            if !full {
                let mut quick: Vec<String> = Vec::new();
                let live = |l: &String| {
                    matches!(
                        self.status_cache.get(l).map(|(_, s)| s),
                        Some(LiveStatus::Live { .. })
                    )
                };
                for l in self
                    .settings
                    .favorites
                    .iter()
                    .chain(self.history.items.iter())
                    .filter(|l| live(l))
                    .cloned()
                    .chain(self.live_followed_with(QUICK_MAX, true))
                {
                    if !quick.contains(&l) && !self.multi.iter().any(|s| s.login == l) {
                        quick.push(l);
                    }
                }
                quick.truncate(QUICK_MAX);
                if !quick.is_empty() {
                    ui.add_space(t::SP_S);
                    c::titre_section(ui, tr("Récent en direct"));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(style::espace(2));
                        for l in &quick {
                            if c::pastille_chaine(ui, l, self.avatars.get(l)).clicked() {
                                add = Some(l.clone());
                            }
                        }
                    });
                }
            }
            ui.add_space(t::SP_M);
        }

        // Vignettes : toute la place restante.
        let area = ui.available_rect_before_wrap();
        let mut actions: Vec<(u64, TileAction)> = Vec::new();
        if self.multi.is_empty() {
            ui.painter()
                .rect_filled(area, CornerRadius::same(t::RADIUS_CARD), t::SURFACE_1());
            ui.put(
                area,
                egui::Label::new(
                    RichText::new(tr("Ajoutez une chaîne pour commencer.")).color(t::MUTED()),
                ),
            );
        } else {
            let ppp = ctx.pixels_per_point();
            // Plein écran d'un seul live : sa vignette prend toute la place, les autres ne sont pas dessinés.
            let solo = self
                .multi_solo
                .filter(|_| self.fullscreen)
                .and_then(|id| self.multi.iter().position(|s| s.id == id));
            let rects: Vec<(usize, Rect)> = match solo {
                Some(i) => vec![(i, area)],
                None if self.settings.multi_focus => focus_rects(area, self.multi.len())
                    .into_iter()
                    .enumerate()
                    .collect(),
                None => tile_rects(area, self.multi.len())
                    .into_iter()
                    .enumerate()
                    .collect(),
            };
            let gliding = self
                .multi_swap_at
                .is_some_and(|at| at.elapsed() < SWAP_GLIDE);
            let mut tiles: Vec<(u64, Rect, egui::Response)> = Vec::new();
            let avatars: Vec<Option<egui::TextureId>> = self
                .multi
                .iter()
                .map(|s| self.avatars.get(&s.login))
                .collect();
            for (i, target) in rects {
                let Some(id) = self.multi.get(i).map(|s| s.id) else {
                    continue;
                };
                let target = snap(target, ppp);
                let shown = snap(glide(ctx, id, target, gliding), ppp);
                if let Some(resp) = self.multi_tile(
                    ui,
                    ctx,
                    i,
                    shown,
                    avatars.get(i).copied().flatten(),
                    &mut actions,
                ) {
                    tiles.push((id, target, resp));
                }
            }
            ui.allocate_rect(area, Sense::hover());
            self.multi_drag_ui(ui, ctx, &tiles);
        }

        for (id, a) in actions {
            match a {
                TileAction::Remove => self.multi_remove(id),
                TileAction::Listen => self.multi_listen(id),
                TileAction::Choisir => {
                    if !self.multi_audio.contains(&id) {
                        self.multi_listen(id);
                    }
                    if self.settings.multi_focus {
                        if let Some(i) = self.multi.iter().position(|s| s.id == id) {
                            self.multi.swap(0, i);
                        }
                    }
                }
                TileAction::Mute => self.multi_mute(id),
                TileAction::Volume(v) => self.multi_set_volume(id, v),
                TileAction::PleinEcran => {
                    self.multi_solo = (!self.fullscreen).then_some(id);
                    self.toggle_fullscreen(ctx, !self.fullscreen);
                }
                TileAction::QuitterFenetre => self.multi_fenetre = false,
            }
        }
        if quality_changed {
            self.multi_restart_streams(ctx);
        }
        if toggle_sound {
            self.multi_toggle_all_sound();
        }
        if fenetre {
            self.multi_fenetre = true;
        }
        if plein_tout {
            self.multi_solo = None;
            self.toggle_fullscreen(ctx, true);
        }
        if stop_all {
            self.multi_stop_all();
        }
        if let Some(l) = add {
            self.multi_input.clear();
            self.multi_sel = None;
            self.multi_add(ctx, l);
        }
    }

    /// Glisser-déposer : bouton maintenu sur un live puis souris déplacée (au-delà de `DRAG_SLOP`) : le live s'attrape
    /// tout de suite et suit le pointeur (même taille que sa vignette, avec une ombre, poing fermé à la place du
    /// curseur) ; la vignette visée s'éclaire ; au relâchement les deux échangent leur place et glissent vers elle.
    /// Échap ou relâchement ailleurs : rien ne change. Un clic sans bouger garde son rôle (donner le son), et le curseur
    /// reste le curseur habituel tant que le live n'est pas attrapé.
    fn multi_drag_ui(
        &mut self,
        ui: &egui::Ui,
        ctx: &egui::Context,
        tiles: &[(u64, Rect, egui::Response)],
    ) {
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        if self.multi_drag.is_none() {
            let down = ctx.input(|i| i.pointer.primary_down());
            match (self.multi_press, pointer) {
                // Bouton maintenu sur un live : attrapé dès que la souris bouge.
                (Some((id, at)), Some(p)) if down => {
                    if p.distance(at) > DRAG_SLOP {
                        self.multi_press = None;
                        if let Some((_, rect, _)) = tiles.iter().find(|(i, ..)| *i == id) {
                            self.multi_drag = Some((id, at - rect.min));
                        }
                    }
                }
                (Some(_), _) => self.multi_press = None,
                (None, Some(p)) => {
                    if let Some((id, ..)) = tiles.iter().find(|(_, _, r)| {
                        r.is_pointer_button_down_on() && ctx.input(|i| i.pointer.primary_pressed())
                    }) {
                        self.multi_press = Some((*id, p));
                    }
                }
                (None, None) => {}
            }
        }
        let Some((held, grab)) = self.multi_drag else {
            return;
        };
        let Some(from) = tiles
            .iter()
            .find(|(id, ..)| *id == held)
            .map(|(_, r, _)| *r)
        else {
            self.multi_drag = None;
            return;
        };
        let places: Vec<(u64, Rect)> = tiles.iter().map(|(id, r, _)| (*id, *r)).collect();
        let target = pointer.and_then(|p| drop_target(&places, held, p));
        // Même taille que la vignette : la vidéo garde sa taille de rendu (un changement de taille fait recalculer ses
        // filtres par libmpv, d'où des saccades).
        let ppp = ctx.pixels_per_point();
        let float = pointer.map(|p| snap(Rect::from_min_size(p - grab, from.size()), ppp));
        let cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if cancel || !ctx.input(|i| i.pointer.primary_down()) {
            self.multi_drag = None;
            if let (false, Some((other, _))) = (cancel, target) {
                let a = self.multi.iter().position(|s| s.id == held);
                let b = self.multi.iter().position(|s| s.id == other);
                if let (Some(a), Some(b)) = (a, b) {
                    self.multi.swap(a, b);
                    self.multi_swap_at = Some(Instant::now());
                    // Le live lâché part de là où il a été relâché ; l'autre part de sa place actuelle.
                    if let Some(f) = float {
                        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("multi_glide", held)), f));
                    }
                }
            }
            ctx.request_repaint();
            return;
        }
        // Vignette visée : voile clair sur l'image et contour d'accent autour (posé sur le fond de la page : visible
        // dans tous les thèmes, même sur une vidéo sombre).
        if let Some((_, r)) = target {
            ui.painter().rect_filled(
                r,
                CornerRadius::same(TILE_RADIUS),
                Color32::from_white_alpha(40),
            );
            ui.painter().rect_stroke(
                r,
                CornerRadius::same(TILE_RADIUS),
                egui::Stroke::new(2.0, t::ACCENT()),
                egui::StrokeKind::Outside,
            );
        }
        // Live tenu : au premier plan, sous le pointeur.
        if let (Some(f), Some(s)) = (float, self.multi.iter().find(|s| s.id == held)) {
            egui::Area::new(egui::Id::unique("multi_drag"))
                .order(egui::Order::Foreground)
                .fixed_pos(f.min)
                .interactable(false)
                .show(ctx, |ui| {
                    let p = ui.painter();
                    p.rect_filled(
                        f.translate(Vec2::new(0.0, 8.0)).expand(4.0),
                        CornerRadius::same(TILE_RADIUS + 4),
                        Color32::from_black_alpha(90),
                    );
                    p.rect_filled(f, CornerRadius::same(TILE_RADIUS), Color32::BLACK);
                    match (&s.state, &s.player) {
                        (SlotState::Playing, Some(player)) if self.settings.multi_quality != 3 => {
                            player.paint(
                                ui,
                                snap(crate::app::logique::lecteur::fit_ratio(f, s.ratio), ppp),
                            );
                        }
                        _ => {
                            p.rect_filled(f, CornerRadius::same(TILE_RADIUS), t::SURFACE_1());
                        }
                    }
                    // Nom à la même place que sur la vignette : en bas à droite.
                    let pill = Rect::from_min_size(
                        Pos2::new(f.left() + 8.0, f.bottom() - 8.0 - TILE_BTN),
                        Vec2::new(f.width() - 16.0, TILE_BTN),
                    );
                    let mut pill_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(pill)
                            .layout(egui::Layout::right_to_left(egui::Align::Center)),
                    );
                    egui::Frame::new()
                        .fill(Color32::from_black_alpha(150))
                        .corner_radius(CornerRadius::same(t::RADIUS_PILL))
                        .inner_margin(egui::Margin::symmetric(10, 3))
                        .show(&mut pill_ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&s.login)
                                        .font(style::police(style::T_PETIT, style::Graisse::Moyen))
                                        .color(Color32::WHITE),
                                )
                                .truncate(),
                            );
                        });
                });
        }
        if let Some(p) = pointer {
            ctx.set_cursor_icon(egui::CursorIcon::None);
            crate::app::vues::mini::paint_hand(ctx, p + FIST_OFFSET, true);
        }
        ctx.request_repaint();
    }

    /// Liste sous le champ « Ajouter une chaîne » : favoris et récents qui correspondent, puis les chaînes proposées par
    /// Twitch, et la saisie elle-même. Renvoie la ligne choisie au clavier et la ligne cliquée.
    fn multi_dropdown(
        &mut self,
        ctx: &egui::Context,
        field: Rect,
        focused: bool,
    ) -> (Option<String>, Option<String>) {
        self.multi_editing = focused || self.multi_hover;
        let needle = self
            .multi_input
            .trim()
            .trim_start_matches(['@', '#'])
            .to_lowercase();
        if needle.is_empty() || !self.multi_editing {
            self.multi_hover = false;
            self.multi_sel = None;
            return (None, None);
        }
        let shown = |l: &String| self.multi.iter().any(|s| s.login == *l);
        let mut rows: Vec<String> = Vec::new();
        for l in self
            .settings
            .favorites
            .iter()
            .chain(self.history.items.iter())
        {
            if !rows.contains(l) && !shown(l) && l.contains(&needle) {
                rows.push(l.clone());
            }
        }
        rows.truncate(4);
        for s in self.suggestions_pour(&needle).take(6) {
            if !rows.contains(&s.login) && !shown(&s.login) {
                rows.push(s.login.clone());
            }
        }
        if let Some(typed) = crate::login::normalize(&self.multi_input) {
            if !rows.contains(&typed) && !shown(&typed) {
                rows.push(typed);
            }
        }
        if rows.is_empty() {
            self.multi_hover = false;
            self.multi_sel = None;
            return (None, None);
        }
        if focused {
            let (down, up) = ctx.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                )
            });
            let last = rows.len() - 1;
            if down {
                self.multi_sel = Some(self.multi_sel.map_or(0, |s| (s + 1).min(last)));
            }
            if up {
                self.multi_sel = Some(self.multi_sel.map_or(last, |s| s.saturating_sub(1)));
            }
        }
        let width = field.width();
        let pos = Pos2::new(field.left(), field.bottom() + 6.0);
        let mut clicked: Option<String> = None;
        let sel = self.multi_sel;
        let area = egui::Area::new(egui::Id::unique("multi_suggest"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(t::SURFACE_1())
                    .stroke(egui::Stroke::new(1.0, t::BORDER_HOVER()))
                    .corner_radius(CornerRadius::same(style::R_CARTE))
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.set_width(width - 14.0);
                        for (i, l) in rows.iter().enumerate() {
                            let viewers = match self.status_cache.get(l).map(|(_, s)| s) {
                                Some(LiveStatus::Live { viewers, .. }) => Some(*viewers),
                                _ => self
                                    .suggestions
                                    .iter()
                                    .find(|s| s.login == *l)
                                    .and_then(|s| s.viewers),
                            };
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), style::espace(9)),
                                Sense::click(),
                            );
                            if sel == Some(i) || resp.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(style::R_PILULE),
                                    style::survol(true),
                                );
                            }
                            t::paint_pressed(ui, &resp, rect, style::R_PILULE);
                            t::focus_ring(ui, &resp, rect, style::R_PILULE);
                            resp.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::Role::Button, true, l.as_str())
                            });
                            let photo = self.avatars.get(l);
                            c::avatar(
                                ui.painter(),
                                Rect::from_center_size(
                                    Pos2::new(rect.left() + 16.0, rect.center().y),
                                    Vec2::splat(22.0),
                                ),
                                photo,
                                l.chars().next().unwrap_or('?'),
                                false,
                                false,
                            );
                            let p = style::palette();
                            let nom = c::une_ligne(
                                ui.painter(),
                                l,
                                style::police(style::T_TEXTE, style::Graisse::Moyen),
                                p.texte,
                                rect.width() - 34.0 - 72.0,
                            );
                            ui.painter().galley(
                                Pos2::new(rect.left() + 34.0, rect.center().y - nom.size().y / 2.0),
                                nom,
                                p.texte,
                            );
                            // En direct : point rouge et spectateurs (chiffres en Space Grotesk).
                            if let Some(v) = viewers {
                                let r = ui.painter().text(
                                    Pos2::new(rect.right() - 10.0, rect.center().y),
                                    egui::Align2::RIGHT_CENTER,
                                    crate::login::format_viewers(v),
                                    style::chiffres(style::T_PETIT),
                                    p.discret,
                                );
                                ui.painter().circle_filled(
                                    Pos2::new(r.left() - 7.0, rect.center().y),
                                    3.0,
                                    p.live,
                                );
                            }
                            if resp.clicked() {
                                clicked = Some(l.clone());
                            }
                        }
                    });
            });
        self.multi_hover = clicked.is_none()
            && ctx
                .input(|i| i.pointer.hover_pos())
                .is_some_and(|p| area.response.rect.contains(p));
        (sel.and_then(|i| rows.get(i).cloned()), clicked)
    }

    /// Une vignette : vidéo (ou chargement, ou message). Au survol : nom de la chaîne, son et volume, retrait.
    /// Un clic sur la vignette lui donne le son ; celle qui l'a est entourée de la couleur d'accent (contour à angles
    /// droits, exactement sur l'image).
    fn multi_tile(
        &self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        idx: usize,
        rect: Rect,
        avatar: Option<egui::TextureId>,
        actions: &mut Vec<(u64, TileAction)>,
    ) -> Option<egui::Response> {
        let tr = crate::i18n::tr;
        let s = self.multi.get(idx)?;
        let audible = self.multi_audio.contains(&s.id);
        let resp = ui.interact(rect, egui::Id::unique(("multi_tile", s.id)), Sense::click());
        let dragging = self.multi_drag.is_some();
        // Live tenu à la souris : sa place reste vide (il est dessiné sous le pointeur, voir `multi_drag_ui`).
        if self.multi_drag.is_some_and(|(id, _)| id == s.id) {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(TILE_RADIUS), t::SURFACE_1());
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(TILE_RADIUS),
                egui::Stroke::new(1.0, t::BORDER_HOVER()),
                egui::StrokeKind::Inside,
            );
            return Some(resp);
        }
        let video = snap(
            crate::app::logique::lecteur::fit_ratio(rect, s.ratio),
            ctx.pixels_per_point(),
        );
        let audio_only = self.settings.multi_quality == 3;
        // Vignette à l'écran, même sous son écran d'attente : sa vidéo n'est pas coupée comme une vidéo cachée (sinon
        // un live lent à démarrer, plus de 3 s, restait sur l'attente jusqu'à 10 s de plus, faute de première image).
        if let Some(p) = &s.player {
            p.marquer_vue();
        }
        // Première image pas encore prête : l'écran d'attente d'avant reste affiché.
        match s
            .image_attendue
            .as_ref()
            .map_or(&s.state, |(avant, _)| avant)
        {
            SlotState::Playing if audio_only => {
                let ch = crate::app::vues::watch::Chargement {
                    login: &s.login,
                    avatar,
                    fond: self.thumbs.ambiance(&s.login).map(|a| a.texture),
                    attente: false,
                };
                crate::app::vues::watch::paint_chargement(
                    ui,
                    rect,
                    tr("Audio du live uniquement"),
                    &ch,
                );
            }
            SlotState::Playing => {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(TILE_RADIUS), Color32::BLACK);
                if let Some(p) = &s.player {
                    p.paint(ui, video);
                }
            }
            SlotState::Checking | SlotState::Starting => {
                let ch = crate::app::vues::watch::Chargement {
                    login: &s.login,
                    avatar,
                    fond: self.thumbs.ambiance(&s.login).map(|a| a.texture),
                    attente: true,
                };
                crate::app::vues::watch::paint_chargement(ui, rect, tr("Connexion en cours"), &ch);
            }
            SlotState::Switching => {
                let ch = crate::app::vues::watch::Chargement {
                    login: &s.login,
                    avatar,
                    fond: self.thumbs.ambiance(&s.login).map(|a| a.texture),
                    attente: true,
                };
                crate::app::vues::watch::paint_chargement(
                    ui,
                    rect,
                    tr("Changement de qualité…"),
                    &ch,
                );
            }
            // Erreur : même écran que l'attente (photo, nom), le message dessous, sans anneau.
            SlotState::Error(msg) => {
                let ch = crate::app::vues::watch::Chargement {
                    login: &s.login,
                    avatar,
                    fond: self.thumbs.ambiance(&s.login).map(|a| a.texture),
                    attente: false,
                };
                crate::app::vues::watch::paint_chargement(ui, rect, msg, &ch);
            }
        }
        // Contour d'accent : quelques secondes après un changement de son, puis il s'efface en fondu.
        let outline_k = self.multi_audio_at.map_or(0.0, |at| {
            let left = OUTLINE_SHOWN - at.elapsed().as_secs_f32();
            let fade = t::anim_secs(ctx, OUTLINE_FADE);
            if left <= 0.0 {
                0.0
            } else {
                ctx.request_repaint_after(Duration::from_secs_f32(
                    (left - fade).max(0.0).max(1.0 / 60.0),
                ));
                if fade > 0.0 {
                    (left / fade).clamp(0.0, 1.0)
                } else {
                    1.0
                }
            }
        });
        if audible && self.multi.len() > 1 && outline_k > 0.0 {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(TILE_RADIUS),
                egui::Stroke::new(2.0, t::ACCENT().gamma_multiply(outline_k)),
                // Autour de la vignette, sur le fond de la page : l'accent noir du thème Clair resterait invisible sur la
                // vidéo.
                egui::StrokeKind::Outside,
            );
        }
        if resp.clicked() {
            actions.push((s.id, TileAction::Choisir));
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, s.login.as_str()));

        // Molette au-dessus d'une vignette : son volume (réglage « Molette de la souris sur la vidéo = volume »).
        let hovered = !dragging && ui.rect_contains_pointer(rect);
        if hovered && self.settings.wheel_volume {
            let d = ctx.input(|i| i.smooth_scroll_delta.y);
            let speed = ctx.options(|o| o.input_options.line_scroll_speed);
            if d != 0.0 && speed > 0.0 {
                // Le défilement lissé arrive par petits morceaux : ils s'additionnent jusqu'à un point de volume entier.
                let acc_id = egui::Id::unique(("multi_wheel", s.id));
                let acc = ctx.data(|m| m.get_temp::<f32>(acc_id)).unwrap_or(0.0) + d / speed * 5.0;
                let whole = acc.trunc();
                ctx.data_mut(|m| m.insert_temp(acc_id, acc - whole));
                if whole != 0.0 {
                    let v = (f32::from(s.volume) + whole)
                        .clamp(0.0, f32::from(self.settings.volume_max));
                    actions.push((s.id, TileAction::Volume(v as u8)));
                }
            }
        }

        // Surcouches au survol (toujours sombres, quel que soit le thème) : retrait en haut à droite ; en bas comme sur le
        // lecteur, à gauche le son et le volume, à droite le nom de la chaîne et le plein écran.
        let k = t::motion::eased(
            ctx,
            egui::Id::unique(("multi_bar", s.id)),
            hovered,
            t::motion::CONTROLS,
        );
        if k <= 0.0 {
            return Some(resp);
        }
        // Dégradés sombres en haut et en bas de la vignette : les commandes blanches restent lisibles sur une image
        // claire.
        let fondu = |a: f32| (a * k).round() as u8;
        // Hauteurs bornées à un tiers de la vignette (les petites vignettes du Focus gardent leur image).
        let h_haut = (TILE_BTN + 48.0).min(rect.height() / 3.0);
        let h_bas = (TILE_BTN + 72.0).min(rect.height() / 2.0);
        c::degrade_video(
            ui.painter(),
            Rect::from_min_size(rect.min, Vec2::new(rect.width(), h_haut)),
            fondu(160.0),
            0,
        );
        c::degrade_video(
            ui.painter(),
            Rect::from_min_max(
                Pos2::new(rect.left(), rect.bottom() - h_bas),
                rect.right_bottom(),
            ),
            0,
            fondu(210.0),
        );
        // Retrait du live : en haut à droite.
        let mut haut_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(
                    Pos2::new(rect.right() - 8.0 - TILE_BTN, rect.top() + 8.0),
                    Vec2::splat(TILE_BTN),
                ))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        haut_ui.set_opacity(k);
        if c::bouton_video(&mut haut_ui, Icone::Fermer, tr("Retirer ce live")).clicked() {
            actions.push((s.id, TileAction::Remove));
        }
        let bar = Rect::from_min_size(
            Pos2::new(rect.left() + 8.0, rect.bottom() - 8.0 - TILE_BTN),
            Vec2::new(rect.width() - 16.0, TILE_BTN),
        );
        let mut bar_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bar)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        bar_ui.set_opacity(k);
        bar_ui.spacing_mut().item_spacing.x = style::espace(1);
        let (icon, tip) = if audible {
            (Icone::Volume, tr("Couper le son"))
        } else {
            (Icone::Muet, tr("Écouter ce live"))
        };
        if c::bouton_video(&mut bar_ui, icon, tip).clicked() {
            actions.push((
                s.id,
                if audible {
                    TileAction::Mute
                } else {
                    TileAction::Listen
                },
            ));
        }
        if rect.width() >= 300.0 {
            let mut v = s.volume;
            if c::curseur_volume(
                &mut bar_ui,
                &mut v,
                self.settings.volume_max,
                TILE_SLIDER_W,
                Color32::WHITE,
            ) {
                actions.push((s.id, TileAction::Volume(v)));
            }
        }
        let plein = self.fullscreen;
        let fenetre_seule = self.multi_fenetre && !plein;
        bar_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (fi, ftip) = if plein {
                (Icone::QuitterPleinEcran, tr("Quitter le plein écran"))
            } else {
                (Icone::PleinEcran, tr("Plein écran"))
            };
            if c::bouton_video(ui, fi, ftip).clicked() {
                actions.push((s.id, TileAction::PleinEcran));
            }
            // « Remplir la fenêtre » : le retour à la page est sur chaque vignette (et Échap).
            if fenetre_seule
                && c::bouton_video(ui, Icone::Reduire, tr("Revenir à la page")).clicked()
            {
                actions.push((s.id, TileAction::QuitterFenetre));
            }
            egui::Frame::new()
                .fill(Color32::from_black_alpha(150))
                .corner_radius(CornerRadius::same(t::RADIUS_PILL))
                .inner_margin(egui::Margin::symmetric(10, 3))
                .show(ui, |ui| {
                    // Nom puis spectateurs : de droite à gauche, le nombre d'abord (le nom est tronqué en premier).
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if let Some(v) = self.spectateurs_de(&s.login) {
                        ui.label(
                            RichText::new(crate::login::format_viewers(v))
                                .font(style::chiffres(style::T_PETIT))
                                .color(Color32::from_white_alpha(190)),
                        );
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(&s.login)
                                .font(style::police(style::T_PETIT, style::Graisse::Moyen))
                                .color(Color32::WHITE),
                        )
                        .truncate(),
                    );
                });
        });
        Some(resp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> Rect {
        Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(1600.0, 900.0))
    }

    #[test]
    fn grille_des_vignettes() {
        assert!(tile_rects(area(), 0).is_empty());
        for n in 1..=MULTI_MAX {
            let r = tile_rects(area(), n);
            assert_eq!(r.len(), n);
            for (i, a) in r.iter().enumerate() {
                assert!(
                    area().expand(0.5).contains_rect(*a),
                    "{n} lives : vignette {i} hors de la zone"
                );
                assert!(
                    (a.width() / a.height() - 16.0 / 9.0).abs() < 0.02,
                    "format 16:9"
                );
                for b in r.iter().skip(i + 1) {
                    assert!(
                        !a.shrink(1.0).intersects(*b),
                        "{n} lives : vignettes superposées"
                    );
                }
            }
        }
        // Deux lives côte à côte dans une zone large, l'un sous l'autre dans une zone haute.
        let wide = tile_rects(area(), 2);
        assert!((wide[0].top() - wide[1].top()).abs() < 1.0);
        let tall = tile_rects(
            Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(700.0, 900.0)),
            2,
        );
        assert!((tall[0].left() - tall[1].left()).abs() < 1.0);
        // Trois lives : le troisième est centré sous les deux premiers.
        let three = tile_rects(area(), 3);
        assert!((three[2].center().x - area().center().x).abs() < 1.0);
    }

    #[test]
    fn disposition_focus() {
        let zones = [
            area(),
            Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(900.0, 900.0)),
        ];
        for zone in zones {
            for n in 1..=MULTI_MAX {
                let r = focus_rects(zone, n);
                assert_eq!(r.len(), n);
                for (i, a) in r.iter().enumerate() {
                    assert!(
                        zone.expand(0.5).contains_rect(*a),
                        "{n} lives : {i} hors zone"
                    );
                    assert!((a.width() / a.height() - 16.0 / 9.0).abs() < 0.02);
                    for b in r.iter().skip(i + 1) {
                        assert!(!a.shrink(1.0).intersects(*b), "{n} lives : superposées");
                    }
                }
                // Le live en grand est plus grand que ceux de la colonne, qui ont tous la même taille.
                for s in r.iter().skip(1) {
                    assert!(r[0].width() > s.width());
                    assert!((s.width() - r[r.len() - 1].width()).abs() < 0.5);
                }
            }
        }
    }

    /// Pendant un glissement, la taille en pixels de la vidéo ne change jamais (sinon libmpv recalcule ses filtres).
    #[test]
    fn taille_en_pixels_stable_pendant_un_glissement() {
        for ppp in [1.0_f32, 1.1, 1.25, 1.5, 1.65] {
            let size = Vec2::new(640.37, 360.21);
            let first = snap(Rect::from_min_size(egui::pos2(0.0, 0.0), size), ppp);
            let px = (first.width() * ppp).round();
            for i in 0..400 {
                let x = i as f32 * 0.37;
                let r = snap(
                    Rect::from_min_size(egui::pos2(17.0 + x, 9.0 + x * 0.5), size),
                    ppp,
                );
                assert!(
                    (r.width() * ppp - px).abs() < 0.01,
                    "ppp {ppp}, décalage {x} : {} au lieu de {px}",
                    r.width() * ppp
                );
                assert!(
                    (r.min.x * ppp - (r.min.x * ppp).round()).abs() < 0.01,
                    "coin sur un pixel"
                );
            }
        }
    }

    #[test]
    fn vignette_visee_au_lacher() {
        let r = tile_rects(area(), 4);
        let places: Vec<(u64, Rect)> = r
            .iter()
            .enumerate()
            .map(|(i, x)| (i as u64 + 1, *x))
            .collect();
        // Pointeur sur la 4e vignette en tenant la 1re : la 4e est visée.
        assert_eq!(
            drop_target(&places, 1, r[3].center()).map(|(id, _)| id),
            Some(4)
        );
        // Pointeur sur sa propre place ou entre deux vignettes : rien.
        assert_eq!(drop_target(&places, 1, r[0].center()), None);
        let gap = Pos2::new((r[0].right() + r[1].left()) / 2.0, r[0].center().y);
        assert_eq!(drop_target(&places, 1, gap), None);
    }
}
