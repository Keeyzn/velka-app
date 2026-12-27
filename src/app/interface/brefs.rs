//! Messages brefs, au-dessus de tout le reste : en haut au milieu, ou en bas quand un titre est écrit là. Jamais sur un titre.
//! Volume, son coupé, favori retiré (avec « Annuler »), capture, connexion perdue, minuteur de veille.
use super::composants::{self as c, Role};
use super::style::{self, Texte};
use super::titre;
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{pos2, vec2, Pos2, Rect, Sense, Shape};

const VOLUME: f32 = 1.3;
/// Le minuteur de veille prévient pendant la dernière minute.
const VEILLE_PREVIENT: Duration = Duration::from_secs(60);
/// Image figée depuis ce temps : la connexion est sans doute perdue.
pub(super) const FIGEE: Duration = Duration::from_secs(3);
/// Messages montrés à la fois.
const MONTRES: usize = 3;
/// Bouton « Annuler » dans son message.
const BOUTON: f32 = style::H_BOUTON - style::E8;

fn id() -> egui::Id {
    egui::Id::unique("messages_brefs")
}

/// La vidéo affichée à cette passe : les messages se posent dessus, sous ses commandes.
pub(super) fn sur_la_video(ctx: &egui::Context, video: Rect) {
    let passe = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(id(), (video, passe)));
}

/// Ce que des places recouvrent : un titre ou non, puis la surface de texte.
type Couvert = (bool, f32);

/// Ajoute à `couvert` ce que chaque place recouvre du texte de `forme`, visible dans `coupe`.
fn compter(forme: &Shape, coupe: Rect, places: &[Rect], couvert: &mut [Couvert]) {
    match forme {
        Shape::Vec(v) => v
            .iter()
            .for_each(|f| compter(f, coupe, places, &mut *couvert)),
        Shape::Text(t) => {
            let taille = |s: &egui::text::LayoutSection| s.format.font_id.size;
            let titre = t.galley.job.sections.iter().map(taille).fold(0.0, f32::max)
                >= Texte::Section.taille();
            for ligne in &t.galley.rows {
                let ecrit = ligne.rect().translate(t.pos.to_vec2()).intersect(coupe);
                for (place, c) in places.iter().zip(couvert.iter_mut()) {
                    let commun = ecrit.intersect(*place);
                    if commun.is_positive() {
                        c.0 |= titre;
                        c.1 += commun.area();
                    }
                }
            }
        }
        _ => {}
    }
}

/// Ce que chaque place recouvre de l'image en cours, messages brefs exclus.
fn couverts(ctx: &egui::Context, places: &[Rect]) -> Vec<Couvert> {
    let mut couvert = vec![(false, 0.0); places.len()];
    let calques: Vec<_> = ctx.memory(|m| m.layer_ids().collect());
    ctx.graphics(|g| {
        for calque in calques.iter().filter(|c| c.order < egui::Order::Tooltip) {
            for f in g.get(*calque).into_iter().flat_map(|l| l.all_entries()) {
                compter(&f.shape, f.clip_rect, places, &mut couvert);
            }
        }
    });
    couvert
}

/// La place à prendre : on garde `tenue` tant qu'elle ne recouvre aucun titre ; sinon celle qui recouvre le moins, la première
/// à égalité.
fn choisir(couvert: &[Couvert], tenue: Option<usize>) -> usize {
    if let Some(i) = tenue.filter(|i| couvert.get(*i).is_some_and(|c| !c.0)) {
        return i;
    }
    let mieux = |a: &Couvert, b: &Couvert| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1));
    (0..couvert.len())
        .min_by(|a, b| mieux(&couvert[*a], &couvert[*b]))
        .unwrap_or_default()
}

/// Opacité d'un message qui s'en va : entière, puis elle baisse sur la fin.
fn force(age: Duration, duree: Duration) -> f32 {
    let reste = (duree.as_secs_f32() - age.as_secs_f32()) / style::FERMETURE;
    1.0 - style::courbe(1.0 - reste)
}

/// Temps pendant lequel un message ne change pas : aucun quand il arrive ou s'en va.
fn repos(age: Duration, duree: Duration) -> Duration {
    if age.as_secs_f32() < style::OUVERTURE {
        return Duration::ZERO;
    }
    duree.saturating_sub(age + Duration::from_secs_f32(style::FERMETURE))
}

