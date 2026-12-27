//! Options du lecteur : qualité, faible latence, vitesse, infos techniques, capture, minuteur de veille.
use crate::app::interface::composants::{self as c, Role};
use crate::app::interface::icones::Icone;
use crate::app::interface::style::{self, Texte};
use crate::app::logique::lecteur::{libelle_vitesse, VITESSES_VOD};
use crate::app::logique::recherche::{format_minutes, sleep_labels, SLEEP_CUSTOM};
use crate::app::logique::reglages::{QUALITIES, QUALITY_ORDER};
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{pos2, vec2, RectAlign, Response, Sense, Ui, Vec2};

const LARGEUR_OPTIONS: f32 = 300.0;
/// Trois lignes restent toujours visibles.
const HAUTEUR_MIN: f32 = 3.0 * style::H_BOUTON;
/// Gardé autour du menu dans une petite fenêtre.
const AUTOUR: f32 = 4.0 * style::H_BOUTON;
/// Durée personnalisée du minuteur : un appui la change d'autant de minutes, entre 5 min et 12 h.
const PAS_VEILLE: u32 = 5;
const VEILLE_MAX: u32 = 720;

pub(in crate::app::interface) fn nom_de_la_qualite(q: u8) -> &'static str {
    if q == super::video::QUALITE_AUDIO {
        return tr("Audio");
    }
    QUALITIES.get(usize::from(q)).copied().unwrap_or_default()
}

/// Les qualités, celle en cours cochée. Rend celle qu'on vient de choisir, si elle est nouvelle ; le menu se ferme.
fn lignes_de_qualite(ui: &mut Ui, actuelle: u8) -> Option<u8> {
    let mut voulue = None;
    for q in QUALITY_ORDER {
        let on = q == actuelle;
        if c::ligne_menu(ui, None, nom_de_la_qualite(q), Some(on)).clicked() {
            voulue = (!on).then_some(q);
            ui.close();
        }
    }
    voulue
}

/// Menu dont la première ligne ouvre la liste des qualités, à la même place ; refermé, il repart du début. `hauteur` : la plus
/// grande, au-delà il défile. Rend la qualité choisie, si elle est nouvelle, et si le menu est ouvert.
pub(in crate::app::interface) fn menu_et_qualites(
    b: &Response,
    [largeur, hauteur]: [f32; 2],
    actuelle: u8,
    lignes: impl FnOnce(&mut Ui),
) -> (Option<u8>, bool) {
    let cle = b.id.with("qualites");
    let mut qualites = b.ctx.data(|d| d.get_temp(cle)).unwrap_or(false);
    let (mut voulue, mut ouvert) = (None, false);
    c::menu_de(b, largeur, true, RectAlign::TOP_END, |ui| {
        ouvert = true;
        egui::ScrollArea::vertical()
            // Sans ce minimum, la liste des qualités garde la hauteur du menu d'avant, et se coupe.
            .min_scrolled_height(hauteur)
            .max_height(hauteur)
            .show(ui, |ui| {
                if qualites {
                    let retour = Some(Icone::ChevronGauche);
                    if c::ligne_menu(ui, retour, tr("Qualité"), None).clicked() {
                        qualites = false;
                    }
                    voulue = lignes_de_qualite(ui, actuelle);
                    return;
                }
                let q = nom_de_la_qualite(actuelle);
                if c::ligne_menu_valeur(ui, tr("Qualité"), q).clicked() {
                    qualites = true;
                }
                lignes(ui);
            });
    });
    b.ctx.data_mut(|d| d.insert_temp(cle, qualites && ouvert));
    (voulue, ouvert)
}

/// Rangée de choix qui passe à la ligne, alignée sur le texte des lignes du menu. Rend le rang choisi.
fn choix(ui: &mut Ui, noms: &[&str], actuel: u8) -> Option<u8> {
    let mut voulu = None;
    egui::Frame::NONE
        .inner_margin(egui::Margin {
            left: style::E12 as i8,
            right: style::E12 as i8,
            top: 0,
            bottom: style::E8 as i8,
        })
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(style::E8);
                voulu = c::choix(ui, noms, usize::from(actuel)).map(|i| i as u8);
            });
        });
    voulu
}

/// Les boutons « − » puis « + » d'une rangée. Rend la nouvelle durée du minuteur, en minutes.
pub(in crate::app::interface) fn moins_et_plus(
    ui: &mut Ui,
    role: Role,
    minutes: u32,
) -> Option<u32> {
    let nom = tr("Durée personnalisée");
    let mut voulu = minutes;
    if c::bouton_rond(ui, role, Icone::Moins, false, &format!("{nom} −")).clicked() {
        voulu = (minutes.div_ceil(PAS_VEILLE)).saturating_sub(1) * PAS_VEILLE;
    }
    if c::bouton_rond(ui, role, Icone::Plus, false, &format!("{nom} +")).clicked() {
        voulu = (minutes / PAS_VEILLE + 1) * PAS_VEILLE;
    }
    let voulu = voulu.clamp(PAS_VEILLE, VEILLE_MAX);
    (voulu != minutes).then_some(voulu)
}

