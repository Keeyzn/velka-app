//! Les lives du multistream : l'image, son nom, ses commandes sous la souris, et le glisser qui échange deux places.
use crate::app::interface::composants::{self as c, Role};
use crate::app::interface::icones::{self, Icone};
use crate::app::interface::lecteur::video::{Attente, QUALITE_AUDIO};
use crate::app::interface::style::{self, Texte};
use crate::app::logique::lecteur::fit_ratio;
use crate::app::logique::multi::{Slot, SlotState};
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{emath::GuiRounding, pos2, CornerRadius, Rect, Response, Sense, Ui, Vec2};

use super::places::FORMAT;

const BOUTON: f32 = style::H_PRINCIPAL;
const VOLUME: f32 = 84.0;
/// En pixels : une largeur juste, calculée un rien trop courte, ne perd pas un pixel à l'arrondi.
const MARGE_DE_CALCUL: f32 = 0.01;
/// Un nom coupé plus court que ça ne dirait plus rien : la photo reste seule.
const NOM_MIN: f32 = 72.0;
/// Image plus étroite : « Hors ligne », sans phrase.
const ETROITE: f32 = 300.0;
/// Hauteur d'image qui laisse la place à « Connexion perdue ».
const AVEC_MESSAGE: f32 = 160.0;
/// Un cran de molette : 5 % de volume.
const CRAN: f32 = 5.0;
/// Le live qui vient de recevoir le son reste entouré ce temps (secondes), puis le contour s'efface.
const CONTOUR: f32 = 3.0;
const CONTOUR_FIN: f32 = style::OUVERTURE;
/// Hauteur du dégradé au-dessus d'une rangée de commandes.
const FONDU: f32 = 64.0;

/// L'image du live est à l'écran.
pub(super) fn joue(s: &Slot) -> bool {
    s.state == SlotState::Playing && s.image_attendue.is_none()
}

/// Live porté : son numéro, et l'écart entre la souris et son coin.
#[derive(Clone, Copy)]
struct Porte {
    id: u64,
    prise: Vec2,
}

fn id_porte() -> egui::Id {
    egui::Id::unique("live_porte")
}

/// La croix et le plein écran tiennent en haut de l'image, au-dessus de la rangée qui finit à `bas`.
fn haut_tient(r: Rect, bas: f32) -> bool {
    r.top() + style::E12 + 2.0 * BOUTON <= bas
}

/// Ce que l'image doit afficher à la place de la vidéo : texte, et vrai si ça charge.
fn attente(s: &Slot, audio_seul: bool) -> Option<(String, bool)> {
    if let Some(m) = s.erreur() {
        return Some((m.to_owned(), false));
    }
    let etat = s
        .image_attendue
        .as_ref()
        .map_or(&s.state, |(avant, _)| avant);
    match etat {
        SlotState::Checking | SlotState::Starting => Some((tr("Connexion en cours").into(), true)),
        SlotState::Switching => Some((tr("Changement de qualité…").into(), true)),
        SlotState::Playing if audio_seul => Some((tr("Audio du live uniquement").into(), false)),
        SlotState::Playing => None,
        SlotState::Error(m) => Some((m.clone(), false)),
    }
}

/// Ce que montre un live à cette image.
struct Vue {
    /// Opacité des commandes.
    k: f32,
    /// La souris est dessus, et rien ne la cache.
    dessous: bool,
    /// Bas de sa rangée de commandes : au-dessus de la barre pour les lives du bas.
    bas: f32,
    /// Hauteur gardée en bas pour les commandes, la même pour tous : ce qui s'écrit sur l'image reste au-dessus.
    reserve: f32,
    /// Où va le live, s'il glisse vers une autre place.
    arrivee: Option<Rect>,
}

impl VelkaApp {
    /// Live affiché seul, en plein écran.
    pub(super) fn multi_seul(&self) -> Option<u64> {
        self.multi_solo.filter(|_| self.fullscreen)
    }

