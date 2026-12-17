//! RÉFÉRENCE DE TEST, jamais compilée dans l'application : copie exacte du dessin du chat de la version 3.1.0
//! (`src/ui/chat.rs` au commit 475deff, mise en page complète de tous les messages à chaque image). Les essais de
//! `nonreg` comparent image par image son rendu à celui de `ui::chat`. Ne pas modifier. Seuls ajouts depuis : le nom du
//! champ pour le lecteur d'écran et le contraste des pseudos (audit du 17/12/2026), repris tels quels de `ui::chat`.
use crate::chat::client::{AuthState, ConnState};
use crate::chat::emotes::Emotes;
use crate::chat::parse::{ChatMessage, Segment};
use crate::chat::ChatState;
use crate::ui::chat::{ChatOpts, Reponse};
use crate::ui::style::{self, Graisse};
use eframe::egui::{self, Color32, RichText};

const EMOTE_SIZE: f32 = 26.0;
const BADGE_SIZE: f32 = 18.0;

/// Couleur de repli stable, dérivée du pseudo.
fn fallback_color(name: &str) -> Color32 {
    const PALETTE: [(u8, u8, u8); 8] = [
        (255, 99, 71),
        (30, 144, 255),
        (50, 205, 50),
        (218, 112, 214),
        (255, 165, 0),
        (0, 206, 209),
        (154, 205, 50),
        (255, 105, 180),
    ];
    let h = name
        .bytes()
        .fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
    let (r, g, b) = PALETTE[h % PALETTE.len()];
    Color32::from_rgb(r, g, b)
}

/// Image d'emote ou de badge ; une image animée visible redemande un affichage pour l'image suivante.
fn image(ui: &mut egui::Ui, tex: egui::TextureId, animated: bool, size: f32) -> egui::Response {
    let resp = ui.add(egui::Image::new((tex, egui::vec2(size, size))));
    if animated && ui.is_rect_visible(resp.rect) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(40));
    }
    resp
}

/// Un message. `peut_repondre` : le pseudo se clique pour lui répondre ; renvoie `true` à ce clic.
/// Couleur réelle sous un message : la teinte de surlignage (translucide) posée sur la carte.
fn fond_du_message(teinte: Color32, carte: Color32) -> Color32 {
    let [r, g, b, a] = teinte.to_srgba_unmultiplied();
    let k = f32::from(a) / 255.0;
    let m = |x: u8, y: u8| (f32::from(x) * k + f32::from(y) * (1.0 - k)).round() as u8;
    Color32::from_rgb(m(r, carte.r()), m(g, carte.g()), m(b, carte.b()))
}

fn message_ui(
    ui: &mut egui::Ui,
    m: &ChatMessage,
    emotes: &mut Emotes,
    opts: &ChatOpts,
    peut_repondre: bool,
) -> bool {
    let mut repondre = false;
    let fill = if m.is_mention {
        Color32::from_rgba_unmultiplied(220, 60, 60, 50)
    } else if m.is_reply {
        Color32::from_rgba_unmultiplied(59, 130, 246, 45)
    } else if m.highlight {
        Color32::from_rgba_unmultiplied(240, 180, 40, 55)
    } else {
        Color32::TRANSPARENT
    };
    egui::Frame::new()
        .fill(fill)
        .inner_margin(egui::Margin::symmetric(2, 1))
        .show(ui, |ui| {
            // Seuls textes de l'application à rester sélectionnables (copie d'un message ou d'un lien).
            ui.style_mut().interaction.selectable_labels = true;
            ui.horizontal_wrapped(|ui| {
                // Lignes d'un même message serrées (l'écart vertical sert aussi entre les lignes repliées).
                ui.spacing_mut().item_spacing = egui::vec2(3.0, 0.0);
                if opts.timestamps && !m.time.is_empty() {
                    ui.label(
                        RichText::new(&m.time)
                            .size(style::T_PETIT * opts.scale)
                            .color(style::palette().discret),
                    );
                }
                let time = ui.input(|i| i.time);
                if let Some(x) = &opts.badges {
                    for b in &m.badges {
                        if let Some((tex, animated)) =
                            x.badges.get(b).and_then(|key| emotes.get(key, time))
                        {
                            image(ui, tex, animated, BADGE_SIZE * opts.scale);
                        }
                    }
                }
                // Couleur choisie sur Twitch, ajustée pour rester lisible (4,5:1) sur le fond du chat dans chaque thème.
                let color = m
                    .color
                    .map(|(r, g, b)| Color32::from_rgb(r, g, b))
                    .unwrap_or_else(|| fallback_color(&m.user));
                // Même règle que `ui::chat` (audit du 17/12/2026).
                let ratio = if style::lueur_affichee() { 6.2 } else { 4.6 };
                // Message surligné (mention, réponse, mot suivi) : teinte posée sur la carte, le pseudo se lit dessus.
                let fond = fond_du_message(fill, style::palette().surface);
                let color = crate::ui::theme::readable_on_ratio(color, fond, ratio);
                let nom = RichText::new(&m.user).color(color).strong();
                if peut_repondre && !m.id.is_empty() {
                    let r = ui.add(
                        egui::Label::new(nom)
                            .sense(egui::Sense::click())
                            .selectable(false),
                    );
                    if r.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    repondre = crate::ui::theme::show_tip(r, crate::i18n::tr("Répondre")).clicked();
                } else {
                    ui.label(nom);
                }
                ui.label(":");
                for seg in &m.segments {
                    match seg {
                        Segment::Text(t) => {
                            let mut rt = RichText::new(crate::twitch::strip_emoji(t));
                            if m.is_action {
                                rt = rt.italics().color(color);
                            }
                            ui.label(rt);
                        }
                        Segment::Emote { id, name } => match emotes.get(id, time) {
                            Some((tex, animated)) => {
                                let resp = image(ui, tex, animated, EMOTE_SIZE * opts.scale);
                                crate::ui::theme::show_tip(resp, name.as_str());
                            }
                            None => {
                                ui.label(name.as_str());
                            }
                        },
                        Segment::Link(url) => {
                            ui.hyperlink_to(url.as_str(), url.as_str());
                        }
                    }
                }
            });
        });
    repondre
}

