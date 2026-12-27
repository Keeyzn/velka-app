//! Planning : le prochain live en grand, puis les lives de la semaine jour par jour. Le nom du jour reste en haut tant que ses lives
//! défilent ; les filtres de la ligne du haut y mènent.
use super::barre::Demande;
use super::composants::{self as c, Role};
use super::icones::Icone;
use super::style::{self, Texte};
use super::titre;
use crate::app::logique::planning::{par_jour, prochain, Jour};
use crate::app::logique::vod::chaines_vod;
use crate::app::*;
use crate::i18n::tr;
use crate::twitch::Prevu;
use eframe::egui::{self, pos2, vec2, CornerRadius, Rect, Sense, Ui, Vec2};

/// Ligne du haut, fixe : le titre et les jours.
pub(super) const H_TETE: f32 = 64.0;
/// Le prochain live, sur une page large puis sur une page plus étroite que `ETROITE` : le panneau, la photo, la marge autour d'elle.
const ETROITE: f32 = 700.0;
const H_PANNEAU: [f32; 2] = [212.0, 164.0];
const PHOTO: [f32; 2] = [120.0, 72.0];
const MARGE_PHOTO: [f32; 2] = [32.0, 20.0];
const ECART_PHOTO: [f32; 2] = [28.0, 16.0];
/// Panneau trop étroit pour le texte de la cloche à côté du titre : elle reste seule.
const CLOCHE_SEULE: f32 = 800.0;
const H_JOUR: f32 = style::H_LIGNE;
const H_LIVE: f32 = style::H_LIGNE_HAUTE;
const L_HEURE: f32 = 44.0;
/// Trait clair autour du prochain live survolé.
const CONTOUR: f32 = 0.35;
/// Lignes grises en attendant.
const EN_ATTENTE: usize = 5;
const L_JOUR_ATTENTE: f32 = 150.0;
const L_TEXTE_ATTENTE: f32 = 320.0;

struct Mesures {
    hauteur: f32,
    photo: f32,
    marge: f32,
    ecart: f32,
    titre: Texte,
}

impl Mesures {
    fn pour(page: f32) -> Self {
        let i = usize::from(page < ETROITE);
        Self {
            hauteur: H_PANNEAU[i],
            photo: PHOTO[i],
            marge: MARGE_PHOTO[i],
            ecart: ECART_PHOTO[i],
            titre: [Texte::Vedette, Texte::Section][i],
        }
    }
}

#[derive(Default)]
struct Choix {
    menu: Demande,
    ouvrir: Option<String>,
    /// La cloche du prochain live.
    cloche: Option<String>,
    reessayer: bool,
    connexion: bool,
}

/// Jour demandé par un filtre : choisi pendant que la page y va. Ensuite, comme toujours, c'est le jour en haut de la page.
#[derive(Clone, Copy)]
struct Vise {
    ecart: i64,
    /// Distance qui restait à parcourir. Infinie : à lancer.
    reste: f32,
    depuis: f64,
}
/// Au-delà, la page n'y va plus.
const TRAJET: f64 = 1.0;

/// Places des jours dans la page qui défile : (haut, bas) de chacun.
fn places(jours: &[Jour], panneau: f32) -> Vec<(f32, f32)> {
    let mut y = style::E8 + panneau + style::E20;
    jours
        .iter()
        .map(|j| {
            let haut = y;
            let bas = haut + H_JOUR + j.lives.len() as f32 * H_LIVE;
            y = bas + style::E20;
            (haut, bas)
        })
        .collect()
}

/// Le jour en haut de la page, une fois défilée de `defile` : le premier qu'on voit encore.
fn jour_en_haut(places: &[(f32, f32)], defile: f32) -> usize {
    let passes = places.iter().filter(|p| p.1 <= defile + 1.0).count();
    passes.min(places.len().saturating_sub(1))
}

/// Ce qu'on peut faire sur une page qui attend des chaînes.
pub(super) enum SansChaine {
    Connexion,
    Rechercher,
}