impl VelkaApp {
    pub(super) fn brefs_ui(&mut self, ctx: &egui::Context) {
        let passe = ctx.cumulative_pass_nr();
        let video: Option<(Rect, u64)> = ctx.data(|d| d.get_temp(id()));
        let video = video.filter(|(_, p)| *p == passe).map(|(r, _)| r);
        // Hors du lecteur : la ligne des boutons de la fenêtre, entre eux et ce qui est à gauche.
        let reglages = super::reglages::bande(ctx);
        let (zone, haut) = match video {
            // Au-dessus de la fenêtre des Réglages : elle ne recouvre ni titre ni ligne.
            _ if reglages.is_some() => {
                let y = reglages.unwrap_or_default() - ctx.content_rect().top();
                (ctx.content_rect(), y - style::H_BOUTON / 2.0)
            }
            Some(r) => (r, style::E12 + style::H_PRINCIPAL + style::E8),
            // Au Planning et aux VOD, cette ligne est prise : dessous.
            None if self.view == View::Vod => (ctx.content_rect(), super::vod::H_TETE + style::E8),
            None if self.view == View::Planning => {
                (ctx.content_rect(), super::planning::H_TETE + style::E8)
            }
            None => (ctx.content_rect(), (titre::HAUTEUR - style::H_BOUTON) / 2.0),
        };
        let mut lignes: Vec<(String, f32, Option<usize>)> = Vec::new();
        // Il arrive une fois, pas à chaque cran du volume.
        let arrive = style::ouvre(ctx, id().with("volume"), self.volume_toast.is_some());
        if let Some(t) = self.volume_toast {
            let k = force(t.elapsed(), Duration::from_secs_f32(VOLUME));
            if k > 0.0 {
                let texte = if self.muted {
                    tr("Son coupé").to_owned()
                } else {
                    format!("{} {} %", tr("Volume"), self.settings.volume)
                };
                lignes.push((texte, k * arrive, None));
            } else {
                self.volume_toast = None;
            }
        }
        self.brefs.retain(|b| b.depuis.elapsed() < b.duree());
        // Les derniers ; les autres attendent leur tour, tant qu'ils ont le temps.
        let montres = if reglages.is_some() { 1 } else { MONTRES };
        let debut = self.brefs.len().saturating_sub(montres);
        for (i, b) in self.brefs.iter().enumerate().skip(debut) {
            let age = b.depuis.elapsed();
            let arrive = if style::duree(ctx, style::OUVERTURE) > 0.0 {
                style::courbe(age.as_secs_f32() / style::OUVERTURE)
            } else {
                1.0
            };
            let k = arrive * force(age, b.duree());
            lignes.push((b.texte.clone(), k, b.retire.is_some().then_some(i)));
        }
        // Entre l'arrivée et le départ, rien ne bouge : pas d'image.
        let volume = self
            .volume_toast
            .map(|t| (t.elapsed(), Duration::from_secs_f32(VOLUME)));
        let brefs = self.brefs.iter().map(|b| (b.depuis.elapsed(), b.duree()));
        if let Some(attend) = brefs.chain(volume).map(|(a, d)| repos(a, d)).min() {
            ctx.request_repaint_after(attend);
        }
        if video.is_some() {
            if self.watch.as_ref().is_some_and(|w| w.on_break) {
                lignes.push((tr("Reprise dans un instant…").to_owned(), 1.0, None));
            } else if self.suivi_direct.fige_depuis().is_some_and(|d| d >= FIGEE) {
                lignes.push((tr("Connexion perdue. Reprise…").to_owned(), 1.0, None));
            }
        }
        if let Some(fin) = self.sleep_deadline {
            let reste = fin.saturating_duration_since(Instant::now());
            if reste < VEILLE_PREVIENT {
                let s = tr("{n} s").replace("{n}", &(reste.as_secs() + 1).to_string());
                let t = format!("{} {s}", tr("Arrêt du live dans"));
                lignes.push((t, 1.0, None));
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }
        // Une seule ligne dans la bande des Réglages : le volume, sinon le dernier message.
        if reglages.is_some() {
            lignes.truncate(1);
        }
        if lignes.is_empty() {
            return;
        }
        // Jamais sous les boutons de la fenêtre, à droite ; la même place est laissée à gauche.
        let cotes = if video.is_some() && reglages.is_none() {
            style::E16
        } else {
            titre::largeur_des_boutons() + style::E16
        };
        let place = zone.width() - 2.0 * cotes;
        let mut y = zone.top() + haut + style::H_BOUTON / 2.0;
        if video.is_none() && reglages.is_none() {
            y = self.place_libre(ctx, zone, y, place, &lignes);
        }
        for (i, (texte, k, annulable)) in lignes.into_iter().enumerate() {
            self.bref_ui(
                ctx,
                i,
                pos2(zone.center().x, y),
                place,
                &texte,
                k,
                annulable,
            );
            y += style::H_BOUTON + style::E8;
        }
    }

    /// Milieu du premier message : en haut (`y`), ou en bas de la page si un titre est écrit là.
    fn place_libre(
        &self,
        ctx: &egui::Context,
        zone: Rect,
        y: f32,
        largeur: f32,
        lignes: &[(String, f32, Option<usize>)],
    ) -> f32 {
        let p = ctx.debug_painter();
        let mesure = |t: &str| {
            c::mise_en_page(&p, t, Texte::Corps, style::BLANC, largeur, 1)
                .size()
                .x
        };
        let bouton = mesure(tr("Annuler")) + 2.0 * style::E16;
        let l = lignes
            .iter()
            .map(|(t, _, a)| mesure(t) + 2.0 * style::E16 + if a.is_some() { bouton } else { 0.0 })
            .fold(0.0, f32::max)
            .min(largeur);
        let pas = style::H_BOUTON + style::E8;
        let h = lignes.len() as f32 * pas - style::E8;
        let bas = zone.bottom() - style::E16 - h;
        // En bas, plus haut d'une ligne ou deux si un titre passe là.
        let hauts = [y - style::H_BOUTON / 2.0, bas, bas - pas, bas - 2.0 * pas];
        let places = hauts.map(|h0| {
            let coin: Pos2 = pos2(zone.center().x - l / 2.0, h0);
            Rect::from_min_size(coin, vec2(l, h))
        });
        let passe = ctx.cumulative_pass_nr();
        let cle = id().with("place");
        let avant: Option<(usize, View, u64)> = ctx.data(|d| d.get_temp(cle));
        let tenue = avant
            .filter(|(_, vue, p)| *vue == self.view && p + 1 >= passe)
            .map(|(i, ..)| i);
        let i = choisir(&couverts(ctx, &places), tenue);
        ctx.data_mut(|d| d.insert_temp(cle, (i, self.view, passe)));
        hauts[i] + style::H_BOUTON / 2.0
    }

    #[allow(clippy::too_many_arguments)]
    fn bref_ui(
        &mut self,
        ctx: &egui::Context,
        i: usize,
        centre: egui::Pos2,
        place: f32,
        texte: &str,
        k: f32,
        annulable: Option<usize>,
    ) {
        egui::Area::new(id().with(i))
            .order(egui::Order::Tooltip)
            .fixed_pos(centre)
            .constrain(false)
            .interactable(annulable.is_some())
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_opacity(k);
                let Some(rang) = annulable else {
                    c::bulle(ui.painter(), centre, texte, place);
                    return;
                };
                let annuler = tr("Annuler");
                let l_bouton = c::largeur_bouton(ui, Role::Image, false, annuler);
                let marge = (style::H_BOUTON - BOUTON) / 2.0;
                let pris = l_bouton + marge + style::E12;
                let r = c::bulle_large(ui.painter(), centre, texte, place, pris);
                ui.interact(r, id().with(("fond", i)), Sense::CLICK | Sense::DRAG);
                let zone = Rect::from_min_size(
                    pos2(r.right() - marge - l_bouton, r.top() + marge),
                    vec2(l_bouton, BOUTON),
                );
                if c::bouton_ici(ui, zone, id().with(("annuler", i)), Role::Image, annuler)
                    .clicked()
                {
                    self.annuler_le_retrait(ctx, rang);
                } else if ui.rect_contains_pointer(r) {
                    // Sous la souris, ils attendent : aucun ne bouge.
                    for b in &mut self.brefs {
                        b.depuis = Instant::now();
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::choisir;

    #[test]
    fn jamais_sur_un_titre() {
        // Rien d'écrit en haut : en haut.
        assert_eq!(choisir(&[(false, 0.0), (false, 0.0)], None), 0);
        // Un titre en haut : en bas, même sur un peu de texte.
        assert_eq!(choisir(&[(true, 5.0), (false, 90.0)], None), 1);
        // Elle ne saute pas pour un texte courant, seulement pour un titre.
        assert_eq!(choisir(&[(false, 0.0), (false, 90.0)], Some(1)), 1);
        assert_eq!(choisir(&[(false, 0.0), (true, 90.0)], Some(1)), 0);
    }
}
