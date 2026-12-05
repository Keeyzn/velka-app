//! Accueil : titre, jeux en direct, live en vedette, puis les autres lives en grille.
use crate::app::logique::accueil::{games_of, sort_infos, LiveInfo};
use crate::app::VelkaApp;
use crate::ui::composants as c;
use crate::ui::icones::Icone;
use crate::ui::style::{self, Graisse};
use crate::ui::theme as t;
use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Rect, RichText, Sense};

/// Espace entre deux cartes de la grille.
const ECART: f32 = 16.0;

/// Grille des cartes : autant de colonnes d'au moins 260 points que la largeur `dispo` en permet, cartes élargies pour
/// remplir la ligne. Renvoie la largeur d'une carte (arrondie vers le bas pour que la ligne ne passe jamais à la suivante).
fn largeur_carte(dispo: f32) -> f32 {
    let colonnes = ((dispo + ECART) / (260.0 + ECART)).floor().max(1.0);
    ((dispo - ECART * (colonnes - 1.0)) / colonnes).floor()
}

/// Hauteur du bandeau vedette : l'aperçu 16:9 occupe la moitié droite, marge de 8 autour ; au plus un tiers de la
/// hauteur visible `vue`, pour que les cartes tiennent aussi sur le premier écran.
fn hauteur_vedette(largeur: f32, vue: f32) -> f32 {
    let ideale = (largeur / 2.0 - style::espace(4)) * 9.0 / 16.0 + style::espace(4);
    ideale.min(vue * 0.34).clamp(180.0, 360.0)
}

/// Menu du clic droit d'un live : ajouter ou retirer des favoris.
fn menu_favori(resp: &egui::Response, login: &str, favori: bool, fav: &mut Option<(String, bool)>) {
    resp.context_menu(|ui| {
        let texte = if favori {
            crate::i18n::tr("Retirer des favoris")
        } else {
            crate::i18n::tr("Ajouter aux favoris")
        };
        if ui.button(texte).clicked() {
            *fav = Some((login.to_string(), !favori));
            ui.close();
        }
    });
}

/// Avatar au centre d'une image absente (aperçus désactivés ou pas encore chargés).
fn avatar_au_centre(painter: &egui::Painter, zone: Rect, info: &LiveInfo) {
    let cote = (zone.height() * 0.35).clamp(32.0, 72.0);
    c::avatar(
        painter,
        Rect::from_center_size(zone.center(), vec2(cote, cote)),
        info.avatar,
        info.login.chars().next().unwrap_or('?'),
        false,
        false,
    );
}

/// Ce que l'utilisateur a demandé sur l'accueil, appliqué après le dessin.
#[derive(Default)]
struct Choix {
    jeu: Option<Option<String>>,
    carte: Option<String>,
    regarder: Option<String>,
    favori: Option<(String, bool)>,
    trier: bool,
    actualiser: bool,
}

/// Part du fond du thème posée sur les couleurs du live : le bandeau reste dans la palette.
const VOILE: f32 = 0.3;

