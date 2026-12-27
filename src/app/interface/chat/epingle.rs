//! Message épinglé, en haut du chat : deux lignes au plus. Un message plus long se déplie par-dessus les autres, qui ne bougent pas. Fermé, il
//! attend derrière la punaise de l'en-tête.
use super::{c, messages, Action, Options};
use crate::app::interface::icones::{self, Icone};
use crate::app::interface::style::{self, Texte};
use crate::chat::emotes::{Emotes, Vue};
use crate::chat::epingle::Epingle;
use crate::chat::parse::Segment;
use crate::chat::ChatState;
use crate::couleurs;
use crate::i18n::tr;
use eframe::egui::{self, pos2, vec2, Color32, Galley, Rect, Sense, Ui, Vec2};
use std::sync::Arc;

/// Lignes montrées d'un message replié.
const LIGNES: usize = 2;
/// Première ligne : qui l'a épinglé, et les boutons.
const TETE: f32 = 28.0;
/// Entre les boutons et les bords de la carte : le même en haut et à droite.
const BORD: f32 = style::E4;
const HAUT: f32 = BORD;
/// Au-dessous de ce qui est écrit.
const BAS: f32 = style::E12;
/// Déplié, il laisse voir au moins cette part du chat.
const PART_MAX: f32 = 0.6;
/// Contraste, sur la carte, du pseudo et de ce qui est en gris.
const LISIBLE: f32 = 4.6;

/// Un mot, un morceau de mot trop long, ou une emote, à sa place.
#[derive(Clone)]
struct Pose {
    ligne: usize,
    x: f32,
    l: f32,
    quoi: Quoi,
}

#[derive(Clone)]
enum Quoi {
    Mot(Mot),
    Emote { id: String, nom: String },
}

#[derive(Clone)]
struct Mot {
    texte: String,
    niveau: Texte,
    couleur: Color32,
    lien: Option<String>,
}

impl Mot {
    fn dessin(&self, p: &egui::Painter, echelle: f32) -> Arc<Galley> {
        let mut job = c::morceau(&self.texte, self.niveau, echelle, self.couleur);
        if self.lien.is_some() {
            for s in &mut job.sections {
                s.format.underline = egui::Stroke::new(style::TRAIT, self.couleur);
            }
        }
        p.layout_job(job)
    }

    /// Le même, avec ses `n` premiers caractères, et le reste.
    fn couper(&self, n: usize) -> (Self, Self) {
        let [debut, fin] = [
            self.texte.chars().take(n).collect(),
            self.texte.chars().skip(n).collect(),
        ]
        .map(|texte| Self {
            texte,
            ..self.clone()
        });
        (debut, fin)
    }
}

/// Combien de caractères de ce mot tiennent dans `place`.
fn tiennent(g: &Galley, place: f32) -> usize {
    g.rows.first().map_or(0, |r| {
        let tient = |g: &&egui::epaint::text::Glyph| g.pos.x + g.advance_width <= place;
        r.glyphs.iter().take_while(tient).count()
    })
}

/// Écritures sans espace entre les mots : la ligne se coupe n'importe où.
fn sans_espaces(t: &str) -> bool {
    t.chars()
        .any(|c| matches!(c as u32, 0x0E00..=0x0E7F | 0x3040..=0x30FF | 0x3400..=0x9FFF))
}

