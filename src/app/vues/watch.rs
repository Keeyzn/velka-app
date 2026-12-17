//! Page lecteur : vidéo dans une card, chat à côté, infos du stream dessous.
//! Modes : normal, plein écran (F) et picture-in-picture (P).
use crate::app::{VelkaApp, View, WatchState};
use crate::i18n::tr;
use crate::twitch::{format_duration, LiveStatus};
use crate::ui::composants as c;
use crate::ui::icones::Icone;
use crate::ui::style::{self, Graisse};
use crate::ui::theme as t;
use eframe::egui::{
    self, pos2, vec2, Color32, CornerRadius, CursorIcon, Margin, Pos2, Rect, RichText, Sense, Vec2,
    ViewportCommand,
};
use std::time::{Duration, Instant};

/// Marge intérieure de la carte d'infos sous la vidéo.
const MARGE_INFO: f32 = 16.0;
/// Hauteur de la carte d'infos sous la vidéo : nom, titre, jeu et spectateurs (68), plus ses marges.
const INFO_HEIGHT: f32 = 68.0 + 2.0 * MARGE_INFO;
/// Marge verticale de la carte d'infos sur une ligne (chat fermé : la vidéo prend la place gagnée).
const MARGE_INFO_COMPACTE: f32 = 8.0;
/// Hauteur de la carte d'infos sur une ligne : le bouton Favori (36) et ses marges.
const INFO_HEIGHT_COMPACTE: f32 = 36.0 + 2.0 * MARGE_INFO_COMPACTE;
/// Espace entre la vidéo et ses infos.
const ECART_INFO: f32 = 16.0;
/// Largeur minimale du chat (points) : en dessous, les messages ne seraient plus lisibles.
const CHAT_MIN_W: f32 = 240.0;
/// Distance (points) à tirer encore au-delà de la largeur minimale pour que le chat se ferme.
const CHAT_CLOSE_PULL: f32 = 90.0;
const GAP: f32 = 12.0;
/// Épaisseur de la zone de redimensionnement du PiP.
const EDGE: f32 = 8.0;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Normal,
    Fullscreen,
    Pip,
}

/// Hauteur commune des contrôles de la barre du bas (boutons carrés et sélecteur de qualité).
const BAR_H: f32 = 36.0;
/// Largeurs de la barre du bas (points) sous lesquelles des commandes sont retirées, une à une : la barre complète en
/// demande environ 344 (qualité réduite à son icône), chaque bouton retiré en libère 40. Restent toujours lecture,
/// son, options et plein écran. Volume : molette et clavier ; PiP : clavier ; chat : bouton de son en-tête ; qualité :
/// Réglages.
const BARRE_SANS_CURSEUR: f32 = 400.0;
const BARRE_SANS_PIP: f32 = 300.0;
const BARRE_SANS_CHAT: f32 = 250.0;
const BARRE_SANS_QUALITE: f32 = 210.0;

/// Dégradé vertical noir sur `rect` (opacité `from` en haut, `to` en bas, 0 à 255), sous les barres de contrôles.
fn scrim(ctx: &egui::Context, id: &'static str, rect: Rect, from: u8, to: u8) {
    if from == 0 && to == 0 {
        return;
    }
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Middle,
        egui::Id::unique(id),
    ));
    c::degrade_video(&painter, rect, from, to);
}

/// Ce que montre l'écran de connexion à un live : la chaîne, sa photo et le fond flou tiré de son aperçu.
pub(in crate::app) struct Chargement<'a> {
    pub login: &'a str,
    pub avatar: Option<egui::TextureId>,
    pub fond: Option<egui::TextureId>,
    /// Vrai pendant une attente (connexion, qualité, actualisation) : anneau qui tourne, apparition après un court
    /// délai. Faux pour un état durable (audio seul) : photo et texte tout de suite, anneau fixe.
    pub attente: bool,
}

/// Lueur du lecteur : deux grandes taches de lumière douces aux couleurs vives du live (`thumbs::Ambiance::vives`),
/// en haut à gauche et en bas à droite de `zone` (toute la fenêtre). Peinte sur le fond de la page, sous la barre
/// latérale, le chat et les cartes, dont le remplissage la laisse passer (`style::film`). `k` : fondu d'apparition.
pub(in crate::app) fn paint_lueur(
    painter: &egui::Painter,
    zone: Rect,
    (vives, k): ([Color32; 2], f32),
) {
    if k <= 0.0 || !zone.is_positive() {
        return;
    }
    // Sur un fond blanc, une couleur peu opaque devient un pastel à peine visible : bien plus forte en Clair.
    let force = if style::palette().fond.r() < 128 {
        0.5
    } else {
        0.75
    } * k;
    let rayon = zone.size().length() * 0.62;
    let mut m = egui::Mesh::default();
    for (c, (fx, fy)) in vives.into_iter().zip([(0.18, 0.22), (0.82, 0.8)]) {
        tache(
            &mut m,
            zone.min + Vec2::new(zone.width() * fx, zone.height() * fy),
            rayon,
            c.gamma_multiply(force),
        );
    }
    painter.add(m);
}

/// Disque de lumière : `c` au centre, 40 % de `c` à mi-rayon, transparent au bord (chute douce, sans arête).
fn tache(m: &mut egui::Mesh, centre: Pos2, rayon: f32, c: Color32) {
    const N: u32 = 64;
    let base = m.vertices.len() as u32;
    m.colored_vertex(centre, c);
    for (f, couleur) in [(0.5, c.gamma_multiply(0.4)), (1.0, Color32::TRANSPARENT)] {
        for i in 0..N {
            let a = std::f32::consts::TAU * i as f32 / N as f32;
            m.colored_vertex(centre + rayon * f * Vec2::new(a.cos(), a.sin()), couleur);
        }
    }
    for i in 0..N {
        let j = (i + 1) % N;
        let (m0, m1, e0, e1) = (
            base + 1 + i,
            base + 1 + j,
            base + 1 + N + i,
            base + 1 + N + j,
        );
        m.add_triangle(base, m0, m1);
        m.add_triangle(m0, e0, m1);
        m.add_triangle(m1, e0, e1);
    }
}

