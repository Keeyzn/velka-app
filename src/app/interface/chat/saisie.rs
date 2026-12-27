//! Champ du chat : réponse en cours, complétion par Tab, choix d'emotes, ou connexion à Twitch.
use super::{c, id_champ, Action, Options};
use crate::app::interface::icones::{self, Icone};
use crate::app::interface::style::{self, Texte};
use crate::chat::client::AuthState;
use crate::chat::emotes::Emotes;
use crate::chat::saisie::{Completion, Reponse};
use crate::chat::ChatState;
use crate::i18n::tr;
use eframe::egui::{self, pos2, vec2, Rect, Sense, Ui, Vec2};

const LARGEUR_EMOTES: f32 = 280.0;
const HAUTEUR_EMOTES: f32 = 240.0;
/// Une emote de la grille, marge comprise.
const CASE: f32 = 36.0;
const EMOTES_MAX: usize = 400;

/// Réponse en cours, puis le champ ; ou la connexion.
pub(super) fn champ(
    ui: &mut Ui,
    chat: &ChatState,
    emotes: &mut Emotes,
    texte: &mut String,
    reponse: &mut Option<Reponse>,
    o: &Options,
) -> Option<Action> {
    if chat.auth == AuthState::Anonymous {
        *reponse = None;
        return connexion(ui, o);
    }
    let peut_ecrire = matches!(chat.auth, AuthState::Authenticated(_)) && !o.reserve;
    if !peut_ecrire {
        *reponse = None;
    }
    let l = ui.available_width();
    if let Some(rep) = reponse.clone() {
        let (r, _) = ui.allocate_exact_size(vec2(l, style::H_BOUTON), Sense::hover());
        // Au-dessus du bouton des emotes, qui est au milieu du bout rond du champ.
        let centre = pos2(r.right() - style::H_PRINCIPAL / 2.0, r.center().y);
        let croix = Rect::from_center_size(centre, Vec2::splat(style::H_BOUTON));
        let t = format!("{} @{}", tr("Réponse à"), rep.user);
        let x = r.left() + style::E4;
        c::ligne(
            ui.painter(),
            pos2(x, r.center().y),
            &t,
            Texte::Second,
            style::palette().discret,
            croix.left() - x,
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(croix), |ui| {
            let nom = tr("Annuler la réponse");
            if c::bouton_rond(ui, c::Role::Nu, Icone::Fermer, false, nom).clicked() {
                *reponse = None;
            }
        });
        ui.add_space(style::E4);
    }
    let (r, _) = ui.allocate_exact_size(vec2(l, style::H_PRINCIPAL), Sense::hover());
    zone_de_texte(ui, r, chat, emotes, texte, reponse, o, peut_ecrire).map(Action::Envoyer)
}

/// Pas de compte : un bouton pour se connecter, puis le code à vérifier pendant la connexion.
fn connexion(ui: &mut Ui, o: &Options) -> Option<Action> {
    let l = ui.available_width();
    let role = c::Role::Discret;
    if let Some(code) = &o.code {
        let t =
            tr("Une page Twitch s'est ouverte. Vérifiez ce code, puis cliquez sur « Autoriser » :");
        c::texte(ui, Texte::Second, t);
        ui.add_space(style::E4);
        c::texte(ui, Texte::Section, code);
        ui.add_space(style::E12);
        let clic = c::bouton_de(ui, role, None, false, tr("Annuler"), Some(l)).clicked();
        return clic.then_some(Action::AnnulerConnexion);
    }
    if let Some(avis) = &o.avis {
        if o.connexion {
            let cle = egui::Id::unique("connexion à Twitch");
            c::attente_ecrite(ui, cle, avis, c::Rythme::VERIFICATION);
        } else {
            c::texte(ui, Texte::Second, avis);
        }
        ui.add_space(style::E8);
    }
    // Chat étroit : « Se connecter » entier plutôt qu'une phrase coupée.
    let long = tr("Se connecter pour écrire");
    let tient = c::largeur_bouton(ui, role, true, long) <= l;
    let t = if tient { long } else { tr("Se connecter") };
    let icone = Some(Icone::Connexion);
    let clic = c::bouton_de(ui, role, icone, false, t, Some(l)).clicked();
    clic.then_some(Action::Connexion)
}