/// Range les mots en lignes de `largeur` au plus.
fn ranger(p: &egui::Painter, mots: Vec<Quoi>, largeur: f32, echelle: f32) -> Vec<Pose> {
    let mut poses = Vec::new();
    let (mut ligne, mut fin) = (0, None::<f32>);
    for quoi in mots {
        let mut reste = Some(quoi);
        while let Some(quoi) = reste.take() {
            let x = fin.map_or(0.0, |f| f + style::E4 * echelle);
            let place = largeur - x;
            let (l, dessin) = match &quoi {
                Quoi::Mot(m) => {
                    let g = m.dessin(p, echelle);
                    (g.size().x, Some(g))
                }
                Quoi::Emote { .. } => (hauteur_de_ligne(echelle), None),
            };
            if l <= place {
                poses.push(Pose { ligne, x, l, quoi });
                fin = Some(x + l);
                continue;
            }
            if let (Quoi::Mot(m), Some(g)) = (&quoi, &dessin) {
                let partout = sans_espaces(&m.texte);
                // Un lien trop long commence sur sa propre ligne, sauf s'il lui reste une bonne place sur celle-ci.
                if partout || l > largeur && (fin.is_none() || place > largeur / 2.0) {
                    let n = tiennent(g, place).max(usize::from(fin.is_none()));
                    if n > 0 {
                        let (debut, suite) = m.couper(n);
                        let l = debut.dessin(p, echelle).size().x;
                        let quoi = Quoi::Mot(debut);
                        poses.push(Pose { ligne, x, l, quoi });
                        if !suite.texte.is_empty() {
                            reste = Some(Quoi::Mot(suite));
                        }
                    } else {
                        reste = Some(quoi);
                    }
                    (ligne, fin) = (ligne + 1, None);
                    continue;
                }
            }
            if fin.is_none() {
                // Plus large que la carte entière : seule sur sa ligne.
                poses.push(Pose { ligne, x, l, quoi });
                fin = Some(l);
            } else {
                (ligne, fin) = (ligne + 1, None);
                reste = Some(quoi);
            }
        }
    }
    poses
}

fn nombre_de_lignes(poses: &[Pose]) -> usize {
    poses.last().map_or(0, |p| p.ligne + 1)
}

/// Les premières lignes, finies par « … ».
fn abreger(p: &egui::Painter, poses: &[Pose], largeur: f32, echelle: f32) -> Vec<Pose> {
    let mut v: Vec<Pose> = poses.iter().filter(|p| p.ligne < LIGNES).cloned().collect();
    let points = Mot {
        texte: "…".to_owned(),
        niveau: Texte::Corps,
        couleur: style::palette().texte,
        lien: None,
    };
    let l = points.dessin(p, echelle).size().x;
    let mut x = 0.0;
    while let Some(d) = v.pop_if(|d| d.ligne + 1 == LIGNES) {
        if d.x + d.l + l <= largeur {
            x = d.x + d.l;
            v.push(d);
            break;
        }
        // Seul sur la ligne : ses premières lettres.
        if let (Quoi::Mot(m), true) = (&d.quoi, d.x == 0.0) {
            let n = tiennent(&m.dessin(p, echelle), largeur - l);
            let debut = m.couper(n).0;
            x = debut.dessin(p, echelle).size().x;
            v.push(Pose {
                l: x,
                quoi: Quoi::Mot(debut),
                ..d
            });
            break;
        }
    }
    v.push(Pose {
        ligne: LIGNES - 1,
        x,
        l,
        quoi: Quoi::Mot(points),
    });
    v
}

fn hauteur_de_ligne(echelle: f32) -> f32 {
    Texte::Corps.interligne() * echelle
}

fn hauteur(lignes: usize, echelle: f32) -> f32 {
    HAUT + TETE + lignes as f32 * hauteur_de_ligne(echelle) + BAS
}

fn fond(o: &Options) -> Color32 {
    o.fond.blend(style::survol(1.0))
}

