//! Listes des Réglages : les langues, les sorties audio, la chaîne ouverte au démarrage.
use super::Etat;
use crate::app::interface::composants::{self as c, Reglage};
use crate::app::interface::multi::vient_de_s_ouvrir;
use crate::app::interface::style::{self, Texte};
use crate::app::logique::reglages::langue_correspond;
use crate::app::logique::vod::chaines_vod;
use crate::app::*;
use crate::i18n::{tr, LANGUAGES};
use eframe::egui::{vec2, Rect, RectAlign, Response, Sense, Ui};

pub(super) const LARGEUR: f32 = 220.0;
const LARGE: f32 = 320.0;
/// Noms de cartes son et d'écrans : longs.
const SORTIES: f32 = 400.0;
/// Hauteur d'une liste, au plus ; elle défile au-delà.
const HAUTEUR: f32 = 340.0;
const HAUTEUR_MIN: f32 = 3.0 * style::H_BOUTON;
const H_CHAINE: f32 = style::H_LIGNE;
const SIENNES: usize = 6;
const PROPOSEES: usize = 6;

/// Liste ouverte par `b`.
pub(super) fn menu(ui: &Ui, b: &Response, largeur: f32, contenu: impl FnOnce(&mut Ui)) {
    c::menu_de(b, largeur, false, cote(ui, b), |ui| {
        let h = hauteur_libre(ui, b, 0.0);
        egui::ScrollArea::vertical()
            .max_height(h)
            .min_scrolled_height(h)
            .show(ui, contenu);
    });
}

/// Hauteur que peut prendre ce qui défile dans la liste de `b`, sous une partie fixe de hauteur `tete`.
fn hauteur_libre(ui: &Ui, b: &Response, tete: f32) -> f32 {
    let (_, place) = place(ui, b);
    let marges = 2.0 * (style::E8 + f32::from(style::MARGE_LISTE)) + style::ENTRE_LIGNES;
    (place - marges - tete).clamp(HAUTEUR_MIN, HAUTEUR)
}

fn phrase(ui: &mut Ui, t: &str) {
    let taille = vec2(ui.available_width(), style::H_BOUTON);
    let (r, _) = ui.allocate_exact_size(taille, Sense::hover());
    let g = r.left_center() + vec2(style::E12, 0.0);
    let gris = style::palette().discret;
    c::ligne(
        ui.painter(),
        g,
        t,
        Texte::Second,
        gris,
        r.width() - style::E24,
    );
}

impl VelkaApp {
    pub(super) fn langue_ui(&mut self, ui: &mut Ui, mut r: Reglage, e: &mut Etat) {
        let actuelle = usize::from(self.settings.language).min(LANGUAGES.len() - 1);
        let valeur = LANGUAGES[actuelle].native;
        r.commande = c::largeur_de_liste(ui, valeur);
        let (mut voulue, mut ouverte) = (None, false);
        c::ligne_de_reglage(ui, &r, |ui| {
            let b = c::bouton_de_liste(ui, r.nom, valeur);
            let id = egui::Id::unique("filtre des langues");
            c::menu_de(&b, LARGE, true, cote(ui, &b), |ui| {
                ouverte = true;
                let ouvre = vient_de_s_ouvrir(ui.ctx(), "langues");
                if ouvre {
                    e.langue.clear();
                }
                let taille = vec2(ui.available_width(), style::H_BOUTON);
                let (champ, _) = ui.allocate_exact_size(taille, Sense::hover());
                let rep = c::champ(ui, champ, id, &mut e.langue, tr("Filtrer les langues"));
                if ouvre {
                    rep.request_focus();
                }
                let besoin = e.langue.trim().to_lowercase();
                let langues = (0..LANGUAGES.len()).filter(|i| langue_correspond(*i, &besoin));
                let langues: Vec<usize> = langues.collect();
                if langues.is_empty() {
                    phrase(ui, tr("Aucune langue trouvée."));
                }
                let h = hauteur_libre(ui, &b, style::H_BOUTON);
                egui::ScrollArea::vertical()
                    .max_height(h)
                    .min_scrolled_height(h)
                    .show(ui, |ui| {
                        for i in langues {
                            let l = &LANGUAGES[i];
                            // Le nom traduit ne répète pas le nom (« Français » en français).
                            let second = Some(tr(l.name)).filter(|t| *t != l.native);
                            let second = second.unwrap_or_default();
                            let on = i == actuelle;
                            let rep = c::ligne_a_cocher(ui, l.native, second, on);
                            if on && ouvre {
                                rep.scroll_to_me(Some(egui::Align::Center));
                            }
                            if rep.clicked() {
                                voulue = (!on).then_some(i as u8);
                                ui.close();
                            }
                        }
                    });
            });
        });
        // Les écritures chinoise, japonaise et coréenne ne sont chargées que liste ouverte.
        self.lang_list_shown |= ouverte;
        if let Some(i) = voulue {
            self.changer_langue(i);
            ui.ctx().request_repaint();
        }
    }

