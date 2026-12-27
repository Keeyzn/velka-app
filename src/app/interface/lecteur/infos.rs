//! Carte sous la vidéo, sur une ligne pour laisser la place à l'image : le titre et la chaîne, les spectateurs et la durée, puis ce
//! qu'on peut faire de la chaîne.
use crate::app::interface::composants::{self as c, Role};
use crate::app::interface::icones::{self, Icone};
use crate::app::interface::style::{self, Texte};
use crate::app::logique::vod::date_vod;
use crate::app::*;
use crate::i18n::tr;
use crate::twitch::LiveStatus;
use eframe::egui::{pos2, vec2, Rect, Sense, Ui, Vec2};

/// Entre la vidéo et la carte.
const DESSUS: f32 = style::E12;
const MARGES: Vec2 = vec2(style::E16, style::E12);
/// La photo, haute comme les deux lignes de texte.
const PHOTO: f32 = 2.0 * Texte::Corps.interligne();
/// Carte moins large : les chiffres et les boutons passent sous le titre.
const ETROITE: f32 = 448.0;
/// Place gardée au titre : le reste se raccourcit avant lui.
const TITRE_MIN: f32 = 220.0;
/// Du titre aux chiffres, trait compris ; des chiffres aux boutons.
const AVANT_LES_CHIFFRES: f32 = 2.0 * style::E16;
const APRES_LES_CHIFFRES: f32 = style::E24;

/// Place prise sous une vidéo de cette largeur.
pub(super) fn hauteur(largeur: f32) -> f32 {
    let dessous = if largeur < ETROITE {
        style::E8 + style::H_BOUTON
    } else {
        0.0
    };
    DESSUS + 2.0 * MARGES.y + PHOTO + dessous
}

/// Ce que dit la carte. `None` : pas encore arrivé.
struct Infos {
    titre: Option<String>,
    /// Un live qui en repasse un ancien, dit par son titre ou ses étiquettes.
    rediffusion: bool,
    /// Jeu, ou ce que c'est (rediffusion, clip).
    second: String,
    /// Spectateurs en entier puis en court, ou la date.
    droite: [String; 2],
    live: bool,
    /// Un live : sa durée, et la phrase entière.
    duree: Option<[String; 2]>,
}

impl VelkaApp {
    /// Chaîne regardée, titre (son nom s'il n'y en a pas) et jeu.
    pub(in crate::app::interface) fn ce_qu_on_regarde(&self) -> Option<(String, String, String)> {
        let w = self.watch.as_ref()?;
        let (titre, jeu) = match (&w.vod, &w.status) {
            (Some(v), _) => (v.title.trim(), ""),
            (None, Some(LiveStatus::Live { title, game, .. })) => (title.trim(), game.as_str()),
            _ => ("", ""),
        };
        let titre = if titre.is_empty() { &w.login } else { titre };
        Some((w.login.clone(), titre.to_owned(), jeu.to_owned()))
    }

    fn infos_de_la_carte(&self) -> Option<Infos> {
        let w = self.watch.as_ref()?;
        Some(match (&w.vod, &w.status) {
            (Some(v), _) => {
                let date = date_vod(v.created_at, crate::auth::now_secs());
                let second = if v.clip {
                    tr("Clip")
                } else {
                    tr("Rediffusion")
                };
                Infos {
                    titre: Some(v.title.trim().to_owned()),
                    rediffusion: false,
                    second: second.to_owned(),
                    droite: [date.clone(), date],
                    live: false,
                    duree: None,
                }
            }
            (
                None,
                Some(
                    s @ LiveStatus::Live {
                        viewers,
                        game,
                        title,
                        started_at,
                    },
                ),
            ) => {
                let vus = c::spectateurs(*viewers);
                let duree = started_at.map(|t| {
                    let d = crate::auth::now_secs().saturating_sub(t);
                    [
                        crate::twitch::format_duration(d),
                        c::en_direct_depuis(Some(s)),
                    ]
                });
                Infos {
                    titre: Some(title.trim().to_owned()),
                    rediffusion: self.chat.epingle_rediffusion
                        || crate::rediffusion::est_rediffusion(
                            &w.login,
                            title,
                            &self.chat.etiquettes,
                        ),
                    second: game.clone(),
                    droite: [vus, crate::login::format_viewers(*viewers)],
                    live: true,
                    duree,
                }
            }
            _ => Infos {
                titre: None,
                rediffusion: false,
                second: String::new(),
                droite: Default::default(),
                live: true,
                duree: None,
            },
        })
    }

