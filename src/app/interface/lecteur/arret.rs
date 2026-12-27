//! À la place de la vidéo quand il n'y a rien à montrer : chaîne hors ligne, live interrompu, erreur. Puis d'autres lives.
use crate::app::interface::composants::{self as c, Role};
use crate::app::interface::icones::Icone;
use crate::app::interface::style::{self, Texte};
use crate::app::*;
use crate::i18n::tr;
use crate::twitch::LiveStatus;
use eframe::egui::{vec2, Sense, Ui, Vec2};

const PHOTO: f32 = 72.0;
/// Largeur de lecture.
const LARGEUR: f32 = 560.0;
/// Fenêtre flottante : la place d'une phrase et d'un bouton seulement.
const PETITE: f32 = 260.0;

impl VelkaApp {
    /// Pourquoi la vidéo ne peut pas être lue ; `None` si elle joue ou se prépare.
    pub(in crate::app::interface) fn raison_de_l_arret(&self) -> Option<String> {
        let w = self.watch.as_ref()?;
        match &w.state {
            WatchState::Error(m) => Some(m.clone()),
            _ => w.essai.clone(),
        }
    }

    pub(super) fn arret_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, raison: &str) {
        let Some(w) = &self.watch else { return };
        let login = w.login.clone();
        let vod = w.vod.is_some();
        let hors_ligne = !vod && raison == tr("La chaîne est hors ligne.");
        let interrompu = !vod && raison.starts_with(tr("Le flux s'est interrompu :"));
        let jeu = match &w.status {
            Some(LiveStatus::Live { game, .. }) if !game.is_empty() => Some(game.clone()),
            _ => None,
        };
        let petite = self.pip || ui.max_rect().height() < PETITE;
        let proposer = (hors_ligne || interrompu) && !self.pip && self.settings.recommendations;
        let lives = if proposer {
            self.recommendations(ctx, &login, jeu.as_deref())
        } else {
            Vec::new()
        };
        let attente = proposer && self.recs.as_ref().is_none_or(|r| r.login != login);
        // La barre de défilement va dans la marge, à côté des cartes ; leur contour dépasse aussi d'un trait.
        let contenu = ui.max_rect();
        let mut zone = contenu;
        if !self.pip {
            ui.set_clip_rect(contenu.expand2(vec2(style::E12, 0.0)));
            zone.max.x += style::E12;
        }
        let mut dans = ui.new_child(egui::UiBuilder::new().max_rect(zone));
        egui::ScrollArea::vertical()
            .id_salt("arret")
            .auto_shrink([false, false])
            .show(&mut dans, |ui| {
                ui.set_max_width(contenu.width());
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                self.raison_ui(ui, ctx, &login, raison, hors_ligne, petite);
                if lives.is_empty() && !attente {
                    return;
                }
                ui.add_space(style::MARGE);
                c::texte(ui, Texte::Section, tr("Chaînes recommandées"));
                ui.add_space(style::E16);
                if attente {
                    let n = self.settings.recs_limit();
                    let a = c::page_en_route(ctx, "recommandées", c::Rythme::PAGE);
                    c::grille(ui, n, |ui, l, _| c::carte_attente(ui, l, &a));
                    return;
                }
                let mut ouvrir = None;
                c::grille(ui, lives.len(), |ui, l, i| {
                    let v = &lives[i];
                    let montre = self.settings.show_thumbnails;
                    let carte = c::Carte {
                        apercu: montre.then(|| self.thumbs.get(&v.login)).flatten(),
                        photo: self.avatars.get(&v.login),
                        titre: "",
                        nom: &v.login,
                        jeu: &v.game,
                        spectateurs: v.viewers,
                        contour: c::Contour::SousLaSouris,
                    };
                    let r = c::carte(ui, l, &carte);
                    crate::app::logique::avance::viser(&r, &v.login);
                    if r.clicked() {
                        ouvrir = Some(v.login.clone());
                    }
                });
                ui.add_space(style::MARGE);
                if let Some(l) = ouvrir {
                    self.start_watch(ctx, l);
                }
            });
    }

    /// Photo éteinte de la chaîne, ce qui se passe, et quoi faire.
    fn raison_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        login: &str,
        raison: &str,
        hors_ligne: bool,
        petite: bool,
    ) {
        let (mut reessayer, mut vod, mut retour, mut coeur) = (false, false, false, false);
        let marge = if petite { style::E12 } else { style::E24 };
        egui::Frame::NONE
            .fill(style::palette().cote)
            .corner_radius(style::R_LISTE)
            .inner_margin(marge)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if !petite {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(PHOTO), Sense::hover());
                    let gris = self.avatars.get_gris(login);
                    c::photo(ui.painter(), r, gris, login);
                    ui.add_space(style::E16);
                }
                ui.scope(|ui| {
                    ui.set_max_width(LARGEUR.min(ui.available_width()));
                    if hors_ligne {
                        c::texte(ui, Texte::Section, login);
                        ui.add_space(style::E4);
                        c::texte(ui, Texte::Corps, tr("Hors ligne"));
                        if !petite {
                            let t =
                                tr("Revenez plus tard, ou regardez une autre chaîne en direct.");
                            c::texte(ui, Texte::Second, t);
                        }
                    } else {
                        if !petite {
                            c::texte(ui, Texte::Section, login);
                            ui.add_space(style::E4);
                        }
                        c::texte(ui, Texte::Corps, raison);
                    }
                    // Toujours sa place, pour que les boutons ne bougent pas.
                    if self
                        .watch
                        .as_ref()
                        .is_some_and(|w| w.net_lost() || w.essai.is_some())
                    {
                        let essai = self.watch.as_ref().is_some_and(|w| w.essai.is_some());
                        let t = if essai { tr("Nouvel essai…") } else { " " };
                        c::texte(ui, Texte::Second, t);
                    }
                });
                ui.add_space(if petite { style::E12 } else { style::E20 });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(style::E8);
                    let nouvel_essai = |ui: &mut Ui, role: Role| {
                        let icone = Some(Icone::Actualiser);
                        c::bouton(ui, role, icone, tr("Réessayer")).clicked()
                    };
                    if self.pip {
                        reessayer = nouvel_essai(ui, Role::Principal);
                        return;
                    }
                    // Revenir est toujours tout à gauche ; puis le plus utile.
                    let icone = Some(Icone::Retour);
                    retour = c::bouton(ui, Role::Discret, icone, tr("Retour")).clicked();
                    if hors_ligne {
                        let t = tr("Dernières VOD");
                        let icone = Some(Icone::Historique);
                        vod = c::bouton(ui, Role::Principal, icone, t).clicked();
                        reessayer = nouvel_essai(ui, Role::Discret);
                    } else {
                        reessayer = nouvel_essai(ui, Role::Principal);
                    }
                    // Déjà en favori, ou sûre d'exister.
                    let favori = self.settings.favorites.iter().any(|f| f == login);
                    if favori || self.chaine_connue(login) {
                        let t = if favori {
                            tr("Retirer des favoris")
                        } else {
                            tr("Ajouter aux favoris")
                        };
                        coeur =
                            c::bouton_rond(ui, Role::Discret, Icone::Coeur, favori, t).clicked();
                    }
                    // Pas de commandes ici : le chat s'ouvre et se ferme à côté des autres boutons.
                    let clip = |w: &Watch| w.vod.as_ref().is_some_and(|v| v.clip);
                    let montre = self.chat_montre();
                    if !self.watch.as_ref().is_some_and(clip)
                        && c::bouton_du_chat(ui, montre, false).clicked()
                    {
                        self.montrer_le_chat(!montre);
                    }
                });
            });
        if reessayer {
            self.reessayer(ctx);
        } else if vod {
            self.voir_vod_de(ctx, login);
        } else if coeur {
            self.basculer_favori(ctx, login);
        } else if retour {
            self.go_back(ctx);
            // Rien ne joue : pas de mini-lecteur.
            if self.view != View::Watch {
                self.stop_watch(ctx);
            }
        }
    }
}