/// Le champ lui-même. Rend le message à envoyer.
#[allow(clippy::too_many_arguments)]
fn zone_de_texte(
    ui: &mut Ui,
    r: Rect,
    chat: &ChatState,
    emotes: &mut Emotes,
    texte: &mut String,
    reponse: &mut Option<Reponse>,
    o: &Options,
    peut_ecrire: bool,
) -> Option<String> {
    let pal = style::palette();
    let id = id_champ();
    let p = ui.painter().clone();
    p.rect_filled(r, style::R_PILULE, pal.puce);
    let mut zone = r.shrink2(vec2(style::E16, 0.0));
    let extras = o.extras.as_deref();
    let avec_emotes = peut_ecrire
        && (!chat.emotes_vues.is_empty() || extras.is_some_and(|x| !x.emotes.is_empty()));
    if avec_emotes {
        let b = Rect::from_center_size(
            pos2(r.right() - r.height() / 2.0, r.center().y),
            Vec2::splat(style::H_BOUTON),
        );
        zone.max.x = b.left() - style::E4;
        choix_emotes(ui, b, chat, emotes, texte, o);
    }

    // Tab complète le mot en cours s'il a des propositions, sinon il change de champ comme d'habitude.
    let cle = id.with("completion");
    let en_cours: Option<Completion> = ui.data(|d| d.get_temp(cle));
    let suite = peut_ecrire
        .then(|| Completion::suivante(en_cours, texte, chat, extras))
        .flatten();
    let completable = suite.is_some();
    if let Some(suite) = suite {
        let tab = ui.memory(|m| m.has_focus(id))
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
        if tab {
            texte.clone_from(&suite.resultat);
            ui.data_mut(|d| d.insert_temp(cle, suite));
            curseur_a_la_fin(ui.ctx(), id, texte);
        }
    }

    ui.visuals_mut().text_cursor.stroke.color = pal.texte;
    let champ = ui.put(zone, |ui: &mut Ui| {
        ui.add_enabled(
            peut_ecrire,
            egui::TextEdit::singleline(texte)
                .id(id)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .font(Texte::Corps.police())
                .text_color(pal.texte)
                .align(egui::Align2::LEFT_CENTER)
                .char_limit(crate::chat::client::MAX_LEN)
                .lock_focus(completable)
                .desired_width(zone.width()),
        )
    });
    if champ.has_focus() {
        p.rect_stroke(
            r,
            style::R_PILULE,
            egui::Stroke::new(style::TRAIT_FORT, pal.texte),
            egui::StrokeKind::Inside,
        );
    } else if style::contraste_eleve() {
        p.rect_stroke(
            r,
            style::R_PILULE,
            egui::Stroke::new(style::TRAIT, pal.trait_),
            egui::StrokeKind::Inside,
        );
    }
    let aide = indication(chat, o);
    ui.ctx()
        .accesskit_node_builder(champ.id, |n| n.set_label(aide.as_str()));
    if texte.is_empty() {
        let gauche = zone.left_center();
        let (_, coupe) = c::ligne(&p, gauche, &aide, Texte::Corps, pal.discret, zone.width());
        if coupe {
            let _ = champ
                .clone()
                .on_hover_text(&aide)
                .on_disabled_hover_text(&aide);
        }
    }
    let touche = |k| ui.input(|i| i.key_pressed(k));
    if champ.lost_focus() && touche(egui::Key::Escape) {
        *reponse = None;
    }
    if peut_ecrire && champ.lost_focus() && touche(egui::Key::Enter) {
        champ.request_focus();
        if !texte.trim().is_empty() {
            return Some(std::mem::take(texte));
        }
    }
    None
}