/// Les mots du message, son auteur d'abord si ce n'est pas lui qui l'a épinglé.
fn mots(e: &Epingle, emotes: &mut Emotes, heure: f64, o: &Options) -> Vec<Quoi> {
    let encre = style::palette().texte;
    let mut segments = e.segments.clone();
    if let Some(x) = &o.extras {
        crate::chat::extra::apply(&x.emotes, &mut segments);
    }
    let mut v = Vec::new();
    if let Some((nom, couleur)) = &e.auteur {
        let couleur =
            couleur.map_or_else(|| couleurs::couleur_du_pseudo(nom), couleurs::depuis_twitch);
        v.push(Quoi::Mot(Mot {
            texte: nom.clone(),
            niveau: Texte::Fort,
            couleur: couleurs::readable_on(couleur, fond(o), LISIBLE),
            lien: None,
        }));
    }
    let mot = |texte: &str, lien: Option<String>| {
        Quoi::Mot(Mot {
            texte: texte.to_owned(),
            niveau: Texte::Corps,
            couleur: encre,
            lien,
        })
    };
    for s in segments {
        match s {
            Segment::Text(t) => {
                let t = crate::twitch::strip_emoji(&t);
                v.extend(t.split_whitespace().map(|m| mot(m, None)));
            }
            Segment::Link(url) => v.push(mot(&url, Some(url.clone()))),
            // Image pas encore là : son nom, comme dans les messages.
            Segment::Emote { id, name } if matches!(emotes.voir(&id, heure), Vue::Texte) => {
                v.push(mot(&name, None))
            }
            Segment::Emote { id, name } => v.push(Quoi::Emote { id, nom: name }),
        }
    }
    v
}

/// La carte, mesurée avant les messages pour leur laisser sa place, dessinée après eux pour passer dessus.
pub(super) struct Carte {
    /// Ce qu'elle couvre.
    pub(super) r: Rect,
    poses: Vec<Pose>,
    /// Message plus long que ce qu'on montre replié.
    long: bool,
    /// Lignes en entier, dans une carte qui se déplie.
    en_entier: bool,
}

/// Prend la place de la carte repliée. `None` : rien d'épinglé, ou fermé.
pub(super) fn preparer(
    ui: &mut Ui,
    chat: &ChatState,
    emotes: &mut Emotes,
    o: &Options,
) -> Option<Carte> {
    let id = ui.scope_id().with(("epingle", chat.numero));
    let montre = chat.epingle.as_ref().map(|e| &e.id) != chat.epingle_ferme.as_ref()
        && chat.epingle.is_some();
    let k = style::ouvre(ui.ctx(), id, montre);
    let e = chat.epingle.as_ref().filter(|_| k > 0.0)?;
    let zone = ui.available_rect_before_wrap();
    let place = zone.shrink2(vec2(style::E8, 0.0));
    let largeur = place.width() - 2.0 * style::E8;
    let mots = mots(e, emotes, ui.input(|i| i.time), o);
    let toutes = ranger(ui.painter(), mots, largeur, o.echelle);
    let lignes = nombre_de_lignes(&toutes);
    let long = lignes > LIGNES;
    let deplie = style::ouvre(ui.ctx(), id.with("deplie"), long && chat.epingle_deplie);
    let repliee = hauteur(lignes.min(LIGNES), o.echelle);
    let entiere = hauteur(lignes, o.echelle).min((zone.height() * PART_MAX).max(repliee));
    let en_entier = deplie > 0.0 || !long;
    let poses = if en_entier {
        toutes
    } else {
        abreger(ui.painter(), &toutes, largeur, o.echelle)
    };
    ui.add_space((k * (repliee + style::E8)).round());
    let h = k * egui::lerp(repliee..=entiere, deplie);
    Some(Carte {
        r: Rect::from_min_size(place.min, vec2(place.width(), h.round())),
        poses,
        long,
        en_entier,
    })
}

