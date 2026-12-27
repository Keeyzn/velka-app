//! Chat : l'état de la connexion, les messages, puis le champ de saisie. Sans lien avec l'écran qui le montre (lecteur, plein
//! écran, multistream) : il rend ce que l'utilisateur demande (`Action`).
mod attente;
mod epingle;
mod messages;
mod saisie;

use super::composants as c;
use super::style::{self, Texte};
use crate::chat::client::ConnState;
use crate::chat::emotes::Emotes;
use crate::chat::extra::ChatExtras;
use crate::chat::saisie::Reponse;
use crate::chat::ChatState;
use eframe::egui::{self, Color32, Ui};
use std::sync::Arc;

/// Réglages d'affichage du chat.
pub(super) struct Options {
    /// Taille du texte et des emotes (1 : normale).
    pub(super) echelle: f32,
    pub(super) heures: bool,
    /// Images des badges ; `None` : pas de badges.
    pub(super) badges: Option<Arc<ChatExtras>>,
    /// Emotes 7TV, BTTV et FFZ ; `None` : désactivées.
    pub(super) extras: Option<Arc<ChatExtras>>,
    /// Chat réservé aux followers, et ce compte ne suit pas la chaîne.
    pub(super) reserve: bool,
    /// Chat rejoué d'une rediffusion : rien à écrire.
    pub(super) lecture_seule: bool,
    /// La connexion à Twitch se prépare : `avis` le dit.
    pub(super) connexion: bool,
    /// Connexion à Twitch en cours : code à vérifier.
    pub(super) code: Option<String>,
    /// Pourquoi la connexion n'a pas marché.
    pub(super) avis: Option<String>,
    /// Surface sous les messages : les pseudos restent lisibles dessus.
    pub(super) fond: Color32,
    /// Les messages s'effacent sous l'en-tête au lieu d'être coupés net (fond uni seulement).
    pub(super) fondu: bool,
}

/// Saisie en cours, gardée par l'écran.
pub(super) struct Saisie<'a> {
    pub(super) texte: &'a mut String,
    pub(super) reponse: &'a mut Option<Reponse>,
    /// Revenir au dernier message.
    pub(super) en_bas: &'a mut bool,
}

/// Ce que l'utilisateur demande dans le chat.
#[derive(Debug, PartialEq)]
pub(super) enum Action {
    Envoyer(String),
    Connexion,
    AnnulerConnexion,
    OuvrirChaine(String),
    Ignorer(String),
    FermerEpingle,
    /// Message épinglé long : en entier, ou deux lignes.
    DeplierEpingle(bool),
}

fn id_champ() -> egui::Id {
    egui::Id::unique("chat_input")
}

pub(super) fn chat(
    ui: &mut Ui,
    chat: &ChatState,
    emotes: &mut Emotes,
    saisie: Saisie,
    o: &Options,
) -> Option<Action> {
    // Coupé en route, au-dessus des messages déjà là ; un chat encore vide le dit à leur place (`attente`).
    if let (ConnState::Reconnecting(s), false) = (&chat.conn, chat.messages.is_empty()) {
        marge(ui, |ui| {
            c::texte(ui, Texte::Second, &attente::reconnexion(*s));
        });
        ui.add_space(style::E8);
    }
    let mut action = None;
    if !o.lecture_seule {
        egui::Panel::bottom("chat_saisie")
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                left: style::E12 as i8,
                right: style::E12 as i8,
                top: style::E8 as i8,
                bottom: style::E12 as i8,
            }))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                action = saisie::champ(ui, chat, emotes, saisie.texte, saisie.reponse, o);
            });
    }
    let haut = ui.available_rect_before_wrap().top();
    let epingle = epingle::preparer(ui, chat, emotes, o);
    let dessus = messages::Dessus {
        pris: ui.available_rect_before_wrap().top() - haut,
        couvert: epingle.as_ref().map(|e| e.r),
    };
    let demande = messages::liste(ui, chat, emotes, saisie.en_bas, saisie.reponse, dessus, o);
    action = action.or(demande);
    if let Some(e) = epingle {
        action = action.or(epingle::dessiner(ui, &e, chat, emotes, o));
    }
    action
}

/// Retrait commun à tout ce qui est écrit dans le chat.
fn marge(ui: &mut Ui, contenu: impl FnOnce(&mut Ui)) {
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(style::E16 as i8, 0))
        .show(ui, contenu);
}