    /// La carte sous la vidéo (`r` commence sous l'image) : tout sur une ligne, pour laisser la place à l'image. Le titre et la chaîne,
    /// puis les spectateurs et la durée, puis ce qu'on peut en faire.
    pub(super) fn infos_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        lueur: Option<style::Lueur>,
    ) {
        let mut r = ui.max_rect();
        r.min.y += DESSUS;
        let Some(login) = self.watch.as_ref().map(|w| w.login.clone()) else {
            return;
        };
        let Some(infos) = self.infos_de_la_carte() else {
            return;
        };
        let pal = style::palette();
        let p = ui.painter().clone();
        let fond = lueur.map_or(pal.cote, |l| l.panneau(pal.cote).0);
        p.rect_filled(r, style::R_LISTE, fond);
        let trait_ = egui::Stroke::new(style::TRAIT, pal.trait_);
        if style::contraste_eleve() {
            p.rect_stroke(r, style::R_LISTE, trait_, egui::StrokeKind::Inside);
        }
        let dedans = r.shrink2(MARGES);
        let tete = Rect::from_min_size(dedans.min, vec2(dedans.width(), PHOTO));
        let photo = Rect::from_min_size(tete.min, Vec2::splat(PHOTO));
        c::photo(&p, photo, self.avatars.get(&login), &login);
        let x = photo.right() + style::E12;

        // Deux lignes : les chiffres et les boutons sont sous le titre.
        if r.width() < ETROITE {
            let haut = pos2(dedans.left(), dedans.bottom() - style::H_BOUTON);
            let rang = Rect::from_min_max(haut, dedans.max);
            let fin = self.actions_sur_la_chaine(ui, ctx, rang, &login, false);
            chaine_et_titre(
                ui,
                pos2(x, tete.center().y),
                [tete.right() - x; 2],
                &login,
                &infos,
            );
            chiffres_en_ligne(
                ui,
                rang.left_center(),
                fin - style::E12 - rang.left(),
                &infos,
            );
        } else {
            let place = tete.right() - x;
            let titre = |texte: bool, court: bool| {
                let pris = self.largeur_des_actions(ui, texte)
                    + infos.largeur_reservee(ui, court)
                    + AVANT_LES_CHIFFRES
                    + APRES_LES_CHIFFRES;
                place - pris
            };
            // Quand la place manque, le favori perd son texte, puis les spectateurs se comptent en milliers.
            let forme = [(true, false), (false, false), (false, true)]
                .into_iter()
                .find(|&(texte, court)| titre(texte, court) >= TITRE_MIN);
            let texte = forme.is_some_and(|(texte, _)| texte);
            let fin = self.actions_sur_la_chaine(ui, ctx, tete, &login, texte);
            let y = tete.center().y;
            if let Some((_, court)) = forme {
                let gauche = fin - APRES_LES_CHIFFRES - infos.largeur(ui, court);
                p.vline(gauche - style::E16, tete.y_range(), trait_);
                chiffres_en_colonne(ui, pos2(gauche, y), &infos, court);
                let l = gauche - AVANT_LES_CHIFFRES - x;
                chaine_et_titre(ui, pos2(x, y), [l, l], &login, &infos);
            } else {
                // Puis ils passent au bout de la ligne de la chaîne ; la durée est dans leur infobulle.
                let l = fin - style::E16 - x;
                let vus = infos.largeur_des_vus(ui, true).min(l / 2.0);
                let g = pos2(x + l - vus, y + Texte::Corps.interligne() / 2.0);
                chiffres_en_ligne(ui, g, vus, &infos);
                let l_nom = l - vus - style::E16;
                chaine_et_titre(ui, pos2(x, y), [l, l_nom], &login, &infos);
            }
        }
        ctx.request_repaint_after(Duration::from_secs(30));
    }

    fn est_un_live(&self) -> bool {
        self.watch.as_ref().is_some_and(|w| w.vod.is_none())
    }

    fn est_favori(&self, login: &str) -> bool {
        self.settings.favorites.iter().any(|f| f == login)
    }

    /// Place de `actions_sur_la_chaine`. La même en favori ou non, pour que le reste ne bouge pas en cliquant.
    fn largeur_des_actions(&self, ui: &Ui, texte: bool) -> f32 {
        let coeur = if texte {
            [false, true]
                .map(|f| c::largeur_bouton(ui, ROLE, true, texte_du_favori(f)))
                .into_iter()
                .fold(0.0, f32::max)
        } else {
            style::H_BOUTON
        };
        let ronds = if self.est_un_live() { 2.0 } else { 1.0 };
        coeur + ronds * (style::H_BOUTON + style::E8)
    }

    /// Favori (`texte` : avec son texte), multistream, capture, calés à droite. Rend le bord gauche de leur place.
    fn actions_sur_la_chaine(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        r: Rect,
        login: &str,
        texte: bool,
    ) -> f32 {
        let vod = !self.est_un_live();
        let favori = self.est_favori(login);
        let nom = if favori {
            tr("Retirer des favoris")
        } else {
            tr("Ajouter aux favoris")
        };
        let (mut basculer, mut multi, mut capture) = (false, false, false);
        let coeur = Icone::Coeur;
        let l = self.largeur_des_actions(ui, texte);
        let ronds = if vod { 1.0 } else { 2.0 } * (style::H_BOUTON + style::E8);
        let l_coeur = if texte {
            c::largeur_bouton(ui, ROLE, true, texte_du_favori(favori))
        } else {
            style::H_BOUTON
        };
        // De gauche à droite : l'ordre de Tab est celui qu'on voit.
        let place = Rect::from_min_max(pos2(r.right() - l_coeur - ronds, r.top()), r.max);
        c::rangee(ui, place, false, |ui| {
            basculer = if texte {
                let t = texte_du_favori(favori);
                let b = c::bouton_de(ui, ROLE, Some(coeur), favori, t, None);
                if favori {
                    c::aide(b, nom).clicked()
                } else {
                    b.clicked()
                }
            } else {
                c::bouton_rond(ui, ROLE, coeur, favori, nom).clicked()
            };
            let t = tr("Ajouter au Multistream");
            multi = !vod && c::bouton_rond(ui, ROLE, Icone::Grille, false, t).clicked();
            let t = tr("Capture d'écran");
            // Pas encore d'image : rien à capturer.
            let joue = self.etat_de_la_video().0 && self.player.is_some();
            ui.add_enabled_ui(joue, |ui| {
                capture = c::bouton_rond(ui, ROLE, Icone::Photo, false, t).clicked();
            });
        });
        if capture {
            self.take_screenshot();
        }
        if basculer {
            self.basculer_favori(ctx, login);
        }
        if multi {
            self.ajouter_au_multistream(ctx, login.to_owned());
        }
        r.right() - l
    }
}