    /// La liste vient du lecteur, créé à son ouverture s'il n'y en a pas : elle arrive un instant après.
    pub(super) fn sortie_ui(&mut self, ui: &mut Ui, mut r: Reglage) {
        let defaut = tr("Périphérique par défaut du système");
        let choisi = self.settings.audio_device.clone();
        let connu = self.audio_devices.iter().find(|(n, _)| *n == choisi);
        // Choisi à un autre lancement : son nom est dans la liste, à demander aussi.
        let inconnu = connu.is_none() && !choisi.is_empty();
        let valeur = match connu {
            Some((_, d)) => d.clone(),
            None if choisi.is_empty() => defaut.to_owned(),
            None => "…".to_owned(),
        };
        r.commande = c::largeur_de_liste(ui, &valeur);
        let (mut voulu, mut ouverte) = (None, false);
        c::ligne_de_reglage(ui, &r, |ui| {
            let b = c::bouton_de_liste(ui, r.nom, &valeur);
            menu(ui, &b, SORTIES, |ui| {
                ouverte = true;
                let defaut = (String::new(), defaut.to_owned());
                for (nom, dit) in std::iter::once(&defaut).chain(&self.audio_devices) {
                    let on = *nom == choisi;
                    let rep = c::ligne_a_cocher(ui, dit, "", on);
                    if rep.clicked() {
                        voulu = (!on).then(|| nom.clone());
                        ui.close();
                    }
                }
                if self.audio_devices.is_empty() && !self.audio_dev_tried {
                    let marge = egui::Margin::symmetric(style::E12 as i8, style::E8 as i8);
                    egui::Frame::NONE.inner_margin(marge).show(ui, |ui| {
                        let cle = egui::Id::unique("sorties audio");
                        c::attente_ecrite(ui, cle, tr("Recherche…"), c::Rythme::RECHERCHE);
                    });
                }
            });
        });
        self.audio_dev_voulus = ouverte || inconnu;
        if let Some(nom) = voulu {
            self.changer_peripherique_audio(nom);
        }
    }