/// `a` rapprochée de `b` de `t` (0 à 1).
fn melange(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Contraste visé pour le texte blanc du bandeau vedette (4,5:1, seuil WCAG du texte courant).
const CONTRASTE_VISE: f32 = 4.5;
/// Contraste minimal du texte blanc (3:1, seuil WCAG des grands textes) : en dessous, même assombri, le texte passe en
/// noir.
const CONTRASTE_BLANC_MIN: f32 = 3.0;
/// Voile noir le plus fort posé sur le bandeau pour garder le texte blanc.
const ASSOMBRI_MAX: f32 = 0.5;

/// Contraste du texte blanc sur `fond` (luminance relative WCAG).
fn contraste_blanc(fond: Color32) -> f32 {
    let lin = |c: u8| {
        let c = c as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let l = 0.2126 * lin(fond.r()) + 0.7152 * lin(fond.g()) + 0.0722 * lin(fond.b());
    1.05 / (l + 0.05)
}

/// Voile noir (0 à `ASSOMBRI_MAX`) à poser sur `fond` pour que le texte blanc y soit lisible : le plus léger qui atteint
/// `CONTRASTE_VISE`, sinon le plus fort s'il atteint au moins `CONTRASTE_BLANC_MIN`. `None` : fond trop clair même
/// assombri, texte noir sans voile.
fn assombrir(fond: Color32) -> Option<f32> {
    let pas = |i: u8| f32::from(i) * ASSOMBRI_MAX / 10.0;
    (0..=10)
        .map(pas)
        .find(|t| contraste_blanc(melange(fond, Color32::BLACK, *t)) >= CONTRASTE_VISE)
        .or_else(|| {
            (contraste_blanc(melange(fond, Color32::BLACK, ASSOMBRI_MAX)) >= CONTRASTE_BLANC_MIN)
                .then_some(ASSOMBRI_MAX)
        })
}

/// Bandeau vedette : fond aux couleurs du live (gris sans aperçu), nom, « jeu ● spectateurs », bouton « Regarder »,
/// aperçu à droite.
fn vedette(
    ui: &mut egui::Ui,
    vue: f32,
    info: &LiveInfo,
    ambiance: Option<crate::thumbs::Ambiance>,
    favori: bool,
    choix: &mut Choix,
) {
    let p = style::palette();
    let largeur = ui.available_width();
    let (bande, _) =
        ui.allocate_exact_size(vec2(largeur, hauteur_vedette(largeur, vue)), Sense::hover());
    let rayon = CornerRadius::same(style::R_CARTE);
    let (texte, discret) = match ambiance {
        Some(a) => {
            // Aperçu réduit à quelques pixels, étiré : un dégradé doux des couleurs du live, puis un voile du thème.
            ui.painter().add(
                egui::epaint::RectShape::filled(bande, rayon, Color32::WHITE).with_texture(
                    a.texture,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                ),
            );
            ui.painter()
                .rect_filled(bande, rayon, p.surface.gamma_multiply(VOILE));
            // Texte blanc plein (nom, titre, jeu, spectateurs) le plus souvent possible : le fond est assombri juste
            // assez pour qu'il reste lisible ; noir seulement sur un fond trop clair même assombri.
            match assombrir(melange(a.moyenne, p.surface, VOILE)) {
                Some(t) => {
                    ui.painter().rect_filled(
                        bande,
                        rayon,
                        Color32::from_black_alpha((t * 255.0).round() as u8),
                    );
                    (Color32::WHITE, Color32::WHITE)
                }
                None => (Color32::BLACK, Color32::BLACK.gamma_multiply(0.75)),
            }
        }
        None => {
            ui.painter().rect_filled(bande, rayon, p.surface);
            (p.texte, p.discret)
        }
    };
    let m = style::espace(2);
    let img = Rect::from_min_max(
        pos2(bande.center().x, bande.top() + m),
        bande.right_bottom() - vec2(m, m),
    );
    let resp = ui.interact(
        img,
        egui::Id::unique(("vedette", &info.login)),
        Sense::click(),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &info.login));
    match info.thumb {
        Some(tex) => c::apercu(ui.painter(), img, tex, style::R_IMAGE_VEDETTE),
        None => {
            ui.painter()
                .rect_filled(img, CornerRadius::same(style::R_IMAGE_VEDETTE), p.trait_);
            avatar_au_centre(ui.painter(), img, info);
        }
    }
    let survol = style::anime(
        ui.ctx(),
        resp.id.with("survol"),
        resp.hovered() as u8 as f32,
        style::DUREE,
    );
    if survol > 0.01 {
        ui.painter().rect_stroke(
            img,
            CornerRadius::same(style::R_IMAGE_VEDETTE),
            egui::Stroke::new(1.5, style::anneau_survol().gamma_multiply(survol)),
            egui::StrokeKind::Inside,
        );
    }
    if resp.clicked() {
        choix.carte = Some(info.login.clone());
    }
    menu_favori(&resp, &info.login, favori, &mut choix.favori);

    // Nom, ligne du jeu, bouton : un bloc centré verticalement dans la moitié gauche.
    let x = bande.left() + style::espace(6);
    let max_x = img.left() - style::espace(6);
    let nom = c::une_ligne(
        ui.painter(),
        &info.login,
        style::police(style::T_GRAND, Graisse::Gras),
        texte,
        max_x - x,
    );
    let h_nom = nom.size().y;
    // Titre du live sous le nom : deux lignes au plus, coupées entre les mots, « … » seulement au-delà.
    let mut job = egui::text::LayoutJob::simple(
        info.title.clone(),
        style::police(style::T_TEXTE, Graisse::Normal),
        texte,
        (max_x - x).max(1.0),
    );
    job.wrap.max_rows = 2;
    job.wrap.overflow_character = Some('…');
    let titre = ui.painter().layout_job(job);
    let h_titre = if info.title.is_empty() {
        0.0
    } else {
        titre.size().y + style::espace(1)
    };
    let bloc = h_nom + style::espace(1) + h_titre + 16.0 + style::espace(5) + style::espace(9);
    let haut = bande.center().y - bloc / 2.0;
    ui.painter().galley(pos2(x, haut), nom, texte);
    if h_titre > 0.0 {
        ui.painter()
            .galley(pos2(x, haut + h_nom + style::espace(1)), titre, texte);
    }
    let y_jeu = haut + h_nom + style::espace(1) + h_titre + 8.0;
    c::ligne_jeu(
        ui.painter(),
        pos2(x, y_jeu),
        max_x,
        &info.game,
        Some(info.viewers),
        discret,
    );
    let y_bouton = y_jeu + 8.0 + style::espace(5);
    let mut b = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_max(
                pos2(x, y_bouton),
                pos2(max_x, bande.bottom()),
            ))
            .layout(egui::Layout::left_to_right(egui::Align::TOP)),
    );
    if c::bouton_principal(&mut b, crate::i18n::tr("Regarder")).clicked() {
        choix.regarder = Some(info.login.clone());
    }
}