/// Aucun bouton plein sous la vidéo.
const ROLE: Role = Role::Discret;

fn texte_du_favori(favori: bool) -> &'static str {
    if favori {
        tr("Favori")
    } else {
        tr("Ajouter aux favoris")
    }
}

/// Le titre du live, et dessous la chaîne puis son jeu, centrés ensemble sur `gauche.y`. Ce qui est coupé se lit entier en infobulle.
/// `l`, `l_nom` : place de chaque ligne.
fn chaine_et_titre(ui: &Ui, gauche: egui::Pos2, [l, l_nom]: [f32; 2], login: &str, infos: &Infos) {
    let p = ui.painter();
    let pal = style::palette();
    let demi = Texte::Corps.interligne() / 2.0;
    let seule = infos.titre.as_ref().is_some_and(String::is_empty);
    let y_nom = if seule { 0.0 } else { demi };
    match &infos.titre {
        None => barre_grise(p, gauche - vec2(0.0, demi), l / 2.0),
        Some(t) if t.is_empty() => {}
        Some(t) => {
            let g = gauche - vec2(0.0, demi);
            let (place, coupe) = c::ligne(p, g, t, Texte::Corps, pal.texte, l);
            let rep = ui.interact(place, ui.scope_id().with("titre"), Sense::hover());
            rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Heading, true, t));
            if coupe {
                c::aide(rep, t);
            }
        }
    }
    let g = gauche + vec2(0.0, y_nom);
    let marque = infos.rediffusion.then(|| tr("Rediffusion"));
    let (fin, coupe) = c::nom_marque_et_jeu(p, g, [login, &infos.second], marque, l_nom);
    let place = Rect::from_min_max(g - vec2(0.0, demi), pos2(fin, g.y + demi));
    let rep = ui.interact(place, ui.scope_id().with("chaine"), Sense::hover());
    let dit = [login, marque.unwrap_or_default(), &infos.second];
    let dit = dit.into_iter().filter(|t| !t.is_empty());
    let dit = &dit.collect::<Vec<_>>().join(" ");
    rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, dit));
    if coupe {
        c::aide(rep, dit);
    }
}

/// Spectateurs, et la durée dessous, chacun après son signe ; la date d'une rediffusion est seule. Centrés sur `gauche.y`.
fn chiffres_en_colonne(ui: &Ui, gauche: egui::Pos2, infos: &Infos, court: bool) {
    let demi = Texte::Corps.interligne() / 2.0;
    let l = infos.largeur(ui, court);
    if infos.titre.is_none() {
        barre_grise(ui.painter(), gauche - vec2(0.0, demi), l);
        barre_grise(ui.painter(), gauche + vec2(0.0, demi), l / 2.0);
        return;
    }
    let y = if infos.duree.is_some() { demi } else { 0.0 };
    infos.spectateurs(ui, gauche - vec2(0.0, y), court);
    if let Some([duree, _]) = &infos.duree {
        chiffre(ui, gauche + vec2(0.0, y), Some(Signe::Horloge), duree);
    }
    let place = Rect::from_center_size(gauche + vec2(l / 2.0, 0.0), vec2(l, 2.0 * (y + demi)));
    infos.aide(ui, place);
}

