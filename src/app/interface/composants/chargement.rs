//! Tout ce qui se fait attendre avance de la même façon : une barre, ou des formes grises qui se remplissent. Elle part dès le début, avance à
//! vitesse égale pendant la durée habituelle, ralentit sans jamais s'arrêter ni reculer si c'est plus long, et file au bout quand c'est
//! là. Le contenu ne l'attend jamais.
use super::*;
use crate::app::interface::style::{self, Texte};
use eframe::egui::{self, vec2, Color32, Context, Id, Painter, Rect, Sense, Ui, Vec2};
use std::time::Duration;

/// La barre posée seule : au milieu d'une image, ou sous une phrase.
pub const BARRE: Vec2 = vec2(160.0, style::E4);
/// Partie vide de la barre, sur une image.
const PISTE: f32 = 0.25;
/// Rien avant ce temps (secondes) : un chargement presque instantané, ou une chaîne hors ligne, ne fait rien clignoter.
const APRES: f64 = 0.2;
/// La barre où elle commence, où elle en est à la fin de la durée habituelle, et ce qu'elle ne dépasse pas avant la fin.
const DEPART: f32 = 0.04;
const HABITUEL: f32 = 0.8;
const PLAFOND: f32 = 0.97;
/// Plus vue pendant ce temps : c'est un autre chargement.
const OUBLI: f64 = 0.5;
/// À la fin, la barre reste ce temps : on la voit arriver au bout.
const PLEINE: f64 = 0.12;
/// Une image toutes les 16 ms ; passé la durée habituelle, elle bouge à peine. Jamais à chaque image : une vidéo peut jouer à côté.
const PAS: Duration = Duration::from_millis(16);
const PAS_LENT: Duration = Duration::from_millis(50);
/// Animations coupées : elle avance par paliers de cette durée.
const PALIER: f64 = 0.5;
/// Formes grises : ce que gagne leur partie remplie.
const REMPLI: f32 = 0.1;

/// Comment une attente avance.
#[derive(Clone, Copy)]
pub struct Rythme {
    /// Durée habituelle, mesurée, en secondes.
    pub duree: f32,
    /// Part déjà faite, quand une vraie étape est passée.
    pub etape: f32,
}

const fn en(duree: f32) -> Rythme {
    Rythme { duree, etape: 0.0 }
}

impl Rythme {
    // Mesurées le 25/12/2026 sur de vrais lives et de vraies pages.
    /// Live, jusqu'à sa première image.
    pub const LIVE: Self = en(2.2);
    /// Rediffusion et clip.
    pub const VOD: Self = en(2.6);
    /// Liste demandée à Twitch.
    pub const PAGE: Self = en(0.3);
    /// Les VOD d'une chaîne, plus longues à venir.
    pub const LISTE_DE_VOD: Self = en(1.3);
    pub const RECHERCHE: Self = en(0.4);
    pub const CHAT: Self = en(0.8);
    /// Compte, composants, mises à jour.
    pub const VERIFICATION: Self = en(0.8);
    /// Le flux est là, il manque son image.
    const FLUX: f32 = 0.8;

    pub fn flux_recu(self, recu: bool) -> Self {
        Self {
            etape: if recu { Self::FLUX } else { 0.0 },
            ..self
        }
    }
}

#[derive(Clone, Copy)]
pub enum Etat {
    EnCours(Rythme),
    /// C'est là : la barre file au bout.
    Arrive,
    /// Échec, ou plus rien à attendre : elle disparaît.
    Arrete,
}

/// Où en est une attente.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Avance {
    /// Part remplie.
    pub k: f32,
    /// Opacité de la barre.
    pub vu: f32,
    /// Opacité de ce qui cachait le contenu ; elle s'efface la première.
    pub voile: f32,
}

#[derive(Clone, Copy)]
struct Suivi {
    debut: f64,
    /// Dernière fois qu'on l'a vue.
    heure: f64,
    passe: u64,
    k: f32,
    vu: f32,
    fin: Option<f64>,
}