/// Barre grise arrondie d'un squelette (texte à venir).
fn barre(ui: &egui::Ui, r: Rect) {
    ui.painter().rect_filled(
        r,
        CornerRadius::same(style::R_PILULE),
        style::palette().trait_,
    );
}

/// Pastilles grises à la place des jeux, mêmes hauteur et espacements que les vraies.
fn attente_pastilles(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(style::espace(2), style::espace(2));
        for largeur in [56.0, 104.0, 88.0, 120.0] {
            let (r, _) = ui.allocate_exact_size(vec2(largeur, style::espace(8)), Sense::hover());
            ui.painter().rect_filled(
                r,
                CornerRadius::same(style::R_PILULE),
                style::palette().surface,
            );
        }
    });
    ui.add_space(style::espace(4));
}

/// Bandeau vedette gris de même taille, aperçu et textes à leur future place.
fn attente_vedette(ui: &mut egui::Ui, vue: f32) {
    let p = style::palette();
    let largeur = ui.available_width();
    let (bande, _) =
        ui.allocate_exact_size(vec2(largeur, hauteur_vedette(largeur, vue)), Sense::hover());
    ui.painter()
        .rect_filled(bande, CornerRadius::same(style::R_CARTE), p.surface);
    let m = style::espace(2);
    let img = Rect::from_min_max(
        pos2(bande.center().x, bande.top() + m),
        bande.right_bottom() - vec2(m, m),
    );
    ui.painter()
        .rect_filled(img, CornerRadius::same(style::R_IMAGE_VEDETTE), p.trait_);
    // Même bloc que `vedette` : nom (28), titre, ligne du jeu, bouton.
    let x = bande.left() + style::espace(6);
    let w = img.left() - style::espace(6) - x;
    let bloc = 34.0 + style::espace(1) + 21.0 + 16.0 + style::espace(5) + style::espace(9);
    let haut = bande.center().y - bloc / 2.0;
    barre(
        ui,
        Rect::from_min_size(pos2(x, haut + 5.0), vec2(w * 0.45, 24.0)),
    );
    let y_titre = haut + 34.0 + style::espace(1);
    barre(
        ui,
        Rect::from_min_size(pos2(x, y_titre + 3.0), vec2(w * 0.7, 12.0)),
    );
    let y_jeu = y_titre + 21.0 + 8.0;
    barre(
        ui,
        Rect::from_center_size(pos2(x + w * 0.15, y_jeu), vec2(w * 0.3, 10.0)),
    );
    let y_bouton = y_jeu + 8.0 + style::espace(5);
    ui.painter().rect_filled(
        Rect::from_min_size(pos2(x, y_bouton), vec2(112.0, style::espace(9))),
        CornerRadius::same(style::R_PILULE),
        p.trait_,
    );
}