    /// `lives` : la place de chacun à cette image, dans l'ordre où les dessiner, et celle où il va ; `k` : opacité des commandes ; `dans_la_barre` : celles du live regardé seul y sont.
    pub(super) fn vignettes_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        [lives, arrivees]: [Vec<(u64, Rect)>; 2],
        barre: Rect,
        k: f32,
        dans_la_barre: bool,
    ) {
        let ppp = ctx.pixels_per_point();
        // Hauteur arrondie au pixel, puis largeur au format de cette hauteur : sinon, un filet noir d'un pixel borde la vidéo.
        let pixels = |(id, r): (u64, Rect)| {
            let mut p = r.round_to_pixels(ppp);
            if (r.width() - r.height() * FORMAT).abs() < style::TRAIT {
                p.set_width((p.height() * FORMAT * ppp + MARGE_DE_CALCUL).floor() / ppp);
            }
            (id, p)
        };
        let tous: Vec<(u64, Rect)> = lives.into_iter().map(pixels).collect();
        let arrivees: Vec<(u64, Rect)> = arrivees.into_iter().map(pixels).collect();
        let porte: Option<Porte> = ctx.data(|d| d.get_temp(id_porte()));
        let souris = ctx.pointer_hover_pos().filter(|p| {
            !(k > 0.0 && barre.contains(*p))
                && ctx.layer_id_at(*p).is_none_or(|l| l == ui.layer_id())
        });
        // La barre est posée sur un live : tous ceux du bas écrivent au-dessus d'elle.
        let couvre = tous.iter().any(|(_, r)| r.intersects(barre));
        let bas = |r: Rect| {
            if couvre && r.bottom() > barre.top() {
                barre.top() - style::E8
            } else {
                r.bottom() - style::E12
            }
        };
        let reserves = tous.iter().map(|(_, r)| r.bottom() - bas(*r) + BOUTON);
        let reserve = reserves.fold(0.0, f32::max);
        for (id, r) in &tous {
            let r = *r;
            let vue = Vue {
                k: if porte.is_some() || dans_la_barre {
                    0.0
                } else {
                    k
                },
                dessous: souris.is_some_and(|p| r.contains(p)),
                bas: bas(r),
                reserve,
                arrivee: arrivees.iter().find(|(i, _)| i == id).map(|(_, r)| *r),
            };
            if porte.is_some_and(|p| p.id == *id) {
                // Sa place l'attend.
                ui.painter().rect_filled(r, 0.0, style::palette().cote);
                continue;
            }
            let rep = self.vignette_ui(ui, ctx, *id, r, &vue);
            if tous.len() > 1 && rep.drag_started_by(egui::PointerButton::Primary) {
                if let Some(p) = ctx.input(|i| i.pointer.press_origin()) {
                    let prise = p - r.min;
                    ctx.data_mut(|d| d.insert_temp(id_porte(), Porte { id: *id, prise }));
                }
            }
        }
        if let Some(p) = porte {
            self.porter(ui, ctx, p, &tous);
        }
    }

    /// Un live porté suit la souris, à sa taille. Lâché sur un autre, ils échangent leurs places ; ailleurs, ou avec Échap, rien ne
    /// change.
    fn porter(&mut self, ui: &Ui, ctx: &egui::Context, porte: Porte, tous: &[(u64, Rect)]) {
        let fini = || ctx.data_mut(|d| d.remove::<Porte>(id_porte()));
        let depart = tous.iter().find(|(id, _)| *id == porte.id);
        let souris = ctx.input(|i| i.pointer.interact_pos());
        let (Some((_, depart)), Some(souris)) = (depart, souris) else {
            fini();
            return;
        };
        let coin = (souris - porte.prise).round_to_pixels(ctx.pixels_per_point());
        let r = Rect::from_min_size(coin, depart.size());
        let vise = tous
            .iter()
            .find(|(id, place)| *id != porte.id && place.contains(souris));
        let (appui, echap) =
            ctx.input(|i| (i.pointer.primary_down(), i.key_pressed(egui::Key::Escape)));
        if echap || !appui {
            // Il part de là où on l'a lâché.
            super::passage::lacher(ctx, porte.id, r);
            if let Some((autre, _)) = vise.filter(|_| !echap) {
                self.multi_echanger(porte.id, *autre);
            }
            fini();
            c::souleve(ctx, id_porte().with(porte.id), false);
            ctx.request_repaint();
            return;
        }
        if let Some((_, place)) = vise {
            let p = ui.painter();
            p.rect_filled(*place, 0.0, style::survol(2.0));
            contour(p, *place, 1.0);
        }
        let k = c::souleve(ctx, id_porte().with(porte.id), true);
        egui::Area::new(id_porte())
            .order(egui::Order::Foreground)
            .fixed_pos(r.min)
            .constrain(false)
            .interactable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                c::ombre_portee(ui.painter(), r, 0, k);
                self.image_du_live(ui, ctx, porte.id, [r, r], None);
                let trait_ = egui::Stroke::new(style::TRAIT, style::palette().trait_);
                ui.painter()
                    .rect_stroke(r, 0.0, trait_, egui::StrokeKind::Outside);
            });
    }

    /// La vidéo dans `r`, en route vers `arrivee`, ou ce qui se passe en l'attendant, écrit dans `dans`.
    fn image_du_live(
        &mut self,
        ui: &Ui,
        ctx: &egui::Context,
        id: u64,
        [r, dans]: [Rect; 2],
        arrivee: Option<Rect>,
    ) {
        let audio_seul = self.settings.multi_quality == QUALITE_AUDIO;
        let Some(s) = self.multi.iter().find(|s| s.id == id) else {
            return;
        };
        // À l'écran, même en attente : sa vidéo n'est pas coupée comme une vidéo cachée.
        if let Some(p) = &s.player {
            p.marquer_vue();
        }
        let texte = attente(s, audio_seul);
        if let (None, Some(p)) = (&texte, &s.player) {
            ui.painter().rect_filled(r, 0.0, style::FOND_IMAGE);
            let ppp = ctx.pixels_per_point();
            let image = |r: Rect| fit_ratio(r, s.ratio, ppp);
            p.paint_vers(ui, image(r), arrivee.map(|a| image(a).size()));
            let login = s.login.clone();
            let a = Attente {
                login: &login,
                apercu: self.apercu_de(&login),
                texte: None,
                etat: c::Etat::Arrive,
                seule: false,
            };
            self.attente_de(ui, ctx, [r, dans], CornerRadius::ZERO, a);
            return;
        }
        let login = s.login.clone();
        let flux = s.image_attendue.is_some();
        let fini = tr("La chaîne est hors ligne.");
        // L'aperçu d'une chaîne hors ligne est un dessin de Twitch : il passerait derrière la photo et le message.
        let hors_ligne = texte.as_ref().is_some_and(|(t, _)| t == fini);
        let apercu = self.apercu_de(&login).filter(|_| !hors_ligne);
        let court = hors_ligne && r.width() < ETROITE;
        let texte = texte.as_ref().map(|(t, charge)| {
            let t = if court { tr("Hors ligne") } else { t };
            (t, *charge)
        });
        let etat = match texte {
            Some((_, true)) => c::Etat::EnCours(c::Rythme::LIVE.flux_recu(flux)),
            _ => c::Etat::Arrete,
        };
        let a = Attente {
            login: &login,
            apercu,
            texte: texte.map(|t| t.0),
            etat,
            seule: true,
        };
        self.attente_de(ui, ctx, [r, dans], CornerRadius::ZERO, a);
    }

    fn vignette_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        id: u64,
        r: Rect,
        vue: &Vue,
    ) -> Response {
        let rep = ui.interact(r, egui::Id::unique(("live", id)), Sense::click_and_drag());
        let erreur = |s: &Slot| s.id == id && s.erreur().is_some();
        let en_erreur = self.multi.iter().any(erreur);
        let mut dans = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - vue.reserve));
        // Le message laisse sa place à la croix.
        if en_erreur && haut_tient(r, vue.bas) {
            dans = dans.shrink2(egui::vec2(BOUTON, 0.0));
        }
        self.image_du_live(ui, ctx, id, [r, dans], vue.arrivee);
        // Trop long pour une petite image, le message se lit en entier sous la souris.
        let slot = self.multi.iter().find(|s| s.id == id);
        if let Some(m) = slot.and_then(Slot::erreur) {
            c::aide(rep.clone(), m);
        }
        let Some(s) = self.multi.iter().find(|s| s.id == id) else {
            return rep;
        };
        let entendu = self.multi_audio.contains(&id);
        let figee = joue(s).then(|| s.suivi.fige_depuis()).flatten();
        rep.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, entendu, &s.login));
        // En Grille seulement, le temps de voir lequel vient de recevoir le son. En Focus, c'est le grand.
        let grille = !self.settings.multi_focus && self.multi_seul().is_none();
        if self.multi.len() > 1 && grille && entendu {
            contour(ui.painter(), r, self.contour_recent(ctx));
        }
        if figee.is_some_and(|d| d >= crate::app::interface::brefs::FIGEE)
            && r.height() > AVEC_MESSAGE
        {
            let y = r.top() + style::E12 + BOUTON + style::E8 + style::H_BOUTON / 2.0;
            let t = tr("Connexion perdue. Reprise…");
            c::bulle(ui.painter(), pos2(r.center().x, y), t, r.width());
        }
        c::anneau(ui, &rep, r.shrink(style::E8), 0, true);
        // Une erreur garde ses commandes : retirer ce live est alors ce qu'on cherche.
        let k = if en_erreur { 1.0 } else { vue.k };
        if k > 0.0 {
            ui.scope(|ui| {
                ui.set_opacity(k);
                self.commandes_du_live(ui, ctx, id, r, vue, en_erreur || c::au_clavier(ctx));
            });
        }
        if vue.dessous && self.settings.wheel_volume {
            self.molette(ctx, id);
        }
        if rep.clicked() {
            self.multi_choisir(id);
        }
        rep
    }

    /// Opacité du contour dans les secondes qui suivent un changement de son.
    fn contour_recent(&self, ctx: &egui::Context) -> f32 {
        let Some(t) = self.multi_audio_at else {
            return 0.0;
        };
        let reste = CONTOUR - t.elapsed().as_secs_f32();
        if reste <= 0.0 {
            return 0.0;
        }
        ctx.request_repaint_after(Duration::from_secs_f32((reste - CONTOUR_FIN).max(0.0)));
        1.0 - style::courbe(1.0 - reste / CONTOUR_FIN)
    }

    /// En bas, le son à gauche, comme dans le lecteur, et le nom à droite ; sous la souris (`toujours` : au clavier, en erreur), le volume, et
    /// en haut le plein écran et la croix.
    fn commandes_du_live(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        id: u64,
        r: Rect,
        vue: &Vue,
        toujours: bool,
    ) {
        let Some(s) = self.multi.iter().find(|s| s.id == id) else {
            return;
        };
        let login = s.login.clone();
        let en_erreur = s.erreur().is_some();
        let entendu = self.multi_entendu(id);
        let agir = vue.dessous || toujours;
        let rang = Rect::from_min_max(
            pos2(r.left() + style::E12, vue.bas - BOUTON),
            pos2(r.right() - style::E12, vue.bas),
        );
        if rang.width() < BOUTON || rang.top() < r.top() {
            return;
        }
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        // En erreur, l'image est déjà voilée : ce dégradé éteindrait le message.
        if !en_erreur {
            let voile = style::voile(style::VOILE_BORD);
            // À pleine force dès le haut du texte.
            let y = rang.center().y - style::PHOTO / 2.0;
            let fondu = Rect::from_x_y_ranges(r.x_range(), (y - FONDU)..=y);
            c::degrade(&p, fondu, style::voile(0.0), voile, false);
            p.rect_filled(
                Rect::from_x_y_ranges(r.x_range(), y..=r.bottom()),
                0.0,
                voile,
            );
        }

        let gauche = if agir {
            let prises = c::rangee(ui, rang, false, |ui| {
                if en_erreur {
                    let nom = tr("Réessayer");
                    if c::bouton_rond(ui, Role::Image, Icone::Actualiser, false, nom).clicked() {
                        self.multi_reessayer(ctx, id);
                    }
                    // Image trop basse pour la croix du haut : retirer ce live reste possible.
                    let nom = tr("Retirer ce live");
                    if !haut_tient(r, vue.bas)
                        && self.multi_seul().is_none()
                        && c::bouton_rond(ui, Role::Image, Icone::Fermer, false, nom).clicked()
                    {
                        self.multi_remove(id);
                    }
                    return;
                }
                self.son_d_un_live(
                    ui,
                    [BOUTON, VOLUME],
                    id,
                    rang.width() >= BOUTON + style::E8 + VOLUME,
                );
            });
            self.haut_du_live(ui, ctx, id, r, vue, en_erreur);
            prises.right()
        } else {
            let centre = pos2(rang.left() + BOUTON / 2.0, rang.center().y);
            let place = Rect::from_center_size(centre, Vec2::splat(style::ICONE));
            if entendu {
                icones::dessiner(&p, place, Icone::Volume, style::BLANC);
            } else {
                c::son_coupe_au_repos(&p, centre);
            }
            place.right()
        };
        // Contre le bord droit : la photo, le nom, puis les spectateurs s'ils tiennent.
        let l = rang.right() - gauche - style::E12 - style::PHOTO;
        if l < 0.0 {
            return;
        }
        let l = l - style::E10;
        let entier = c::largeur_texte(ui, &login, Texte::Fort).ceil();
        let nb = self.spectateurs_de(&login).map(c::nombre);
        let nb = nb.unwrap_or_default();
        let l_nb = c::largeur_texte(ui, &nb, Texte::Second).ceil() + style::E16;
        let l_nb = if nb.is_empty() || entier + l_nb > l {
            0.0
        } else {
            l_nb
        };
        let l_nom = if l >= entier.min(NOM_MIN) {
            entier.min(l)
        } else {
            0.0
        };
        let mut x = rang.right() - l_nb - l_nom;
        if l_nom > 0.0 {
            c::ligne(
                &p,
                pos2(x, rang.center().y),
                &login,
                Texte::Fort,
                style::BLANC,
                l_nom,
            );
            x -= style::E10;
        }
        if l_nb > 0.0 {
            let g = pos2(rang.right() - l_nb + style::E16, rang.center().y);
            c::ligne(&p, g, &nb, Texte::Second, style::BLANC_DISCRET, l_nb);
        }
        let photo = Rect::from_center_size(
            pos2(x - style::PHOTO / 2.0, rang.center().y),
            Vec2::splat(style::PHOTO),
        );
        c::photo(&p, photo, self.avatars.get(&login), &login);
    }

    /// Couper ou écouter ce live, et son volume à lui (`curseur`).
    pub(super) fn son_d_un_live(
        &mut self,
        ui: &mut Ui,
        [bouton, largeur]: [f32; 2],
        id: u64,
        curseur: bool,
    ) {
        let Some(volume) = self.multi.iter().find(|s| s.id == id).map(|s| s.volume) else {
            return;
        };
        let entendu = self.multi_entendu(id);
        let nom = if entendu {
            tr("Couper le son")
        } else {
            tr("Écouter ce live")
        };
        let role = if bouton == BOUTON {
            Role::Image
        } else {
            Role::Nu
        };
        if c::bouton_du_son(ui, role, !entendu, nom).clicked() {
            if entendu {
                self.multi_mute(id);
            } else {
                self.multi_ecouter(id);
            }
        }
        if curseur {
            let actuel = if entendu { volume } else { 0 };
            let nom = tr("Volume de ce live");
            let voulu =
                super::barre::curseur_du_son(ui, [largeur, BOUTON], [actuel, volume, 100], nom);
            if let Some(v) = voulu {
                self.multi_set_volume(id, v);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn haut_du_live(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        id: u64,
        r: Rect,
        vue: &Vue,
        en_erreur: bool,
    ) {
        let haut = Rect::from_min_max(
            r.min + Vec2::splat(style::E12),
            pos2(r.right() - style::E12, r.top() + style::E12 + BOUTON),
        );
        // Image trop basse : le bas garde sa place.
        if !haut_tient(r, vue.bas) {
            return;
        }
        ui.push_id("haut", |ui| {
            c::rangee(ui, haut, true, |ui| {
                // Seul en plein écran, une croix semblerait en sortir.
                let nom = tr("Retirer ce live");
                if self.multi_seul().is_none()
                    && c::bouton_rond(ui, Role::Image, Icone::Fermer, false, nom).clicked()
                {
                    self.multi_remove(id);
                }
                // Déjà en plein écran : celui de la barre en sort.
                let nom = tr("Plein écran");
                if !self.fullscreen
                    && !en_erreur
                    && c::bouton_rond(ui, Role::Image, Icone::PleinEcran, false, nom).clicked()
                {
                    // Regardé seul, on l'entend.
                    if !self.multi_audio.contains(&id) {
                        self.multi_listen(id);
                    }
                    self.multi_plein_ecran(ctx, Some(id));
                }
            });
        });
    }

    /// Molette au-dessus d'un live : son volume. Le défilement arrive par petits morceaux, additionnés jusqu'à un point entier.
    fn molette(&mut self, ctx: &egui::Context, id: u64) {
        let d = ctx.input(|i| i.smooth_scroll_delta.y);
        let ligne = ctx.options(|o| o.input_options.line_scroll_speed);
        if d == 0.0 || ligne <= 0.0 {
            return;
        }
        let cle = egui::Id::unique(("molette", id));
        let total = ctx.data(|m| m.get_temp::<f32>(cle)).unwrap_or(0.0) + d / ligne * CRAN;
        let entier = total.trunc();
        ctx.data_mut(|m| m.insert_temp(cle, total - entier));
        let Some(s) = self.multi.iter().find(|s| s.id == id) else {
            return;
        };
        if entier != 0.0 {
            let v = (f32::from(s.volume) + entier).clamp(0.0, 100.0);
            self.multi_set_volume(id, v as u8);
        }
    }
}

/// Contour blanc dans l'image, cerné de noir : visible sur une vidéo claire comme sur une sombre.
fn contour(p: &egui::Painter, r: Rect, k: f32) {
    if k <= 0.0 {
        return;
    }
    let trait_ = |r: Rect, e: f32, couleur: egui::Color32| {
        let t = egui::Stroke::new(e, couleur.gamma_multiply(k));
        p.rect_stroke(r, 0.0, t, egui::StrokeKind::Inside);
    };
    let e = style::TRAIT_RENFORCE;
    trait_(r, e, style::BLANC);
    trait_(
        r.shrink(e),
        style::TRAIT,
        style::voile(style::VOILE_PASTILLE),
    );
}