/// Part à montrer au bout de `t` secondes : droite jusqu'à la durée habituelle, puis de plus en plus lente, à la même vitesse au départ.
fn part(t: f32, duree: f32) -> f32 {
    let vitesse = (HABITUEL - DEPART) / duree;
    if t <= duree {
        return DEPART + vitesse * t.max(0.0);
    }
    let reste = PLAFOND - HABITUEL;
    // Jamais tout à fait immobile, même après plusieurs fois la durée habituelle.
    let x = (t - duree) * vitesse / reste;
    HABITUEL + reste * x / (1.0 + x)
}

/// À appeler à chaque image, avant et après l'arrivée : ce qu'il y a à dessiner, s'il y a quelque chose. `cle` : ce qu'on attend.
pub fn chargement(ctx: &Context, cle: Id, etat: Etat) -> Option<Avance> {
    let cle = cle.with("chargement");
    let (t, passe) = (ctx.input(|i| i.time), ctx.cumulative_pass_nr());
    let avant: Option<Suivi> = ctx.data(|d| d.get_temp(cle));
    let avant = avant.filter(|s| t - s.heure <= OUBLI);
    let bouge = style::duree(ctx, 1.0) > 0.0;
    let mut s = match (etat, avant) {
        (Etat::EnCours(_), Some(s)) if s.fin.is_none() => s,
        (Etat::EnCours(_), _) => Suivi {
            debut: t,
            heure: t,
            passe,
            k: DEPART,
            vu: 0.0,
            fin: None,
        },
        (Etat::Arrive, Some(s)) if bouge && s.vu > 0.0 => s,
        _ => {
            ctx.data_mut(|d| d.remove::<Suivi>(cle));
            return None;
        }
    };
    // Vers `but`, une fois par image.
    let avancer = |s: &mut Suivi, but: f32, secs: f32| {
        if s.passe != passe {
            s.k += (but - s.k).max(0.0) * style::pas(ctx, secs);
        }
    };
    let mut voile = 1.0;
    if let Etat::EnCours(r) = etat {
        let age = t - s.debut;
        let compte = if bouge {
            age
        } else {
            (age / PALIER).floor() * PALIER
        };
        let but = part(compte as f32, r.duree).max(r.etape);
        avancer(&mut s, but, style::GLISSEMENT);
        s.vu = if age < APRES {
            0.0
        } else if bouge {
            style::courbe((age - APRES) as f32 / style::OUVERTURE)
        } else {
            1.0
        };
        ctx.request_repaint_after(if age < f64::from(2.0 * r.duree) {
            PAS
        } else {
            PAS_LENT
        });
    } else {
        let age = t - *s.fin.get_or_insert(t);
        avancer(&mut s, 1.0, style::FERMETURE);
        voile = s.vu * (1.0 - style::courbe(age as f32 / style::OUVERTURE));
        s.vu =
            s.vu.min(1.0 - style::courbe((age - PLEINE) as f32 / style::OUVERTURE));
        ctx.request_repaint();
    }
    (s.heure, s.passe) = (t, passe);
    ctx.data_mut(|d| d.insert_temp(cle, s));
    Some(Avance {
        k: s.k,
        vu: s.vu,
        voile,
    })
}

/// Un avancement connu (téléchargement) : le vrai, sans à-coups.
pub fn avancement_reel(ctx: &Context, cle: Id, part: f32) -> Avance {
    #[derive(Clone, Copy)]
    struct Vrai {
        k: f32,
        heure: f64,
        passe: u64,
    }
    let cle = cle.with("avancement");
    let (part, passe) = (part.clamp(0.0, 1.0), ctx.cumulative_pass_nr());
    let t = ctx.input(|i| i.time);
    let avant: Option<Vrai> = ctx.data(|d| d.get_temp(cle));
    let avant = avant.filter(|v| t - v.heure <= OUBLI);
    let mut v = avant.unwrap_or(Vrai {
        k: part,
        heure: t,
        passe,
    });
    if v.passe != passe {
        v.k += (part - v.k) * style::pas(ctx, style::GLISSEMENT);
    }
    if (part - v.k).abs() > 0.001 {
        ctx.request_repaint_after(PAS);
    }
    (v.heure, v.passe) = (t, passe);
    ctx.data_mut(|d| d.insert_temp(cle, v));
    Avance {
        k: v.k,
        vu: 1.0,
        voile: 1.0,
    }
}

