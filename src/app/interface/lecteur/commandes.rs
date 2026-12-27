//! Commandes posées sur la vidéo : en haut, revenir, arrêter et actualiser ; en bas, lecture, son, options (dont la qualité), chat, fenêtre
//! flottante, plein écran. Une petite vidéo garde l'essentiel, le reste va dans les options.
use super::Mode;
use crate::app::interface::composants::{self as c, Role};
use crate::app::interface::icones::Icone;
use crate::app::interface::style::{self, Texte};
use crate::app::logique::vod::format_position;
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{pos2, vec2, Rect, Ui, Vec2};

const BOUTON: f32 = style::H_PRINCIPAL;
/// Bouton et l'espace qui le suit.
const PAS: f32 = BOUTON + style::E8;
/// Lecture, son, options et plein écran : jamais retirés.
const TOUJOURS: f32 = 4.0 * PAS;
const VOLUME: f32 = 96.0;
/// Le volume bouge de 5 % par flèche ; une rediffusion, de 10 secondes.
const PAS_VOLUME: f32 = 0.05;
const PAS_VOD: f64 = 10.0;
/// Hauteur sensible de la barre d'une rediffusion.
const AVANCEMENT: f32 = style::E20;

/// Ce qui tient dans la rangée du bas, du plus utile au moins utile.
#[derive(Debug, PartialEq, Default)]
pub(super) struct Tient {
    temps: bool,
    chat: bool,
    flottante: bool,
    volume: bool,
}

/// `largeur` : la rangée ; `temps` : largeur de ce texte (0 : absent). Restent toujours : lecture, son, options,
/// plein écran.
fn ce_qui_tient(largeur: f32, temps: f32, sans_chat: bool) -> Tient {
    let mut reste = largeur - TOUJOURS;
    let mut prend = |l: f32| {
        let tient = reste >= l;
        if tient {
            reste -= l;
        }
        tient
    };
    // Seul moyen d'ouvrir et de fermer le chat : il passe avant le reste.
    let chat = !sans_chat && prend(PAS);
    let temps = temps > 0.0 && prend(temps + style::E8);
    let volume = prend(VOLUME + style::E8);
    let flottante = prend(PAS);
    Tient {
        temps,
        chat,
        flottante,
        volume,
    }
}

