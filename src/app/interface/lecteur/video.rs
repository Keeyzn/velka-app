//! L'image du live, ce qu'on y fait à la souris, et les messages brefs posés dessus.
use super::Mode;
use crate::app::interface::composants as c;
use crate::app::interface::mini::arrivee_du_mini;
use crate::app::interface::style::{self, Texte};
use crate::app::logique::lecteur::fit_ratio;
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{emath::GuiRounding, pos2, vec2, CornerRadius, Rect, Sense, Ui, Vec2};
use std::sync::Arc;

/// Un clic attend ce temps avant de mettre en pause : un second clic en fait un double-clic (plein écran).
const DOUBLE_CLIC: Duration = Duration::from_millis(280);
/// Fenêtre flottante : les commandes s'effacent plus vite.
const EFFACEMENT_FLOTTANTE: Duration = Duration::from_millis(1200);
/// Bord de la fenêtre flottante qui la redimensionne.
const BORD: f32 = 8.0;
/// Un cran de molette : 5 % de volume.
const CRAN: f32 = 5.0;
/// Attente : photo de la chaîne.
const PHOTO: f32 = 64.0;
/// Hauteur d'image qui laisse la place à la photo.
const AVEC_PHOTO: f32 = 4.0 * PHOTO;
/// Informations techniques.
const LARGEUR_INFOS: f32 = 380.0;
const COLONNE_INFOS: f32 = 0.58;

/// Ce que montre un live qui n'a pas encore son image.
pub(in crate::app::interface) struct Attente<'a> {
    pub login: &'a str,
    pub apercu: Option<egui::TextureId>,
    pub texte: Option<&'a str>,
    pub etat: c::Etat,
    /// Rien d'autre à montrer : l'aperçu, même sans texte.
    pub seule: bool,
}