impl VelkaApp {
    /// Menu de l'icône des options. Ce qui ne tient pas parmi les commandes est ici : le volume, le chat.
    pub(super) fn options_ui(
        &mut self,
        ctx: &egui::Context,
        b: &Response,
        [volume, chat]: [bool; 2],
    ) {
        let vod = self.watch.as_ref().is_some_and(|w| w.vod.is_some());
        // Jamais plus haut que la place au-dessus du bouton : il le recouvrirait.
        let ecran = ctx.content_rect();
        let dessus = b.rect.top() - ecran.top() - 2.0 * (style::E8 + f32::from(style::MARGE_LISTE));
        let h = (ecran.height() - AUTOUR).min(dessus).max(HAUTEUR_MIN);
        let actuelle = self.settings.quality;
        let (voulue, _) = menu_et_qualites(b, [LARGEUR_OPTIONS, h], actuelle, |ui| {
            if volume {
                self.volume_des_options(ui);
            }
            let on = self.chat_montre();
            if chat && c::interrupteur(ui, None, tr("Chat"), on).clicked() {
                self.montrer_le_chat(!on);
            }
            self.lignes_d_options(ui, ctx, vod);
        });
        if let Some(q) = voulue {
            self.changer_qualite(ctx, q);
        }
    }

    /// Volume, quand la vidéo est trop étroite pour son curseur.
    fn volume_des_options(&mut self, ui: &mut Ui) {
        let taille = vec2(ui.available_width(), style::H_BOUTON);
        let (r, _) = ui.allocate_exact_size(taille, Sense::hover());
        let r = r.shrink2(vec2(style::E12, 0.0));
        let encre = style::palette().texte;
        let p = ui.painter();
        let (nom, _) = c::ligne(
            p,
            r.left_center(),
            tr("Volume"),
            Texte::Corps,
            encre,
            r.width() / 2.0,
        );
        let l = r.right() - nom.right() - style::E24;
        c::rangee(ui, r, true, |ui| {
            self.curseur_du_volume(ui, [l, style::H_BOUTON], encre);
        });
    }

    fn lignes_d_options(&mut self, ui: &mut Ui, ctx: &egui::Context, vod: bool) {
        if vod {
            c::titre_de_groupe(ui, tr("Vitesse"));
            let noms: Vec<String> = VITESSES_VOD.iter().map(|v| libelle_vitesse(*v)).collect();
            let noms: Vec<&str> = noms.iter().map(String::as_str).collect();
            if let Some(v) = choix(ui, &noms, self.settings.vod_vitesse) {
                self.settings.vod_vitesse = v;
                self.appliquer_vitesse();
            }
        } else {
            let on = self.settings.low_latency;
            if c::interrupteur(ui, None, tr("Faible latence"), on).clicked() {
                self.settings.low_latency = !on;
                self.restart_stream(ctx);
                ui.close();
            }
        }
        // Le chat du plein écran est toujours à droite.
        if !self.fullscreen && self.chat_ouvert_ici() {
            let nom = tr("Changer le côté du chat");
            if c::ligne_menu(ui, None, nom, None).clicked() {
                self.settings.chat_left = !self.settings.chat_left;
                ui.close();
            }
        }
        let on = self.tech_info;
        if c::interrupteur(ui, None, tr("Infos techniques"), on).clicked() {
            self.tech_info = !on;
        }
        let joue = self.etat_de_la_video().0 && self.player.is_some();
        ui.add_enabled_ui(joue, |ui| {
            if c::ligne_menu(ui, None, tr("Capture d'écran"), None).clicked() {
                self.take_screenshot();
                ui.close();
            }
        });
        // Le menu s'ouvre vers le haut : rien ne s'ajoute sous les choix, qui monteraient sous la souris.
        if let Some(fin) = self.sleep_deadline {
            let s = fin.saturating_duration_since(Instant::now()).as_secs();
            let reste = format_minutes(u32::try_from(s.div_ceil(60)).unwrap_or(u32::MAX));
            c::titre_de_groupe(ui, &format!("{} {reste}", tr("Arrêt du live dans")));
            ctx.request_repaint_after(Duration::from_secs(1));
        } else {
            c::titre_de_groupe(ui, tr("Minuteur de veille"));
        }
        if self.settings.sleep_timer == SLEEP_CUSTOM {
            self.duree_de_veille_ui(ui);
        }
        if let Some(v) = choix(
            ui,
            &sleep_labels().each_ref().map(String::as_str),
            self.settings.sleep_timer,
        ) {
            self.settings.sleep_timer = v;
            self.reset_sleep_timer();
        }
    }

    /// « 45 min », « − » et « + ».
    fn duree_de_veille_ui(&mut self, ui: &mut Ui) {
        let (r, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), style::H_BOUTON + style::E8),
            Sense::hover(),
        );
        let r = r.shrink2(vec2(style::E12, 0.0));
        let minutes = self.settings.sleep_custom_min;
        let mut voulue = None;
        c::ligne(
            ui.painter(),
            pos2(r.left(), r.center().y),
            &format_minutes(minutes),
            Texte::Fort,
            style::palette().texte,
            r.width() / 2.0,
        );
        let boutons = r.with_min_x(r.right() - 2.0 * style::H_BOUTON - style::E8);
        c::rangee(ui, boutons, false, |ui| {
            voulue = moins_et_plus(ui, Role::Discret, minutes);
        });
        if let Some(v) = voulue {
            self.settings.sleep_custom_min = v;
            self.reset_sleep_timer();
        }
    }
}