impl VelkaApp {
    /// Planning et VOD sans aucune chaîne : se connecter, ou en chercher une.
    pub(super) fn sans_chaine_ui(&self, ui: &mut Ui, phrase: &str) -> Option<SansChaine> {
        let connexion = (Some(Icone::Connexion), tr("Se connecter"));
        let rechercher = (Some(Icone::Recherche), tr("Rechercher une chaîne"));
        let actions = [connexion, rechercher];
        let actions = &actions[usize::from(self.connected())..];
        let place = ui.max_rect().shrink2(vec2(style::MARGE, 0.0));
        let mut choisie = None;
        super::dans(ui, place, |ui| {
            let reserve = self.reserve_du_mini(ui.ctx());
            choisie = c::message_a_choix(ui, phrase, "", actions, reserve);
        });
        choisie.map(|i| {
            if i + 1 == actions.len() {
                SansChaine::Rechercher
            } else {
                SansChaine::Connexion
            }
        })
    }

    pub(super) fn planning_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let chaines = chaines_vod(&self.settings.favorites, &self.followed);
        self.demander_planning(ctx, &chaines, false);
        let mut choix = Choix::default();
        let page = ui.max_rect();
        let (tete, zone) = page.split_top_bottom_at_y(page.top() + H_TETE);
        let maintenant = u64::from(commun::now_secs());
        // Pris le temps du dessin, plutôt que copié à chaque image.
        let recu = self.planning.take();
        let liste: &[Prevu] = match &recu {
            Some(Some(l)) => l,
            _ => &[],
        };
        let jours = par_jour(liste, maintenant, crate::procs::decalage_utc);
        let suivies_en_route = self.connected()
            && matches!(
                self.follows_state,
                FollowsState::Idle | FollowsState::Loading
            );
        let attente = if chaines.is_empty() {
            suivies_en_route
        } else {
            recu.is_none()
        };
        let mut filtres = None;
        super::dans(ui, zone, |ui| {
            if attente {
                page_en_attente(ui);
            } else if chaines.is_empty() {
                let t = tr("Ajoutez des favoris ou connectez votre compte Twitch pour voir le planning de vos chaînes.");
                match self.sans_chaine_ui(ui, t) {
                    Some(SansChaine::Connexion) => choix.connexion = true,
                    Some(SansChaine::Rechercher) => super::recherche::ouvrir(ctx, false),
                    None => {}
                }
            } else if matches!(recu, Some(None)) {
                self.message_du_planning(
                    ui,
                    tr("Impossible de charger le planning."),
                    Some((Some(Icone::Actualiser), tr("Réessayer"))),
                    &mut choix.reessayer,
                );
            } else if jours.is_empty() {
                let t = tr("Aucun live prévu cette semaine par vos chaînes.");
                self.message_du_planning(ui, t, None, &mut false);
            } else {
                filtres = Some(self.semaine_ui(ui, ctx, liste, &jours, maintenant, &mut choix));
                // Le compte à rebours, et les lives qui commencent.
                let avant_la_minute = 60 - maintenant % 60;
                ctx.request_repaint_after(Duration::from_secs(avant_la_minute));
            }
        });
        tete_ui(ui, tete, &jours, filtres);
        self.planning = recu;
        if choix.reessayer {
            self.demander_planning(ctx, &chaines, true);
        }
        if choix.connexion {
            self.start_login(ctx);
        }
        if let Some(l) = choix.cloche {
            self.basculer_notification(&l);
        }
        self.appliquer_demande(ctx, choix.menu);
        if let Some(l) = choix.ouvrir {
            self.ouvrir_live_prevu(ctx, l);
        }
    }

    fn message_du_planning(
        &self,
        ui: &mut Ui,
        phrase: &str,
        action: Option<(Option<Icone>, &str)>,
        clic: &mut bool,
    ) {
        let place = ui.max_rect().shrink2(vec2(style::MARGE, 0.0));
        super::dans(ui, place, |ui| {
            *clic = c::message(ui, phrase, "", action, self.reserve_du_mini(ui.ctx()));
        });
    }

    /// La page qui défile. Rend le rang du jour choisi.
    fn semaine_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        liste: &[Prevu],
        jours: &[Jour],
        maintenant: u64,
        choix: &mut Choix,
    ) -> usize {
        let vue = ui.max_rect();
        let m = &Mesures::pour(vue.width());
        let places = places(jours, m.hauteur);
        let mut fin = places.last().map_or(0.0, |p| p.1) + style::MARGE + self.reserve_du_mini(ctx);
        if let [_, .., dernier] = places.as_slice() {
            // Assez de place dessous pour que le dernier jour monte en haut, lui aussi.
            fin = fin.max(dernier.0 + vue.height());
        }
        let course = (fin - vue.height()).max(0.0);
        // Le premier jour montre aussi le prochain live.
        let but = |i: usize| {
            let haut = if i == 0 { 0.0 } else { places[i].0 };
            haut.min(course)
        };
        let cle = id_vise();
        let mut vise = ui.data(|d| d.get_temp::<Vise>(cle));
        let rang = |v: Vise| jours.iter().position(|j| j.ecart == v.ecart);
        let sortie = egui::ScrollArea::vertical()
            .id_salt("planning")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let (tout, _) = ui.allocate_exact_size(vec2(vue.width(), fin), Sense::hover());
                let depart = vise.filter(|v| v.reste.is_infinite()).and_then(rang);
                if let Some(i) = depart {
                    let haut = tout.min + vec2(0.0, but(i));
                    let mouvement = ui.style().scroll_animation;
                    let place = Rect::from_min_size(haut, vue.size());
                    ui.scroll_to_rect_animation(place, Some(egui::Align::TOP), mouvement);
                }
                let dedans = tout.shrink2(vec2(style::MARGE, 0.0));
                let panneau = Rect::from_min_size(
                    dedans.min + vec2(0.0, style::E8),
                    vec2(dedans.width(), m.hauteur),
                );
                let (heure, i) = &jours[0].lives[0];
                let quand = if jours[0].ecart == 0 {
                    heure.clone()
                } else {
                    format!("{} {heure}", jours[0].court)
                };
                if panneau.bottom() > vue.top() {
                    self.prochain_ui(ui, panneau, m, &liste[*i], &quand, maintenant, choix);
                }
                for (jour, (haut, _)) in jours.iter().zip(&places) {
                    let debut = tout.top() + haut + H_JOUR;
                    for (n, (heure, i)) in jour.lives.iter().enumerate() {
                        let r = Rect::from_min_size(
                            pos2(dedans.left(), debut + n as f32 * H_LIVE),
                            vec2(dedans.width(), H_LIVE),
                        );
                        // Un peu au-delà de la vue : au clavier, le focus y va.
                        if r.expand(2.0 * H_LIVE).intersects(vue) {
                            self.live_prevu_ui(ui, r, *i, &liste[*i], heure, choix);
                        }
                    }
                }
                // Au repos, le panneau est entier : la place est arrondie au pixel, d'où la marge.
                if tout.top() < vue.top() - style::TRAIT {
                    let fond = style::palette().fond;
                    c::fondre_les_bords(ui.painter(), vue, [true, false], fond);
                }
                for (jour, (haut, bas)) in jours.iter().zip(&places) {
                    let a_sa_place = tout.top() + haut;
                    let y = a_sa_place.max(vue.top()).min(tout.top() + bas - H_JOUR);
                    let r = Rect::from_min_size(pos2(vue.left(), y), vec2(vue.width(), H_JOUR));
                    if r.intersects(vue) {
                        jour_ui(ui, r, jour, y > a_sa_place);
                    }
                }
            });
        let defile = sortie.state.clamped_offset().y;
        // Le jour demandé reste choisi tant que la page s'en approche. La molette reprend la main.
        if let Some(v) = &mut vise {
            let (molette, t) = ctx.input(|i| {
                let molette = |e: &egui::Event| matches!(e, egui::Event::MouseWheel { .. });
                (i.events.iter().any(molette), i.time)
            });
            let en_route = !molette && t - v.depuis < TRAJET;
            let reste = rang(*v).map(|i| (but(i) - defile).abs());
            match reste.filter(|r| en_route && *r > 1.0 && *r <= v.reste + 1.0) {
                Some(r) => v.reste = r,
                None => vise = None,
            }
        }
        ui.data_mut(|d| match vise {
            Some(v) => {
                d.insert_temp(cle, v);
            }
            None => {
                d.remove::<Vise>(cle);
            }
        });
        vise.and_then(rang)
            .unwrap_or_else(|| jour_en_haut(&places, defile))
    }

    /// Le prochain live, sur les couleurs de la photo de sa chaîne.
    #[allow(clippy::too_many_arguments)]
    fn prochain_ui(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        m: &Mesures,
        prevu: &Prevu,
        quand: &str,
        maintenant: u64,
        choix: &mut Choix,
    ) {
        let login = prevu.login.as_str();
        let id = ui.scope_id().with("prochain live");
        let rep = ui.interact(r, id, Sense::click_and_drag());
        let dessus = prochain(prevu.debut, maintenant);
        let titre = if prevu.titre.is_empty() {
            login
        } else {
            &prevu.titre
        };
        let nom = format!("{dessus}, {titre}, {login}, {}, {quand}", prevu.categorie);
        rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &nom));
        self.menu_chaine(&rep, login, &mut choix.menu);
        if rep.clicked() {
            choix.ouvrir = Some(login.to_owned());
        }
        suivre_au_clavier(ui, &rep, r);

        let p = ui.painter().clone();
        let coins = CornerRadius::same(style::R_LISTE);
        p.rect_filled(r, coins, style::FOND_IMAGE);
        let grande = self.avatars.grande(login);
        if let Some([_, couleurs]) = grande {
            c::image(&p, r, couleurs, coins, c::uv_couvrir(Vec2::splat(1.0), 0.0));
            p.rect_filled(r, coins, style::voile(style::VOILE_COULEURS));
        }
        // Les couleurs arrivent après la page : en fondu.
        let id = ui.scope_id().with(("couleurs", login));
        let k = style::ouvre(ui.ctx(), id, grande.is_some());
        if k < 1.0 {
            p.rect_filled(r, coins, style::FOND_IMAGE.gamma_multiply(1.0 - k));
        }
        let contour = style::BLANC.gamma_multiply(CONTOUR * c::survol(ui, &rep));
        let trait_ = egui::Stroke::new(style::TRAIT_FORT, contour);
        p.rect_stroke(r, coins, trait_, egui::StrokeKind::Inside);
        c::anneau(ui, &rep, r, style::R_LISTE, false);
        let photo = Rect::from_center_size(
            pos2(r.left() + m.marge + m.photo / 2.0, r.center().y),
            Vec2::splat(m.photo),
        );
        let petite = || self.avatars.get(login);
        let image = grande.map(|g| g[0]).or_else(petite);
        c::photo(&p, photo, image, login);

        let mut droite = r.right() - m.marge;
        let place = Rect::from_min_max(pos2(photo.right(), r.top()), pos2(droite, r.bottom()));
        let b = c::rangee(ui, place, true, |ui| {
            if cloche_ui(ui, self.previent(login), r.width() < CLOCHE_SEULE) {
                choix.cloche = Some(login.to_owned());
            }
        });
        droite = b.left() - style::E24;

        let x = photo.right() + m.ecart;
        let l = droite - x;
        let g = c::mise_en_page(&p, titre, m.titre, style::BLANC, l, 2);
        let coupe = g.elided;
        let (h1, h2) = (Texte::Fort.interligne(), Texte::Corps.interligne());
        let h = h1 + g.size().y + h2 + 2.0 * style::E8;
        let mut y = r.center().y - h / 2.0;
        let ici = pos2(x, y + h1 / 2.0);
        c::ligne(&p, ici, &dessus, Texte::Fort, style::BLANC, l);
        y += h1 + style::E8;
        let h_titre = g.size().y;
        p.galley(pos2(x, y), g, style::BLANC);
        y += h_titre + style::E8 + h2 / 2.0;
        // L'heure est toujours entière : le nom et le jeu se coupent avant elle.
        let encre = style::BLANC_DISCRET;
        let l_quand = c::largeur_texte(ui, quand, Texte::Corps) + style::E16;
        let chaine = if prevu.titre.is_empty() { "" } else { login };
        let infos = [chaine, prevu.categorie.as_str()];
        let garder = c::Garder::Premiere;
        let place = l - l_quand;
        let bas = c::cote_a_cote(&p, pos2(x, y), infos, Texte::Corps, encre, place, garder);
        let vide = infos.iter().all(|t| t.is_empty());
        let x = if vide { x } else { bas + style::E16 };
        c::ligne(&p, pos2(x, y), quand, Texte::Corps, encre, l_quand);
        if coupe {
            c::aide(rep, titre);
        }
    }

    /// Une ligne : l'heure, la photo, le titre, puis la chaîne et le jeu.
    fn live_prevu_ui(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        rang: usize,
        prevu: &Prevu,
        heure: &str,
        choix: &mut Choix,
    ) {
        let login = prevu.login.as_str();
        // Le fond du survol dépasse du texte, sans toucher celui de la ligne voisine.
        let place = r.expand2(vec2(style::E12, -style::ENTRE_LIGNES / 2.0));
        let id = ui.scope_id().with(("live prévu", rang));
        let rep = ui.interact(place, id, Sense::click_and_drag());
        let nom = format!("{heure}, {}, {login}, {}", prevu.titre, prevu.categorie);
        rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &nom));
        self.menu_chaine(&rep, login, &mut choix.menu);
        if rep.clicked() {
            choix.ouvrir = Some(login.to_owned());
        }
        suivre_au_clavier(ui, &rep, r);
        c::fond_ligne(ui, &rep, place, c::Ligne::Repos);
        let p = ui.painter();
        let y = r.center().y;
        let encre = Texte::Fort.couleur();
        c::ligne(p, pos2(r.left(), y), heure, Texte::Fort, encre, L_HEURE);
        let photo = Rect::from_center_size(
            pos2(
                r.left() + L_HEURE + style::E16 + style::PHOTO_CARTE / 2.0,
                y,
            ),
            Vec2::splat(style::PHOTO_CARTE),
        );
        c::photo(p, photo, self.avatars.get(login), login);
        let g = pos2(photo.right() + style::E12, y);
        let (haut, bas) = if prevu.titre.is_empty() {
            (login, [prevu.categorie.as_str(), ""])
        } else {
            (prevu.titre.as_str(), [login, prevu.categorie.as_str()])
        };
        let l = r.right() - style::H_BOUTON - style::E16 - g.x;
        // Ni titre ni jeu : le nom seul, au milieu de la ligne.
        let coupe = if bas == ["", ""] {
            let (_, coupe) = c::ligne(p, g, haut, Texte::Fort, encre, l);
            coupe
        } else {
            c::deux_lignes(p, g, haut, bas, l)
        };
        if coupe {
            c::aide(rep, haut);
        }
        // La même cloche que sur le panneau, au bout de la ligne.
        let bout = Rect::from_min_max(pos2(r.right() - style::H_BOUTON, r.top()), r.max);
        c::rangee(ui, bout, true, |ui| {
            let on = self.previent(login);
            let nom = nom_de_la_cloche(on);
            if c::bouton_rond(ui, Role::Nu, Icone::Cloche, on, nom).clicked() {
                choix.cloche = Some(login.to_owned());
            }
        });
    }
}