/// Ce que le champ vide dit : ce qu'on peut y écrire, ou pourquoi on ne peut pas.
fn indication(chat: &ChatState, o: &Options) -> String {
    if let AuthState::Invalid(m) = &chat.auth {
        return m.clone();
    }
    if o.reserve {
        tr("Chat réservé aux followers").to_owned()
    } else if chat.emotes_seules {
        tr("Chat réservé aux emotes").to_owned()
    } else if chat.abonnes {
        tr("Chat réservé aux abonnés").to_owned()
    } else if chat.lent > 0 {
        tr("Mode lent : un message toutes les {n} s").replace("{n}", &chat.lent.to_string())
    } else {
        tr("Envoyer un message").to_owned()
    }
}

fn curseur_a_la_fin(ctx: &egui::Context, id: egui::Id, texte: &str) {
    if let Some(mut etat) = egui::TextEdit::load_state(ctx, id) {
        let fin = egui::text::CCursor::new(texte.chars().count());
        let place = egui::text::CCursorRange::one(fin);
        etat.cursor.set_char_range(Some(place));
        etat.store(ctx, id);
    }
}

/// Bouton « Emotes » au bout du champ, et sa grille : celles vues dans ce chat, puis celles de la chaîne.
fn choix_emotes(
    ui: &mut Ui,
    b: Rect,
    chat: &ChatState,
    emotes: &mut Emotes,
    texte: &mut String,
    o: &Options,
) {
    let mut bouton = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(b), |ui| {
        let nom = tr("Emotes");
        bouton = Some(c::bouton_rond(ui, c::Role::Nu, Icone::Sourire, false, nom));
    });
    let Some(bouton) = bouton else { return };
    let mut choisie: Option<String> = None;
    let cote = egui::RectAlign::TOP_END;
    c::menu_de(&bouton, LARGEUR_EMOTES, true, cote, |ui| {
        let mut liste: Vec<(&String, &String)> = chat.emotes_vues.iter().collect();
        liste.sort_by_key(|(n, _)| n.to_lowercase());
        let mut tiers: Vec<(&String, &String)> = o
            .extras
            .iter()
            .flat_map(|x| x.emotes.iter())
            .filter(|(n, _)| !chat.emotes_vues.contains_key(*n))
            .collect();
        tiers.sort_by_key(|(n, _)| n.to_lowercase());
        liste.extend(tiers);
        liste.truncate(EMOTES_MAX);
        let heure = ui.input(|i| i.time);
        egui::ScrollArea::vertical()
            .max_height(HAUTEUR_EMOTES)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(style::E4);
                    for (nom, cle) in liste {
                        let (r, rep) =
                            ui.allocate_exact_size(Vec2::splat(CASE), Sense::click_and_drag());
                        // Hors de la vue : l'image n'est même pas demandée.
                        if !ui.is_rect_visible(r) {
                            continue;
                        }
                        rep.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, true, nom.as_str())
                        });
                        c::fond_ligne(ui, &rep, r, c::Ligne::Repos);
                        let p = ui.painter();
                        if let Some((t, _)) = emotes.get(cle, heure) {
                            let zone = r.shrink(style::E4);
                            c::image(p, zone, t, Default::default(), c::IMAGE_ENTIERE);
                        } else {
                            let zone =
                                Rect::from_center_size(r.center(), Vec2::splat(style::ICONE));
                            let gris = style::palette().discret;
                            icones::dessiner(p, zone, Icone::Sourire, gris);
                        }
                        if c::aide(rep, nom).clicked() {
                            choisie = Some(nom.clone());
                        }
                    }
                });
            });
    });
    if let Some(n) = choisie {
        if !texte.is_empty() && !texte.ends_with(' ') {
            texte.push(' ');
        }
        texte.push_str(&n);
        texte.push(' ');
        ui.memory_mut(|m| m.request_focus(id_champ()));
        curseur_a_la_fin(ui.ctx(), id_champ(), texte);
    }
}