/// Les mêmes sur une ligne ; la durée seulement si elle tient, sinon dans l'infobulle.
fn chiffres_en_ligne(ui: &Ui, gauche: egui::Pos2, l: f32, infos: &Infos) {
    if infos.titre.is_none() {
        return barre_grise(ui.painter(), gauche, l / 2.0);
    }
    let mut fin = infos.spectateurs(ui, gauche, true);
    if let Some([duree, _]) = &infos.duree {
        let x = fin + style::E16;
        if x + largeur_chiffre(ui, true, duree) <= gauche.x + l {
            fin = chiffre(ui, pos2(x, gauche.y), Some(Signe::Horloge), duree);
        }
    }
    let taille = vec2(fin - gauche.x, Texte::Corps.interligne());
    infos.aide(
        ui,
        Rect::from_min_size(gauche - vec2(0.0, taille.y / 2.0), taille),
    );
}

#[derive(Clone, Copy)]
enum Signe {
    Point,
    Horloge,
}

/// Les chiffres pas encore arrivés.
const ATTENTE: f32 = 96.0;
/// Du signe au texte.
const APRES_LE_SIGNE: f32 = style::ICONE_PETITE + style::E8;

fn largeur_chiffre(ui: &Ui, signe: bool, t: &str) -> f32 {
    let signe = if signe { APRES_LE_SIGNE } else { 0.0 };
    signe + c::largeur_texte(ui, t, Texte::Second).ceil()
}

/// Une information en gris après son signe. Rend sa fin.
fn chiffre(ui: &Ui, gauche: egui::Pos2, signe: Option<Signe>, t: &str) -> f32 {
    let p = ui.painter();
    let gris = style::palette().discret;
    let milieu = gauche + vec2(style::ICONE_PETITE / 2.0, 0.0);
    match signe {
        Some(Signe::Point) => c::point_live(p, milieu),
        Some(Signe::Horloge) => {
            let zone = Rect::from_center_size(milieu, Vec2::splat(style::ICONE_PETITE));
            icones::dessiner(p, zone, Icone::Horloge, gris);
        }
        None => {}
    }
    let fin = gauche.x + largeur_chiffre(ui, signe.is_some(), t);
    let g = gauche + vec2(signe.map_or(0.0, |_| APRES_LE_SIGNE), 0.0);
    c::ligne(p, g, t, Texte::Second, gris, fin - g.x + style::TRAIT);
    fin
}

impl Infos {
    /// Largeur des chiffres en colonne.
    fn largeur(&self, ui: &Ui, court: bool) -> f32 {
        if self.titre.is_none() {
            return ATTENTE;
        }
        let vus = self.largeur_des_vus(ui, court);
        let duree = self.duree.as_ref();
        vus.max(duree.map_or(0.0, |[d, _]| largeur_chiffre(ui, true, d)))
    }

    /// Largeur des spectateurs, ou de la date.
    fn largeur_des_vus(&self, ui: &Ui, court: bool) -> f32 {
        if self.titre.is_none() {
            return ATTENTE;
        }
        largeur_chiffre(ui, self.live, &self.droite[usize::from(court)])
    }

    /// Place comptée pour choisir la disposition : un spectateur de plus, ou le live qui arrive, ne la change pas.
    fn largeur_reservee(&self, ui: &Ui, court: bool) -> f32 {
        const BEAUCOUP: u64 = 99_999;
        let l = self.largeur(ui, court);
        if self.live && !court {
            l.max(largeur_chiffre(ui, true, &c::spectateurs(BEAUCOUP)))
        } else {
            l
        }
    }

    fn spectateurs(&self, ui: &Ui, gauche: egui::Pos2, court: bool) -> f32 {
        let point = self.live.then_some(Signe::Point);
        chiffre(ui, gauche, point, &self.droite[usize::from(court)])
    }

    /// Infobulle et lecteur d'écran : le nombre entier et « En direct depuis 3 h 20 min ».
    fn aide(&self, ui: &Ui, place: Rect) {
        let rep = ui.interact(place, ui.scope_id().with("spectateurs"), Sense::hover());
        let phrase = self.duree.as_ref().map_or("", |[_, phrase]| phrase);
        let nom = format!("{} {phrase}", self.droite[0]);
        let nom = nom.trim_end();
        rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, nom));
        if self.live {
            c::aide(rep, format!("{}\n{phrase}", self.droite[0]).trim_end());
        }
    }
}

/// Texte pas encore arrivé.
fn barre_grise(p: &egui::Painter, gauche: egui::Pos2, l: f32) {
    let r = Rect::from_min_size(gauche - vec2(0.0, style::E4), vec2(l, style::E8));
    p.rect_filled(r, style::R_PILULE, style::palette().puce);
}