/// Une ligne de cartes grises (voir `carte_attente`).
fn attente_cartes(ui: &mut egui::Ui) {
    let largeur = ui.available_width();
    let w = largeur_carte(largeur);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(ECART, style::espace(6));
        let colonnes = ((largeur + ECART) / (w + ECART)).floor().max(1.0) as usize;
        for _ in 0..colonnes {
            carte_attente(ui, w);
        }
    });
}

/// Une carte grise de largeur `w` : image au format des vraies, puis nom, titre et jeu à leur future place.
pub(super) fn carte_attente(ui: &mut egui::Ui, w: f32) {
    let (zi, zt) = c::zones_carte(w);
    let (r, _) = ui.allocate_exact_size(vec2(w, zt.bottom()), Sense::hover());
    let img = zi.translate(r.min.to_vec2());
    ui.painter().rect_filled(
        img,
        CornerRadius::same(style::R_CARTE),
        style::palette().surface,
    );
    let t = zt.translate(r.min.to_vec2());
    barre(
        ui,
        Rect::from_min_size(t.left_top() + vec2(0.0, 4.0), vec2(w * 0.4, 12.0)),
    );
    barre(
        ui,
        Rect::from_min_size(t.left_top() + vec2(0.0, 26.0), vec2(w * 0.75, 10.0)),
    );
    barre(
        ui,
        Rect::from_min_size(t.left_top() + vec2(0.0, 45.0), vec2(w * 0.35, 10.0)),
    );
}

/// Ligne discrète quand rien n'est en direct.
fn vide(ui: &mut egui::Ui, texte: &str) {
    ui.label(
        RichText::new(texte)
            .font(style::police(style::T_TEXTE, Graisse::Normal))
            .color(style::palette().discret),
    );
}