/// Écran de connexion à un live (« Connexion en cours »), à la place de l'image : aperçu du live flou et assombri,
/// photo de la chaîne entourée d'un anneau de couleur qui tourne, nom et état dessous.
pub(in crate::app) fn paint_chargement(ui: &egui::Ui, rect: Rect, text: &str, ch: &Chargement) {
    let ctx = ui.ctx();
    let time = ctx.input(|i| i.time);
    let p = ui.painter_at(rect);
    // Fond : l'aperçu du live réduit à quelques pixels puis étiré (flou naturel), assombri ; noir sinon.
    p.rect_filled(rect, CornerRadius::ZERO, Color32::BLACK);
    if let Some(tex) = ch.fond {
        p.image(
            tex,
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        p.rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(150));
    }
    // Apparition en fondu après un court délai (une connexion rapide ne fait rien clignoter).
    let k = if ch.attente {
        let age = loader_age(ctx, time);
        let fade = f64::from(t::anim_secs(ctx, LOADER_FADE)).max(0.001);
        ctx.request_repaint();
        (((age - LOADER_DELAY) / fade).clamp(0.0, 1.0)) as f32
    } else {
        1.0
    };
    if k <= 0.0 {
        return;
    }
    let bouge = ch.attente && t::moves(ctx);
    // Accent clair (celui des thèmes sombres) : lisible sur le fond sombre, quel que soit le thème.
    let accent = style::palette_de(1, false).accent.gamma_multiply(k);
    let blanc = Color32::WHITE.gamma_multiply(k);
    let discret = Color32::from_white_alpha((170.0 * k) as u8);
    let initiale = ch.login.chars().next().unwrap_or('?');
    // Photo de la chaîne au centre, anneau qui tourne autour, nom et état dessous.
    let cote = (rect.width().min(rect.height()) * 0.2).clamp(32.0, 80.0);
    let montre_texte = rect.height() >= 150.0 && rect.width() >= 160.0;
    let groupe = cote + 16.0 + if montre_texte { 52.0 } else { 0.0 };
    let centre = pos2(
        rect.center().x,
        rect.center().y - groupe / 2.0 + cote / 2.0 + 8.0,
    );
    c::avatar(
        &p,
        Rect::from_center_size(centre, vec2(cote, cote)),
        ch.avatar,
        initiale,
        false,
        false,
    );
    let r = cote / 2.0 + 8.0;
    p.circle_stroke(
        centre,
        r,
        egui::Stroke::new(3.0, Color32::from_white_alpha((40.0 * k) as u8)),
    );
    let debut = if bouge {
        (time * 1.4) as f32 * std::f32::consts::TAU
    } else {
        0.0
    };
    let points: Vec<Pos2> = (0..=32)
        .map(|i| {
            let a = debut + i as f32 / 32.0 * std::f32::consts::FRAC_PI_2 * 1.5;
            centre + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    if ch.attente {
        p.add(egui::Shape::line(points, egui::Stroke::new(3.0, accent)));
    }
    if montre_texte {
        let y = centre.y + r + style::espace(4);
        let nom = c::une_ligne(
            &p,
            ch.login,
            style::police(style::T_TITRE, Graisse::Gras),
            blanc,
            rect.width() - 32.0,
        );
        let w = nom.size().x;
        let h = nom.size().y;
        p.galley(pos2(rect.center().x - w / 2.0, y), nom, blanc);
        // État (ou message d'erreur) centré, sur plusieurs lignes si besoin.
        let mut job = egui::text::LayoutJob::simple(
            text.to_owned(),
            style::police(style::T_PETIT, Graisse::Moyen),
            discret,
            rect.width() - 32.0,
        );
        job.halign = egui::Align::Center;
        p.galley(
            pos2(rect.center().x, y + h + 4.0),
            p.layout_job(job),
            discret,
        );
    }
}

/// Délai (secondes) avant que la photo et le texte d'un chargement apparaissent, et durée de leur fondu.
const LOADER_DELAY: f64 = 0.25;
const LOADER_FADE: f32 = 0.15;

/// Secondes écoulées depuis le début de l'attente en cours. Une attente est continue tant que le placeholder est dessiné
/// à chaque image ; s'il disparaît plus de 0,25 s, la suivante repart de zéro.
fn loader_age(ctx: &egui::Context, now: f64) -> f64 {
    let id = egui::Id::unique("loader_since");
    let (first, last) =
        ctx.data_mut(|d| *d.get_temp_mut_or_insert_with::<(f64, f64)>(id, || (now, now)));
    let first = if now - last > 0.25 { now } else { first };
    ctx.data_mut(|d| d.insert_temp(id, (first, now)));
    now - first
}

impl VelkaApp {
    fn mode(&self) -> Mode {
        if self.pip {
            Mode::Pip
        } else if self.fullscreen {
            Mode::Fullscreen
        } else {
            Mode::Normal
        }
    }

    pub(in crate::app) fn watch_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let chat_opts = crate::ui::chat::ChatOpts {
            scale: self.settings.chat_font_scale,
            timestamps: self.settings.chat_timestamps,
            badges: self
                .chat_extras
                .clone()
                .filter(|_| self.settings.chat_badges),
            followers_locked: self.followers_locked(),
        };
        let mode = self.mode();
        self.cur_anim = self.expand_progress(ctx);
        let fade = self.cur_anim.map(|(_, k)| k);
        let mut to_send: Option<String> = None;
        // Chat replié : l'ancien bouton « Chat » de la barre est remplacé par une flèche en haut du chat
        // (et une languette sur le bord de la vidéo pour le rouvrir), avec un glissement animé.
        let mut chat_open = self.settings.chat_visible;
        // VOD : pas de chat (pas de replay), la vidéo prend toute la largeur.
        let vod = self.watch.as_ref().is_some_and(|w| w.vod.is_some());
        if mode == Mode::Normal && !vod {
            let left = self.settings.chat_left;
            let panel = if left {
                egui::Panel::left("chat_panel")
            } else {
                egui::Panel::right("chat_panel")
            };
            let mut hide_chat = false;
            let mut changer_cote = false;
            // Séparateur du chat : le chat se rétrécit jusqu'à CHAT_MIN_W (messages lisibles), puis le séparateur se bloque ;
            // il faut continuer à tirer sur CHAT_CLOSE_PULL pour que le chat se ferme (il s'estompe pendant ce temps).
            let edge_id = egui::Id::unique("chat_edge_x");
            let drag_id = egui::Id::unique("chat_edge_drag");
            let area_rect = ui.max_rect();
            let mut pull = 0.0_f32;
            if chat_open {
                let (pressed, down, pos) = ctx.input(|i| {
                    (
                        i.pointer.primary_pressed(),
                        i.pointer.primary_down(),
                        i.pointer.interact_pos(),
                    )
                });
                let edge: Option<f32> = ctx.data(|d| d.get_temp(edge_id));
                let mut dragging: bool = ctx.data(|d| d.get_temp(drag_id)).unwrap_or(false);
                if pressed {
                    dragging = matches!((pos, edge), (Some(p), Some(e)) if (p.x - e).abs() <= 6.0);
                }
                if !down {
                    dragging = false;
                }
                if let (true, Some(p)) = (dragging, pos) {
                    let raw = if left {
                        p.x - area_rect.left()
                    } else {
                        area_rect.right() - p.x
                    };
                    pull = (CHAT_MIN_W - raw).max(0.0);
                }
                ctx.data_mut(|d| d.insert_temp(drag_id, dragging));
                if dragging {
                    ctx.request_repaint();
                }
            }
            let pull_k = 1.0 - 0.55 * (pull / CHAT_CLOSE_PULL).clamp(0.0, 1.0);
            let was_open = chat_open;
            // Séparateur d'origine, mais plus marqué au survol et pendant qu'on modifie la largeur du chat. Les couleurs
            // du contenu du chat restent celles d'avant (rétablies dans le panneau).
            let (old_hover, old_active) = (
                ui.visuals().widgets.hovered.fg_stroke,
                ui.visuals().widgets.active.fg_stroke,
            );
            ui.visuals_mut().widgets.hovered.fg_stroke =
                egui::Stroke::new(2.0, style::palette().discret);
            ui.visuals_mut().widgets.active.fg_stroke =
                egui::Stroke::new(3.0, style::palette().texte);
            let out = panel
                .drag_to_open(false)
                .resizable(true)
                .show_separator_line(false)
                .default_size(self.settings.chat_width)
                .size_range(CHAT_MIN_W..=800.0)
                .frame(egui::Frame::NONE.inner_margin(Margin::same(GAP as i8)))
                .show_collapsible(ui, &mut chat_open, |ui| {
                    ui.visuals_mut().widgets.hovered.fg_stroke = old_hover;
                    ui.visuals_mut().widgets.active.fg_stroke = old_active;
                    egui::Frame::new()
                        .fill(style::film(style::palette().surface))
                        .corner_radius(CornerRadius::same(style::R_CARTE))
                        .inner_margin(16.0)
                        .show(ui, |ui| {
                            ui.set_min_size(ui.available_size().max(Vec2::ZERO));
                            let content_k = fade.unwrap_or(1.0) * pull_k;
                            if content_k < 1.0 {
                                ui.set_opacity(content_k);
                            }
                            // « Chat du live » à gauche ; à droite, changer le chat de côté (le panneau montre le côté
                            // d'arrivée) puis le replier (vers le bord où il se range).
                            ui.horizontal(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = style::espace(1);
                                        let (replier, cote) = if left {
                                            (Icone::ReplierGauche, Icone::PanneauDroit)
                                        } else {
                                            (Icone::ReplierDroite, Icone::BarreLaterale)
                                        };
                                        if c::bouton_icone(ui, replier, tr("Replier le chat"), true)
                                            .clicked()
                                        {
                                            hide_chat = true;
                                        }
                                        if c::bouton_icone(
                                            ui,
                                            cote,
                                            tr("Changer le côté du chat"),
                                            true,
                                        )
                                        .clicked()
                                        {
                                            changer_cote = true;
                                        }
                                        // Titre ensuite, dans la place restante, coupé par « … » (langue longue, chat
                                        // étroit) : il passait sous les boutons.
                                        ui.with_layout(
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(tr("Chat du live"))
                                                            .font(style::police(
                                                                style::T_TEXTE,
                                                                Graisse::Gras,
                                                            ))
                                                            .color(style::palette().texte),
                                                    )
                                                    .truncate(),
                                                );
                                            },
                                        );
                                    },
                                );
                            });
                            ui.add_space(style::espace(1));
                            to_send = crate::ui::chat::show(
                                ui,
                                &self.chat,
                                &mut self.emotes,
                                &mut self.chat_jump,
                                &mut self.chat_input,
                                &mut self.chat_reply,
                                &chat_opts,
                            );
                        });
                });
            if let Some(o) = out {
                // Largeur mémorisée seulement quand le panneau est entièrement ouvert.
                if chat_open && self.settings.chat_visible {
                    self.settings.chat_width = o.response.rect.width();
                }
                // Position du séparateur, pour repérer le début d'un tirage à la prochaine image.
                let pr = o.response.rect;
                let x = if left { pr.right() } else { pr.left() };
                ctx.data_mut(|d| d.insert_temp(edge_id, x));
            }
            // Séparateur d'origine rétabli (voir plus haut : couleur d'accent seulement au survol et pendant le tirage).
            ui.visuals_mut().widgets.hovered.fg_stroke = old_hover;
            ui.visuals_mut().widgets.active.fg_stroke = old_active;
            // Le panneau se replie de lui-même dès que le séparateur passe sous la largeur minimale : on s'y oppose tant que
            // l'utilisateur n'a pas tiré CHAT_CLOSE_PULL de plus (le séparateur reste bloqué, le chat s'estompe).
            if was_open && !chat_open && !hide_chat && pull < CHAT_CLOSE_PULL {
                chat_open = true;
            }
            if hide_chat {
                chat_open = false;
            }
            if changer_cote {
                self.settings.chat_left = !self.settings.chat_left;
            }
            self.settings.chat_visible = chat_open;
        }
        let margin = if mode == Mode::Normal {
            Margin::same(GAP as i8)
        } else {
            Margin::ZERO
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.inner_margin(margin))
            .show(ui, |ui| {
                if let Some(m) = self.watch_ui(ui, ctx, mode) {
                    to_send = Some(m);
                }
            });
        if let Some(m) = to_send {
            self.send_chat(&m);
        }
    }

    /// Dessine la vidéo et ses surcouches ; renvoie un message de chat à envoyer (surimpression).
    fn watch_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, mode: Mode) -> Option<String> {
        let chat_opts = crate::ui::chat::ChatOpts {
            scale: self.settings.chat_font_scale,
            timestamps: self.settings.chat_timestamps,
            badges: self
                .chat_extras
                .clone()
                .filter(|_| self.settings.chat_badges),
            followers_locked: self.followers_locked(),
        };
        let avail = ui.available_rect_before_wrap();
        // Colonne vidéo + infos : même retrait à gauche et en bas que le contenu du chat (bord de la
        // zone de saisie), pour que tout soit aligné ; l'écart avec le chat reste inchangé.
        let avail = if mode == Mode::Normal {
            Rect::from_min_max(
                avail.min + Vec2::new(GAP, 0.0),
                avail.max - Vec2::new(0.0, GAP),
            )
        } else {
            avail
        };
        let vod = self.watch.as_ref().and_then(|w| w.vod.clone());
        // Chat fermé (ou VOD, sans chat) : infos sur une seule ligne, la vidéo s'agrandit d'autant.
        let compacte = !self.settings.chat_visible || vod.is_some();
        let info_h = if compacte {
            INFO_HEIGHT_COMPACTE
        } else {
            INFO_HEIGHT
        };
        let (rect, info_rect) = if mode == Mode::Normal {
            split_video_info(avail, info_h)
        } else {
            (avail, None)
        };

        // La vidéo prend toujours le format du live, la carte d'infos se colle dessous et l'ensemble est centré dans la
        // place disponible.
        let (rect, info_rect) = match info_rect {
            Some(_) if mode == Mode::Normal => {
                let v = self.fit_video_rect(ctx, rect);
                let group_h = v.height() + ECART_INFO + info_h;
                let top = (avail.top() + (avail.height() - group_h) / 2.0).max(avail.top());
                let v = Rect::from_min_size(Pos2::new(v.left(), top.round()), v.size());
                let iw = v.width().max(avail.width().min(520.0));
                let ix = (v.center().x - iw / 2.0)
                    .clamp(avail.left(), (avail.right() - iw).max(avail.left()));
                (
                    v,
                    Some(Rect::from_min_size(
                        Pos2::new(ix, v.bottom() + ECART_INFO),
                        Vec2::new(iw, info_h),
                    )),
                )
            }
            _ => (rect, info_rect),
        };
        self.last_video_rect = rect;
        self.shown_video_rect = rect;
        // Agrandissement depuis le mini-lecteur : la vidéo glisse jusqu'à sa place.
        // Les bandes autour de l'image (format du live, taille de la fenêtre) sont dessinées ici, pas par mpv : changer la
        // couleur de fond de mpv recompile ses filtres (environ 200 ms d'arrêt à chaque passage en plein écran). mpv
        // reçoit donc seulement le rectangle de l'image, et son fond reste toujours celui de l'application.
        let ratio = self.video_ratio(ctx);
        if let Some(p) = &self.player {
            let bg_id = egui::Id::unique("video_bg");
            let mpv_bg = style::palette().fond;
            if ctx.data(|d| d.get_temp::<Color32>(bg_id)) != Some(mpv_bg) {
                p.set_background(mpv_bg);
                ctx.data_mut(|d| d.insert_temp(bg_id, mpv_bg));
            }
        }
        // Agrandissement depuis le mini-lecteur ou plein écran : la vidéo glisse jusqu'à sa place.
        if let Some((from, k)) = self.cur_anim {
            let r = Rect::from_min_max(from.min.lerp(rect.min, k), from.max.lerp(rect.max, k));
            self.shown_video_rect = r;
            ui.painter()
                .rect_filled(r, CornerRadius::ZERO, Color32::BLACK);
            if let Some(p) = &self.player {
                p.paint(ui, crate::app::logique::lecteur::fit_ratio(r, ratio));
            }
            return None;
        }
        // Vidéo à angles droits dans tous les modes (choix de l'utilisateur, 01/12/2026).
        // Bandes : couleur de fond de l'application ; noir en plein écran et en PiP.
        let bg = if mode == Mode::Normal {
            style::palette().fond
        } else {
            Color32::BLACK
        };
        ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
        // Live terminé ou en erreur : mpv est arrêté mais sa texture garde la dernière image ; elle n'est plus
        // dessinée (sinon un morceau du live reste visible autour du message).
        let arrete = self
            .watch
            .as_ref()
            .is_some_and(|w| matches!(w.state, WatchState::Error(_)));
        if let (Some(p), false) = (&self.player, arrete) {
            p.paint(ui, crate::app::logique::lecteur::fit_ratio(rect, ratio));
        }
        let w = self.watch.as_ref()?;
        // Flux lancé mais première image pas encore prête : l'écran d'attente d'avant reste affiché.
        let state = match &w.image_attendue {
            Some((avant, _)) => avant.clone(),
            None => w.state.clone(),
        };
        let (login, status, on_break) = (w.login.clone(), w.status.clone(), w.on_break);
        // Connexion, changement de qualité ou de source : grand placeholder animé à la place de l'image.
        // En audio seul (flux lancé), le même cadre reste fixe avec un simple message.
        let audio_only = self.settings.quality == 3;
        let placeholder = match &state {
            WatchState::Checking | WatchState::Starting => Some((
                match &w.vod {
                    Some(v) if v.clip => crate::i18n::tr("Chargement du clip en cours"),
                    Some(_) => crate::i18n::tr("Chargement de la VOD en cours"),
                    None => crate::i18n::tr("Connexion en cours"),
                },
                true,
            )),
            WatchState::Switching => Some((crate::i18n::tr("Changement de qualité…"), true)),
            WatchState::Refreshing => Some((crate::i18n::tr("Actualisation en cours"), true)),
            WatchState::Playing if audio_only => {
                Some((crate::i18n::tr("Audio du live uniquement"), false))
            }
            WatchState::Error(_) => None,
            WatchState::Playing => None,
        };
        if let Some((text, attente)) = placeholder {
            let ch = Chargement {
                login: &login,
                avatar: self.avatars.get(&login),
                fond: self.thumbs.ambiance(&login).map(|a| a.texture),
                attente,
            };
            paint_chargement(ui, rect, text, &ch);
        }

        // Interactions directes avec la vidéo : double-clic, déplacement et bords du PiP.
        let video = ui.interact(
            rect,
            egui::Id::unique("video_area"),
            Sense::click_and_drag(),
        );
        t::focus_ring(ui, &video, rect, 0);
        let mut resizing = false;
        if mode == Mode::Pip {
            self.pip_fit_ratio(ctx);
            if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                if let Some((dir, icon)) = t::resize_zone(rect, pos, EDGE) {
                    ctx.set_cursor_icon(icon);
                    if ctx.input(|i| i.pointer.primary_pressed()) {
                        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
                        resizing = true;
                    }
                }
            }
            if video.drag_started() && !resizing {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
        }
        // Clic = pause : le pointeur devient une main sur la vidéo (curseur normal si l'option est désactivée).
        if self.settings.click_pause
            && video.hovered()
            && ctx.output(|o| o.cursor_icon) == CursorIcon::Default
        {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        if video.double_clicked() {
            match mode {
                Mode::Pip => self.exit_pip(ctx),
                _ => self.toggle_fullscreen(ctx, !self.fullscreen),
            }
        }

        // Activité de la souris sur la vidéo.
        let hovered = ctx
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|p| rect.contains(p));

        // Molette = volume (une cran de molette = 5 %), seulement si rien n'est ouvert par-dessus la vidéo sous le
        // pointeur : Réglages et autres overlays (voile modal), menus, chat du plein écran. Les barres de contrôles
        // du lecteur, elles, laissent passer la molette.
        let molette_libre = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|p| {
            rect.contains(p)
                && ctx.layer_id_at(p).is_none_or(|l| {
                    l == ui.layer_id()
                        || [
                            "watch_top",
                            "watch_progress",
                            "watch_bottom",
                            "volume_toast",
                            "info_toast",
                            "sleep_toast",
                            "tech_info",
                            "watch_state",
                        ]
                        .iter()
                        .any(|id| l.id == egui::Id::unique(*id))
                })
        });
        if molette_libre && self.settings.wheel_volume {
            let d = ctx.input(|i| i.smooth_scroll_delta.y);
            let speed = ctx.options(|o| o.input_options.line_scroll_speed);
            if d != 0.0 && speed > 0.0 {
                self.change_volume(d / speed * 5.0);
            }
        }
        // Clic simple = pause ; attendu un instant pour ne pas gêner le double-clic (plein écran).
        if video.double_clicked() {
            self.pending_click = None;
        } else if video.clicked() && self.settings.click_pause {
            self.pending_click = Some(Instant::now());
        }
        if let Some(t0) = self.pending_click {
            if t0.elapsed() >= Duration::from_millis(280) {
                self.pending_click = None;
                self.toggle_pause();
            } else {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        }
        let moved = ctx.input(|i| i.pointer.delta() != Vec2::ZERO || i.pointer.any_pressed());
        // Réglages ouverts par-dessus le live : barres de contrôle masquées, curseur toujours visible. À la fermeture,
        // les contrôles réapparaissent puis reprennent leur délai normal.
        let under_settings = self.view == View::Settings;
        if (hovered && moved) || under_settings {
            self.controls_seen = Instant::now();
        }
        let since = self.controls_seen.elapsed();
        let playing = state == WatchState::Playing;
        // En PiP les contrôles se masquent plus vite (la fenêtre est petite).
        let hide_after = self.settings.controls_hide_after().map(|h| {
            if mode == Mode::Pip {
                h.min(Duration::from_millis(1200))
            } else {
                h
            }
        });
        let shown = hide_after.is_none_or(|h| since < h);
        let active = !under_settings && (!playing || shown);
        if let Some(h) = hide_after {
            if playing && since < h {
                ctx.request_repaint_after(h - since + Duration::from_millis(20));
            }
        }
        if playing
            && !active
            && !under_settings
            && hovered
            && mode != Mode::Pip
            && hide_after.is_some()
        {
            ctx.set_cursor_icon(CursorIcon::None);
        }
        let alpha = t::motion::eased(
            ctx,
            egui::Id::unique("controls_alpha"),
            active,
            if under_settings {
                0.0
            } else {
                t::motion::CONTROLS
            },
        );

        let (mut back, mut retry, mut restart) = (false, false, false);
        let live = matches!(&status, Some(LiveStatus::Live { .. }));
        let mut stop = false;
        let mut refresh = false;
        let mut open_chat = false;
        let (mut fs_toggle, mut pip_toggle) = (false, false);
        let mut pin_toggle = false;
        let mut volume_changed = false;
        let mut pause_toggled = false;
        // Menu « Options du lecteur » : faible latence (relance le flux) et minuteur de veille (décompte remis à zéro).
        let (mut latency_changed, mut sleep_changed) = (false, false);
        let sleep_left = self
            .sleep_deadline
            .map(|d| d.saturating_duration_since(Instant::now()));
        let mut mute_toggled = false;
        // VOD terminée : mpv s'est mis en pause sur la dernière image, le bouton passe sur « Lecture ».
        if vod.is_some() && self.vod_finie() {
            self.paused = true;
        }
        // VOD : position et durée lues dans mpv (la durée de Twitch sert tant que mpv ne la connaît pas).
        let temps_vod = vod.as_ref().map(|v| {
            let lire = |nom: &str| {
                self.player
                    .as_ref()
                    .and_then(|p| p.get_property(nom))
                    .and_then(|s| s.parse::<f64>().ok())
            };
            let duree = lire("duration")
                .filter(|d| *d > 0.0)
                .unwrap_or(v.length_secs as f64);
            (lire("time-pos").unwrap_or(0.0).clamp(0.0, duree), duree)
        });
        let mut seek_to: Option<f64> = None;
        if temps_vod.is_some() {
            // La vidéo avance : les temps affichés suivent.
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        // Mode normal : les commandes sont posées sur l'image elle-même, pas sur les bandes autour.
        let image = if mode == Mode::Normal {
            crate::app::logique::lecteur::fit_ratio(rect, ratio)
        } else {
            rect
        };
        let bar_w = (image.width() - 24.0).max(120.0);
        // Chaîne hors ligne (pas en PiP, trop petit) : écran dédié, sans ton d'erreur, avec ses propres « Retour » et
        // « Réessayer » ; les commandes du lecteur n'y servent à rien et tombaient dessus dans une petite fenêtre.
        let hors_ligne = vod.is_none()
            && mode != Mode::Pip
            && matches!(&state, WatchState::Error(m) if m.as_str() == tr("La chaîne est hors ligne."));

        if alpha > 0.0 && !hors_ligne {
            // Dégradés sombres sous les barres : les contrôles restent lisibles sur une image claire.
            let fade = |a: f32| (a * alpha).round() as u8;
            // Ombres plus hautes et plus denses près des bords (commandes lisibles sur une image claire).
            let top = Rect::from_min_size(
                image.left_top(),
                Vec2::new(image.width(), 110.0_f32.min(image.height() * 0.4)),
            );
            let bottom = Rect::from_min_max(
                Pos2::new(
                    image.left(),
                    image.bottom() - 150.0_f32.min(image.height() * 0.5),
                ),
                image.right_bottom(),
            );
            scrim(ctx, "watch_scrim_top", top, fade(170.0), 0);
            scrim(ctx, "watch_scrim_bottom", bottom, 0, fade(210.0));
            // Barre du haut : retour, arrêt, actualisation (PiP : sortir du PiP, premier plan).
            egui::Area::new(egui::Id::unique("watch_top"))
                .fixed_pos(image.left_top() + Vec2::splat(12.0))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    ui.set_opacity(alpha);
                    let _dark = t::DarkScope::enter(ui);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = style::espace(1);
                        if mode == Mode::Pip {
                            pip_toggle =
                                c::bouton_video(ui, Icone::Pip, tr("Quitter le PiP")).clicked();
                            let icone = if self.pip_on_top {
                                Icone::Epingle
                            } else {
                                Icone::EpingleBarree
                            };
                            pin_toggle = c::bouton_video(ui, icone, tr("Toujours au premier plan"))
                                .clicked();
                        } else {
                            back = c::bouton_video(ui, Icone::Retour, tr("Retour")).clicked();
                            // Sans mini-lecteur, « Retour » arrête déjà le live : « Arrêter » ferait double emploi.
                            if self.settings.mini_player {
                                stop = c::bouton_video(ui, Icone::Arreter, tr("Arrêter")).clicked();
                            }
                            if mode == Mode::Normal {
                                refresh = c::bouton_video(ui, Icone::Actualiser, tr("Actualiser"))
                                    .clicked();
                            }
                        }
                        if on_break {
                            ui.add_space(style::espace(2));
                            ui.label(
                                RichText::new(tr("Reprise dans un instant…"))
                                    .font(style::police(style::T_PETIT, Graisse::Moyen))
                                    .color(Color32::WHITE),
                            );
                        }
                    });
                });

            // VOD : barre de progression juste au-dessus de la barre du bas.
            if let (Some((pos, duree)), true) = (temps_vod, mode != Mode::Pip) {
                egui::Area::new(egui::Id::unique("watch_progress"))
                    .fixed_pos(Pos2::new(
                        image.left() + 12.0,
                        image.bottom() - 12.0 - BAR_H - 24.0,
                    ))
                    .order(egui::Order::Foreground)
                    .show(ctx, |ui| {
                        ui.set_opacity(alpha);
                        seek_to = c::barre_progression(
                            ui,
                            bar_w,
                            pos,
                            duree,
                            crate::app::vues::vod::format_position,
                        );
                    });
            }
            // Barre du bas : lecture, son, en direct ; à droite qualité, options, chat, PiP, plein écran.
            let largeur = if mode == Mode::Pip {
                (rect.width() - 24.0).max(120.0)
            } else {
                bar_w
            };
            egui::Area::new(egui::Id::unique("watch_bottom"))
                .fixed_pos(Pos2::new(
                    image.left() + 12.0,
                    image.bottom() - 12.0 - BAR_H,
                ))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    ui.set_opacity(alpha);
                    let _dark = t::DarkScope::enter(ui);
                    ui.allocate_ui_with_layout(
                        Vec2::new(largeur, BAR_H),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = style::espace(1);
                            let (pi, ptip) = if self.paused {
                                (Icone::Lecture, tr("Lecture"))
                            } else {
                                (Icone::Pause, crate::i18n::tr("Pause"))
                            };
                            pause_toggled = c::bouton_video(ui, pi, ptip).clicked();
                            let (mi, mtip) = if self.muted {
                                (Icone::Muet, tr("Réactiver le son"))
                            } else {
                                (Icone::Volume, tr("Couper le son"))
                            };
                            mute_toggled = c::bouton_video(ui, mi, mtip).clicked();
                            let large = largeur >= 560.0;
                            let curseur = if mode == Mode::Pip {
                                72.0
                            } else if large {
                                104.0
                            } else {
                                64.0
                            };
                            // Petite vidéo (fenêtre minimale à 150 %, chat large) : le curseur de volume, puis le
                            // PiP, laissent leur place aux autres commandes, qui s'empilaient sinon (volume à la
                            // molette et au clavier, PiP au clavier).
                            if (mode == Mode::Pip || largeur >= BARRE_SANS_CURSEUR)
                                && c::curseur_volume(
                                    ui,
                                    &mut self.settings.volume,
                                    self.settings.volume_max,
                                    curseur,
                                    Color32::WHITE,
                                )
                            {
                                volume_changed = true;
                            }
                            if mode == Mode::Pip {
                                return;
                            }
                            if large {
                                ui.label(
                                    RichText::new(format!("{} %", self.settings.volume))
                                        .font(style::chiffres(style::T_PETIT))
                                        .color(Color32::from_white_alpha(200)),
                                );
                            }
                            // « En direct » seulement s'il reste la place des boutons de droite (environ 300 points).
                            // VOD : temps écoulé / durée à la place de « En direct ».
                            if let (Some((pos, duree)), true) =
                                (temps_vod, ui.available_width() >= 300.0)
                            {
                                ui.add_space(style::espace(3));
                                ui.label(
                                    RichText::new(format!(
                                        "{} / {}",
                                        crate::app::vues::vod::format_position(pos),
                                        crate::app::vues::vod::format_position(duree)
                                    ))
                                    .font(style::chiffres(style::T_PETIT))
                                    .color(Color32::WHITE),
                                );
                            }
                            if live && ui.available_width() >= 400.0 {
                                ui.add_space(style::espace(3));
                                let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                                ui.painter()
                                    .circle_filled(r.center(), 4.0, style::palette().live);
                                ui.label(
                                    RichText::new(tr("En direct"))
                                        .font(style::police(style::T_PETIT, Graisse::Moyen))
                                        .color(Color32::WHITE),
                                );
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let (fi, ftip) = if mode == Mode::Fullscreen {
                                        (Icone::QuitterPleinEcran, tr("Quitter le plein écran"))
                                    } else {
                                        (Icone::PleinEcran, tr("Plein écran"))
                                    };
                                    fs_toggle = c::bouton_video(ui, fi, ftip).clicked();
                                    // Chat juste à gauche du plein écran, PiP ensuite (de droite à gauche).
                                    // Chat ouvert : il se replie aussi depuis son en-tête.
                                    if mode == Mode::Normal
                                        && vod.is_none()
                                        && (largeur >= BARRE_SANS_CHAT
                                            || !self.settings.chat_visible)
                                    {
                                        let tip = if self.settings.chat_visible {
                                            tr("Replier le chat")
                                        } else {
                                            tr("Afficher le chat")
                                        };
                                        open_chat = c::bouton_video(ui, Icone::Chat, tip).clicked();
                                    }
                                    if largeur >= BARRE_SANS_PIP {
                                        pip_toggle = c::bouton_video(
                                            ui,
                                            Icone::Pip,
                                            tr("Fenêtre flottante (PiP)"),
                                        )
                                        .clicked();
                                    }
                                    // Options du lecteur (mêmes réglages que la page Réglages).
                                    let gear = c::bouton_video(
                                        ui,
                                        Icone::Reglages,
                                        tr("Options du lecteur"),
                                    );
                                    (latency_changed, sleep_changed) =
                                        crate::app::vues::settings::player_options_menu(
                                            ui,
                                            &gear,
                                            rect,
                                            &mut self.settings.low_latency,
                                            &mut self.settings.sleep_timer,
                                            &mut self.settings.sleep_custom_min,
                                            sleep_left,
                                        );
                                    if largeur >= BARRE_SANS_QUALITE {
                                        restart = crate::app::vues::settings::quality_dropdown(
                                            ui,
                                            &mut self.settings.quality,
                                            BAR_H,
                                            largeur < 420.0,
                                        );
                                    }
                                    if egui::Popup::is_any_open(ctx) {
                                        self.controls_seen = Instant::now();
                                    }
                                },
                            );
                        },
                    );
                });
        }

        // Chat en surimpression (plein écran, si l'option est activée).
        let mut to_send = None;
        if mode == Mode::Fullscreen
            && self.settings.fullscreen_chat_overlay
            && self.settings.chat_visible
        {
            let w = self.settings.chat_width.min(rect.width() * 0.4);
            let h = (rect.height() - 160.0).max(120.0);
            egui::Area::new(egui::Id::unique("fs_chat"))
                .fixed_pos(Pos2::new(rect.right() - w - 12.0, rect.top() + 64.0))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    let _dark = t::DarkScope::enter(ui);
                    egui::Frame::new()
                        .fill(Color32::from_black_alpha(150))
                        .corner_radius(CornerRadius::same(style::R_CARTE))
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.set_min_size(Vec2::new((w - 20.0).max(0.0), h));
                            ui.set_max_size(Vec2::new((w - 20.0).max(0.0), h));
                            to_send = crate::ui::chat::show(
                                ui,
                                &self.chat,
                                &mut self.emotes,
                                &mut self.chat_jump,
                                &mut self.chat_input,
                                &mut self.chat_reply,
                                &chat_opts,
                            );
                        });
                });
        }

        // Indication du volume, quelques instants après chaque changement.
        if let Some(t0) = self.volume_toast {
            let age = t0.elapsed().as_secs_f32();
            if age < 1.3 {
                let a = t::motion::toast_alpha(ctx, age, 1.3, false);
                egui::Area::new(egui::Id::unique("volume_toast"))
                    .pivot(egui::Align2::CENTER_TOP)
                    .fixed_pos(Pos2::new(rect.center().x, rect.top() + 78.0))
                    .order(egui::Order::Foreground)
                    .interactable(false)
                    .show(ctx, |ui| {
                        ui.set_opacity(a);
                        let text =
                            format!("{} {} %", crate::i18n::tr("Volume"), self.settings.volume);
                        t::pill(
                            ui,
                            None,
                            &text,
                            Color32::WHITE,
                            Color32::from_black_alpha(190),
                        );
                    });
            } else {
                self.volume_toast = None;
            }
        }

        // Message bref (capture d'écran…), sous l'indication du volume.
        if let Some((t0, text)) = &self.info_toast {
            let age = t0.elapsed().as_secs_f32();
            if age < 2.5 {
                let a = t::motion::toast_alpha(ctx, age, 2.5, true);
                let text = text.clone();
                egui::Area::new(egui::Id::unique("info_toast"))
                    .pivot(egui::Align2::CENTER_TOP)
                    .fixed_pos(Pos2::new(rect.center().x, rect.top() + 118.0))
                    .order(egui::Order::Foreground)
                    .interactable(false)
                    .fade_in(false)
                    .show(ctx, |ui| {
                        ui.set_opacity(a);
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        t::pill(
                            ui,
                            None,
                            &text,
                            Color32::WHITE,
                            Color32::from_black_alpha(190),
                        );
                    });
            } else {
                self.info_toast = None;
            }
        }

        // Minuteur de veille : compte à rebours pendant la dernière minute.
        if let Some(left) = self
            .sleep_deadline
            .map(|d| d.saturating_duration_since(Instant::now()))
        {
            if left < Duration::from_secs(60) {
                let text = format!(
                    "{} {} s",
                    crate::i18n::tr("Arrêt du live dans"),
                    left.as_secs() + 1
                );
                egui::Area::new(egui::Id::unique("sleep_toast"))
                    .pivot(egui::Align2::CENTER_BOTTOM)
                    .fixed_pos(Pos2::new(rect.center().x, rect.bottom() - 74.0))
                    // Sous les menus et les barres (Foreground) : le menu des options du lecteur passe par-dessus.
                    .order(egui::Order::Middle)
                    .interactable(false)
                    .show(ctx, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        // Avertissement lisible sans écraser l'image : texte 14 demi-gras sur fond sombre.
                        egui::Frame::new()
                            .fill(Color32::from_black_alpha(205))
                            .corner_radius(CornerRadius::same(style::R_CARTE))
                            .inner_margin(egui::Margin::symmetric(18, 8))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(&text)
                                        .font(style::police(style::T_TEXTE, Graisse::DemiGras))
                                        .color(Color32::WHITE),
                                );
                            });
                    });
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }

        // Panneau d'infos techniques (touche I).
        if self.tech_info && state == WatchState::Playing {
            let rows = self.tech_values();
            egui::Area::new(egui::Id::unique("tech_info"))
                .pivot(egui::Align2::LEFT_TOP)
                .fixed_pos(Pos2::new(rect.left() + 12.0, rect.top() + 64.0))
                .order(egui::Order::Foreground)
                .interactable(false)
                .show(ctx, |ui| {
                    let _dark = t::DarkScope::enter(ui);
                    egui::Frame::new()
                        .fill(Color32::from_black_alpha(190))
                        .corner_radius(CornerRadius::same(style::R_CARTE))
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                            ui.label(
                                RichText::new(crate::i18n::tr("Infos techniques"))
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.add_space(4.0);
                            egui::Grid::new(egui::Id::unique("tech_grid"))
                                .num_columns(2)
                                .spacing([14.0, 3.0])
                                .show(ui, |ui| {
                                    for (label, value) in &rows {
                                        ui.label(
                                            RichText::new(crate::i18n::tr(label))
                                                .size(12.0)
                                                .color(t::MUTED()),
                                        );
                                        ui.label(
                                            RichText::new(value).size(12.0).color(Color32::WHITE),
                                        );
                                        ui.end_row();
                                    }
                                });
                        });
                });
            ctx.request_repaint_after(Duration::from_millis(500));
        }

        // Messages d'état toujours visibles.
        let message = match &state {
            WatchState::Error(m) => Some((m.clone(), true)),
            // Les autres états sont montrés par le placeholder qui remplace l'image.
            _ => None,
        };
        // Live hors ligne ou terminé : on propose d'autres chaînes (même jeu en priorité).
        // (Pas pour une VOD : son erreur ne dit rien de la chaîne en direct.)
        let offline_error = vod.is_none()
            && matches!(
                &state,
                WatchState::Error(m) if m.as_str() == crate::i18n::tr("La chaîne est hors ligne.")
                    || m.starts_with(crate::i18n::tr("Le flux s'est interrompu :"))
            );
        let known_game = match &status {
            Some(LiveStatus::Live { game, .. }) if !game.is_empty() => Some(game.clone()),
            _ => None,
        };
        let rec_on = offline_error && mode != Mode::Pip && self.settings.recommendations;
        let rec_rows: Vec<(crate::twitch::StreamRec, Option<egui::TextureId>)> = if rec_on {
            let recs = self.recommendations(ctx, &login, known_game.as_deref());
            recs.into_iter()
                .map(|r| {
                    let photo = self.avatars.get(&r.login);
                    (r, photo)
                })
                .collect()
        } else {
            Vec::new()
        };
        // Recherche en cours : des lignes factices tiennent la place, puis les vraies apparaissent de haut en bas.
        let rec_loading = rec_on && !self.recs.as_ref().is_some_and(|r| r.login == login);
        let rec_slots = self.settings.recs_limit();
        let rec_placeholders = if rec_loading { rec_slots } else { 0 };
        let rec_reveal_id = egui::Id::unique("recs_reveal").with(login.as_str());
        let rec_reveal = if rec_on && !rec_loading {
            let now = ctx.input(|i| i.time);
            let start = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(rec_reveal_id, || now));
            (now - start) as f32
        } else {
            // Pendant un chargement, on oublie l'apparition précédente ; hors de l'écran d'erreur on la garde
            // (« Réessayer » ne rejoue pas l'animation).
            if rec_loading {
                ctx.data_mut(|d| d.remove::<f64>(rec_reveal_id));
            }
            0.0
        };
        let mut rec_pick: Option<String> = None;
        if hors_ligne {
            let (r, re, pick) = self.hors_ligne_ui(
                ui,
                ctx,
                rect,
                &login,
                &rec_rows,
                rec_placeholders,
                rec_reveal,
            );
            stop |= r;
            retry |= re;
            rec_pick = pick;
        } else if let Some((text, is_error)) = message {
            egui::Area::new(egui::Id::unique("watch_state"))
                .pivot(egui::Align2::CENTER_CENTER)
                .fixed_pos(rect.center())
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    let _dark = t::DarkScope::enter(ui);
                    t::card(ui, |ui| {
                        ui.set_max_width((rect.width() - 80.0).max(160.0));
                        if is_error {
                            ui.label(RichText::new(text).color(t::NEGATIVE()));
                            ui.add_space(t::SP_S);
                            ui.horizontal(|ui| {
                                // Même taille pour « Retour » et « Réessayer » (la plus large des deux).
                                let (back_l, retry_l) =
                                    (crate::i18n::tr("Retour"), crate::i18n::tr("Réessayer"));
                                let w = t::icon_text_button_width(ui, back_l)
                                    .max(t::icon_text_button_width(ui, retry_l));
                                if t::icon_text_button_min(
                                    ui,
                                    t::BtnKind::Secondary,
                                    t::NavIcon::Back,
                                    back_l,
                                    w,
                                )
                                .clicked()
                                {
                                    stop = true;
                                }
                                retry = t::icon_text_button_min(
                                    ui,
                                    t::BtnKind::Primary,
                                    t::NavIcon::Refresh,
                                    retry_l,
                                    w,
                                )
                                .clicked();
                            });
                            if !rec_rows.is_empty() || rec_placeholders > 0 {
                                ui.add_space(t::SP_L);
                                ui.label(
                                    RichText::new(crate::i18n::tr("Chaînes recommandées"))
                                        .font(style::police(style::T_PETIT, Graisse::Moyen))
                                        .color(style::palette().discret),
                                );
                                ui.add_space(4.0);
                                let list_w = (rect.width() - 80.0).clamp(160.0, 440.0);
                                ui.set_min_width(list_w);
                                ui.set_max_width(list_w);
                                // Hauteur de la carte limitée : marge de sécurité sous les boutons du haut et au-dessus de la
                                // barre du bas ; la liste défile à l'intérieur (comme la liste « Favoris »).
                                let three_rows =
                                    3.0 * 40.0 + 2.0 * ui.spacing().item_spacing.y + 24.0;
                                let max_list_h =
                                    ((rect.height() - 130.0) - 48.0 - ui.min_rect().height())
                                        .max(three_rows);
                                let n_rows =
                                    rec_rows.len().max(rec_placeholders).max(rec_slots) as f32;
                                let content_h = n_rows * 40.0
                                    + (n_rows - 1.0).max(0.0) * ui.spacing().item_spacing.y;
                                let list_h = content_h.min(max_list_h);
                                // Hauteur imposée à la zone (et non déduite de la place restante, trop petite dans la fenêtre flottante).
                                ui.allocate_ui(Vec2::new(list_w, list_h), |ui| {
                                    egui::ScrollArea::vertical()
                                        .id_salt("recs_scroll")
                                        .max_height(list_h)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            if rec_placeholders > 0 {
                                                let time = ctx.input(|i| i.time);
                                                for i in 0..rec_placeholders {
                                                    let (rrect, _) = ui.allocate_exact_size(
                                                        Vec2::new(ui.available_width(), 40.0),
                                                        egui::Sense::hover(),
                                                    );
                                                    let p = ui.painter();
                                                    let bar = |y: f32, f: f32, h: f32| {
                                                        Rect::from_min_size(
                                                            Pos2::new(
                                                                rrect.left() + 42.0,
                                                                rrect.top() + y,
                                                            ),
                                                            Vec2::new(
                                                                (rrect.width() - 100.0) * f,
                                                                h,
                                                            ),
                                                        )
                                                    };
                                                    p.circle_filled(
                                                        Pos2::new(
                                                            rrect.left() + 20.0,
                                                            rrect.center().y,
                                                        ),
                                                        14.0,
                                                        t::SURFACE_3(),
                                                    );
                                                    p.rect_filled(
                                                        bar(8.0, 0.55, 10.0),
                                                        CornerRadius::same(4),
                                                        t::SURFACE_3(),
                                                    );
                                                    p.rect_filled(
                                                        bar(24.0, 0.35, 8.0),
                                                        CornerRadius::same(4),
                                                        t::SURFACE_3(),
                                                    );
                                                    if t::moves(ctx) {
                                                        let phase = ((time * 0.9 - i as f64 * 0.08)
                                                            % 1.0)
                                                            as f32;
                                                        let a = (1.0 - (phase * 2.0 - 1.0).abs())
                                                            .max(0.0)
                                                            * 14.0;
                                                        p.rect_filled(
                                                            rrect,
                                                            CornerRadius::same(style::R_PILULE),
                                                            Color32::from_white_alpha(a as u8),
                                                        );
                                                    }
                                                }
                                                ctx.request_repaint();
                                            }
                                            let pal = style::palette();
                                            for (i, (r, photo)) in rec_rows.iter().enumerate() {
                                                // Apparition en fondu, ligne après ligne (aucune animation si elles sont réduites).
                                                let k = t::motion::stagger_in(
                                                    ctx,
                                                    ctx.input(|i| i.time) - f64::from(rec_reveal),
                                                    i,
                                                );
                                                ui.scope(|ui| {
                                                    ui.set_opacity(k);
                                                    let (rrect, resp) = ui.allocate_exact_size(
                                                        Vec2::new(ui.available_width(), 40.0),
                                                        egui::Sense::click(),
                                                    );
                                                    if resp.hovered() {
                                                        ui.painter().rect_filled(
                                                            rrect,
                                                            CornerRadius::same(style::R_PILULE),
                                                            style::survol(true),
                                                        );
                                                    }
                                                    t::focus_ring(
                                                        ui,
                                                        &resp,
                                                        rrect,
                                                        style::R_PILULE,
                                                    );
                                                    resp.widget_info(|| {
                                                        egui::WidgetInfo::labeled(
                                                            egui::Role::Button,
                                                            true,
                                                            r.login.as_str(),
                                                        )
                                                    });
                                                    let a = Rect::from_center_size(
                                                        pos2(rrect.left() + 20.0, rrect.center().y),
                                                        vec2(28.0, 28.0),
                                                    );
                                                    c::avatar(
                                                        ui.painter(),
                                                        a,
                                                        *photo,
                                                        r.login.chars().next().unwrap_or('?'),
                                                        false,
                                                        false,
                                                    );
                                                    let x = a.right() + style::espace(3);
                                                    let max_x = rrect.right() - style::espace(3);
                                                    let nom = c::une_ligne(
                                                        ui.painter(),
                                                        &r.login,
                                                        style::police(
                                                            style::T_TEXTE,
                                                            Graisse::Moyen,
                                                        ),
                                                        pal.texte,
                                                        max_x - x,
                                                    );
                                                    ui.painter().galley(
                                                        pos2(x, rrect.top() + 3.0),
                                                        nom,
                                                        pal.texte,
                                                    );
                                                    c::ligne_jeu(
                                                        ui.painter(),
                                                        pos2(x, rrect.bottom() - 10.0),
                                                        max_x,
                                                        &r.game,
                                                        Some(r.viewers),
                                                        pal.discret,
                                                    );
                                                    if resp.clicked() {
                                                        rec_pick = Some(r.login.clone());
                                                    }
                                                });
                                            }
                                            // Moins de chaînes que de lignes factices : la place reste réservée, rien ne bouge.
                                            let missing =
                                                rec_slots.saturating_sub(rec_rows.len()) as f32;
                                            if !rec_rows.is_empty() && missing > 0.0 {
                                                let gap = ui.spacing().item_spacing.y;
                                                ui.allocate_exact_size(
                                                    Vec2::new(
                                                        1.0,
                                                        missing * 40.0 + (missing - 1.0) * gap,
                                                    ),
                                                    Sense::hover(),
                                                );
                                            }
                                        });
                                });
                            }
                        } else {
                            ui.add(
                                egui::Label::new(RichText::new(text).color(t::TEXT()))
                                    .wrap_mode(egui::TextWrapMode::Extend),
                            );
                        }
                    });
                });
        }

        // Infos sous la vidéo (mode normal) : nom, titre, jeu ● spectateurs et durée ; favori à droite.
        let mut toggle_follow = false;
        if let Some(carte) = info_rect {
            let p = style::palette();
            // Lueur affichée : la carte est translucide, son fond réel suit la vidéo ; le texte discret garde une marge
            // (« Hors ligne » relevé à 4,47:1 en Clair).
            let discret = if style::lueur_affichee() {
                crate::ui::theme::readable_on_ratio(p.discret, p.surface, 5.7)
            } else {
                p.discret
            };
            ui.painter().rect_filled(
                carte,
                CornerRadius::same(style::R_CARTE),
                style::film(p.surface),
            );
            let info_rect = if compacte {
                carte.shrink2(vec2(MARGE_INFO, MARGE_INFO_COMPACTE))
            } else {
                carte.shrink(MARGE_INFO)
            };
            let infos = match &status {
                Some(LiveStatus::Live {
                    title,
                    viewers,
                    game,
                    started_at,
                    ..
                }) => Some((title.clone(), *viewers, game.clone(), *started_at)),
                _ => None,
            };
            let offline =
                infos.is_none() && (offline_error || matches!(&status, Some(LiveStatus::Offline)));
            let favori = self.settings.favorites.contains(&login);
            let aide = if favori {
                tr("Retirer des favoris")
            } else {
                tr("Ajouter aux favoris")
            };
            // Bouton en pilule « ★ Favori » à droite de la carte, centré en hauteur.
            let mut b = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(info_rect)
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            let bouton = c::bouton_bascule(&mut b, Icone::Etoile, tr("Favori"), favori, aide);
            toggle_follow = bouton.clicked();
            let zone_btn = bouton.rect;
            let x = info_rect.left();
            let max_x = zone_btn.left() - style::espace(4);
            let painter = ui.painter_at(info_rect);
            if compacte {
                // Une ligne : nom, puis « jeu ● spectateurs » (ou « Hors ligne ») s'il reste la place.
                let cy = info_rect.center().y;
                let nom = c::une_ligne(
                    &painter,
                    &login,
                    style::police(style::T_TITRE, Graisse::Gras),
                    p.texte,
                    max_x - x,
                );
                let x2 = x + nom.size().x + style::espace(3);
                let haut_nom = cy - nom.size().y / 2.0;
                // Petit texte posé sur la même ligne de base que le nom (bas des lettres alignés, pas les centres).
                let petit = painter.layout_no_wrap(
                    "Ag".to_owned(),
                    style::police(style::T_PETIT, Graisse::Normal),
                    discret,
                );
                let cy = haut_nom + c::ligne_de_base(&nom) - c::ligne_de_base(&petit)
                    + petit.size().y / 2.0;
                painter.galley(pos2(x, haut_nom), nom, p.texte);
                if let Some(v) = &vod {
                    // VOD : titre puis date de la rediffusion, sur la ligne de base du nom.
                    let date = crate::app::vues::vod::date_vod(
                        v.created_at,
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_or(v.created_at, |d| d.as_secs()),
                    );
                    if x2 + 40.0 < max_x {
                        let g = c::une_ligne(
                            &painter,
                            &format!("{date}  ·  {}", v.title),
                            style::police(style::T_PETIT, Graisse::Normal),
                            discret,
                            max_x - x2,
                        );
                        painter.galley(pos2(x2, cy - g.size().y / 2.0), g, discret);
                    }
                } else if offline {
                    // Seulement s'il tient avant « Favori » (carte étroite : il passait sous le bouton).
                    let g = painter.layout_no_wrap(
                        tr("Hors ligne").to_owned(),
                        style::police(style::T_PETIT, Graisse::Moyen),
                        discret,
                    );
                    if x2 + g.size().x <= max_x {
                        painter.galley(pos2(x2, cy - g.size().y / 2.0), g, discret);
                    }
                } else if let Some((_, spectateurs, jeu, _)) = &infos {
                    if x2 + 40.0 < max_x {
                        c::ligne_jeu(
                            &painter,
                            pos2(x2, cy),
                            max_x,
                            jeu,
                            Some(*spectateurs),
                            discret,
                        );
                    }
                }
            } else {
                let nom = c::une_ligne(
                    &painter,
                    &login,
                    style::police(style::T_TITRE, Graisse::Gras),
                    p.texte,
                    max_x - x,
                );
                let (h_nom, fin_nom) = (nom.size().y, x + nom.size().x);
                painter.galley(pos2(x, info_rect.top()), nom, p.texte);
                if offline {
                    let g = painter.layout_no_wrap(
                        tr("Hors ligne").to_owned(),
                        style::police(style::T_PETIT, Graisse::Moyen),
                        discret,
                    );
                    let x2 = fin_nom + style::espace(3);
                    if x2 + g.size().x <= max_x {
                        let y = info_rect.top() + (h_nom - g.size().y) / 2.0;
                        painter.galley(pos2(x2, y), g, discret);
                    }
                }
                if let Some((titre, spectateurs, jeu, debut)) = infos {
                    let mut y = info_rect.top() + h_nom + style::espace(1);
                    if !titre.is_empty() {
                        let g = c::une_ligne(
                            &painter,
                            &titre,
                            style::police(style::T_TEXTE, Graisse::Normal),
                            p.texte,
                            max_x - x,
                        );
                        let h = g.size().y;
                        painter.galley(pos2(x, y), g, p.texte);
                        y += h + style::espace(1);
                    }
                    let fin = c::ligne_jeu(
                        &painter,
                        pos2(x, y + 8.0),
                        max_x,
                        &jeu,
                        Some(spectateurs),
                        discret,
                    );
                    // Durée du live, si elle tient sur la ligne.
                    if let Some(s) = debut {
                        let now = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(s);
                        let duree = format!(
                            "·  {} {}",
                            tr("depuis"),
                            format_duration(now.saturating_sub(s))
                        );
                        if fin + 140.0 < max_x {
                            painter.text(
                                pos2(fin + style::espace(2), y + 8.0),
                                egui::Align2::LEFT_CENTER,
                                duree,
                                style::police(style::T_PETIT, Graisse::Normal),
                                discret,
                            );
                        }
                        ctx.request_repaint_after(Duration::from_secs(30));
                    }
                }
            }
        }
        if toggle_follow {
            crate::history::toggle_favorite(&mut self.settings.favorites, &login);
            let ajoute = self.settings.favorites.contains(&login);
            let texte = if ajoute {
                tr("Ajouté aux favoris")
            } else {
                tr("Retiré des favoris")
            };
            self.info_toast = Some((Instant::now(), texte.to_string()));
            if ajoute {
                self.refresh_after_follow(ctx, &login);
            }
        }

        if volume_changed {
            // Bouger le curseur alors que le son est coupé le réactive au niveau choisi.
            if self.muted {
                self.toggle_mute();
            }
            self.apply_volume();
        }
        if pause_toggled {
            self.toggle_pause();
        }
        if let (Some(s), Some(p)) = (seek_to, &self.player) {
            let _ = p.command(&["seek", &format!("{s:.1}"), "absolute"]);
            self.controls_seen = Instant::now();
        }
        if mute_toggled {
            self.toggle_mute();
        }
        if sleep_changed {
            self.reset_sleep_timer();
        }
        // Faible latence changée depuis le menu : le flux est relancé tout de suite (comme un changement de qualité).
        restart |= latency_changed;
        if open_chat {
            self.settings.chat_visible = !self.settings.chat_visible;
        }
        if fs_toggle {
            self.toggle_fullscreen(ctx, !self.fullscreen);
        }
        if pip_toggle {
            self.toggle_pip(ctx);
        }
        if pin_toggle {
            self.pip_on_top = !self.pip_on_top;
            crate::app::apply_on_top(ctx, self.pip_on_top);
        }
        if stop {
            self.stop_watch(ctx);
        } else if back {
            // VOD : retour à la page « VOD », d'où elle a été ouverte.
            let page = if vod.is_some() { View::Vod } else { View::Home };
            self.minimize_watch(ctx, page);
        } else if let Some(l) = rec_pick {
            self.start_watch(ctx, l);
        } else if retry {
            match vod {
                Some(v) => self.start_vod(ctx, login, v),
                None => self.start_watch(ctx, login),
            }
        } else if restart {
            self.restart_stream(ctx);
        } else if refresh {
            self.refresh_stream(ctx);
        }
        to_send
    }
    /// Chaîne hors ligne : aperçu flou et assombri, photo de la chaîne éteinte (gris) dans un anneau en pointillés,
    /// pastille « Hors ligne », nom, Retour / Réessayer, puis les chaînes en direct en vignettes. Renvoie (retour,
    /// réessayer, chaîne choisie).
    #[allow(clippy::too_many_arguments)]
    fn hors_ligne_ui(
        &mut self,
        ui: &egui::Ui,
        ctx: &egui::Context,
        rect: Rect,
        login: &str,
        recs: &[(crate::twitch::StreamRec, Option<egui::TextureId>)],
        attente: usize,
        reveal: f32,
    ) -> (bool, bool, Option<String>) {
        let fond = ui.painter_at(rect);
        fond.rect_filled(rect, CornerRadius::ZERO, Color32::BLACK);
        if let Some(a) = self.thumbs.ambiance(login) {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            fond.image(a.texture, rect, uv, Color32::WHITE);
            fond.rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(170));
        }
        let gris = self.avatars.get_gris(login);
        let couleur = if gris.is_none() {
            self.avatars.get(login)
        } else {
            None
        };
        let vignettes: Vec<Option<egui::TextureId>> = recs
            .iter()
            .map(|(r, _)| self.thumbs.get(&r.login))
            .collect();
        let largeur = (rect.width() - 48.0).clamp(200.0, 520.0);
        let (mut retour, mut reessayer, mut choix) = (false, false, None);
        egui::Area::new(egui::Id::unique("watch_state"))
            .pivot(egui::Align2::CENTER_CENTER)
            .fixed_pos(rect.center())
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let _dark = t::DarkScope::enter(ui);
                ui.set_width(largeur);
                ui.vertical_centered(|ui| {
                    let encre = Color32::from_gray(215);
                    let pastille_hors_ligne = |p: &egui::Painter, centre: Pos2| {
                        let g = p.layout_no_wrap(
                            tr("Hors ligne").to_owned(),
                            style::police(style::T_PETIT, Graisse::Gras),
                            encre,
                        );
                        let pastille = Rect::from_center_size(centre, g.size() + vec2(20.0, 6.0));
                        p.rect(
                            pastille,
                            CornerRadius::same(style::R_PILULE),
                            Color32::from_gray(38),
                            egui::Stroke::new(1.0, Color32::from_gray(64)),
                            egui::StrokeKind::Inside,
                        );
                        p.galley(pastille.center() - g.size() / 2.0, g, encre);
                    };
                    // Zone vidéo basse (petite fenêtre, grand zoom) : ni photo ni phrase, sinon le bloc débordait sur
                    // la carte d'infos (le bloc complet fait environ 245 points de haut).
                    let compact = rect.height() < 260.0;
                    if compact {
                        let (zone, _) = ui.allocate_exact_size(vec2(largeur, 22.0), Sense::hover());
                        pastille_hors_ligne(ui.painter(), zone.center());
                        ui.add_space(style::espace(1));
                    } else {
                        // Photo éteinte : en gris (assombrie tant que la version grise n'est pas prête).
                        let cote = 88.0;
                        let (zone, _) =
                            ui.allocate_exact_size(Vec2::splat(cote + 28.0), Sense::hover());
                        let p = ui.painter();
                        let centre = zone.center();
                        let initiale = login.chars().next().unwrap_or('?');
                        let photo = Rect::from_center_size(centre, Vec2::splat(cote));
                        c::avatar(p, photo, gris.or(couleur), initiale, false, false);
                        if couleur.is_some() {
                            p.circle_filled(centre, cote / 2.0, Color32::from_black_alpha(130));
                        }
                        // Anneau en pointillés : celui de l'écran de connexion, à l'arrêt.
                        let r = cote / 2.0 + 9.0;
                        let cercle: Vec<Pos2> = (0..=96)
                            .map(|i| {
                                let a = i as f32 / 96.0 * std::f32::consts::TAU;
                                centre + vec2(a.cos(), a.sin()) * r
                            })
                            .collect();
                        p.extend(egui::Shape::dashed_line(
                            &cercle,
                            egui::Stroke::new(2.5, Color32::from_gray(110)),
                            6.0,
                            7.0,
                        ));
                        // Pastille « Hors ligne », à cheval sur le bas de l'anneau.
                        pastille_hors_ligne(p, pos2(centre.x, centre.y + r));
                        ui.add_space(style::espace(3));
                    }
                    ui.label(
                        RichText::new(login)
                            .font(style::police(style::T_TITRE, Graisse::Gras))
                            .color(Color32::WHITE),
                    );
                    if !compact {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(tr(
                                "Revenez plus tard, ou regardez une autre chaîne en direct.",
                            ))
                            .font(style::police(style::T_PETIT, Graisse::Moyen))
                            .color(Color32::from_white_alpha(170)),
                        );
                    }
                    ui.add_space(style::espace(4));
                    // Retour / Réessayer, même largeur, centrés.
                    let (retour_l, reessayer_l) = (tr("Retour"), tr("Réessayer"));
                    let w = t::icon_text_button_width(ui, retour_l)
                        .max(t::icon_text_button_width(ui, reessayer_l));
                    ui.horizontal(|ui| {
                        let gap = ui.spacing().item_spacing.x;
                        ui.add_space(((ui.available_width() - 2.0 * w - gap) / 2.0).max(0.0));
                        retour = t::icon_text_button_min(
                            ui,
                            t::BtnKind::Secondary,
                            t::NavIcon::Back,
                            retour_l,
                            w,
                        )
                        .clicked();
                        reessayer = t::icon_text_button_min(
                            ui,
                            t::BtnKind::Primary,
                            t::NavIcon::Refresh,
                            reessayer_l,
                            w,
                        )
                        .clicked();
                    });
                    let n = recs.len().max(attente);
                    if n == 0 {
                        return;
                    }
                    // Vignettes : 3 par ligne (2 si c'est étroit), autant de lignes que la hauteur le permet.
                    let cols = if largeur >= 380.0 { 3 } else { 2 };
                    let gap = style::espace(2);
                    let cw = (largeur - gap * (cols - 1) as f32) / cols as f32;
                    let img_h = (cw * 9.0 / 16.0).round();
                    let ch = img_h + 44.0;
                    let deja = ui.min_rect().height() + style::espace(6) + 20.0;
                    let lignes = (((rect.height() - 48.0 - deja) + gap) / (ch + gap))
                        .floor()
                        .max(0.0) as usize;
                    let n = n.min(lignes * cols);
                    if n == 0 {
                        return;
                    }
                    ui.add_space(style::espace(6));
                    ui.allocate_ui_with_layout(
                        vec2(largeur, 18.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(
                                RichText::new(tr("Chaînes recommandées"))
                                    .font(style::police(style::T_PETIT, Graisse::Moyen))
                                    .color(Color32::from_white_alpha(170)),
                            );
                        },
                    );
                    ui.add_space(style::espace(2));
                    let time = ctx.input(|i| i.time);
                    let rayon = CornerRadius::same(12);
                    let haut = CornerRadius {
                        nw: 12,
                        ne: 12,
                        sw: 0,
                        se: 0,
                    };
                    for debut in (0..n).step_by(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for i in debut..(debut + cols).min(n) {
                                let rec = recs.get(i);
                                let k = if rec.is_some() {
                                    t::motion::stagger_in(ctx, time - f64::from(reveal), i)
                                } else {
                                    1.0
                                };
                                ui.scope(|ui| {
                                    ui.set_opacity(k);
                                    let sens = if rec.is_some() {
                                        Sense::click()
                                    } else {
                                        Sense::hover()
                                    };
                                    let (cr, resp) = ui.allocate_exact_size(vec2(cw, ch), sens);
                                    let p = ui.painter();
                                    let survol = rec.is_some() && resp.hovered();
                                    p.rect(
                                        cr,
                                        rayon,
                                        Color32::from_rgba_unmultiplied(26, 26, 26, 235),
                                        egui::Stroke::new(
                                            1.0,
                                            Color32::from_gray(if survol { 96 } else { 48 }),
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                    let img = Rect::from_min_size(cr.min, vec2(cw, img_h));
                                    let Some((r, _)) = rec else {
                                        // Recherche en cours : vignette et lignes grises qui pulsent.
                                        p.rect_filled(img, haut, t::SURFACE_3());
                                        let x = cr.left() + 8.0;
                                        for (y, f) in
                                            [(img.bottom() + 9.0, 0.6), (img.bottom() + 27.0, 0.4)]
                                        {
                                            p.rect_filled(
                                                Rect::from_min_size(
                                                    pos2(x, y),
                                                    vec2((cw - 16.0) * f, 8.0),
                                                ),
                                                CornerRadius::same(4),
                                                t::SURFACE_3(),
                                            );
                                        }
                                        if t::moves(ctx) {
                                            let phase =
                                                ((time * 0.9 - i as f64 * 0.08) % 1.0) as f32;
                                            let a =
                                                (1.0 - (phase * 2.0 - 1.0).abs()).max(0.0) * 14.0;
                                            p.rect_filled(
                                                cr,
                                                rayon,
                                                Color32::from_white_alpha(a as u8),
                                            );
                                            ctx.request_repaint();
                                        }
                                        return;
                                    };
                                    match vignettes.get(i).copied().flatten() {
                                        Some(tex) => {
                                            egui::Image::new((tex, img.size()))
                                                .corner_radius(haut)
                                                .paint_at(ui, img);
                                        }
                                        None => {
                                            p.rect_filled(img, haut, t::SURFACE_3());
                                        }
                                    }
                                    if survol {
                                        p.rect_filled(img, haut, Color32::from_white_alpha(18));
                                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                                    }
                                    // Pastille « En direct » sur l'aperçu : fond sombre (comme les pastilles des
                                    // vignettes de VOD), point rouge, texte blanc. Blanc sur rouge plein : 3,91:1.
                                    let g = p.layout_no_wrap(
                                        tr("En direct").to_owned(),
                                        style::police(11.0, Graisse::Gras),
                                        Color32::WHITE,
                                    );
                                    let badge = Rect::from_min_size(
                                        img.min + vec2(6.0, 6.0),
                                        g.size() + vec2(20.0, 2.0),
                                    );
                                    p.rect_filled(
                                        badge,
                                        CornerRadius::same(4),
                                        Color32::from_black_alpha(190),
                                    );
                                    p.circle_filled(
                                        pos2(badge.left() + 8.0, badge.center().y),
                                        3.0,
                                        style::palette().live,
                                    );
                                    p.galley(badge.min + vec2(15.0, 1.0), g, Color32::WHITE);
                                    let x = cr.left() + 8.0;
                                    let nom = c::une_ligne(
                                        p,
                                        &r.login,
                                        style::police(style::T_TEXTE, Graisse::Moyen),
                                        Color32::WHITE,
                                        cw - 16.0,
                                    );
                                    p.galley(pos2(x, img.bottom() + 5.0), nom, Color32::WHITE);
                                    c::ligne_jeu(
                                        p,
                                        pos2(x, cr.bottom() - 12.0),
                                        cr.right() - 8.0,
                                        &r.game,
                                        Some(r.viewers),
                                        Color32::from_gray(170),
                                    );
                                    t::focus_ring(ui, &resp, cr, 12);
                                    resp.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::Button,
                                            true,
                                            r.login.as_str(),
                                        )
                                    });
                                    if resp.clicked() {
                                        choix = Some(r.login.clone());
                                    }
                                });
                            }
                        });
                    }
                });
            });
        (retour, reessayer, choix)
    }
}

