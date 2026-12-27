//! Page qui commence par une image en grand, jusqu'en haut de la fenêtre, puis des cartes dessous : l'accueil, Parcourir.
use super::barre::Demande;
use super::composants::{self as c, Role};
use super::icones::Icone;
use super::style::{self, Texte};
use crate::app::logique::accueil::LiveInfo;
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{pos2, vec2, CornerRadius, Rect, Sense, TextureId, Ui, Vec2};

/// Hauteur de l'image : sa part de la page, au moins et au plus.
const PART_IMAGE: f32 = 0.55;
const IMAGE_MIN: f32 = 320.0;
const IMAGE_MAX: f32 = 540.0;
/// Partie de l'image gardée quand elle est coupée en hauteur (0 : le haut), et place des voiles : tête et pied.
const CADRAGE: f32 = 0.35;
const TETE: f32 = 0.3;
const PIED: f32 = 0.4;
/// En sombre, l'image se fond dans la page sur cette hauteur.
const FONDU: f32 = 90.0;
/// Texte posé sur l'image.
const LARGEUR_TEXTE: f32 = 540.0;
/// Largeur assombrie au moins : le nom de la chaîne et depuis quand elle est en direct.
const TEXTE_MIN: f32 = 380.0;
/// Hauteur du texte et des boutons, avec un titre sur deux lignes.
const TEXTE_ENTIER: f32 = 184.0;
/// La page remonte sur le bas de l'image.
const RECOUVRE: f32 = 28.0;

/// Hauteur de l'image : un peu plus de la moitié de la page, la première rangée de cartes reste visible.
fn hauteur_vedette(vue: f32) -> f32 {
    (vue * PART_IMAGE).clamp(IMAGE_MIN, IMAGE_MAX).round()
}

/// Où finit ce qui est posé sur l'image `r`, du titre aux boutons.
pub(super) fn bas_du_texte(r: Rect) -> f32 {
    r.bottom() - RECOUVRE - style::E24
}

/// Largeur du texte posé sur l'image, à partir de `x`.
pub(super) fn largeur_du_texte(r: Rect, x: f32) -> f32 {
    (r.right() - style::MARGE - x).min(LARGEUR_TEXTE)
}

/// La page arrive sous ce qui est posé en haut, une fois défilée de `defile` : 0 tant que c'est l'image, 1 quand c'est elle. `vue` : hauteur
/// visible.
pub(super) fn sur_la_page(vue: f32, defile: f32) -> f32 {
    let depart = hauteur_vedette(vue) - RECOUVRE - style::H_PRINCIPAL - style::E24;
    ((defile - depart) / style::E24).clamp(0.0, 1.0)
}

/// La même chose dès que le texte de l'image arrive sous un en-tête de hauteur `tete` : les deux ne se mélangent pas.
pub(super) fn sous_une_tete(vue: f32, defile: f32, tete: f32) -> f32 {
    let depart = hauteur_vedette(vue) - RECOUVRE - style::E24 - TEXTE_ENTIER - tete;
    ((defile - depart) / style::E24).clamp(0.0, 1.0)
}

/// Ce qu'on demande à un live montré, appliqué après le dessin.
#[derive(Default)]
pub(super) struct ChoixDeLive {
    ouvrir: Option<String>,
    /// Le cœur du live en grand.
    pub(super) favori: Option<String>,
    multi: Option<String>,
    menu: Demande,
}

/// L'image, ou un fond sombre en attendant, assombrie là où on écrit (`texte`).
pub(super) fn image_de_tete(ui: &Ui, r: Rect, image: Option<TextureId>, texte: Rect) {
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    p.rect_filled(r, 0.0, style::FOND_IMAGE);
    // Sans image, le fond uni est déjà sombre : un voile y ferait une tache.
    let Some(t) = image else {
        return fondu_dans_la_page(ui.painter(), r);
    };
    let uv = c::uv_couvrir(r.size(), CADRAGE);
    c::image(&p, r, t, CornerRadius::ZERO, uv);
    let rien = style::voile(0.0);
    let bord = style::voile(style::VOILE_BORD);
    let part = |x0: f32, y0: f32, x1: f32, y1: f32| {
        Rect::from_min_max(
            r.min + r.size() * vec2(x0, y0),
            r.min + r.size() * vec2(x1, y1),
        )
    };
    c::degrade(&p, part(0.0, 0.0, 1.0, TETE), bord, rien, false);
    // Un live peut montrer du texte : le voile est entier derrière le nôtre, et s'efface autour.
    let voile = style::voile(style::VOILE_TEXTE);
    c::voile_de_texte(&p, r, texte, voile);
    c::degrade(&p, part(0.0, PIED, 1.0, 1.0), rien, bord, false);
    fondu_dans_la_page(ui.painter(), r);
}