fn nom_de_la_cloche(on: bool) -> &'static str {
    if on {
        tr("Notification activée")
    } else {
        tr("Me prévenir quand elle passe en direct")
    }
}

/// Atteint au clavier, il revient dans la vue, sous le nom du jour collé en haut.
fn suivre_au_clavier(ui: &Ui, rep: &egui::Response, r: Rect) {
    if rep.gained_focus() && c::au_clavier(ui.ctx()) {
        let mut avec_le_jour = r;
        avec_le_jour.min.y -= H_JOUR;
        ui.scroll_to_rect(avec_le_jour, None);
    }
}

fn id_vise() -> egui::Id {
    egui::Id::unique("jour visé du planning")
}

/// Le titre de la page, et un filtre par jour. `choisi` : rang du jour choisi ; aucun filtre sans lui.
fn tete_ui(ui: &mut Ui, r: Rect, jours: &[Jour], choisi: Option<usize>) {
    let mut ligne = r;
    ligne.min.y += style::E8;
    ligne.min.x += style::MARGE;
    let mut clic = None;
    c::rangee(ui, ligne, false, |ui| {
        c::titre_de_partie(ui, tr("Planning"), "");
        let Some(choisi) = choisi else {
            return;
        };
        ui.add_space(style::E12);
        let noms: Vec<(&str, bool)> = jours
            .iter()
            .enumerate()
            .map(|(i, j)| (j.court.as_str(), i == choisi))
            .collect();
        let droite = titre::largeur_des_boutons().max(style::MARGE - style::E16) + style::E16;
        clic = c::filtres(ui, &noms, droite);
    });
    if let Some(j) = clic.and_then(|i| jours.get(i)) {
        let vise = Vise {
            ecart: j.ecart,
            reste: f32::INFINITY,
            depuis: ui.input(|i| i.time),
        };
        ui.data_mut(|d| d.insert_temp(id_vise(), vise));
        ui.ctx().request_repaint();
    }
}