impl VelkaApp {
    /// Titre de la section des cartes, avec le tri (et « Actualiser » en mode manuel) à droite.
    fn titre_cartes(&self, ui: &mut egui::Ui, choix: &mut Choix) {
        let tr = crate::i18n::tr;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr("En direct maintenant"))
                    .font(style::police(style::T_TITRE, Graisse::Gras))
                    .color(style::palette().texte),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let croissant = self.settings.home_sort != 0;
                let aide = if croissant {
                    tr("Affiche d'abord les lives qui ont le moins de spectateurs.")
                } else {
                    tr("Affiche d'abord les lives qui ont le plus de spectateurs.")
                };
                // Changement de sens : une flèche glisse et s'efface, l'autre arrive.
                if c::bouton_icone_bascule(
                    ui,
                    Icone::TriDecroissant,
                    Icone::TriCroissant,
                    croissant,
                    aide,
                    false,
                )
                .clicked()
                {
                    choix.trier = true;
                }
                if self.settings.refresh_mode == 2
                    && c::bouton_icone(ui, Icone::Actualiser, tr("Actualiser"), false).clicked()
                {
                    choix.actualiser = true;
                }
            });
        });
        // Même écart sous le titre qu'au-dessus (vedette : `espace(3)` + écart entre éléments).
        ui.add_space(style::espace(3));
    }

    pub(in crate::app) fn home_main(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let tr = crate::i18n::tr;
        let mut choix = Choix::default();
        // Chaînes suivies sur Twitch en direct, puis favoris en direct (sans doublon).
        let mut lives = self.live_followed_infos();
        lives.extend(self.live_favorites());
        let jeux = games_of(&[&lives]);
        // Pastilles seulement à partir de deux jeux ; un jeu retenu qui n'est plus en direct revient à « Tous ».
        let jeu = self
            .home_game
            .clone()
            .filter(|g| jeux.len() >= 2 && jeux.iter().any(|(j, _)| j.eq_ignore_ascii_case(g)));
        if let Some(g) = &jeu {
            lives.retain(|l| l.game.eq_ignore_ascii_case(g));
        }
        // Captures du site (version de développement seulement) : `VELKA_VEDETTE=<login>` force la vedette.
        let forcee = cfg!(debug_assertions)
            .then(|| std::env::var("VELKA_VEDETTE").ok())
            .flatten()
            .and_then(|v| lives.iter().position(|l| l.login.eq_ignore_ascii_case(&v)));
        let vedette_i = forcee.or_else(|| {
            lives
                .iter()
                .enumerate()
                .max_by_key(|(_, l)| l.viewers)
                .map(|(i, _)| i)
        });
        let en_vedette = vedette_i.map(|i| lives.remove(i));
        sort_infos(&mut lives, self.settings.home_sort, None);
        // Même règle que la barre latérale : chaînes suivies pas encore reçues, ou statuts des favoris pas encore lus.
        let attend = (self.settings.show_follows
            && self.connected()
            && matches!(
                self.follows_state,
                crate::app::FollowsState::Idle | crate::app::FollowsState::Loading
            ))
            || (!self.settings.favorites.is_empty()
                && self
                    .settings
                    .favorites
                    .iter()
                    .all(|l| !self.status_cache.contains_key(l)));

        let vue = ui.available_height();
        let fenetre = ui.available_rect_before_wrap();
        egui::ScrollArea::vertical()
            .id_salt("accueil")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                t::follow_keyboard_focus(ui);
                ui.label(
                    RichText::new(tr("Accueil"))
                        .font(style::police(style::T_GRAND, Graisse::Gras))
                        .color(style::palette().texte),
                );
                ui.add_space(style::espace(4));

                if attend && en_vedette.is_none() {
                    attente_pastilles(ui);
                } else if jeux.len() >= 2 {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(style::espace(2), style::espace(2));
                        if c::pastille(ui, tr("Tous"), jeu.is_none()).clicked() {
                            choix.jeu = Some(None);
                        }
                        for (g, _) in &jeux {
                            let actif = jeu.as_deref().is_some_and(|j| j.eq_ignore_ascii_case(g));
                            if c::pastille(ui, g, actif).clicked() {
                                choix.jeu = Some(Some(g.clone()));
                            }
                        }
                    });
                    ui.add_space(style::espace(4));
                }

                match &en_vedette {
                    Some(v) => {
                        let favori = self.settings.favorites.contains(&v.login);
                        // Pas de fond coloré quand les aperçus sont désactivés.
                        let ambiance = v.thumb.and_then(|_| self.thumbs.ambiance(&v.login));
                        vedette(ui, vue, v, ambiance, favori, &mut choix);
                    }
                    None if attend => {
                        attente_vedette(ui, vue);
                        ui.add_space(style::espace(3));
                        self.titre_cartes(ui, &mut choix);
                        attente_cartes(ui);
                    }
                    None if self.settings.favorites.is_empty() => vide(
                        ui,
                        tr("Aucun favori pour le moment. Cherchez une chaîne puis choisissez « Ajouter aux favoris »."),
                    ),
                    None => vide(ui, tr("Aucun favori en direct pour le moment.")),
                }

                if !lives.is_empty() {
                    ui.add_space(style::espace(3));
                    self.titre_cartes(ui, &mut choix);
                    let w = largeur_carte(ui.available_width());
                    let (zi, _) = c::zones_carte(w);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(ECART, style::espace(6));
                        for l in &lives {
                            let resp = c::carte(
                                ui,
                                w,
                                l.thumb,
                                l.avatar,
                                &l.login,
                                &l.title,
                                &l.game,
                                Some(l.viewers),
                            );
                            if l.thumb.is_none() {
                                avatar_au_centre(
                                    ui.painter(),
                                    zi.translate(resp.rect.min.to_vec2()),
                                    l,
                                );
                            }
                            if resp.clicked() {
                                choix.carte = Some(l.login.clone());
                            }
                            let favori = self.settings.favorites.contains(&l.login);
                            menu_favori(&resp, &l.login, favori, &mut choix.favori);
                        }
                    });
                }

                // Le mini-lecteur flotte au-dessus du contenu : une marge en bas laisse tout voir au-dessus de lui,
                // seulement si le contenu passerait dessous (sinon une barre de défilement apparaît pour rien).
                if self.mini_visible() {
                    if let Some(r) = self.mini_last {
                        let limite = r.top() - 20.0;
                        let contenu = ui.min_rect();
                        if fenetre.top() + contenu.height() > limite.min(fenetre.bottom()) {
                            ui.add_space((fenetre.bottom() - limite).max(0.0));
                        }
                    }
                }
            });

        if let Some(g) = choix.jeu {
            if self.settings.remember_game {
                self.settings.home_game = g.clone().unwrap_or_default();
            }
            self.home_game = g;
        }
        if choix.trier {
            self.settings.home_sort = 1 - self.settings.home_sort.min(1);
        }
        if choix.actualiser {
            // Actualisation manuelle : le prochain passage redemande les statuts et les chaînes suivies.
            self.last_status_req = None;
            self.follows_at = None;
        }
        if let Some((l, ajouter)) = choix.favori {
            if ajouter {
                self.ajouter_favori(ctx, &l);
            } else {
                self.retirer_favori(&l);
            }
        }
        if let Some(l) = choix.carte {
            self.start_watch(ctx, l);
            if self.settings.card_click == 1 {
                self.pending_pip = true;
            }
        }
        if let Some(l) = choix.regarder {
            self.start_watch(ctx, l);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encre_lisible_sur_le_fond() {
        // Fond sombre : aucun voile.
        assert_eq!(assombrir(Color32::from_rgb(20, 30, 60)), Some(0.0));
        // Fond clair (beige, gris clair du thème Clair) : assombri, le blanc y atteint au moins 3:1.
        for fond in [Color32::from_rgb(240, 220, 180), Color32::from_gray(243)] {
            let t = assombrir(fond).expect("texte blanc sur un fond assombri");
            assert!(t > 0.0 && t <= ASSOMBRI_MAX);
            assert!(contraste_blanc(melange(fond, Color32::BLACK, t)) >= CONTRASTE_BLANC_MIN);
        }
        // Gris moyen : le voile le plus léger qui donne 4,5:1.
        let t = assombrir(Color32::from_gray(128)).unwrap();
        assert!(
            contraste_blanc(melange(Color32::from_gray(128), Color32::BLACK, t)) >= CONTRASTE_VISE
        );
        // Fond blanc pur : assombri de moitié (gris 128, 3,9:1), le texte reste blanc.
        assert_eq!(assombrir(Color32::WHITE), Some(ASSOMBRI_MAX));
        assert_eq!(
            melange(Color32::BLACK, Color32::WHITE, 0.5),
            Color32::from_gray(128)
        );
    }

    #[test]
    fn grille_et_vedette_bornes() {
        assert_eq!(largeur_carte(100.0), 100.0);
        assert_eq!(largeur_carte(880.0), 282.0);
        assert_eq!(largeur_carte(1000.0), 322.0);
        assert_eq!(hauteur_vedette(200.0, 1000.0), 180.0);
        assert_eq!(hauteur_vedette(4000.0, 2000.0), 360.0);
        assert!((hauteur_vedette(1400.0, 700.0) - 238.0).abs() < 0.01);
    }
}