impl VelkaApp {
    pub(super) fn commandes_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, r: Rect, mode: Mode) {
        let dedans = r.shrink(style::E12);
        let mut haut = Rect::from_min_size(dedans.min, vec2(dedans.width(), BOUTON));
        // Sur Mac, la fenêtre flottante garde les boutons ronds du système, dans ce coin.
        if crate::cadre::MACOS && mode == Mode::Flottante {
            haut.min.x = r.left() + crate::app::interface::titre::apres_les_boutons_du_mac(ctx);
        }
        let bas = Rect::from_min_max(pos2(dedans.left(), dedans.bottom() - BOUTON), dedans.max);
        self.commandes_du_haut(ui, ctx, haut, mode);
        if mode == Mode::Flottante {
            c::rangee(ui, bas, false, |ui| {
                self.lecture_et_son(ui, bas.width() >= 2.0 * PAS + VOLUME);
            });
            return;
        }
        let temps = self.temps_vod();
        if let Some((pos, duree)) = temps {
            let barre = Rect::from_min_size(
                bas.min - vec2(0.0, style::E8 + AVANCEMENT),
                vec2(bas.width(), AVANCEMENT),
            );
            self.avancement_ui(ui, ctx, barre, pos, duree);
        }
        self.commandes_du_bas(ui, ctx, bas, temps);
    }

    fn commandes_du_haut(&mut self, ui: &mut Ui, ctx: &egui::Context, r: Rect, mode: Mode) {
        let boutons = c::rangee(ui, r, false, |ui| {
            let role = Role::Image;
            if mode == Mode::Flottante {
                let nom = tr("Quitter le PiP");
                if c::bouton_rond(ui, role, Icone::Pip, false, nom).clicked() {
                    self.exit_pip(ctx);
                }
                let icone = if self.pip_on_top {
                    Icone::Epingle
                } else {
                    Icone::EpingleBarree
                };
                let nom = tr("Toujours au premier plan");
                if c::bouton_rond(ui, role, icone, false, nom).clicked() {
                    self.basculer_punaise_pip(ctx);
                }
                return;
            }
            if c::bouton_rond(ui, role, Icone::Retour, false, tr("Retour")).clicked() {
                self.go_back(ctx);
            }
            // Sans mini-lecteur, revenir arrête déjà le live.
            let arreter = self.settings.mini_player;
            if arreter && c::bouton_rond(ui, role, Icone::Arreter, true, tr("Arrêter")).clicked() {
                self.stop_watch(ctx);
            }
            if c::bouton_rond(ui, role, Icone::Actualiser, false, tr("Actualiser")).clicked() {
                self.refresh_stream(ctx);
            }
        });
        if mode != Mode::PleinEcran {
            return;
        }
        // En plein écran, rien d'autre ne dit ce qu'on regarde.
        let Some((login, titre, jeu)) = self.ce_qu_on_regarde() else {
            return;
        };
        let centre = pos2(
            boutons.right() + style::E16 + style::PHOTO_CARTE / 2.0,
            r.center().y,
        );
        let photo = Rect::from_center_size(centre, Vec2::splat(style::PHOTO_CARTE));
        let p = ui.painter();
        c::photo(p, photo, self.avatars.get(&login), &login);
        let g = pos2(photo.right() + style::E12, r.center().y);
        let encres = [style::BLANC, style::BLANC_DISCRET];
        c::deux_lignes_en(p, g, &titre, [&login, &jeu], r.right() - g.x, encres);
    }

    fn lecture_et_son(&mut self, ui: &mut Ui, volume: bool) {
        let role = Role::Image;
        let (icone, nom) = if self.paused {
            (Icone::Lecture, tr("Lecture"))
        } else {
            (Icone::Pause, tr("Pause"))
        };
        if c::bouton_rond(ui, role, icone, true, nom).clicked() {
            self.toggle_pause();
        }
        let coupe = self.son_coupe();
        let nom = if coupe {
            tr("Réactiver le son")
        } else {
            tr("Couper le son")
        };
        if c::bouton_du_son(ui, role, coupe, nom).clicked() {
            self.toggle_mute();
        }
        if !volume {
            return;
        }
        self.curseur_du_volume(ui, [VOLUME, BOUTON], style::BLANC);
    }

    /// Dans la rangée, ou dans les options quand elle est trop étroite.
    pub(super) fn curseur_du_volume(
        &mut self,
        ui: &mut Ui,
        taille: [f32; 2],
        encre: egui::Color32,
    ) {
        let max = f32::from(self.settings.volume_max.max(1));
        let part = if self.muted {
            0.0
        } else {
            f32::from(self.settings.volume) / max
        };
        let nom = tr("Volume");
        let (r, voulu) = c::curseur_en(ui, taille, part, PAS_VOLUME, nom, encre);
        if let Some(v) = voulu {
            self.regler_volume((v * max).round() as u8);
        }
        c::aide(r, &format!("{nom} {} %", self.settings.volume));
    }

    fn commandes_du_bas(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        r: Rect,
        temps: Option<(f64, f64)>,
    ) {
        let clip = |w: &Watch| w.vod.as_ref().is_some_and(|v| v.clip);
        let sans_chat = self.watch.as_ref().is_some_and(clip);
        let montre = self.chat_montre();
        let temps = temps
            .map(|(pos, duree)| format!("{} / {}", format_position(pos), format_position(duree)));
        let l_temps = temps.as_ref().map_or(0.0, |t| {
            let p = ui.painter();
            c::mise_en_page(p, t, Texte::Second, style::BLANC, f32::INFINITY, 1)
                .size()
                .x
        });
        let tient = ce_qui_tient(r.width(), l_temps, sans_chat);
        c::rangee(ui, r, false, |ui| {
            self.lecture_et_son(ui, tient.volume);
            if let Some(t) = temps.filter(|_| tient.temps) {
                let (z, _) = ui.allocate_exact_size(vec2(l_temps, BOUTON), egui::Sense::hover());
                let g = z.left_center();
                c::ligne(
                    ui.painter(),
                    g,
                    &t,
                    Texte::Second,
                    style::BLANC,
                    l_temps + 1.0,
                );
            }
        });
        c::rangee(ui, r, true, |ui| {
            let role = Role::Image;
            let (icone, nom) = if self.fullscreen {
                (Icone::QuitterPleinEcran, tr("Quitter le plein écran"))
            } else {
                (Icone::PleinEcran, tr("Plein écran"))
            };
            if c::bouton_rond(ui, role, icone, false, nom).clicked() {
                self.set_fullscreen(ctx, !self.fullscreen);
            }
            let nom = tr("Fenêtre flottante (PiP)");
            if tient.flottante && c::bouton_rond(ui, role, Icone::Pip, false, nom).clicked() {
                self.toggle_pip(ctx);
            }
            if tient.chat && c::bouton_du_chat(ui, montre, true).clicked() {
                self.montrer_le_chat(!montre);
            }
            let nom = tr("Options du lecteur");
            let b = c::bouton_rond(ui, role, Icone::Curseurs, false, nom);
            let absents = [!tient.volume, !tient.chat && !sans_chat];
            self.options_ui(ctx, &b, absents);
        });
    }

    /// Rediffusion : où on en est ; un clic ou un glisser va à un autre moment.
    fn avancement_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, r: Rect, pos: f64, duree: f64) {
        ctx.request_repaint_after(Duration::from_millis(250));
        let duree = duree.max(1.0);
        // Pendant le glisser, la poignée suit la souris ; la vidéo n'y va qu'au relâchement.
        let cle = egui::Id::unique("avancement_vise");
        let vise = ctx.data(|d| d.get_temp::<f64>(cle));
        let part = (vise.unwrap_or(pos) / duree) as f32;
        c::rangee(ui, r, false, |ui| {
            let pas = (PAS_VOD / duree) as f32;
            let nom = tr("Lecture");
            let (rep, voulu) = c::curseur(ui, r.width(), r.height(), part, pas, nom);
            if let Some(v) = voulu {
                let secs = f64::from(v) * duree;
                if rep.is_pointer_button_down_on() {
                    ctx.data_mut(|d| d.insert_temp(cle, secs));
                } else {
                    self.aller_a(secs);
                }
            }
            if let Some(secs) = vise.filter(|_| !rep.is_pointer_button_down_on()) {
                self.aller_a(secs);
                ctx.data_mut(|d| d.remove::<f64>(cle));
            }
            // Le moment visé, au-dessus du pointeur.
            let x = rep.hover_pos().or(rep.interact_pointer_pos()).map(|p| p.x);
            if let Some(x) = x.filter(|_| rep.hovered() || rep.dragged()) {
                let k = ((x - r.left()) / r.width()).clamp(0.0, 1.0);
                let t = format_position(f64::from(k) * duree);
                let y = r.top() - style::H_BOUTON / 2.0;
                c::bulle(ui.painter(), pos2(x, y), &t, r.width());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// De la plus petite vidéo à la plus grande : jamais plus que la place, et l'ordre d'importance est tenu.
    #[test]
    fn rangee_du_bas() {
        let mut volume_avant = false;
        for l in [200.0, 260.0, 295.0, 340.0, 420.0, 900.0] {
            for sans_chat in [true, false] {
                let t = ce_qui_tient(l, 0.0, sans_chat);
                let boutons = [t.chat, t.flottante].iter().filter(|x| **x).count();
                let volume = if t.volume { VOLUME + style::E8 } else { 0.0 };
                let pris = TOUJOURS + boutons as f32 * PAS + volume;
                assert!(pris <= l.max(TOUJOURS), "{l} : {t:?}");
            }
            // Le volume passe avant la fenêtre flottante : une fois là, il y reste.
            let t = ce_qui_tient(l, 0.0, false);
            assert!(t.volume || !volume_avant, "{l}");
            volume_avant = t.volume;
        }
        let t = ce_qui_tient(900.0, 0.0, false);
        assert!(t.volume && t.flottante && t.chat, "tout tient");
        assert!(ce_qui_tient(260.0, 0.0, false).chat, "rouvrir le chat");
    }
}