/// Partage de la zone du lecteur (mode normal) entre la vidéo et la carte d'infos dessous. La vidéo garde au moins
/// 120 px ; s'il ne reste pas la place de la carte (fenêtre minuscule, par exemple pendant sa restauration depuis la
/// barre des tâches), la carte n'est pas dessinée plutôt que de recevoir une hauteur négative.
fn split_video_info(avail: Rect, info_h: f32) -> (Rect, Option<Rect>) {
    let video_bottom = (avail.bottom() - info_h - ECART_INFO).max(avail.top() + 120.0);
    let video = Rect::from_min_max(avail.min, Pos2::new(avail.right(), video_bottom));
    let info = Rect::from_min_max(
        Pos2::new(avail.left(), video_bottom + ECART_INFO),
        avail.max,
    );
    // Hauteur minimale de la carte : ses marges verticales (20 px) ; largeur minimale : ses marges horizontales.
    let fits = info.height() >= 20.0 && info.width() >= 48.0;
    (video, fits.then_some(info))
}

#[cfg(test)]
mod tests_disposition {
    use super::*;

    #[test]
    fn carte_d_infos_jamais_de_hauteur_negative() {
        let grande = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0));
        let (video, info) = split_video_info(grande, INFO_HEIGHT);
        let info = info.expect("carte d'infos présente");
        assert!((info.height() - INFO_HEIGHT).abs() < 0.5, "{info:?}");
        assert!(video.bottom() + ECART_INFO <= info.top() + 0.5);
        // Fenêtre minuscule (restauration depuis la barre des tâches) : pas de carte, aucune taille négative.
        for h in [0.0, 24.0, 120.0, 150.0] {
            let petite = Rect::from_min_size(Pos2::ZERO, Vec2::new(160.0, h));
            let (video, info) = split_video_info(petite, INFO_HEIGHT);
            assert!(video.height() >= 0.0);
            assert!(
                info.is_none_or(|r| r.height() >= 20.0 && r.width() >= 48.0),
                "hauteur {h} : {info:?}"
            );
        }
    }
}
