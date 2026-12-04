//! Page « VOD » : chaînes (favoris puis suivies) à gauche, anciens lives de la chaîne choisie à droite.
use crate::app::*;
use crate::i18n::tr;
use crate::twitch::Vod;
use crate::ui::composants as c;
use crate::ui::style::{self, Graisse};
use eframe::egui::{self, pos2, vec2, Align2, CornerRadius, RichText, Sense};

/// Largeur de la colonne des chaînes.
const COLONNE: f32 = 220.0;
const ECART: f32 = 16.0;

/// Chaînes de la page : favoris puis chaînes suivies, sans doublon (casse ignorée).
pub(in crate::app) fn chaines_vod(favoris: &[String], suivies: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in favoris.iter().chain(suivies) {
        if !out.iter().any(|x| x.eq_ignore_ascii_case(l)) {
            out.push(l.clone());
        }
    }
    out
}

/// Date d'une VOD, relative à `maintenant` (secondes depuis 1970) : « Aujourd'hui », « Hier », « Il y a 3 jours ».
pub(in crate::app) fn date_vod(debut: u64, maintenant: u64) -> String {
    match maintenant.saturating_sub(debut) / 86_400 {
        0 => tr("Aujourd'hui").to_string(),
        1 => tr("Hier").to_string(),
        n => tr("Il y a {n} jours").replace("{n}", &n.to_string()),
    }
}

/// Durée d'une VOD au format du lecteur : « 3:09:15 », « 4:05 ».
pub(in crate::app) fn format_position(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    let (h, m, s) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Grille : autant de colonnes d'au moins 240 points que la largeur en permet.
fn largeur_carte(dispo: f32) -> f32 {
    let colonnes = ((dispo + ECART) / (240.0 + ECART)).floor().max(1.0);
    ((dispo - ECART * (colonnes - 1.0)) / colonnes).floor()
}

fn maintenant() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn phrase(ui: &mut egui::Ui, texte: &str) {
    ui.label(
        RichText::new(texte)
            .font(style::police(style::T_TEXTE, Graisse::Normal))
            .color(style::palette().discret),
    );
}

impl VelkaApp {
    /// Demande les VOD d'une chaîne en arrière-plan (une seule demande à la fois par chaîne).
    fn demander_vods(&mut self, ctx: &egui::Context, login: &str) {
        self.vods.insert(login.to_string(), None);
        let (tx, ctx, login) = (self.tx.clone(), ctx.clone(), login.to_string());
        std::thread::spawn(move || {
            let r = crate::twitch::fetch_videos(&login);
            let _ = tx.send(Msg::Vods(login, r));
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn vod_main(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = style::palette();
        ui.label(
            RichText::new(tr("VOD"))
                .font(style::police(style::T_GRAND, Graisse::Gras))
                .color(p.texte),
        );
        ui.add_space(style::espace(4));
        let chaines = chaines_vod(&self.settings.favorites, &self.followed);
        if chaines.is_empty() {
            phrase(ui, tr("Ajoutez des favoris ou connectez votre compte Twitch pour voir les rediffusions de vos chaînes."));
            return;
        }
        let choisie = match &self.vod_chaine {
            Some(l) if chaines.contains(l) => l.clone(),
            _ => chaines.first().cloned().unwrap_or_default(),
        };
        self.vod_chaine = Some(choisie.clone());
        if !self.vods.contains_key(&choisie) {
            self.demander_vods(ctx, &choisie);
        }
        let mut ouvrir: Option<Vod> = None;
        let mut reessayer = false;
        ui.horizontal_top(|ui| {
            ui.allocate_ui(vec2(COLONNE, ui.available_height()), |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("vod_chaines")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(COLONNE);
                        for l in &chaines {
                            let img = self.avatars.get(l);
                            if c::ligne_chaine(ui, img, l, "", *l == choisie, Sense::click())
                                .clicked()
                            {
                                self.vod_chaine = Some(l.clone());
                            }
                        }
                    });
            });
            ui.add_space(style::espace(4));
            egui::ScrollArea::vertical()
                .id_salt("vod_videos")
                .auto_shrink([false, false])
                .show(ui, |ui| match self.vods.get(&choisie).cloned() {
                    None | Some(None) => {
                        ui.add_space(style::espace(4));
                        ui.spinner();
                    }
                    Some(Some(None)) => {
                        phrase(ui, tr("Impossible de charger les rediffusions."));
                        ui.add_space(style::espace(2));
                        reessayer = crate::ui::theme::icon_text_button(
                            ui,
                            crate::ui::theme::BtnKind::Secondary,
                            crate::ui::theme::NavIcon::Refresh,
                            tr("Réessayer"),
                        )
                        .clicked();
                    }
                    Some(Some(Some(liste))) if liste.is_empty() => {
                        phrase(ui, tr("Cette chaîne n'a aucune rediffusion."));
                    }
                    Some(Some(Some(liste))) => {
                        let w = largeur_carte(ui.available_width());
                        let (zi, _) = c::zones_carte(w);
                        let avatar = self.avatars.get(&choisie);
                        let now = maintenant();
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(ECART, style::espace(6));
                            for v in &liste {
                                let thumb = if v.thumb_url.is_empty() {
                                    None
                                } else {
                                    self.thumbs.get(&v.thumb_url)
                                };
                                let resp = c::carte(
                                    ui,
                                    w,
                                    thumb,
                                    avatar,
                                    &v.title,
                                    &date_vod(v.created_at, now),
                                    "",
                                    None,
                                );
                                let img = zi.translate(resp.rect.min.to_vec2());
                                pastille_image(
                                    ui,
                                    img,
                                    &format_position(v.length_secs as f64),
                                    false,
                                );
                                if v.subs_only {
                                    pastille_image(ui, img, tr("Abonnés"), true);
                                }
                                if resp.clicked() {
                                    ouvrir = Some(v.clone());
                                }
                            }
                        });
                    }
                });
        });
        if reessayer {
            self.demander_vods(ctx, &choisie);
        }
        if let Some(v) = ouvrir {
            self.start_vod(ctx, choisie, v);
        }
    }
}

