//! Interface, redessinée écran par écran (un fichier par écran dans ce dossier ; jetons : `style`, composants : `composants`).
//! Sens unique : l'interface lit l'état de `VelkaApp` et appelle le moteur (`super::logique`), jamais l'inverse. Ce que le
//! moteur offre, écran par écran : `docs/moteur.md`.
use crate::app::*;

mod accueil;
mod barre;
mod brefs;
mod chat;
mod composants;
mod fond;
mod icones;
mod installation;
mod lecteur;
mod mini;
mod multi;
mod parcourir;
mod planning;
mod recherche;
mod reglages;
pub(crate) mod style;
mod titre;
mod vedette;
mod vod;

/// Fenêtre plus étroite : le menu de gauche se réduit seul à ses icônes.
const LARGEUR_MENU_ENTIER: f32 = 860.0;

impl VelkaApp {
    /// Dessine une image. Le moteur a déjà avancé (`tick_all`) et finit après (`apres_dessin`).
    pub(in crate::app) fn dessiner(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        style::suivre(ctx, &self.settings);
        composants::suivre_focus(ctx);
        let fenetre = ui.max_rect().shrink(crate::cadre::maximized_inset(ctx));
        ui.painter()
            .rect_filled(ui.max_rect(), 0.0, style::palette().fond);
        // Lue à chaque image, même ailleurs : hors du lecteur, la vidéo n'est plus analysée.
        let vives = self
            .couleurs_du_live(ctx)
            .filter(|_| !style::contraste_eleve());
        let lueur = vives
            .filter(|_| self.page_active() == View::Watch)
            .filter(|_| self.raison_de_l_arret().is_none())
            .map(style::Lueur::new);
        // Peinte sous tout le reste, une fois la place de la vidéo connue.
        let dessous = ui.painter().add(egui::Shape::Noop);
        // Les Réglages sont posés sur la page, qui continue dessous.
        let vue = self.page_active();
        let couverte = self.view == View::Settings;
        match vue {
            View::Watch if self.fullscreen || self.pip => {
                dans(ui, fenetre, |ui| self.lecteur_plein(ui, ctx));
            }
            View::FirstRun => dans(ui, fenetre, |ui| self.installation_ui(ui, ctx)),
            View::Multi if !self.multi.is_empty() && !self.multi_choix => {
                dans(ui, fenetre, |ui| {
                    reglages::taire(ui, couverte);
                    self.multi_ui(ui, ctx, vives);
                });
                self.recherche_centrale(ctx);
            }
            _ => {
                // Le lecteur garde la place pour la vidéo : menu réduit à ses icônes.
                let etroite = fenetre.width() < LARGEUR_MENU_ENTIER || vue == View::Watch;
                let k = self.ouverture_du_menu(ctx, vue, etroite);
                let l = barre::largeur(if etroite { 0.0 } else { k });
                let (menu, page) = fenetre.split_left_right_at_x(fenetre.left() + l);
                dans(ui, menu, |ui| {
                    reglages::taire(ui, couverte);
                    // Ouvert par-dessus la page : celui-là seulement.
                    if !etroite || k == 0.0 {
                        self.barre_ui(ui, ctx, k, etroite, lueur);
                    }
                });
                dans(ui, page, |ui| {
                    reglages::taire(ui, couverte);
                    // Sous le contenu : un clic va d'abord à lui, ce qui dépasse déplace la fenêtre.
                    let mut haut = page;
                    haut.max.y = page.top() + titre::HAUTEUR;
                    titre::zone_de_deplacement(ui, ctx, haut, "page");
                    let dessous = match vue {
                        View::Home => self.accueil_ui(ui, ctx),
                        View::Parcourir => self.parcourir_ui(ui, ctx),
                        // Il place lui-même ces boutons, avec le chat.
                        View::Watch => return self.lecteur_ui(ui, ctx, lueur),
                        View::Multi => {
                            self.multi_vide_ui(ui, ctx);
                            titre::PAGE
                        }
                        View::Planning => {
                            self.planning_ui(ui, ctx);
                            // Rien ne défile sous ses boutons : pas de voile.
                            let encre = style::palette().texte;
                            return titre::boutons_de_fenetre(ui, ctx, page, encre);
                        }
                        View::Vod => {
                            self.vod_ui(ui, ctx);
                            let encre = style::palette().texte;
                            return titre::boutons_de_fenetre(ui, ctx, page, encre);
                        }
                        View::FirstRun | View::Settings => titre::PAGE,
                    };
                    titre::boutons_de_la_page(ui, ctx, page, dessous);
                });
                barre::retenir_le_clic_en_trop(ui);
                if self.mini_visible() {
                    self.mini_ui(ctx, page);
                }
                if etroite && k > 0.0 {
                    self.menu_par_dessus(ctx, fenetre, k);
                }
                self.recherche_centrale(ctx);
            }
        }
        if let Some(l) = lueur {
            let fond = composants::lueur(ui.max_rect(), self.last_video_rect, &l);
            ui.painter().set(dessous, fond);
        }
        self.reglages_ui(ctx);
        self.brefs_ui(ctx);
        self.voile_de_redemarrage(ctx);
    }
}