/// Nom et date du jour, nombre de lives à droite. `colle` : ses lives passent dessous, il a la couleur de la page.
fn jour_ui(ui: &mut Ui, r: Rect, jour: &Jour, colle: bool) {
    if colle {
        let fond = style::palette().fond;
        ui.painter().rect_filled(r, 0.0, fond);
        let mut dessous = r.translate(vec2(0.0, r.height()));
        dessous.set_height(style::E16);
        c::fondre_les_bords(ui.painter(), dessous, [true, false], fond);
        // Les lives cachés dessous ne se cliquent plus.
        let id = ui.scope_id().with(("jour", jour.ecart));
        ui.interact(r, id, Sense::CLICK | Sense::DRAG);
    }
    let n = jour.lives.len();
    let modele = if n > 1 {
        tr("{n} lives")
    } else {
        tr("{n} live")
    };
    let nombre = modele.replace("{n}", &n.to_string());
    let dedans = r.shrink2(vec2(style::MARGE, 0.0));
    let l_nombre = c::largeur_texte(ui, &nombre, Texte::Second);
    let p = ui.painter();
    let y = r.center().y;
    let droite = dedans.right() - l_nombre;
    let gris = Texte::Second.couleur();
    let place = droite - style::E16 - dedans.left();
    let encre = Texte::Section.couleur();
    let (nom, _) = c::ligne(
        p,
        dedans.left_center(),
        jour.nom,
        Texte::Section,
        encre,
        place,
    );
    // Posés sur la même ligne d'écriture que le nom, plus grand.
    let bas = y + (Texte::Section.police().size - Texte::Second.police().size) / 3.0;
    let x = nom.right() + style::E12;
    c::ligne(
        p,
        pos2(x, bas),
        &jour.date,
        Texte::Second,
        gris,
        droite - style::E16 - x,
    );
    c::ligne(
        p,
        pos2(droite, bas),
        &nombre,
        Texte::Second,
        gris,
        l_nombre + style::TRAIT,
    );
    let rep = ui.interact(
        dedans,
        ui.scope_id().with(("titre", jour.ecart)),
        Sense::hover(),
    );
    let dit = format!("{}, {}, {nombre}", jour.nom, jour.date);
    rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Heading, true, &dit));
}