/// Pastille sombre posée sur l'image d'une carte : durée en bas à droite, ou « Abonnés » en haut à gauche.
fn pastille_image(ui: &egui::Ui, img: egui::Rect, texte: &str, en_haut: bool) {
    let police = if en_haut {
        style::police(style::T_PETIT, Graisse::Moyen)
    } else {
        style::chiffres(style::T_PETIT)
    };
    let g = ui
        .painter()
        .layout_no_wrap(texte.to_string(), police, egui::Color32::WHITE);
    let taille = g.size() + vec2(style::espace(4), style::espace(1));
    let coin = if en_haut {
        pos2(img.left() + style::espace(2), img.top() + style::espace(2))
    } else {
        pos2(
            img.right() - style::espace(2) - taille.x,
            img.bottom() - style::espace(2) - taille.y,
        )
    };
    let r = egui::Rect::from_min_size(coin, taille);
    ui.painter().rect_filled(
        r,
        CornerRadius::same(style::R_PILULE),
        egui::Color32::from_black_alpha(190),
    );
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        texte,
        if en_haut {
            style::police(style::T_PETIT, Graisse::Moyen)
        } else {
            style::chiffres(style::T_PETIT)
        },
        egui::Color32::WHITE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaines_de_la_page_vod() {
        let f = vec!["kameto".to_string(), "xqc".to_string()];
        let s = vec!["XQC".to_string(), "gotaga".to_string()];
        assert_eq!(chaines_vod(&f, &s), ["kameto", "xqc", "gotaga"]);
        assert!(chaines_vod(&[], &[]).is_empty());
    }

    #[test]
    fn dates_et_positions() {
        let j = 86_400;
        assert_eq!(date_vod(10 * j, 10 * j + 3600), "Aujourd'hui");
        assert_eq!(date_vod(10 * j, 11 * j + 5), "Hier");
        assert_eq!(date_vod(10 * j, 13 * j), "Il y a 3 jours");
        assert_eq!(date_vod(20 * j, 10 * j), "Aujourd'hui");
        assert_eq!(format_position(3725.4), "1:02:05");
        assert_eq!(format_position(59.0), "0:59");
        assert_eq!(format_position(-3.0), "0:00");
    }
}
