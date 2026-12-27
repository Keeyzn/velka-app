//! Menu de gauche : pages, multistream en fond, chaînes en direct, Réglages en bas. Réduit : les icônes et les photos.
use super::composants as c;
use super::icones::{self, Icone};
use super::style::{self, Texte};
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{pos2, vec2, Rect, Response, Sense, Ui, Vec2};

pub(super) const LARGEUR: f32 = 216.0;
const LARGEUR_ICONES: f32 = 60.0;
/// Réduit ; sur Mac, il contient les boutons ronds de la fenêtre.
pub(super) const LARGEUR_REDUITE: f32 = if crate::cadre::MACOS {
    super::titre::BOUTONS_DU_MAC.x
} else {
    LARGEUR_ICONES
};
const MARGE: f32 = style::E12;
/// Part de l'ouverture à partir de laquelle les textes sont dessinés : avant, il n'y a la place que des icônes.
const TEXTES: f32 = 0.08;
pub(super) const H_LIGNE: f32 = style::H_BOUTON;
/// Place qu'il faut aux chaînes en direct : leur titre et une ligne, au-dessus de Réglages.
const H_CHAINES: f32 = 2.0 * H_LIGNE + style::E24;
/// Au-dessus de leur titre.
const AVANT_CHAINES: f32 = style::E20;

/// Ce qu'une chaîne demande par son menu du clic droit, appliqué après le dessin.
#[derive(Default)]
pub(super) struct Demande {
    pub(super) favori: Option<String>,
    pub(super) cloche: Option<String>,
    pub(super) multi: Option<String>,
}

/// Le menu là où il manque de place pour rester ouvert : il s'ouvre par-dessus la page.
#[derive(Clone, Copy, PartialEq)]
struct Etat {
    par_dessus: bool,
    page: View,
    etroite: bool,
}

fn id() -> egui::Id {
    egui::Id::unique("menu_de_gauche")
}

/// Largeur du menu ; `k` : 0 réduit, 1 ouvert.
pub(super) fn largeur(k: f32) -> f32 {
    egui::lerp(LARGEUR_REDUITE..=LARGEUR, k).round()
}

/// Secondes pendant lesquelles un second clic au même endroit est de trop, après celui qui a déplacé le bouton.
const CLIC_EN_TROP: f64 = 0.4;

/// Le bouton du menu part de sous la souris : le second clic d'un double-clic tomberait sur ce qui prend sa place, et agrandirait la
/// fenêtre. À appeler après tout ce qui est sur ce calque.
pub(super) fn retenir_le_clic_en_trop(ui: &Ui) {
    let clic: Option<(f64, egui::Pos2)> = ui.data(|d| d.get_temp(id().with("clic")));
    if let Some((_, ou)) = clic.filter(|(t, _)| ui.input(|i| i.time) - t < CLIC_EN_TROP) {
        let r = Rect::from_center_size(ou, Vec2::splat(style::E8));
        let cle = id().with(("clic en trop", ui.layer_id()));
        ui.interact(r, cle, Sense::CLICK | Sense::DRAG);
    }
}

fn fermer_par_dessus(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        if let Some(mut e) = d.get_temp::<Etat>(id()) {
            e.par_dessus = false;
            d.insert_temp(id(), e);
        }
    });
}

impl VelkaApp {
    /// 0 réduit, 1 ouvert. Il ne glisse que quand on le demande : une autre page, ou une fenêtre rétrécie, le montre tout de suite à sa
    /// taille.
    pub(super) fn ouverture_du_menu(&self, ctx: &egui::Context, page: View, etroite: bool) -> f32 {
        let avant = ctx.data(|d| d.get_temp::<Etat>(id()));
        let couvert = self.view == View::Settings || super::recherche::ouverte(ctx);
        let meme = avant.is_some_and(|e| e.page == page && e.etroite == etroite);
        let par_dessus = etroite && meme && !couvert && avant.is_some_and(|e| e.par_dessus);
        let e = Etat {
            par_dessus,
            page,
            etroite,
        };
        ctx.data_mut(|d| d.insert_temp(id(), e));
        let ouvert = if etroite {
            par_dessus
        } else {
            !self.settings.sidebar_collapsed
        };
        if !meme || (etroite && couvert) || self.settings.motion_level() != 0 {
            style::poser(ctx, id(), ouvert);
        }
        style::anime(ctx, id(), ouvert, style::GLISSEMENT)
    }