/// Place de l'image tant qu'on ne sait pas laquelle montrer.
pub(super) fn image_attente(ui: &Ui, r: Rect) {
    ui.painter().rect_filled(r, 0.0, style::FOND_IMAGE);
    fondu_dans_la_page(ui.painter(), r);
}

/// En sombre, le bas de l'image se fond dans la page (en clair, la page est une feuille posée dessus).
fn fondu_dans_la_page(p: &egui::Painter, image: Rect) {
    if !style::clair() {
        let fond = style::palette().fond;
        // Un point de plus en bas : le bord adouci de l'image y laissait une ligne claire.
        let fin = image.max + vec2(0.0, style::TRAIT);
        let bas = Rect::from_min_max(pos2(image.left(), image.bottom() - FONDU), fin);
        c::degrade(p, bas, fond.gamma_multiply(0.0), fond, false);
    }
}

/// À côté de la photo, sur l'image : le nom et depuis quand la chaîne est en direct, puis le jeu et les spectateurs.
fn chaine_en_direct(
    p: &egui::Painter,
    gauche: egui::Pos2,
    [nom, depuis]: [&str; 2],
    infos: [&str; 2],
    largeur: f32,
) {
    let (h1, h2) = (Texte::Fort.interligne(), Texte::Second.interligne());
    let debut = gauche - vec2(0.0, (h1 + h2) / 2.0);
    let y = debut.y + h1 / 2.0;
    let (r, _) = c::ligne(p, pos2(debut.x, y), nom, Texte::Fort, style::BLANC, largeur);
    let x = r.right() + style::E12 + c::R_POINT;
    let reste = gauche.x + largeur - x - style::E12;
    if reste > 0.0 {
        c::point_live(p, pos2(x, y));
        let g = pos2(x + style::E12, y);
        c::ligne(p, g, depuis, Texte::Second, style::BLANC_DISCRET, reste);
    }
    let g = pos2(debut.x, debut.y + h1 + h2 / 2.0);
    let encre = style::BLANC_DISCRET;
    let garder = c::Garder::Seconde;
    c::cote_a_cote(p, g, infos, Texte::Second, encre, largeur, garder);
}