pub(super) fn dessiner(
    ui: &mut Ui,
    carte: &Carte,
    chat: &ChatState,
    emotes: &mut Emotes,
    o: &Options,
) -> Option<Action> {
    let e = chat.epingle.as_ref()?;
    let r = carte.r;
    let id = ui.scope_id().with("carte epinglee");
    // Rien ne traverse la carte.
    ui.interact(r, id, Sense::CLICK | Sense::DRAG);
    let pal = style::palette();
    let gris = couleurs::readable_on(pal.discret, fond(o), LISIBLE);
    if carte.long && carte.en_entier {
        let ombre = style::ombre().as_shape(r, style::R_LIGNE);
        ui.painter().add(ombre);
    }
    ui.painter().rect_filled(r, style::R_LIGNE, fond(o));
    if style::contraste_eleve() {
        let trait_ = egui::Stroke::new(style::TRAIT, pal.trait_);
        let dedans = egui::StrokeKind::Inside;
        ui.painter().rect_stroke(r, style::R_LIGNE, trait_, dedans);
    }
    let mut action = None;
    crate::app::interface::dans(ui, r, |ui| {
        let tete = Rect::from_min_size(
            r.min + vec2(style::E8, HAUT),
            vec2(r.width() - 2.0 * style::E8, TETE),
        );
        // Les boutons, de droite à gauche ; l'ordre de Tab est celui qu'on voit.
        let rond = |n: f32| {
            let x = r.right() - BORD - TETE * (n + 0.5);
            Rect::from_center_size(pos2(x, tete.center().y), Vec2::splat(TETE))
        };
        let boutons = if carte.long { 2.0 } else { 1.0 };
        let icone = Rect::from_center_size(
            tete.left_center() + vec2(style::ICONE_PETITE / 2.0, 0.0),
            Vec2::splat(style::ICONE_PETITE),
        );
        icones::dessiner(ui.painter(), icone, Icone::Epingle, gris);
        let titre = if e.par.is_empty() {
            tr("Message épinglé").to_owned()
        } else {
            tr("Épinglé par {nom}").replace("{nom}", &e.par)
        };
        let g = pos2(icone.right() + style::E8, tete.center().y);
        let l = r.right() - BORD - TETE * boutons - style::E4 - g.x;
        let (place, coupe) = c::ligne(ui.painter(), g, &titre, Texte::Second, gris, l);
        let rep = ui.interact(place, id.with("titre"), Sense::hover());
        let dit = format!("{titre} : {}", en_clair(e));
        rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &dit));
        if coupe {
            c::aide(rep, &titre);
        }
        let nu = c::Role::Nu;
        if carte.long {
            let (icone, nom) = if chat.epingle_deplie {
                (Icone::ChevronHaut, tr("Replier le message épinglé"))
            } else {
                (Icone::ChevronBas, tr("Lire le message épinglé en entier"))
            };
            if c::bouton_rond_ici(ui, rond(1.0), id.with("deplier"), nu, icone, nom).clicked() {
                action = Some(Action::DeplierEpingle(!chat.epingle_deplie));
            }
        }
        let nom = tr("Fermer");
        if c::bouton_rond_ici(ui, rond(0.0), id.with("fermer"), nu, Icone::Fermer, nom).clicked() {
            action = Some(Action::FermerEpingle);
        }
        let texte = Rect::from_min_max(tete.left_bottom(), pos2(tete.right(), r.bottom() - BAS));
        let texte = texte.with_max_y(texte.bottom().max(texte.top()));
        if carte.long && carte.en_entier {
            crate::app::interface::dans(ui, texte, |ui| {
                let vue = egui::ScrollArea::vertical()
                    .id_salt(("epingle", &e.id))
                    .auto_shrink([false, false])
                    .show(ui, |ui| ecrire(ui, &carte.poses, emotes, o));
                let haut = vue.state.clamped_offset().y;
                let reste = vue.content_size.y - vue.inner_rect.height() - haut;
                let coupe = [haut > style::TRAIT, reste > style::TRAIT];
                c::fondre_les_bords(ui.painter(), vue.inner_rect, coupe, fond(o));
            });
        } else {
            crate::app::interface::dans(ui, texte, |ui| ecrire(ui, &carte.poses, emotes, o));
        }
    });
    action
}

/// Le message en une phrase, pour le lecteur d'écran.
fn en_clair(e: &Epingle) -> String {
    let auteur = e.auteur.iter().map(|(nom, _)| nom.as_str());
    let texte: String = e.segments.iter().map(messages::texte_du_segment).collect();
    auteur.chain([texte.trim()]).collect::<Vec<_>>().join(" : ")
}

