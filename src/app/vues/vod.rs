//! Page « VOD » : chaînes (favoris puis suivies) à gauche, anciens lives ou clips de la chaîne choisie à droite.
use crate::app::*;
use crate::i18n::tr;
use crate::twitch::Vod;
use crate::ui::composants as c;
use crate::ui::style::{self, Graisse};
use eframe::egui::{self, pos2, vec2, Align2, CornerRadius, RichText, Sense};

/// Largeur de la colonne des chaînes.
const COLONNE: f32 = 220.0;
const ECART: f32 = 16.0;
/// Pause de frappe avant de proposer la chaîne tapée (photo et VOD demandées seulement ensuite).
const RECHERCHE_PAUSE: Duration = Duration::from_millis(250);
/// Âge au-delà duquel la liste des VOD ou des clips d'une chaîne est redemandée.
const RECHARGE: Duration = Duration::from_secs(600);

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

/// Chaînes affichées pour une recherche : celles dont le nom contient le texte (casse ignorée), puis la chaîne
/// tapée elle-même si c'est un nom Twitch valide absent de la liste (pour voir les VOD de n'importe quelle chaîne).
/// `avec_tapee` faux pendant la frappe : pas de photo ni de VOD demandées pour « z », « ze », « zer »…
pub(in crate::app) fn filtrer_chaines(
    chaines: &[String],
    recherche: &str,
    avec_tapee: bool,
) -> Vec<String> {
    let q = recherche.trim().to_lowercase();
    let mut out: Vec<String> = chaines
        .iter()
        .filter(|l| l.to_lowercase().contains(&q))
        .cloned()
        .collect();
    if let Some(l) = crate::login::normalize(recherche).filter(|_| avec_tapee) {
        if !out.iter().any(|x| x.eq_ignore_ascii_case(&l)) {
            out.push(l);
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

/// Grille : autant de colonnes d'au moins 260 points (comme l'accueil) que la largeur en permet (`max` au plus). Renvoie le nombre de
/// colonnes et la largeur d'une carte.
fn grille(dispo: f32, max: Option<f32>) -> (usize, f32) {
    let colonnes = ((dispo + ECART) / (260.0 + ECART))
        .floor()
        .min(max.unwrap_or(f32::MAX))
        .max(1.0);
    (
        colonnes as usize,
        ((dispo - ECART * (colonnes - 1.0)) / colonnes).floor(),
    )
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
    /// Demande les VOD (ou les clips) d'une chaîne en arrière-plan (une seule demande à la fois par chaîne et onglet).
    /// Une liste déjà affichée le reste pendant son rechargement.
    fn demander_vods(&mut self, ctx: &egui::Context, login: &str, clips: bool) {
        let cle = (login.to_string(), clips);
        self.vods_at.insert(cle.clone(), Instant::now());
        self.vods.entry(cle).or_insert(None);
        let (tx, ctx, login) = (self.tx.clone(), ctx.clone(), login.to_string());
        std::thread::spawn(move || {
            let r = if clips {
                crate::twitch::fetch_clips(&login)
            } else {
                crate::twitch::fetch_videos(&login)
            };
            let _ = tx.send(Msg::Vods(login, clips, r));
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn vod_main(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = style::palette();
        // En-tête de la hauteur du titre seul, puis `SP_M`, comme le Multistream : la recherche reste à la même
        // hauteur d'une page à l'autre (le choix Vidéos / Clips, plus haut que le titre, est centré dessus).
        let police = style::police(style::T_GRAND, Graisse::Gras);
        let h_titre = ui
            .painter()
            .layout_no_wrap(tr("VOD").to_owned(), police.clone(), p.texte)
            .size()
            .y;
        let (ligne, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), h_titre), Sense::hover());
        ui.new_child(
            egui::UiBuilder::new()
                .max_rect(ligne)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        )
        .scope(|ui| {
            ui.label(RichText::new(tr("VOD")).font(police).color(p.texte));
            ui.add_space(style::espace(4));
            // Comme sur Twitch : anciens lives ou clips de la chaîne.
            let mut onglet = u8::from(self.vod_clips);
            if crate::ui::theme::segmented_outil(ui, &mut onglet, &[tr("Vidéos"), tr("Clips")]) {
                self.vod_clips = onglet == 1;
            }
        });
        ui.add_space(crate::ui::theme::SP_M);
        let clips = self.vod_clips;
        let toutes = chaines_vod(&self.settings.favorites, &self.followed);
        let tapee = self.vod_recherche_at.elapsed() >= RECHERCHE_PAUSE;
        let chaines = filtrer_chaines(&toutes, &self.vod_recherche, tapee);
        let choisie = match &self.vod_chaine {
            Some(l) if chaines.contains(l) => l.clone(),
            _ => chaines.first().cloned().unwrap_or_default(),
        };
        let cle = (choisie.clone(), clips);
        if !chaines.is_empty() {
            self.vod_chaine = Some(choisie.clone());
            // Nouvelle VOD pendant la session : la liste est redemandée au plus toutes les 10 min.
            if self
                .vods_at
                .get(&cle)
                .is_none_or(|t| t.elapsed() >= RECHARGE)
            {
                self.demander_vods(ctx, &choisie, clips);
            }
        }
        // Barre latérale ouverte : 3 cartes par ligne au plus, pour qu'elles restent grandes. Décidé sur la largeur
        // animée de la barre (passé la moitié du glissement), comme le changement de colonnes de l'accueil.
        let mi_chemin = (super::barre::LARGEUR_COLONNE + super::barre::LARGEUR_MIN_BARRE) / 2.0;
        let max_colonnes = (self.sidebar_w > mi_chemin).then_some(3.0);
        let mut ouvrir: Option<Vod> = None;
        let mut reessayer = false;
        let mut entree = false;
        ui.horizontal_top(|ui| {
            // Disposition verticale explicite : sinon la colonne hérite de `horizontal_top` et range les chaînes en ligne.
            let haut_bas = egui::Layout::top_down(egui::Align::Min);
            ui.allocate_ui_with_layout(vec2(COLONNE, ui.available_height()), haut_bas, |ui| {
                // Recherche en haut de la colonne : les cartes commencent à sa hauteur.
                let champ = c::champ_recherche(
                    ui,
                    &mut self.vod_recherche,
                    tr("Rechercher une chaîne"),
                    egui::Id::unique("vod_recherche"),
                );
                // Entrée dans le champ : première chaîne trouvée.
                entree = champ.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if champ.changed() {
                    self.vod_recherche_at = Instant::now();
                    ctx.request_repaint_after(RECHERCHE_PAUSE);
                }
                ui.add_space(style::espace(3));
                egui::ScrollArea::vertical()
                    .id_salt("vod_chaines")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(COLONNE);
                        ui.with_layout(haut_bas, |ui| {
                            ui.add_space(style::espace(1));
                            for l in &chaines {
                                let img = self.avatars.get(l);
                                // Nom en 16 (14 dans la barre latérale) : la colonne ne montre que des noms.
                                if c::ligne_chaine(ui, img, l, "", false, *l == choisie, Sense::click(), 16.0)
                                    .clicked()
                                {
                                    self.vod_chaine = Some(l.clone());
                                }
                            }
                        });
                    });
            });
            ui.add_space(style::espace(4));
            // Largeur fixe, place de la barre de défilement toujours retirée : sinon les cartes changent de taille
            // selon que la liste déborde ou non.
            let dispo = ui.available_width() - ui.spacing().scroll.floating_allocated_width;
            egui::ScrollArea::vertical()
                .id_salt("vod_videos")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        // Marge : le contour et le zoom au survol des cartes dépassent de leur rectangle.
                        ui.add_space(style::espace(1));
                        if chaines.is_empty() {
                            phrase(
                                ui,
                                if toutes.is_empty() {
                                    tr("Ajoutez des favoris ou connectez votre compte Twitch pour voir les rediffusions de vos chaînes.")
                                } else {
                                    tr("Aucune chaîne trouvée.")
                                },
                            );
                        } else {
                        match self.vods.get(&cle).cloned() {
                            None | Some(None) => {
                                // Cartes grises comme l'accueil, assez de lignes pour remplir la zone visible.
                                let (colonnes, w) = grille(dispo, max_colonnes);
                                let h = ui.clip_rect().bottom() - ui.cursor().top();
                                let rangee = c::zones_carte(w).1.bottom() + style::espace(6);
                                let n = colonnes * (h / rangee).ceil().max(1.0) as usize;
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(ECART, style::espace(6));
                                    for _ in 0..n {
                                        super::home::carte_attente(ui, w);
                                    }
                                });
                            }
                            Some(Some(None)) => {
                                phrase(
                                    ui,
                                    if clips {
                                        tr("Impossible de charger les clips.")
                                    } else {
                                        tr("Impossible de charger les rediffusions.")
                                    },
                                );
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
                                phrase(
                                    ui,
                                    if clips {
                                        tr("Aucun clip sur cette chaîne ces 30 derniers jours.")
                                    } else {
                                        tr("Cette chaîne n'a aucune rediffusion.")
                                    },
                                );
                            }
                            Some(Some(Some(liste))) => {
                                let w = grille(dispo, max_colonnes).1;
                                let (zi, _) = c::zones_carte(w);
                                let avatar = self.avatars.get(&choisie);
                                let now = maintenant();
                                let en_lecture = self.watch.as_ref().and_then(|w| w.vod.as_ref()).map(|v| v.id.clone());
                                // Même grille que l'accueil : les cartes suivent la largeur pendant que la barre glisse.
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
                                        // VOD en cours de lecture (lecteur réduit par « Retour ») : contour vert.
                                        // 2 + 2 px = la marge du haut (`espace(1)`) : pas coupé sur la première ligne.
                                        if en_lecture.as_ref() == Some(&v.id) {
                                            ui.painter().rect_stroke(
                                                img.expand(2.0),
                                                egui::CornerRadius::same(style::R_CARTE + 2),
                                                egui::Stroke::new(2.0, crate::ui::theme::POSITIVE()),
                                                egui::StrokeKind::Outside,
                                            );
                                        }
                                        pastille_image(ui, img, &format_position(v.length_secs as f64), false);
                                        if v.subs_only {
                                            pastille_image(ui, img, tr("Abonnés"), true);
                                        }
                                        if resp.clicked() {
                                            ouvrir = Some(v.clone());
                                        }
                                    }
                                });
                            }
                        }
                        }
                    })
                });
        });
        if entree {
            self.vod_chaine = chaines.first().cloned();
            // Entrée : la chaîne tapée compte tout de suite, sans attendre la fin de la pause.
            self.vod_recherche_at = Instant::now()
                .checked_sub(RECHERCHE_PAUSE)
                .unwrap_or(self.vod_recherche_at);
            ctx.request_repaint();
        }
        if reessayer {
            self.vods.insert(cle.clone(), None);
            self.demander_vods(ctx, &choisie, clips);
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
    fn colonnes_de_la_grille() {
        // 4 cartes de 268 dans 1120 ; 3 au plus quand la barre est ouverte.
        assert_eq!(grille(1120.0, None), (4, 268.0));
        assert_eq!(grille(1120.0, Some(3.0)), (3, 362.0));
        assert_eq!(grille(100.0, Some(3.0)), (1, 100.0));
    }

    #[test]
    fn recherche_de_chaines() {
        let c = vec!["kameto".to_string(), "xqc".to_string()];
        assert_eq!(filtrer_chaines(&c, "", true), ["kameto", "xqc"]);
        assert_eq!(filtrer_chaines(&c, "KAM", true), ["kameto", "kam"]);
        assert_eq!(filtrer_chaines(&c, "xqc", true), ["xqc"]);
        assert_eq!(filtrer_chaines(&c, "twitch.tv/Gotaga", true), ["gotaga"]);
        assert!(filtrer_chaines(&c, "é?", true).is_empty());
        // Pendant la frappe : seulement les chaînes de la liste.
        assert_eq!(filtrer_chaines(&c, "KAM", false), ["kameto"]);
        assert!(filtrer_chaines(&c, "gotaga", false).is_empty());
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