impl VelkaApp {
    /// La page qui défile : `image` dessine dans la place de l'image (s'il y en a une), `corps` ce qui suit, entre les marges. `nom` :
    /// chaque page garde son défilement. Rend de combien elle a défilé ; infini sans image.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn page_sur_image<C>(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        nom: &str,
        avec_image: bool,
        choix: &mut C,
        image: impl FnOnce(&mut Self, &mut Ui, Rect, &mut C),
        corps: impl FnOnce(&mut Self, &mut Ui, &mut C),
    ) -> f32 {
        let zone = ui.max_rect();
        let h = hauteur_vedette(zone.height());
        let sortie = egui::ScrollArea::vertical()
            .id_salt(nom)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(zone.width());
                let haut = ui.max_rect().min;
                if avec_image {
                    let r = Rect::from_min_size(haut, vec2(zone.width(), h));
                    image(self, ui, r, choix);
                    ui.advance_cursor_after_rect(r);
                } else {
                    ui.add_space(style::H_PRINCIPAL);
                }
                // En clair, la page est une feuille aux coins ronds posée sur le bas de l'image.
                if avec_image && style::clair() {
                    let feuille = Rect::from_min_size(
                        haut + vec2(0.0, h - RECOUVRE),
                        vec2(zone.width(), RECOUVRE + style::TRAIT),
                    );
                    let coins = CornerRadius {
                        nw: style::R_PAGE,
                        ne: style::R_PAGE,
                        ..CornerRadius::ZERO
                    };
                    ui.painter()
                        .rect_filled(feuille, coins, style::palette().fond);
                    ui.add_space(style::E20 - RECOUVRE);
                } else if avec_image {
                    ui.add_space(-style::E4);
                } else {
                    ui.add_space(style::E12);
                }
                let marge = egui::Margin {
                    left: style::MARGE as i8,
                    right: style::MARGE as i8,
                    top: 0,
                    bottom: style::MARGE as i8,
                };
                egui::Frame::NONE.inner_margin(marge).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    corps(self, ui, choix);
                });
                ui.add_space(self.reserve_du_mini(ctx));
            });
        if !avec_image {
            return f32::INFINITY;
        }
        sortie.state.clamped_offset().y
    }

    /// Un live en grand. `avec_jeu` : son jeu est écrit, sauf quand toute la page est celle de ce jeu.
    pub(super) fn vedette_ui(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        v: &LiveInfo,
        avec_jeu: bool,
        choix: &mut ChoixDeLive,
    ) {
        let large = ui.interact(r, ui.scope_id().with("vedette"), Sense::CLICK);
        // Image en grand ; en attendant, le petit aperçu ; sans aperçu, un fond sombre uni.
        let image = self.grande_image(&v.login).or(v.thumb);
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        // Du bas vers le haut : boutons, chaîne, titre. Seul le titre a une hauteur qui change, et il grandit vers le haut : d'un live à
        // l'autre, la photo, le nom et les boutons ne bougent pas.
        let x = r.left() + style::MARGE;
        let largeur = largeur_du_texte(r, x);
        let bas = bas_du_texte(r);
        let titre = if v.title.trim().is_empty() {
            &v.login
        } else {
            v.title.trim()
        };
        let g_titre = c::mise_en_page(&p, titre, Texte::Vedette, style::BLANC, largeur, 2);
        let bas_photo = bas - style::H_PRINCIPAL - style::E16;
        let coin = pos2(x, bas_photo - style::PHOTO_CARTE);
        let photo = Rect::from_min_size(coin, Vec2::splat(style::PHOTO_CARTE));
        let y_titre = photo.top() - style::E16 - g_titre.size().y;
        let texte = Rect::from_min_max(
            pos2(x, y_titre),
            pos2(x + g_titre.size().x.max(TEXTE_MIN.min(largeur)), bas),
        );
        image_de_tete(ui, r, image, texte);
        c::photo(&p, photo, v.avatar, &v.login);
        let nb = c::spectateurs(v.viewers);
        let infos = if avec_jeu {
            [v.game.as_str(), &nb]
        } else {
            [&nb, ""]
        };
        let depuis = c::en_direct_depuis(self.status_cache.get(&v.login).map(|(_, s)| s));
        let g = pos2(photo.right() + style::E12, photo.center().y);
        let l = largeur - style::PHOTO_CARTE - style::E12;
        chaine_en_direct(&p, g, [&v.login, &depuis], infos, l);
        let coupe = g_titre.elided;
        p.galley(pos2(x, y_titre), g_titre, style::BLANC);

        let boutons = Rect::from_min_size(
            pos2(x, bas - style::H_PRINCIPAL),
            vec2(r.width() - 2.0 * style::MARGE, style::H_PRINCIPAL),
        );
        c::rangee(ui, boutons, false, |ui| {
            let regarder = Some(Icone::Lecture);
            if c::bouton(ui, Role::PrincipalImage, regarder, tr("Regarder")).clicked() {
                choix.ouvrir = Some(v.login.clone());
            }
            let favori = self.settings.favorites.contains(&v.login);
            let t = if favori {
                tr("Retirer des favoris")
            } else {
                tr("Ajouter aux favoris")
            };
            if c::bouton_rond(ui, Role::Image, Icone::Coeur, favori, t).clicked() {
                choix.favori = Some(v.login.clone());
            }
            let ajouter = tr("Ajouter au Multistream");
            let multi = c::bouton_rond(ui, Role::Image, Icone::Grille, false, ajouter);
            if multi.clicked() {
                choix.multi = Some(v.login.clone());
            }
        });
        let large = if coupe { c::aide(large, titre) } else { large };
        self.menu_chaine(&large, &v.login, &mut choix.menu);
        if large.clicked() {
            choix.ouvrir = Some(v.login.clone());
        }
    }

    /// Une image est montrée pour ce live en grand.
    pub(super) fn a_une_image(&mut self, v: &LiveInfo) -> bool {
        v.thumb.is_some() || self.grande_image(&v.login).is_some()
    }

    /// L'aperçu d'un live en grande taille, s'il est arrivé et si les aperçus sont montrés.
    pub(super) fn grande_image(&mut self, login: &str) -> Option<TextureId> {
        self.settings
            .show_thumbnails
            .then(|| self.thumbs.get(&crate::thumbs::cle_grande(login)))
            .flatten()
    }

    pub(super) fn cartes(
        &mut self,
        ui: &mut Ui,
        lives: &[LiveInfo],
        avec_jeu: bool,
        choix: &mut ChoixDeLive,
    ) {
        c::grille(ui, lives.len(), |ui, l, i| {
            let v = &lives[i];
            let carte = c::Carte {
                apercu: v.thumb,
                photo: v.avatar,
                titre: &v.title,
                nom: &v.login,
                jeu: if avec_jeu { &v.game } else { "" },
                spectateurs: v.viewers,
                contour: c::Contour::SousLaSouris,
            };
            let r = c::carte(ui, l, &carte);
            self.menu_chaine(&r, &v.login, &mut choix.menu);
            if r.clicked() {
                choix.ouvrir = Some(v.login.clone());
            }
        });
    }

    pub(super) fn appliquer_choix_de_live(&mut self, ctx: &egui::Context, choix: ChoixDeLive) {
        if let Some(l) = choix.favori {
            self.basculer_favori(ctx, &l);
        }
        self.appliquer_demande(ctx, choix.menu);
        if let Some(l) = choix.multi {
            self.ajouter_au_multistream(ctx, l);
        } else if let Some(l) = choix.ouvrir {
            self.ouvrir_carte(ctx, l);
        }
    }
}