    /// Aucune, une des siennes, ou n'importe laquelle : on tape son nom.
    pub(super) fn chaine_du_demarrage_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        mut r: Reglage,
    ) {
        let choisie = self.settings.startup_channel.clone();
        let valeur = if choisie.is_empty() {
            tr("Aucune")
        } else {
            &choisie
        };
        r.commande = c::largeur_de_liste(ui, valeur);
        // `Some("")` : aucune.
        let mut voulue: Option<String> = None;
        let mut ouverte = false;
        c::ligne_de_reglage(ui, &r, |ui| {
            let b = c::bouton_de_liste(ui, r.nom, valeur);
            c::menu_de(&b, LARGE, true, cote(ui, &b), |ui| {
                ouverte = true;
                voulue = self.chaines_du_demarrage(ui, ctx, &b, &choisie);
                if voulue.is_some() {
                    ui.close();
                }
            });
        });
        // Les propositions de Twitch suivent ce champ, pas la recherche.
        self.startup_editing = ouverte;
        let Some(nom) = voulue else { return };
        if nom.is_empty() {
            self.settings.startup_channel.clear();
        } else {
            self.choisir_chaine_au_demarrage(&nom);
        }
    }

    fn chaines_du_demarrage(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        b: &Response,
        choisie: &str,
    ) -> Option<String> {
        let ouvre = vient_de_s_ouvrir(ctx, "chaîne du démarrage");
        if ouvre {
            self.startup_draft.clear();
        }
        let (bas, haut, valider) = ctx.input_mut(|i| {
            let mut appui = |k| i.consume_key(egui::Modifiers::NONE, k);
            (
                appui(egui::Key::ArrowDown),
                appui(egui::Key::ArrowUp),
                appui(egui::Key::Enter),
            )
        });
        let l = ui.available_width();
        let (champ, _) = ui.allocate_exact_size(vec2(l, style::H_BOUTON), Sense::hover());
        let id = egui::Id::unique("champ de la chaîne du démarrage");
        let nom = tr("Nom de la chaîne");
        let rep = c::champ(ui, champ, id, &mut self.startup_draft, nom);
        if ouvre {
            rep.request_focus();
        }
        let besoin = self.startup_draft.trim().trim_start_matches(['@', '#']);
        let besoin = besoin.to_lowercase();
        let siennes = chaines_vod(&self.settings.favorites, &self.followed);
        let siennes = chaines_vod(&siennes, &self.history.items);
        let mut liste: Vec<String> = Vec::new();
        if besoin.is_empty() {
            // Vide : ne plus en ouvrir, puis la sienne en premier.
            if !choisie.is_empty() {
                liste.push(String::new());
                liste.push(choisie.to_owned());
            }
            liste.extend(siennes.into_iter().filter(|l| l != choisie));
        } else {
            let trouvees = crate::proximite::trouver(&besoin, siennes);
            liste.extend(trouvees.into_iter().take(SIENNES));
            let twitch = self.suggestions_pour(&besoin).map(|s| s.login.clone());
            for l in twitch.take(PROPOSEES).collect::<Vec<_>>() {
                if !liste.contains(&l) {
                    liste.push(l);
                }
            }
            liste = crate::proximite::classer(&besoin, liste, |_| ());
            // Le nom exact, d'abord s'il est connu, sinon à la fin.
            if let Some(exact) = crate::login::normalize(&besoin) {
                match liste.iter().position(|l| *l == exact) {
                    Some(i) => liste[..=i].rotate_right(1),
                    None => liste.push(exact),
                }
            }
        }
        if liste.is_empty() {
            phrase(ui, tr("Tapez le nom d'une chaîne."));
            return None;
        }
        let cle = id.with("rang");
        let mut rang = ctx.data(|d| d.get_temp::<usize>(cle)).unwrap_or(0);
        if ouvre || rep.changed() {
            rang = 0;
        }
        let dernier = liste.len() - 1;
        rang = (rang.min(dernier) + usize::from(bas))
            .saturating_sub(usize::from(haut))
            .min(dernier);
        let bouge = bas || haut;
        // Entrée ne choisit que ce qu'on a tapé ou désigné : ouvrir la liste et valider ne change rien.
        let designe = !besoin.is_empty() || rang > 0;
        let mut voulue = (valider && designe).then(|| liste[rang].clone());
        let souris = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
        let place = hauteur_libre(ui, b, style::H_BOUTON);
        let h = liste.len() as f32 * H_CHAINE;
        egui::ScrollArea::vertical()
            .max_height(place)
            .min_scrolled_height(place.min(h))
            .show(ui, |ui| {
                for (i, nom) in liste.iter().enumerate() {
                    let taille = vec2(ui.available_width(), H_CHAINE - style::ENTRE_LIGNES);
                    let (r, _) = ui.allocate_exact_size(taille, Sense::hover());
                    let rep = if nom.is_empty() {
                        aucune_ui(ui, r, i == rang)
                    } else {
                        let photo = if self.chaine_connue(nom) || besoin.is_empty() {
                            self.avatars.get(nom)
                        } else {
                            None
                        };
                        c::chaine_de_menu(ui, r, nom, photo, [i == rang, nom == choisie])
                    };
                    if bouge && i == rang {
                        rep.scroll_to_me(None);
                    }
                    if rep.hovered() && souris {
                        rang = i;
                    }
                    if rep.clicked() {
                        voulue = Some(nom.clone());
                    }
                }
            });
        ctx.data_mut(|d| d.insert_temp(cle, rang));
        voulue
    }
}

fn aucune_ui(ui: &Ui, r: Rect, designee: bool) -> Response {
    let t = tr("Aucune");
    let id = ui.scope_id().with("aucune chaîne");
    let rep = ui.interact(r, id, Sense::CLICK | Sense::DRAG);
    rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t));
    let etat = if designee {
        c::Ligne::Choisie
    } else {
        c::Ligne::Repos
    };
    c::fond_ligne(ui, &rep, r, etat);
    let g = r.left_center() + vec2(style::E12, 0.0);
    let encre = style::palette().texte;
    c::ligne(
        ui.painter(),
        g,
        t,
        Texte::Corps,
        encre,
        r.width() - style::E24,
    );
    rep
}

/// Dessous si la liste y tient, sinon du côté où il y a le plus de place : (dessus, sa hauteur).
fn place(ui: &Ui, b: &Response) -> (bool, f32) {
    let ecran = ui.ctx().content_rect();
    let dessous = ecran.bottom() - b.rect.bottom();
    let dessus = b.rect.top() - ecran.top();
    if dessous >= dessus.min(HAUTEUR + 2.0 * style::H_BOUTON) {
        (false, dessous)
    } else {
        (true, dessus)
    }
}

fn cote(ui: &Ui, b: &Response) -> RectAlign {
    if place(ui, b).0 {
        RectAlign::TOP_END
    } else {
        RectAlign::BOTTOM_END
    }
}