/// La cloche de la chaîne : son texte et son fond disent si elle est active. Elle garde sa largeur en changeant.
fn cloche_ui(ui: &mut Ui, on: bool, seule: bool) -> bool {
    let (oui, non) = (tr("Notification activée"), tr("Me prévenir"));
    let l = [oui, non]
        .map(|t| c::largeur_bouton(ui, Role::Image, true, t))
        .into_iter()
        .fold(0.0, f32::max);
    let (role, t) = if on {
        (Role::Image, oui)
    } else {
        (Role::PrincipalImage, non)
    };
    if seule {
        return c::bouton_rond(ui, role, Icone::Cloche, on, nom_de_la_cloche(on)).clicked();
    }
    let dit = tr("Me prévenir quand elle passe en direct");
    let b = c::bouton_de(ui, role, Some(Icone::Cloche), on, t, Some(l));
    c::aide(b, dit).clicked()
}

/// Le panneau, un jour et ses lives, en gris, aux mêmes places.
fn page_en_attente(ui: &mut Ui) {
    let vue = ui.max_rect();
    let h = Mesures::pour(vue.width()).hauteur;
    let r = vue.shrink2(vec2(style::MARGE, 0.0));
    let panneau = Rect::from_min_size(r.min + vec2(0.0, style::E8), vec2(r.width(), h));
    let jour = panneau.bottom() + style::E20;
    let a = c::page_en_route(ui.ctx(), "planning", c::Rythme::PAGE);
    c::formes(ui.painter(), r, &a, style::palette().puce, |p, gris| {
        p.rect_filled(panneau, CornerRadius::same(style::R_LISTE), gris);
        let barre = |x: f32, y: f32, l: f32, h: f32| {
            let r = Rect::from_min_size(pos2(x, y - h / 2.0), vec2(l, h));
            p.rect_filled(r, style::R_PILULE, gris);
        };
        barre(r.left(), jour + H_JOUR / 2.0, L_JOUR_ATTENTE, style::E12);
        for i in 0..EN_ATTENTE {
            let y = jour + H_JOUR + (i as f32 + 0.5) * H_LIVE;
            barre(r.left(), y, L_HEURE, style::E8);
            let x = r.left() + L_HEURE + style::E16;
            let rayon = style::PHOTO_CARTE / 2.0;
            p.circle_filled(pos2(x + rayon, y), rayon, gris);
            let g = pos2(x + style::PHOTO_CARTE + style::E12, y);
            c::deux_lignes_attente(p, g, L_TEXTE_ATTENTE.min(r.right() - g.x), gris);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour(ecart: i64, n: usize) -> Jour {
        Jour {
            ecart,
            nom: "",
            date: String::new(),
            court: String::new(),
            lives: vec![(String::new(), 0); n],
        }
    }

    #[test]
    fn le_jour_en_haut_suit_le_defilement() {
        let p = places(&[jour(0, 3), jour(1, 4), jour(3, 1)], H_PANNEAU[0]);
        assert_eq!(p[0].0, 240.0);
        assert_eq!(p[0].1, 240.0 + 44.0 + 180.0);
        assert_eq!(p[1].0, p[0].1 + 20.0);
        assert_eq!(jour_en_haut(&p, 0.0), 0);
        assert_eq!(jour_en_haut(&p, p[0].1 - 2.0), 0);
        assert_eq!(jour_en_haut(&p, p[1].0), 1);
        assert_eq!(jour_en_haut(&p, 5_000.0), 2);
    }
}