/// Dessine dans `zone`, sans rien laisser dépasser.
fn dans(ui: &mut egui::Ui, zone: egui::Rect, contenu: impl FnOnce(&mut egui::Ui)) {
    ui.scope_builder(egui::UiBuilder::new().max_rect(zone), |ui| {
        ui.set_clip_rect(zone.intersect(ui.clip_rect()));
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        contenu(ui);
    });
}

#[cfg(test)]
mod tests {
    /// Partie du code avant les tests, commentaires retirés, avec le numéro de chaque ligne.
    fn lignes(code: &str) -> impl Iterator<Item = (usize, &str)> {
        let code = code.split("#[cfg(test)]").next().unwrap_or_default();
        let nu = |l| str::split(l, "//").next().unwrap_or_default();
        code.lines()
            .enumerate()
            .map(move |(n, l)| (n + 1, nu(l)))
            .filter(|(_, l)| !l.trim_start().starts_with("use "))
    }

    /// Un écran n'écrit ni couleur, ni police, ni mesure : il prend un jeton de `style`, un composant, ou une constante
    /// nommée en tête de fichier. Seuls restent les petits entiers et 0,5 (moitiés, doubles, bornes), et 100 (pourcentage).
    #[test]
    fn aucune_valeur_en_dur_dans_un_ecran() {
        for (nom, code) in [
            ("mod", include_str!("mod.rs")),
            ("accueil", include_str!("accueil.rs")),
            ("barre", include_str!("barre.rs")),
            ("multistream en fond", include_str!("fond.rs")),
            ("mini", include_str!("mini.rs")),
            ("recherche", include_str!("recherche.rs")),
            ("reglages", include_str!("reglages/mod.rs")),
            ("lignes des réglages", include_str!("reglages/lignes.rs")),
            ("listes des réglages", include_str!("reglages/listes.rs")),
            ("blocs des réglages", include_str!("reglages/blocs.rs")),
            ("titre", include_str!("titre.rs")),
            ("brefs", include_str!("brefs.rs")),
            ("vedette", include_str!("vedette.rs")),
            ("parcourir", include_str!("parcourir.rs")),
            ("planning", include_str!("planning.rs")),
            ("vod", include_str!("vod.rs")),
            ("multi", include_str!("multi/mod.rs")),
            ("barre du multistream", include_str!("multi/barre.rs")),
            ("choisir", include_str!("multi/choisir.rs")),
            ("groupes", include_str!("multi/groupes.rs")),
            ("vignettes", include_str!("multi/vignettes.rs")),
            ("places", include_str!("multi/places.rs")),
            ("passage", include_str!("multi/passage.rs")),
            ("installation", include_str!("installation.rs")),
            ("chat", include_str!("chat/mod.rs")),
            ("messages", include_str!("chat/messages.rs")),
            ("chat sans message", include_str!("chat/attente.rs")),
            ("message epinglé", include_str!("chat/epingle.rs")),
            ("saisie", include_str!("chat/saisie.rs")),
            ("lecteur", include_str!("lecteur/mod.rs")),
            ("arret", include_str!("lecteur/arret.rs")),
            ("commandes", include_str!("lecteur/commandes.rs")),
            ("infos", include_str!("lecteur/infos.rs")),
            ("options", include_str!("lecteur/options.rs")),
            ("video", include_str!("lecteur/video.rs")),
        ] {
            for (n, l) in lignes(code) {
                // Sans le glisser, un bouton posé sur du texte ou une vidéo laisse passer l'appui à ce qui est derrière.
                assert!(!l.contains("Sense::click()"), "{nom}:{n} : {l}");
                // Tout mouvement passe par `style` (`anime`, `ouvre`, `suit`, `courbe`) : mêmes durées, même courbe.
                for interdit in ["Color32::", "FontId", "RichText", "animate_"] {
                    assert!(!l.contains(interdit), "{nom}:{n} : {l}");
                }
                if l.contains("const ") {
                    continue;
                }
                let en_dur = l
                    .split(|c: char| !(c.is_alphanumeric() || c == '.' || c == '_'))
                    .filter(|m| m.contains('.'))
                    .filter_map(|m| m.parse::<f32>().ok())
                    .any(|v| v != 100.0 && (v > 3.0 || v.fract() != 0.0) && v != 0.5);
                assert!(!en_dur, "{nom}:{n} : {l}");
            }
        }
    }