    /// Le bouton de la tête du menu.
    fn basculer_le_menu(&mut self, ctx: &egui::Context, etroite: bool) {
        let ouvert = if etroite {
            let Some(mut e) = ctx.data(|d| d.get_temp::<Etat>(id())) else {
                return;
            };
            e.par_dessus = !e.par_dessus;
            ctx.data_mut(|d| d.insert_temp(id(), e));
            e.par_dessus
        } else {
            self.settings.sidebar_collapsed = !self.settings.sidebar_collapsed;
            !self.settings.sidebar_collapsed
        };
        // Rien ne bouge au clavier.
        if c::au_clavier(ctx) {
            style::poser(ctx, id(), ouvert);
        }
        ctx.request_repaint();
    }

    /// Lecteur ou fenêtre étroite : le menu ouvert est posé sur la page assombrie, qui garde sa place. Un clic à côté, Échap ou un choix
    /// le referme.
    pub(super) fn menu_par_dessus(&mut self, ctx: &egui::Context, fenetre: Rect, k: f32) {
        let ouvert = ctx
            .data(|d| d.get_temp::<Etat>(id()))
            .is_some_and(|e| e.par_dessus);
        let calque = id().with("par_dessus");
        if ouvert {
            // Ni Tab, ni la souris, ni les raccourcis n'atteignent la page.
            let l = egui::LayerId::new(egui::Order::Foreground, calque);
            ctx.memory_mut(|m| m.set_modal_layer(l));
            if !egui::Popup::is_any_open(ctx)
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                fermer_par_dessus(ctx);
            }
        }
        egui::Area::new(calque)
            .order(egui::Order::Foreground)
            .fixed_pos(fenetre.min)
            .constrain(false)
            .interactable(ouvert)
            .fade_in(false)
            .show(ctx, |ui| {
                let (r, clic) = ui.allocate_exact_size(fenetre.size(), Sense::CLICK | Sense::DRAG);
                ui.painter()
                    .rect_filled(r, 0.0, style::voile(style::VOILE_PAGE * k));
                // La fenêtre se déplace et se ferme toujours.
                let haut = r.with_max_y(r.top() + super::titre::HAUTEUR);
                let en_haut = super::titre::zone_de_deplacement(ui, ctx, haut, "sous_le_menu");
                super::titre::boutons_de_fenetre(ui, ctx, r, style::BLANC.gamma_multiply(k));
                let menu = r.with_max_x(r.left() + largeur(k));
                super::dans(ui, menu, |ui| {
                    // Un clic entre deux lignes n'est pas un clic à côté.
                    ui.interact(menu, calque.with("fond"), Sense::CLICK | Sense::DRAG);
                    if self.barre_ui(ui, ctx, k, true, None) || clic.clicked() || en_haut {
                        fermer_par_dessus(ctx);
                    }
                    retenir_le_clic_en_trop(ui);
                });
            });
    }

    /// Menu du clic droit d'une chaîne : favori, multistream, et la cloche.
    pub(super) fn menu_chaine(&self, r: &Response, login: &str, d: &mut Demande) {
        crate::app::logique::avance::viser(r, login);
        let favori = self.settings.favorites.iter().any(|f| f == login);
        let cloche = tr("Me prévenir quand elle passe en direct");
        let t = if favori {
            tr("Retirer des favoris")
        } else {
            tr("Ajouter aux favoris")
        };
        let ajouter = tr("Ajouter au Multistream");
        c::menu_clic_droit(r, &[t, ajouter, cloche], true, |ui| {
            if c::ligne_menu(ui, Some(Icone::Coeur), t, None).clicked() {
                d.favori = Some(login.to_owned());
                ui.close();
            }
            if c::ligne_menu(ui, Some(Icone::Grille), ajouter, None).clicked() {
                d.multi = Some(login.to_owned());
                ui.close();
            }
            let on = self.previent(login);
            if c::interrupteur(ui, Some(Icone::Cloche), cloche, on).clicked() {
                d.cloche = Some(login.to_owned());
                ui.close();
            }
        });
    }

    pub(super) fn appliquer_demande(&mut self, ctx: &egui::Context, d: Demande) {
        if let Some(l) = d.favori {
            self.basculer_favori(ctx, &l);
        }
        if let Some(l) = d.cloche {
            self.basculer_notification(&l);
        }
        if let Some(l) = d.multi {
            self.ajouter_au_multistream(ctx, l);
        }
    }

    /// Ajoute un live au multistream et y va.
    pub(super) fn ajouter_au_multistream(&mut self, ctx: &egui::Context, login: String) {
        self.multi_add(ctx, login);
        self.aller(ctx, View::Multi);
    }

    /// `k` : 0 réduit, 1 ouvert ; entre les deux, il glisse : son contenu, déjà à sa taille, se découvre. Rend vrai si on y a choisi
    /// quelque chose.
    pub(super) fn barre_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        k: f32,
        etroite: bool,
        lueur: Option<style::Lueur>,
    ) -> bool {
        let reduit = k < TEXTES;
        let k = if reduit { 0.0 } else { k };
        let mut choisi = false;
        let zone = ui.max_rect();
        let pal = style::palette();
        let fond = lueur.map_or(pal.cote, |l| l.panneau(pal.cote).0);
        ui.painter().rect_filled(zone, 0.0, fond);
        if style::contraste_eleve() {
            ui.painter().vline(
                zone.right() - style::TRAIT / 2.0,
                zone.y_range(),
                (style::TRAIT, pal.trait_),
            );
        }
        // Mac : la place des boutons ronds de la fenêtre.
        let haut = if crate::cadre::MACOS { style::E24 } else { 0.0 };
        let tete = Rect::from_min_size(zone.min, vec2(zone.width(), super::titre::HAUTEUR + haut));
        super::titre::zone_de_deplacement(ui, ctx, tete, "menu");
        let ligne_tete = Rect::from_min_max(pos2(zone.left(), tete.top() + haut), tete.max);
        self.tete_du_menu(ui, ctx, ligne_tete, k, etroite);

        // Réduit, les icônes sont au milieu.
        let marge = egui::lerp((LARGEUR_REDUITE - H_LIGNE) / 2.0..=MARGE, k);
        let l = if reduit {
            H_LIGNE
        } else {
            LARGEUR - 2.0 * MARGE
        };
        let corps = Rect::from_min_max(
            pos2(zone.left() + marge, tete.bottom()),
            pos2(zone.left() + marge + l, zone.bottom() - style::E12),
        );
        super::dans(ui, corps, |ui| {
            // La barre de défilement des chaînes va dans la marge.
            ui.set_clip_rect(zone);
            ui.spacing_mut().item_spacing.y = style::ENTRE_LIGNES;
            let page = self.page_active();
            let ouverts = self.view == View::Settings;
            let ouverte = super::recherche::ouverte(ctx);
            if c::ligne_recherche(ui, ouverte, reduit).clicked() {
                super::recherche::ouvrir(ctx, false);
                choisi = true;
            }
            for (icone, nom, vue) in [
                (Icone::Maison, tr("Accueil"), View::Home),
                (Icone::Boussole, tr("Parcourir"), View::Parcourir),
                (Icone::Calendrier, tr("Planning"), View::Planning),
                (Icone::Historique, tr("VOD"), View::Vod),
                (Icone::Grille, tr("Multistream"), View::Multi),
            ] {
                let actif = page == vue && !ouverts;
                if c::ligne_nav(ui, icone, nom, actif, reduit).clicked() {
                    // Déjà dans une catégorie : le menu ramène à toutes.
                    if actif {
                        self.parcourir.categorie = None;
                    }
                    self.aller(ctx, vue);
                    choisi = true;
                }
            }
            if self.multi_en_fond() {
                if reduit {
                    self.multi_en_fond_reduit(ui);
                } else {
                    let reste = ui.available_height() - H_LIGNE - style::E8;
                    // Une ligne de la liste, si on a des chaînes en direct : Réglages et son écart sont déjà hors de `reste`.
                    let liste = if self.lives_barre().is_empty() {
                        0.0
                    } else {
                        AVANT_CHAINES + H_CHAINES - H_LIGNE
                    };
                    self.multi_en_fond_ui(ui, ctx, [reste, liste]);
                }
            }
            ui.add_space(AVANT_CHAINES - style::ENTRE_LIGNES);
            choisi |= self.chaines_ui(ui, ctx, k, zone.right(), fond);
            // Réglages : après la liste, pour que Tab suive l'ordre affiché.
            let bas = Rect::from_min_max(pos2(corps.left(), corps.bottom() - H_LIGNE), corps.max);
            super::dans(ui, bas, |ui| {
                let nom = tr("Réglages");
                let rep = c::ligne_nav(ui, Icone::Curseurs, nom, ouverts, reduit);
                super::reglages::rendre_le_focus(ctx, &rep);
                if rep.clicked() {
                    self.aller(ctx, View::Settings);
                    choisi = true;
                }
            });
        });
        choisi
    }

    /// Logo et nom, et le bouton du menu, toujours visible : à droite, ou réduit, à la place du logo.
    fn tete_du_menu(&mut self, ui: &mut Ui, ctx: &egui::Context, r: Rect, k: f32, etroite: bool) {
        let reduit = k == 0.0;
        let y = r.center().y;
        // Il suit le bord du menu qui glisse, d'une place à l'autre.
        let ouvert = LARGEUR - MARGE - style::H_BOUTON / 2.0;
        let x = r.left() + egui::lerp(LARGEUR_REDUITE / 2.0..=ouvert, k);
        let bouton = Rect::from_center_size(pos2(x, y), Vec2::splat(style::H_BOUTON));
        // Avant le bouton, pour qu'il passe dessus.
        if !reduit {
            ui.scope(|ui| {
                ui.set_opacity(k);
                let mut coupe = ui.clip_rect();
                coupe.max.x = coupe.max.x.min(bouton.left());
                ui.set_clip_rect(coupe);
                // Là où commencent les photos des chaînes.
                let x = r.left() + MARGE + style::E8;
                let logo =
                    Rect::from_min_size(pos2(x, y - style::E24 / 2.0), Vec2::splat(style::E24));
                c::logo(ui, logo);
                let x = logo.right() + style::E10;
                c::ligne(
                    ui.painter(),
                    pos2(x, y),
                    "Velka",
                    Texte::Fort,
                    style::palette().texte,
                    r.left() + ouvert - style::H_BOUTON / 2.0 - x,
                );
            });
        }
        let nom = if reduit {
            tr("Agrandir la barre latérale")
        } else {
            tr("Réduire la barre latérale")
        };
        // Le même bouton aux deux places : il garde le focus du clavier.
        let b = ui.interact(bouton, id().with("replier"), Sense::click_and_drag());
        b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, nom));
        let encre = c::fond_bouton(ui, &b, bouton, c::Role::Nu);
        let i = Rect::from_center_size(bouton.center(), Vec2::splat(style::ICONE));
        icones::dessiner(ui.painter(), i, Icone::BarreLaterale, encre);
        let b = if reduit {
            c::aide_a_cote(b, nom)
        } else {
            c::aide(b, nom)
        };
        if b.clicked() {
            if let Some(ou) = b.interact_pointer_pos() {
                let t = ctx.input(|i| i.time);
                ctx.data_mut(|d| d.insert_temp(id().with("clic"), (t, ou)));
            }
            self.basculer_le_menu(ctx, etroite);
        }
    }

    /// `bord` : le bord droit du menu ; `fond` : sa couleur. Rend vrai si on a ouvert un live.
    fn chaines_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        k: f32,
        bord: f32,
        fond: egui::Color32,
    ) -> bool {
        // Petite fenêtre, sous un multistream en fond : rien ne passe sous Réglages.
        if ui.available_height() < H_CHAINES {
            return false;
        }
        let reduit = k == 0.0;
        let pal = style::palette();
        let lives = self.lives_barre();
        let attente = lives.is_empty() && self.lives_en_attente();
        let reconnexion = !reduit
            && self.settings.show_follows
            && self.connected()
            && self.follows_state == FollowsState::NeedsReconnect;
        if lives.is_empty() && !attente && !reconnexion {
            return false;
        }
        if !reduit {
            let r = ui.available_rect_before_wrap();
            let g = pos2(r.left() + style::E8, r.top() + style::E8);
            c::ligne(
                ui.painter(),
                g,
                tr("En direct"),
                Texte::Second,
                pal.discret,
                r.width(),
            );
            ui.add_space(style::E24 * k);
        }
        if reconnexion {
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(style::E8 as i8, 0))
                .show(ui, |ui| {
                    c::texte(
                        ui,
                        Texte::Second,
                        tr("Reconnectez-vous dans Réglages pour afficher vos chaînes suivies sur Twitch."),
                    );
                });
            ui.add_space(style::E8);
        }
        let mut vue = ui.available_rect_before_wrap();
        let l = vue.width();
        vue.max = pos2(bord, (vue.bottom() - H_LIGNE - style::E8).max(vue.top()));
        let mut ouvrir = None;
        let mut d = Demande::default();
        super::dans(ui, vue, |ui| {
            let zone = egui::ScrollArea::vertical()
                .id_salt("chaines")
                .auto_shrink([false, false])
                .min_scrolled_height(0.0);
            let zone = zone.show(ui, |ui| {
                ui.set_max_width(l);
                ui.spacing_mut().item_spacing.y = style::ENTRE_LIGNES;
                if attente {
                    let a = c::page_en_route(ctx, "lives", c::Rythme::PAGE);
                    for _ in 0..4 {
                        c::ligne_chaine_attente(ui, k, &a);
                    }
                    return;
                }
                // Un seul arrêt de Tab pour toute la liste : les flèches vont d'une chaîne à l'autre.
                let cle = ui.scope_id().with("ligne_active");
                let dernier = lives.len().saturating_sub(1);
                let actif = ui
                    .data(|d| d.get_temp::<usize>(cle))
                    .unwrap_or(0)
                    .min(dernier);
                for (i, l) in lives.iter().enumerate() {
                    let r = c::ligne_chaine(
                        ui,
                        &c::Chaine {
                            photo: l.avatar,
                            nom: &l.login,
                            jeu: &l.game,
                            spectateurs: l.viewers,
                            en_cours: self.watching_login() == Some(l.login.as_str()),
                        },
                        k,
                        i == actif,
                    );
                    if r.has_focus() {
                        let cible = fleches(ui, &r, i, dernier);
                        if cible != i {
                            ui.data_mut(|d| d.insert_temp(cle, cible));
                            ui.data_mut(|d| d.insert_temp(cle.with("focus"), true));
                            ctx.request_repaint();
                        }
                    } else if i == actif
                        && ui
                            .data_mut(|d| d.remove_temp::<bool>(cle.with("focus")))
                            .is_some()
                    {
                        r.request_focus();
                        r.scroll_to_me(None);
                    }
                    self.menu_chaine(&r, &l.login, &mut d);
                    if r.clicked() {
                        ouvrir = Some(l.login.clone());
                    }
                }
            });
            let y = zone.state.clamped_offset().y;
            let suite = y + zone.inner_rect.height() < zone.content_size.y - style::TRAIT;
            // Sur la lueur, le fond n'est pas d'une seule couleur.
            if fond.is_opaque() {
                c::fondre_les_bords(ui.painter(), vue, [y > 0.0, suite], fond);
            }
        });
        self.appliquer_demande(ctx, d);
        let Some(l) = ouvrir else {
            return false;
        };
        self.start_watch(ctx, l);
        true
    }
}

/// Flèches haut et bas sur une ligne qui a le focus : le rang de la ligne voulue.
fn fleches(ui: &Ui, r: &Response, i: usize, dernier: usize) -> usize {
    ui.memory_mut(|m| {
        m.set_focus_lock_filter(
            r.id,
            egui::EventFilter {
                vertical_arrows: true,
                ..Default::default()
            },
        );
    });
    let (bas, haut) = ui.input_mut(|e| {
        (
            e.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
            e.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
        )
    });
    match (bas, haut) {
        (true, _) => (i + 1).min(dernier),
        (_, true) => i.saturating_sub(1),
        _ => i,
    }
}