impl VelkaApp {
    pub(super) fn video_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, r: Rect, mode: Mode) {
        self.last_video_rect = r;
        if mode == Mode::Page {
            // Elle arrive du mini-lecteur : seule l'image, jusqu'à sa place. Un autre live n'en a pas encore : son attente, tout de suite
            // à sa place.
            let une_image = matches!(self.etat_de_la_video(), (true, None));
            let bouge = self.settings.motion_level() == 0 && une_image;
            let en_route = arrivee_du_mini(ctx, r, bouge);
            if en_route != r {
                let en_route = en_route.round_to_pixels(ctx.pixels_per_point());
                ui.painter().rect_filled(en_route, 0.0, style::FOND_IMAGE);
                self.peindre_la_video(ui, ctx, en_route, Some(r));
                return;
            }
        }
        // Coins droits dans tous les modes (choix de l'utilisateur) : un arrondi couperait un bout de l'image du live.
        let coins = CornerRadius::ZERO;
        ui.painter().rect_filled(r, coins, style::FOND_IMAGE);
        self.peindre_la_video(ui, ctx, r, None);
        if self.watch.is_none() {
            return;
        }
        let (joue, attente) = self.etat_de_la_video();
        self.attente_ui(ui, ctx, r, coins, attente.map(|t| (t, !joue)));

        let chat = self.chat_sur_la_video(r, mode);
        let video = ui.interact(r, egui::Id::unique("video"), Sense::CLICK | Sense::DRAG);
        self.souris_sur_la_video(ui, ctx, r, mode, &video, chat);
        let garder = !joue || self.paused;
        let k = self.commandes_visibles(ctx, r, garder, mode == Mode::Flottante);
        // Les commandes laissent sa place au chat du plein écran.
        let mut place = r;
        if let Some(c) = chat {
            place.max.x = c.left();
        }
        if k > 0.0 {
            let p = ui.painter();
            let rien = style::voile(0.0);
            let (haut, bas) = r.split_top_bottom_at_fraction(0.5);
            // En plein écran, un titre est écrit en haut.
            let force = if mode == Mode::PleinEcran {
                style::VOILE_TEXTE
            } else {
                style::VOILE_BORD
            };
            c::degrade(p, haut, style::voile(force * k), rien, false);
            c::degrade(p, bas, rien, style::voile(style::VOILE_TEXTE * k), false);
        }
        if k > 0.0 {
            ui.scope(|ui| {
                ui.set_opacity(k);
                self.commandes_ui(ui, ctx, place, mode);
            });
        }
        crate::app::interface::brefs::sur_la_video(ctx, place);
        if self.tech_info && joue && mode != Mode::Flottante {
            self.infos_techniques_ui(ui, ctx, place);
        }
    }

    /// L'image du live, à son format, au milieu de `r` ; en route vers `arrivee`.
    pub(in crate::app::interface) fn peindre_la_video(
        &mut self,
        ui: &Ui,
        ctx: &egui::Context,
        r: Rect,
        arrivee: Option<Rect>,
    ) {
        let ratio = self.video_ratio(ctx);
        let Some(p) = &self.player else { return };
        let cle = egui::Id::unique("fond_de_la_video");
        if ctx.data(|d| d.get_temp::<bool>(cle)).is_none() {
            p.set_background(style::FOND_IMAGE);
            ctx.data_mut(|d| d.insert_temp(cle, true));
        }
        let ppp = ctx.pixels_per_point();
        let arrivee = arrivee.map(|a| fit_ratio(a, ratio, ppp).size());
        p.paint_vers(ui, fit_ratio(r, ratio, ppp), arrivee);
    }

    /// Le live joue ; et ce qu'il faut écrire à la place de l'image, s'il n'y en a pas (encore).
    pub(in crate::app::interface) fn etat_de_la_video(&self) -> (bool, Option<&'static str>) {
        let Some(w) = &self.watch else {
            return (false, None);
        };
        // Flux lancé, première image pas encore là : l'écran d'attente d'avant reste.
        let etat = match &w.image_attendue {
            Some((avant, _)) => avant,
            None => &w.state,
        };
        let attente = match etat {
            WatchState::Checking | WatchState::Starting => Some(match &w.vod {
                Some(v) if v.clip => tr("Chargement du clip en cours"),
                Some(_) => tr("Chargement de la VOD en cours"),
                None => tr("Connexion en cours"),
            }),
            WatchState::Switching => Some(tr("Changement de qualité…")),
            WatchState::Refreshing => Some(tr("Actualisation en cours")),
            WatchState::Playing if self.settings.quality == QUALITE_AUDIO => {
                Some(tr("Audio du live uniquement"))
            }
            WatchState::Playing | WatchState::Error(_) => None,
        };
        (*etat == WatchState::Playing, attente)
    }

    /// Clic (pause), double-clic (plein écran), molette (volume) ; fenêtre flottante : la déplacer, tirer ses bords.
    fn souris_sur_la_video(
        &mut self,
        ui: &Ui,
        ctx: &egui::Context,
        r: Rect,
        mode: Mode,
        video: &egui::Response,
        chat: Option<Rect>,
    ) {
        if mode == Mode::Flottante {
            self.deplacer_la_fenetre(ui, ctx, r);
        }
        let cle = video.id.with("clic");
        if video.double_clicked() {
            ctx.data_mut(|d| d.remove::<Instant>(cle));
            if mode == Mode::Flottante {
                self.exit_pip(ctx);
            } else {
                self.set_fullscreen(ctx, !self.fullscreen);
            }
        } else if video.clicked() && self.settings.click_pause {
            ctx.data_mut(|d| d.insert_temp(cle, Instant::now()));
        }
        if let Some(t) = ctx.data(|d| d.get_temp::<Instant>(cle)) {
            if t.elapsed() >= DOUBLE_CLIC {
                ctx.data_mut(|d| d.remove::<Instant>(cle));
                self.toggle_pause();
            } else {
                ctx.request_repaint_after(DOUBLE_CLIC - t.elapsed());
            }
        }
        if self.settings.click_pause
            && video.hovered()
            && ctx.output(|o| o.cursor_icon) == egui::CursorIcon::Default
        {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // Molette : seulement si rien n'est ouvert sous le pointeur (menu, réglages, chat du plein écran).
        let libre = ctx.pointer_hover_pos().is_some_and(|p| {
            r.contains(p)
                && chat.is_none_or(|c| !c.contains(p))
                && ctx.layer_id_at(p).is_none_or(|l| l == ui.layer_id())
        });
        if libre && self.settings.wheel_volume {
            let d = ctx.input(|i| i.smooth_scroll_delta.y);
            let ligne = ctx.options(|o| o.input_options.line_scroll_speed);
            if d != 0.0 && ligne > 0.0 {
                self.change_volume(d / ligne * CRAN);
            }
        }
    }

    pub(super) fn deplacer_la_fenetre(&mut self, ui: &Ui, ctx: &egui::Context, r: Rect) {
        let appui = ctx.input(|i| i.pointer.primary_pressed());
        let bord = ctx
            .pointer_hover_pos()
            .and_then(|p| crate::cadre::resize_zone(r, p, BORD));
        if let Some((sens, icone)) = bord {
            ctx.set_cursor_icon(icone);
            if appui {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(sens));
            }
            return;
        }
        let video = egui::Id::unique("video");
        let sur_la_video = ctx.read_response(video).is_some_and(|v| v.drag_started());
        let vide = ui.interact(r, video.with("fond"), Sense::hover()).hovered();
        if sur_la_video || (self.raison_de_l_arret().is_some() && vide && appui) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
    }

    /// Opacité des commandes : elles viennent avec la souris et s'effacent après le délai choisi, avec le pointeur.
    /// `garder` : elles restent (pause, attente, erreur).
    pub(in crate::app::interface) fn commandes_visibles(
        &mut self,
        ctx: &egui::Context,
        r: Rect,
        garder: bool,
        flottante: bool,
    ) -> f32 {
        let dessus = ctx.pointer_hover_pos().is_some_and(|p| r.contains(p));
        // Un bouton de souris tenu compte aussi : le volume qu'on règle ne disparaît pas sous la main.
        let bouge = ctx.input(|i| i.pointer.delta() != Vec2::ZERO || i.pointer.any_down());
        // Une fenêtre posée dessus a la souris, et garde son pointeur.
        let couvert = self.view == View::Settings || crate::app::interface::recherche::ouverte(ctx);
        if !couvert && ((dessus && bouge) || egui::Popup::is_any_open(ctx)) {
            self.controls_seen = Instant::now();
        }
        let vu = self.controls_seen.elapsed();
        let delai = self.settings.controls_hide_after().map(|d| {
            if flottante {
                d.min(EFFACEMENT_FLOTTANTE)
            } else {
                // Le temps choisi compte leur fondu : à la fin, il n'en reste rien.
                d - Duration::from_secs_f32(style::duree(ctx, style::FERMETURE))
            }
        });
        // Une commande qui a le focus du clavier reste visible.
        let clavier = !couvert && c::au_clavier(ctx) && !ctx.text_edit_focused();
        let visible = garder || clavier || delai.is_none_or(|d| vu < d);
        if visible && !garder {
            if let Some(d) = delai.filter(|d| vu < *d) {
                ctx.request_repaint_after(d - vu);
            }
        }
        if !visible && dessus && !flottante && !couvert {
            ctx.set_cursor_icon(egui::CursorIcon::None);
        }
        style::ouvre(ctx, egui::Id::unique("commandes"), visible)
    }

    /// En attendant l'image : l'aperçu du live assombri, la photo de la chaîne, ce qui se passe, et une barre qui avance
    /// (`charge`). À appeler aussi quand l'image est là (sans texte) : l'attente s'efface dessus, sans la retarder. Sans lecteur : l'aperçu
    /// seul.
    pub(in crate::app::interface) fn attente_ui(
        &mut self,
        ui: &Ui,
        ctx: &egui::Context,
        r: Rect,
        coins: CornerRadius,
        texte: Option<(&str, bool)>,
    ) {
        let Some(login) = self.watching_login().map(str::to_owned) else {
            return;
        };
        // Une rediffusion a sa propre vignette : l'aperçu de la chaîne montre le direct.
        let vignette = self
            .watch
            .as_ref()
            .and_then(|w| w.vod.as_ref())
            .map(|v| v.thumb_url.clone());
        let apercu = match &vignette {
            Some(url) => self.thumbs.get(url),
            None => self.apercu_de(&login),
        };
        let etat = match (texte, &self.watch) {
            (Some((_, true)), Some(w)) => {
                let rythme = if w.vod.is_some() {
                    c::Rythme::VOD
                } else {
                    c::Rythme::LIVE
                };
                c::Etat::EnCours(rythme.flux_recu(w.image_attendue.is_some()))
            }
            (None, Some(w)) if w.state == WatchState::Playing => c::Etat::Arrive,
            _ => c::Etat::Arrete,
        };
        let a = Attente {
            login: &login,
            apercu,
            texte: texte.map(|t| t.0),
            etat,
            seule: self.player.is_none() || self.raison_de_l_arret().is_some(),
        };
        self.attente_de(ui, ctx, [r, r], coins, a);
    }

    /// Le plus grand aperçu connu du live de `login`.
    pub(in crate::app::interface) fn apercu_de(&mut self, login: &str) -> Option<egui::TextureId> {
        let grande = self.thumbs.get(&crate::thumbs::cle_grande(login));
        grande.or_else(|| self.thumbs.get(login))
    }

    /// L'attente de n'importe quel live : `attente_ui`, et chaque live du multistream. `r` : l'image ; `dans` : où écrire.
    pub(in crate::app::interface) fn attente_de(
        &mut self,
        ui: &Ui,
        ctx: &egui::Context,
        [r, dans]: [Rect; 2],
        coins: CornerRadius,
        a: Attente,
    ) {
        let login = a.login;
        let cle = egui::Id::unique(("attente_du_live", login));
        let avance = c::chargement(ctx, cle, a.etat);
        // Pendant qu'elle s'efface, elle garde ce qu'elle disait.
        let dit = cle.with("texte");
        let finit = matches!(a.etat, c::Etat::Arrive);
        let ecrit: Option<Arc<str>> = match a.texte {
            Some(t) => Some(t.into()),
            None if finit && avance.is_some() => ctx.data(|d| d.get_temp(dit)),
            None => None,
        };
        if avance.is_none() && ecrit.is_none() && !a.seule {
            return;
        }
        if let (Some(t), c::Etat::EnCours(_)) = (&ecrit, a.etat) {
            ctx.data_mut(|d| d.insert_temp(dit, t.clone()));
        }
        let mut p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        let sur_l_image = p.clone();
        if finit && !a.seule {
            p.multiply_opacity(avance.map_or(0.0, |a| a.voile));
        }
        p.rect_filled(r, coins, style::FOND_IMAGE);
        if let Some(t) = a.apercu {
            c::image(&p, r, t, coins, c::uv_couvrir(r.size(), 0.5));
        }
        let Some(texte) = ecrit else { return };
        p.rect_filled(r, coins, style::voile(style::VOILE_TEXTE));
        let centre = dans.center();
        // Petite image : le texte seul.
        let avec_photo = dans.height() > AVEC_PHOTO;
        if avec_photo {
            let photo = Rect::from_center_size(
                centre - vec2(0.0, PHOTO / 2.0 + style::E8),
                Vec2::splat(PHOTO),
            );
            c::photo(&p, photo, self.avatars.get(login), login);
        }
        let y = if avec_photo {
            centre.y + style::E16
        } else {
            centre.y
        };
        let place = dans.width() - 2.0 * style::E16;
        let g = c::mise_en_page(&p, &texte, Texte::Corps, style::BLANC, place, 3);
        let g = c::au_milieu(&p, &g);
        // Plusieurs lignes : elles descendent, la première reste sous la photo.
        let haut = if avec_photo {
            y - Texte::Corps.interligne() / 2.0
        } else {
            y - g.size().y / 2.0
        };
        // Chaque ligne est centrée sur ce point.
        p.galley(pos2(centre.x, haut), g, style::BLANC);
        if let Some(a) = avance {
            let piste = Rect::from_center_size(pos2(centre.x, y + style::E24), c::BARRE);
            c::barre(&sur_l_image, piste, &a, true);
        }
    }

    fn infos_techniques_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, r: Rect) {
        let lignes = self.tech_values();
        let h = Texte::Second.interligne() + style::E4;
        let n = lignes.len() as f32 + 1.0;
        let zone = Rect::from_min_size(
            r.min + vec2(style::E12, style::E20 + style::H_PRINCIPAL),
            vec2(
                LARGEUR_INFOS.min(r.width() - style::E24),
                n * h + 2.0 * style::E12,
            ),
        );
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        p.rect_filled(zone, style::R_LISTE, style::verre());
        let dedans = zone.shrink2(vec2(style::E16, style::E12));
        let l = dedans.width();
        let mut g = pos2(dedans.left(), dedans.top() + h / 2.0);
        let (fort, second) = (Texte::Fort, Texte::Second);
        c::ligne(&p, g, tr("Infos techniques"), fort, style::BLANC, l);
        for (nom, valeur) in &lignes {
            g.y += h;
            let nom_l = l * COLONNE_INFOS - style::E8;
            c::ligne(&p, g, tr(nom), second, style::BLANC_DISCRET, nom_l);
            let droite = g + vec2(l * COLONNE_INFOS, 0.0);
            c::ligne(
                &p,
                droite,
                valeur,
                second,
                style::BLANC,
                l - l * COLONNE_INFOS,
            );
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}

/// Rang de « Audio » dans les qualités.
pub(in crate::app::interface) const QUALITE_AUDIO: u8 = 3;