/// La barre elle-même. `sur_image` : blanche.
pub fn barre(p: &Painter, piste: Rect, a: &Avance, sur_image: bool) {
    let (vide, plein) = if sur_image {
        (style::BLANC.gamma_multiply(PISTE), style::BLANC)
    } else {
        (style::palette().trait_, style::palette().texte)
    };
    let mut fait = piste;
    fait.set_width((piste.width() * a.k).max(piste.height()));
    p.rect_filled(piste, style::R_PILULE, vide.gamma_multiply(a.vu));
    p.rect_filled(fait, style::R_PILULE, plein.gamma_multiply(a.vu));
}

/// La barre dans une ligne de réglage, à la place de son bouton.
pub fn progression(ui: &mut Ui, largeur: f32, a: &Avance) {
    let (r, _) = ui.allocate_exact_size(vec2(largeur, style::H_BOUTON), Sense::hover());
    let piste = Rect::from_center_size(r.center(), vec2(largeur, BARRE.y));
    barre(ui.painter(), piste, a, false);
}

/// Un avancement connu, seul au milieu d'un écran : la barre, et dessous ce qui se fait et la part faite. Même hauteur que le bouton
/// (`Role::Grand`) dont elle prend la place. Sans texte, la barre seule.
pub fn grande_barre(ui: &mut Ui, largeur: f32, a: &Avance, t: Option<&str>) {
    let l = largeur.min(ui.available_width());
    let taille = vec2(ui.available_width(), style::H_GRAND);
    let (r, rep) = ui.allocate_exact_size(taille, Sense::hover());
    let haut = r.center_top() + vec2(0.0, style::E4 + BARRE.y / 2.0);
    let piste = Rect::from_center_size(haut, vec2(l, BARRE.y));
    barre(ui.painter(), piste, a, false);
    let Some(t) = t else {
        return;
    };
    // 100 % : seulement une fois fini.
    let part = format!("{}\u{a0}%", (a.k * 100.0).round().min(99.0));
    let dit = format!("{t} {part}");
    rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, &dit));
    // Place du nombre le plus large : la ligne ne tremble pas quand il change.
    let l_part = largeur_texte(ui, "100\u{a0}%", Texte::Fort).ceil();
    let l_t = largeur_texte(ui, t, Texte::Corps).ceil();
    let l_t = l_t.min(r.width() - l_part - style::E12);
    let x = r.center().x - (l_t + style::E12 + l_part) / 2.0;
    let y = r.bottom() - Texte::Corps.interligne() / 2.0;
    let (p, encre) = (ui.painter(), style::palette().texte);
    ligne(
        p,
        egui::pos2(x, y),
        t,
        Texte::Corps,
        encre,
        l_t + style::TRAIT,
    );
    let x = x + l_t + style::E12;
    ligne(
        p,
        egui::pos2(x, y),
        &part,
        Texte::Fort,
        encre,
        l_part + style::TRAIT,
    );
}

/// Ce qu'on attend, écrit, et la barre dessous. Leur place est prise tout de suite.
pub fn attente_ecrite(ui: &mut Ui, cle: Id, t: &str, rythme: Rythme) {
    let a = chargement(ui.ctx(), cle, Etat::EnCours(rythme));
    let vu = a.map_or(0.0, |a| a.vu);
    ui.scope(|ui| {
        ui.multiply_opacity(vu);
        texte(ui, Texte::Second, t);
    });
    ui.add_space(style::E8);
    let l = BARRE.x.min(ui.available_width());
    let (r, _) = ui.allocate_exact_size(vec2(l, BARRE.y), Sense::hover());
    if let Some(a) = a {
        barre(ui.painter(), r, &a, false);
    }
}