/// Dessine le chat. `jump_to_bottom` force le retour en bas (puis repasse à `false`).
/// Renvoie le message à envoyer si l'utilisateur vient de valider le champ de saisie.
pub fn show(
    ui: &mut egui::Ui,
    chat: &ChatState,
    emotes: &mut Emotes,
    jump_to_bottom: &mut bool,
    input: &mut String,
    reponse: &mut Option<Reponse>,
    opts: &ChatOpts,
) -> Option<String> {
    let input_id = egui::Id::unique("chat_input");
    let mut to_send = None;
    // État affiché seulement tant que le chat n'est pas connecté.
    let status = match &chat.conn {
        ConnState::Connecting => Some(crate::i18n::tr("Connexion au chat…").to_string()),
        ConnState::Connected => None,
        ConnState::Reconnecting(s) => Some(format!(
            "{} ({s} s)…",
            crate::i18n::tr("Reconnexion du chat")
        )),
    };
    if let Some(status) = status {
        ui.label(
            egui::RichText::new(status)
                .font(style::police(style::T_PETIT, Graisse::Normal))
                .color(style::palette().discret),
        );
        ui.add_space(style::espace(2));
    }

    // Champ de saisie en bas : actif seulement avec un jeton valide.
    egui::Panel::bottom("chat_input_panel")
        .frame(egui::Frame::NONE.inner_margin(egui::Margin {
            left: 0,
            right: 0,
            top: 8,
            bottom: 0,
        }))
        .show_separator_line(false)
        .show(ui, |ui| {
            let can_send =
                matches!(chat.auth, AuthState::Authenticated(_)) && !opts.followers_locked;
            if !can_send {
                *reponse = None;
            }
            // Réponse en cours : « Réponse à @pseudo » au-dessus du champ, avec un bouton pour l'annuler.
            if let Some(r) = reponse.clone() {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} @{}", crate::i18n::tr("Réponse à"), r.user))
                            .font(style::police(style::T_PETIT, Graisse::Moyen))
                            .color(style::palette().discret),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::ui::composants::bouton_icone(
                            ui,
                            crate::ui::icones::Icone::Fermer,
                            crate::i18n::tr("Annuler la réponse"),
                            true,
                        )
                        .clicked()
                        {
                            *reponse = None;
                        }
                    });
                });
            }
            let hint = match &chat.auth {
                AuthState::Authenticated(_) if opts.followers_locked => {
                    crate::i18n::tr("Chat réservé aux followers")
                }
                AuthState::Authenticated(_) => crate::i18n::tr("Envoyer un message"),
                AuthState::Invalid(m) => m.as_str(),
                AuthState::Anonymous => crate::i18n::tr("Jeton requis pour écrire (Réglages)"),
            };
            // Champ en pilule (fond de la page, trait fin ; trait marqué quand il a le focus).
            let p = style::palette();
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), style::espace(9)),
                egui::Sense::hover(),
            );
            let zone = rect.shrink2(egui::vec2(style::espace(4), 0.0));
            let fond = ui.painter().add(egui::Shape::Noop);
            let police = style::police(style::T_TEXTE, Graisse::Normal);
            let edit = ui.put(zone, |ui: &mut egui::Ui| {
                ui.add_enabled(
                    can_send,
                    egui::TextEdit::singleline(input)
                        .id(input_id)
                        .frame(egui::Frame::NONE)
                        .font(police.clone())
                        .text_color(p.texte)
                        .align(egui::Align2::LEFT_CENTER)
                        .char_limit(crate::chat::client::MAX_LEN)
                        .desired_width(zone.width()),
                )
            });
            ui.ctx()
                .accesskit_node_builder(edit.id, |n| n.set_label(hint));
            let bord = if edit.has_focus() {
                egui::Stroke::new(1.5, p.texte)
            } else {
                egui::Stroke::new(1.0, p.trait_)
            };
            ui.painter().set(
                fond,
                egui::epaint::RectShape::new(
                    rect,
                    egui::CornerRadius::same(style::R_PILULE),
                    style::film(p.fond),
                    bord,
                    egui::StrokeKind::Inside,
                ),
            );
            // Indication dessinée ici : celle d'egui est pâlie et passerait sous 4,5:1.
            if input.is_empty() {
                ui.painter().with_clip_rect(zone).text(
                    zone.left_center(),
                    egui::Align2::LEFT_CENTER,
                    hint,
                    police,
                    p.discret,
                );
            }
            // Échap dans le champ annule la réponse en cours.
            if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                *reponse = None;
            }
            if can_send && edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if !input.trim().is_empty() {
                    to_send = Some(std::mem::take(input));
                }
                edit.request_focus();
            }
        });

    let mut area = egui::ScrollArea::vertical()
        .stick_to_bottom(true)
        .auto_shrink([false, false]);
    if *jump_to_bottom {
        area = area.vertical_scroll_offset(1.0e9);
        *jump_to_bottom = false;
    }
    let out = area.show(ui, |ui| {
        if (opts.scale - 1.0).abs() > f32::EPSILON {
            ui.style_mut().override_font_id = Some(egui::FontId::proportional(14.0 * opts.scale));
        }
        ui.spacing_mut().item_spacing.y = 2.0;
        // Connecté mais aucun message encore : on le dit, sinon la zone vide laisse croire à une panne.
        if chat.messages.is_empty() && matches!(chat.conn, ConnState::Connected) {
            ui.add_space(style::espace(2));
            ui.label(
                egui::RichText::new(crate::i18n::tr("En attente de messages…"))
                    .font(style::police(style::T_PETIT, Graisse::Normal))
                    .color(style::palette().discret),
            );
        }
        let peut_repondre =
            matches!(chat.auth, AuthState::Authenticated(_)) && !opts.followers_locked;
        for m in &chat.messages {
            if message_ui(ui, m, emotes, opts, peut_repondre) {
                *reponse = Some(Reponse {
                    id: m.id.clone(),
                    user: m.user.clone(),
                });
                ui.memory_mut(|mem| mem.request_focus(input_id));
            }
        }
    });
    let at_bottom =
        out.state.clamped_offset().y + out.inner_rect.height() >= out.content_size.y - 8.0;
    if !at_bottom {
        let rect = egui::Rect::from_center_size(
            egui::pos2(out.inner_rect.center().x, out.inner_rect.bottom() - 22.0),
            egui::vec2(150.0, style::espace(8)),
        );
        // Bouton dessiné et sensible sur toute sa surface (posé après la liste : il est prioritaire sur les messages
        // dessous, dont les textes sélectionnables donneraient le curseur « texte »).
        let label = crate::i18n::tr("Revenir en bas");
        let resp = ui.interact(
            rect,
            egui::Id::unique("chat_jump_button"),
            egui::Sense::click(),
        );
        // Pilule noire (accent), comme les boutons principaux ; un peu plus claire au survol.
        let p = style::palette();
        let k = crate::ui::theme::hover_k(ui, resp.id, resp.hovered());
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(style::R_PILULE),
            p.accent.lerp_to_gamma(p.discret, 0.25 * k),
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            style::police(style::T_PETIT, Graisse::Moyen),
            p.sur_accent,
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        crate::ui::theme::focus_ring(ui, &resp, rect, style::R_PILULE);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        if resp.clicked() {
            // Retour direct au dernier message (décalage posé d'un coup, sans refaire le défilement).
            *jump_to_bottom = true;
            ui.ctx().request_repaint();
        }
    }
    to_send
}