fn ecrire(ui: &mut Ui, poses: &[Pose], emotes: &mut Emotes, o: &Options) {
    let h = hauteur_de_ligne(o.echelle);
    let taille = vec2(ui.available_width(), nombre_de_lignes(poses) as f32 * h);
    let (r, _) = ui.allocate_exact_size(taille, Sense::hover());
    let heure = ui.input(|i| i.time);
    for (n, pose) in poses.iter().enumerate() {
        let coin = r.min + vec2(pose.x, pose.ligne as f32 * h);
        let place = Rect::from_min_size(coin, vec2(pose.l, h));
        let id = ui.scope_id().with(("mot epingle", n));
        match &pose.quoi {
            Quoi::Mot(m) => {
                let g = m.dessin(ui.painter(), o.echelle);
                ui.painter().galley(coin, g, m.couleur);
                if let Some(url) = &m.lien {
                    let rep = ui.interact(place, id, Sense::click_and_drag());
                    rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, url));
                    c::anneau(ui, &rep, place, style::R_MINI, false);
                    if rep.clicked() {
                        messages::suivre_le_lien(ui, url);
                    }
                }
            }
            Quoi::Emote { id: cle, nom } => {
                if let Some((t, anime)) = emotes.get(cle, heure) {
                    c::image(ui.painter(), place, t, Default::default(), c::IMAGE_ENTIERE);
                    if anime && ui.is_rect_visible(place) {
                        ui.ctx().request_repaint_after(messages::IMAGE_SUIVANTE);
                    }
                }
                c::aide(ui.interact(place, id, Sense::hover()), nom);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn avec_un_peintre(f: impl Fn(&egui::Painter)) {
        let ctx = egui::Context::default();
        crate::polices::ensure(&ctx, false);
        let mut sortie = ctx.run_ui(Default::default(), |ui| f(ui.painter()));
        sortie.textures_delta.clear();
    }

    fn phrase(t: &str) -> Vec<Quoi> {
        t.split_whitespace()
            .map(|m| {
                Quoi::Mot(Mot {
                    texte: m.to_owned(),
                    niveau: Texte::Corps,
                    couleur: style::BLANC,
                    lien: None,
                })
            })
            .collect()
    }

    fn ecrit(poses: &[Pose]) -> String {
        let mot = |p: &Pose| match &p.quoi {
            Quoi::Mot(m) => m.texte.clone(),
            Quoi::Emote { nom, .. } => nom.clone(),
        };
        poses.iter().map(mot).collect()
    }

    /// Rien ne dépasse et rien ne se perd : phrases, lien plus large que la carte, japonais, emotes, texte agrandi.
    #[test]
    fn tout_tient_dans_la_carte() {
        avec_un_peintre(|p| {
            let lien = format!("https://exemple.test/{}", "chemin".repeat(20));
            let japonais = "再放送です。次の配信は明日の夜九時からです。".repeat(6);
            for t in [
                "Bonsoir",
                "Rediffusion du live de mardi, retour en direct demain à 21 h pour la suite",
                &format!("Le planning est ici {lien} et merci"),
                &japonais,
            ] {
                for echelle in [0.8, 1.0, 1.6] {
                    for largeur in [208.0, 308.0, 600.0] {
                        let mut mots = phrase(t);
                        mots.push(Quoi::Emote {
                            id: "25".into(),
                            nom: "Kappa".into(),
                        });
                        let poses = ranger(p, mots, largeur, echelle);
                        let entier: String = t.split_whitespace().collect();
                        assert_eq!(ecrit(&poses), format!("{entier}Kappa"));
                        assert!(poses.iter().all(|p| p.x + p.l <= largeur + 0.5), "{t}");
                        let ordre = poses.windows(2).all(|d| {
                            d[1].ligne == d[0].ligne + 1 && d[1].x == 0.0
                                || d[1].ligne == d[0].ligne && d[1].x >= d[0].x + d[0].l
                        });
                        assert!(ordre, "{t}");
                        if nombre_de_lignes(&poses) > LIGNES {
                            let court = abreger(p, &poses, largeur, echelle);
                            assert!(ecrit(&court).ends_with('…'));
                            assert_eq!(nombre_de_lignes(&court), LIGNES);
                            assert!(court.iter().all(|p| p.x + p.l <= largeur + 0.5), "{t}");
                        }
                    }
                }
            }
        });
    }
}