/// L'avance d'une page dont les formes grises attendent le contenu.
pub fn page_en_route(ctx: &Context, page: &str, rythme: Rythme) -> Avance {
    let cle = Id::unique(("page en attente", page));
    let rien = Avance {
        k: 0.0,
        vu: 0.0,
        voile: 0.0,
    };
    chargement(ctx, cle, Etat::EnCours(rythme)).unwrap_or(rien)
}

/// Des formes grises aux places du contenu, dans `r` : elles se remplissent de gauche à droite, comme la barre.
pub fn formes(
    p: &Painter,
    r: Rect,
    a: &Avance,
    gris: Color32,
    dessiner: impl Fn(&Painter, Color32),
) {
    dessiner(p, gris.gamma_multiply(a.vu));
    let fait = r.with_max_x(egui::lerp(r.x_range(), a.k));
    let plus = style::melange(gris, style::palette().texte, REMPLI);
    let p = p.with_clip_rect(fait.intersect(p.clip_rect()));
    dessiner(&p, plus.gamma_multiply(a.vu));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_barre_avance_toujours_sans_dire_fini() {
        for duree in [0.5, 2.6] {
            let mut avant = part(0.0, duree);
            assert!((avant - DEPART).abs() < 1e-6);
            let mut pas_d_avant = f32::INFINITY;
            for i in 1..=400 {
                let k = part(i as f32 * duree / 50.0, duree);
                let pas = k - avant;
                assert!(pas > 0.0 && k < PLAFOND, "{i} : {avant} puis {k}");
                // Elle ne ralentit jamais d'un coup.
                assert!(i == 1 || pas > 0.6 * pas_d_avant, "{i}");
                (avant, pas_d_avant) = (k, pas);
            }
            assert!((part(duree, duree) - HABITUEL).abs() < 1e-5);
        }
    }

    /// Ce que montre un chargement de `n` images de 16 ms, puis ce qui suit son arrivée.
    fn jouer(n: usize, etape_a: usize) -> (Vec<Avance>, Vec<Avance>) {
        let ctx = Context::default();
        let cle = Id::unique("essai");
        let (mut pendant, mut apres) = (Vec::new(), Vec::new());
        for i in 0..n + 60 {
            let entree = egui::RawInput {
                time: Some(i as f64 * 0.016),
                predicted_dt: 0.016,
                ..Default::default()
            };
            let etat = if i < n {
                Etat::EnCours(Rythme::LIVE.flux_recu(i >= etape_a))
            } else {
                Etat::Arrive
            };
            let mut sortie = ctx.run_ui(entree, |ui| {
                if let Some(a) = chargement(ui.ctx(), cle, etat) {
                    if i < n { &mut pendant } else { &mut apres }.push(a);
                }
            });
            sortie.textures_delta.clear();
        }
        (pendant, apres)
    }

    #[test]
    fn elle_ne_recule_jamais_et_file_au_bout() {
        let (pendant, apres) = jouer(150, 100);
        let toutes: Vec<_> = pendant.iter().chain(&apres).collect();
        assert!(toutes.windows(2).all(|w| w[1].k >= w[0].k));
        assert!(pendant[99].k < Rythme::FLUX && pendant[130].k > 0.9 * Rythme::FLUX);
        assert!(pendant.iter().all(|a| a.k < PLAFOND));
        // Arrivée au bout pendant qu'on la voit encore, puis plus rien.
        let au_bout = apres.iter().find(|a| a.k > 0.98).expect("au bout");
        assert!(au_bout.vu > 0.5, "{au_bout:?}");
        assert!(apres.len() < 30 && apres.last().is_some_and(|a| a.vu < 0.05));
    }

    #[test]
    fn un_chargement_presque_instantane_ne_montre_rien() {
        let (pendant, apres) = jouer(5, 9);
        assert!(pendant.iter().all(|a| a.vu == 0.0));
        assert!(apres.is_empty());
    }
}