    /// Les composants ne créent aucune couleur : toutes viennent du thème.
    #[test]
    fn couleurs_du_theme_seulement() {
        for (nom, code) in [
            ("boutons", include_str!("composants/boutons.rs")),
            ("carte", include_str!("composants/carte.rs")),
            ("chargement", include_str!("composants/chargement.rs")),
            ("choix", include_str!("composants/choix.rs")),
            ("curseurs", include_str!("composants/curseurs.rs")),
            ("etats", include_str!("composants/etats.rs")),
            ("fenetre", include_str!("composants/fenetre.rs")),
            ("images", include_str!("composants/images.rs")),
            ("listes", include_str!("composants/listes.rs")),
            ("navigation", include_str!("composants/navigation.rs")),
            ("reglages", include_str!("composants/reglages.rs")),
            ("texte", include_str!("composants/texte.rs")),
        ] {
            for (n, l) in lignes(code) {
                assert!(!l.contains("Sense::click()"), "{nom}:{n} : {l}");
                for interdit in ["Color32::", "hex_color", "animate_"] {
                    assert!(!l.contains(interdit), "{nom}:{n} : {l}");
                }
            }
        }
    }

    /// Chaque composant qui se clique, posé sur du texte sélectionnable lui-même posé sur une surface qui se glisse : pendant le survol,
    /// l'appui et le glisser, rien de ce qui est derrière ne réagit, et le curseur n'est pas celui du texte.
    #[test]
    fn rien_ne_traverse_ce_qui_est_pose_dessus() {
        use super::composants::{self as c, Role};
        use super::icones::Icone;
        use eframe::egui::{self, pos2, vec2, Event, PointerButton, Rect, Sense};
        type Dessin = fn(&mut egui::Ui, Rect);
        let dessins: [(&str, Dessin); 16] = [
            ("bouton_rond_ici", |ui, r| {
                let id = egui::Id::unique("rond");
                c::bouton_rond_ici(ui, r, id, Role::Image, Icone::Retour, "x");
            }),
            ("croix", |ui, r| {
                c::croix(ui, r.min + vec2(22.0, 17.0), egui::Id::unique("croix"), "x");
            }),
            ("bouton", |ui, _| {
                c::bouton(ui, Role::Principal, None, "Bouton large");
            }),
            ("bouton_de_details", |ui, _| {
                c::bouton_de_details(ui, "Détails", false);
            }),
            ("bouton_rond", |ui, _| {
                c::bouton_rond(ui, Role::Image, Icone::Chat, false, "x");
            }),
            ("bouton_du_son", |ui, _| {
                c::bouton_du_son(ui, Role::Image, true, "x");
            }),
            ("bouton_ici", |ui, r| {
                c::bouton_ici(ui, r, egui::Id::unique("ici"), Role::Principal, "x");
            }),
            ("curseur", |ui, _| {
                c::curseur(ui, 100.0, 40.0, 0.5, 0.1, "x");
            }),
            ("interrupteur", |ui, _| {
                c::interrupteur(ui, None, "x", true);
            }),
            ("ligne_menu", |ui, _| {
                c::ligne_menu(ui, None, "x", None);
            }),
            ("ligne à interrupteur", |ui, _| {
                let l = c::Reglage {
                    clic: c::Clic::Bascule(true),
                    aide: Some("x"),
                    ..c::Reglage::new("x")
                };
                c::ligne_de_reglage(ui, &l, |_| {});
            }),
            ("bouton_de_liste", |ui, _| {
                c::bouton_de_liste(ui, "x", "Une valeur");
            }),
            ("segments_en", |ui, _| {
                c::segments_en(ui, &["Un", "Deux", "Trois"], 0, Role::ChoixPanneau);
            }),
            ("apercu_de_theme", |ui, r| {
                c::apercu_de_theme(ui, r, "x", 0, false);
            }),
            ("titre_de_reglages", |ui, _| {
                c::titre_de_reglages(ui, "Lecture vidéo", true);
            }),
            ("bouton_fenetre", |ui, r| {
                let blanc = super::style::BLANC;
                c::bouton_fenetre(ui, r, c::BoutonFenetre::Fermer, "x", blanc);
            }),
        ];
        let place = Rect::from_min_size(pos2(20.0, 20.0), vec2(120.0, 40.0));
        let ici = place.min + vec2(15.0, 15.0);
        for (nom, dessiner) in dessins {
            let ctx = egui::Context::default();
            crate::polices::ensure(&ctx, false);
            let appui = |pressed, pos| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            let etapes = [
                vec![],
                vec![Event::PointerMoved(ici)],
                vec![],
                vec![appui(true, ici)],
                vec![Event::PointerMoved(ici + vec2(9.0, 3.0))],
                vec![Event::PointerMoved(ici + vec2(15.0, 5.0))],
                vec![appui(false, ici + vec2(15.0, 5.0))],
            ];
            for (n, events) in etapes.into_iter().enumerate() {
                let entree = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 100.0))),
                    events,
                    ..Default::default()
                };
                let mut touche = false;
                let mut sortie = ctx.run_ui(entree, |ui| {
                    let fond = ui.interact(
                        ui.max_rect(),
                        egui::Id::unique("fond"),
                        Sense::click_and_drag(),
                    );
                    let texte =
                        egui::Label::new("du texte\nsur\nplusieurs\nlignes").selectable(true);
                    let texte = ui.put(place, texte);
                    let dans = egui::UiBuilder::new().max_rect(place);
                    ui.scope_builder(dans, |ui| dessiner(ui, place));
                    touche = [fond, texte]
                        .iter()
                        .any(|r| r.hovered() || r.is_pointer_button_down_on() || r.dragged());
                });
                sortie.textures_delta.clear();
                // Première image avec la souris : egui ne connaît pas encore les places.
                if n > 1 {
                    assert!(!touche, "{nom}, étape {n} : l'arrière réagit");
                    let curseur = sortie.platform_output.cursor_icon;
                    assert!(curseur != egui::CursorIcon::Text, "{nom}, étape {n}");
                }
            }
        }
    }
}
