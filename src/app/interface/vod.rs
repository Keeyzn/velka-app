//! VOD : les anciens lives et les clips d'une chaîne, en liste. La chaîne se choisit en haut à gauche, parmi les siennes ou n'importe
//! laquelle ; une vidéo commencée montre où on en est.
use super::composants::{self as c, Role};
use super::icones::{self, Icone};
use super::multi::vient_de_s_ouvrir;
use super::planning::SansChaine;
use super::style::{self, Texte};
use super::titre;
use crate::app::logique::vod::{
    chaines_vod, date_vod, de_la_semaine, filtrer_chaines, format_position, RECHERCHE_PAUSE,
};
use crate::app::*;
use crate::i18n::tr;
use crate::twitch::Vod;
use eframe::egui::{self, pos2, vec2, Align2, CornerRadius, Rect, Response, Sense, Ui, Vec2};

/// Ligne du haut, fixe, tout à gauche : la chaîne, vidéos ou clips, la période des clips. La période passe dessous quand la place
/// manque.
pub(super) const H_TETE: f32 = 72.0;
const H_PERIODE: f32 = style::H_LIGNE;
/// Bouton de la chaîne, sa photo, et son menu.
const H_CHAINE: f32 = style::H_LIGNE;
const PHOTO: f32 = 32.0;
const LARGEUR_MENU: f32 = 280.0;
const CHAINES_VISIBLES: f32 = 9.5;
/// Une ligne prend toute la page ; dès qu'il y a la place de deux de cette largeur, elles sont côte à côte.
const COLONNE_MIN: f32 = 800.0;
/// Page plus étroite : images plus petites, sans bouton.
const ETROITE: f32 = 700.0;
const IMAGE: [f32; 2] = [224.0, 168.0];
const BOUTON: f32 = 128.0;
const ENTRE_COLONNES: f32 = 2.0 * style::E24;
const H_GROUPE: f32 = style::H_LIGNE;
/// Lignes grises en attendant.
const EN_ATTENTE: usize = 6;
const L_GROUPE_ATTENTE: f32 = 130.0;
const L_TEXTE_ATTENTE: f32 = 320.0;
/// Clips d'une autre période, en attendant les nouveaux.
const PERIMES: f32 = 0.4;
/// Image d'une vidéo réservée aux abonnés.
const FERMEE: f32 = 0.5;

#[derive(Default)]
struct Choix {
    ouvrir: Option<Vod>,
    chaine: Option<String>,
    reessayer: bool,
    retour: bool,
    /// Ouvrir le menu des chaînes.
    chercher: bool,
    menu: Option<egui::Id>,
}

/// Ce qui défile, à sa hauteur.
enum Element<'a> {
    Groupe(&'static str),
    Video(&'a Vod),
}

/// Mesures d'une ligne, selon la largeur de la page.
#[derive(Clone, Copy)]
struct Mesures {
    image: Vec2,
    etroite: bool,
}

impl Mesures {
    fn pour(page: f32) -> Self {
        let etroite = page < ETROITE;
        let l = IMAGE[usize::from(etroite)];
        Self {
            image: vec2(l, (l / c::SEIZE_NEUVIEMES).round()),
            etroite,
        }
    }

    fn ligne(&self) -> f32 {
        self.image.y + 2.0 * style::E8
    }
}

/// Où on en est dans une vidéo commencée : (part vue, « Il reste 1 h 36 min »).
fn reste(position: u64, duree: u64) -> Option<(f32, String)> {
    (duree > 0).then(|| {
        let reste = duree.saturating_sub(position).max(60);
        let t = tr("Il reste {durée}").replace("{durée}", &twitch::format_duration(reste));
        (position as f32 / duree as f32, t)
    })
}

impl VelkaApp {
    pub(super) fn vod_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let toutes = chaines_vod(&self.settings.favorites, &self.followed);
        if self.vod_chaine.is_none() {
            self.vod_chaine = toutes.first().cloned();
        }
        let page = ui.max_rect();
        let mut choix = Choix::default();
        let bas = self.tete_des_vod(ui, ctx, page, &toutes, &mut choix);
        let zone = Rect::from_min_max(pos2(page.left(), bas), page.max);
        match self.vod_chaine.clone() {
            Some(chaine) => {
                let clips = self.vod_clips;
                self.vods_a_jour(ctx, &chaine, clips);
                super::dans(ui, zone, |ui| self.liste_ui(ui, &chaine, &mut choix));
                if choix.reessayer {
                    self.vods.insert((chaine.clone(), clips), None);
                    self.demander_vods(ctx, &chaine, clips);
                }
                if let Some(v) = choix.ouvrir {
                    self.start_vod(ctx, chaine, v);
                }
            }
            None => {
                let en_route = self.connected()
                    && matches!(
                        self.follows_state,
                        FollowsState::Idle | FollowsState::Loading
                    );
                let mut action = None;
                super::dans(ui, zone, |ui| {
                    if en_route {
                        return liste_en_attente(ui);
                    }
                    let t = tr("Ajoutez des favoris ou connectez votre compte Twitch pour voir les rediffusions de vos chaînes.");
                    action = self.sans_chaine_ui(ui, t);
                });
                match action {
                    Some(SansChaine::Connexion) => self.start_login(ctx),
                    // Le menu des chaînes, en haut : ses vidéos s'ouvrent ici, pas son live.
                    Some(SansChaine::Rechercher) => choix.chercher = true,
                    None => {}
                }
            }
        }
        if let Some(l) = choix.chaine {
            self.choisir_chaine_vod(l);
        }
        if choix.retour {
            self.go_back(ctx);
        }
        if let Some(menu) = choix.menu.filter(|_| choix.chercher) {
            egui::Popup::open_id(ctx, menu);
        }
    }

    fn message_des_vod(
        &self,
        ui: &mut Ui,
        phrase: &str,
        action: Option<(Option<Icone>, &str)>,
    ) -> bool {
        let place = ui.max_rect().shrink2(vec2(style::MARGE, 0.0));
        let mut clic = false;
        super::dans(ui, place, |ui| {
            clic = c::message(ui, phrase, "", action, self.reserve_du_mini(ui.ctx()));
        });
        clic
    }

    /// La ligne du haut. Rend sa fin.
    fn tete_des_vod(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        page: Rect,
        toutes: &[String],
        choix: &mut Choix,
    ) -> f32 {
        let genres = [tr("Vidéos"), tr("Clips")];
        let periodes = [tr("24 h"), tr("7 jours"), tr("30 jours"), tr("Tout")];
        let mut ligne = page;
        ligne.max.y = page.top() + H_TETE;
        ligne.min.y += style::E12;
        ligne.min.x += style::MARGE;
        ligne.max.x -= titre::largeur_des_boutons().max(style::MARGE - style::E16) + style::E16;
        // Venu d'une autre page : Retour d'abord, à gauche.
        if self.vod_visite.is_some() {
            let r = Rect::from_min_max(ligne.min, pos2(ligne.min.x + style::H_BOUTON, ligne.max.y));
            c::rangee(ui, r, false, |ui| {
                let nom = tr("Retour");
                choix.retour =
                    c::bouton_rond(ui, Role::Discret, Icone::Retour, false, nom).clicked();
            });
            ligne.min.x = r.right() + style::E12;
        }
        let l_genres = c::largeur_segments(ui, &genres);
        let l_periodes = c::largeur_segments(ui, &periodes);
        // La période reste sur la ligne si le nom de la chaîne tient encore en entier.
        let nom = self.vod_chaine.clone();
        let l_nom = largeur_de_la_chaine(ui, nom.as_deref());
        let tient = l_nom + style::E12 + l_genres + style::E24 + l_periodes <= ligne.width();
        let connue = nom.is_some();
        let reserve = if connue { l_genres + style::E12 } else { 0.0 };
        let place = Rect::from_min_max(ligne.min, pos2(ligne.right() - reserve, ligne.max.y));
        let b = self.bouton_de_la_chaine(ui, place, nom.as_deref());
        choix.chaine = self.menu_des_chaines(ctx, &b, toutes);
        choix.menu = Some(egui::Popup::default_response_id(&b));
        let mut periode = None;
        let mut bas = ligne.bottom();
        // Vidéos ou clips, contre la chaîne ; la période des clips les suit.
        let x = b.rect.right() + style::E12;
        if connue {
            let r = Rect::from_min_max(pos2(x, ligne.top()), ligne.max);
            c::rangee(ui, r, false, |ui| {
                if let Some(i) = c::segments(ui, &genres, usize::from(self.vod_clips)) {
                    self.vod_clips = i == 1;
                }
            });
        }
        if connue && self.vod_clips {
            // Plus d'écart qu'avec la chaîne : les deux pilules choisies ne se lisent pas comme un seul groupe.
            let r = if tient {
                Rect::from_min_max(pos2(x + l_genres + style::E24, ligne.top()), ligne.max)
            } else {
                bas += H_PERIODE;
                Rect::from_min_max(pos2(ligne.left(), ligne.bottom()), pos2(ligne.right(), bas))
            };
            c::rangee(ui, r, false, |ui| {
                periode = c::segments(ui, &periodes, self.vod_periode);
            });
        }
        if let Some(p) = periode {
            self.changer_periode_clips(p);
        }
        bas
    }

    /// Photo, nom et flèche ; sans chaîne, une loupe et ce qu'on peut y faire.
    fn bouton_de_la_chaine(&mut self, ui: &mut Ui, place: Rect, nom: Option<&str>) -> Response {
        let l = largeur_de_la_chaine(ui, nom).min(place.width());
        let r = Rect::from_min_size(
            pos2(place.left(), place.center().y - H_CHAINE / 2.0),
            vec2(l, H_CHAINE),
        );
        let id = ui.scope_id().with("chaîne des vod");
        let rep = ui.interact(r, id, Sense::click_and_drag());
        let t = nom.unwrap_or(tr("Rechercher une chaîne"));
        rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, t));
        let encre = c::fond_bouton(ui, &rep, r, Role::Discret);
        let p = ui.painter();
        let rond = Rect::from_center_size(
            pos2(r.left() + style::E8 + PHOTO / 2.0, r.center().y),
            Vec2::splat(PHOTO),
        );
        let icone = Vec2::splat(style::ICONE);
        match nom {
            Some(n) => c::photo(p, rond, self.avatars.get(n), n),
            None => {
                let place = Rect::from_center_size(rond.center(), icone);
                icones::dessiner(p, place, Icone::Recherche, encre);
            }
        }
        let fleche = pos2(r.right() - style::E12 - style::ICONE / 2.0, r.center().y);
        let fleche = Rect::from_center_size(fleche, icone);
        icones::dessiner(p, fleche, Icone::ChevronBas, encre);
        let g = pos2(rond.right() + style::E10, r.center().y);
        let l = fleche.left() - style::E8 - g.x;
        let (_, coupe) = c::ligne(p, g, t, Texte::Section, encre, l);
        if coupe {
            c::aide(rep, t)
        } else {
            rep
        }
    }

    /// Le champ, puis les chaînes : flèches, Entrée et Échap. Un nom qui n'est pas dans la liste est proposé après une pause.
    fn menu_des_chaines(
        &mut self,
        ctx: &egui::Context,
        b: &Response,
        toutes: &[String],
    ) -> Option<String> {
        let mut choisie = None;
        // Du bouton au bas de la fenêtre, sans le champ ni les marges.
        let place =
            ctx.content_rect().bottom() - b.rect.bottom() - style::H_BOUTON - 2.0 * style::E24;
        let place = place.clamp(H_CHAINE, CHAINES_VISIBLES * H_CHAINE);
        c::menu_de(b, LARGEUR_MENU, true, egui::RectAlign::BOTTOM_START, |ui| {
            choisie = self.chaines_du_menu(ui, ctx, toutes, place);
            if choisie.is_some() {
                ui.close();
            }
        });
        choisie
    }

    fn chaines_du_menu(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        toutes: &[String],
        place: f32,
    ) -> Option<String> {
        let cle = egui::Id::unique("rang dans le menu des vod");
        let ouvre = vient_de_s_ouvrir(ctx, "chaînes des vod");
        if ouvre {
            self.vod_recherche.clear();
        }
        // La chaîne montrée est dans la liste, même si elle a été cherchée.
        let mut siennes = toutes.to_vec();
        if let Some(l) = &self.vod_chaine {
            if !siennes.contains(l) {
                siennes.insert(0, l.clone());
            }
        }
        let (pas, valider) = ctx.input_mut(|i| {
            let mut appui = |k| i.consume_key(egui::Modifiers::NONE, k);
            let pas = i32::from(appui(egui::Key::ArrowDown)) - i32::from(appui(egui::Key::ArrowUp));
            (pas, appui(egui::Key::Enter))
        });

        let largeur = ui.available_width();
        let (champ, _) = ui.allocate_exact_size(vec2(largeur, style::H_BOUTON), Sense::hover());
        let id = egui::Id::unique("recherche des vod");
        let nom = tr("Rechercher une chaîne");
        let rep = c::champ(ui, champ, id, &mut self.vod_recherche, nom);
        if ouvre {
            rep.request_focus();
        }
        if rep.changed() {
            self.vod_recherche_at = Instant::now();
        }
        let vide = self.vod_recherche.trim().is_empty();
        let attend = RECHERCHE_PAUSE.saturating_sub(self.vod_recherche_at.elapsed());
        // Entrée compte tout de suite, sans attendre la fin de la pause.
        let pause_finie = attend.is_zero() || valider;
        if !vide && !attend.is_zero() {
            ctx.request_repaint_after(attend);
        }
        let liste = filtrer_chaines(&siennes, &self.vod_recherche, pause_finie);

        let actuelle = |l: &String| Some(l) == self.vod_chaine.as_ref();
        let tapee = crate::login::normalize(&self.vod_recherche);
        let mut rang = ctx.data(|d| d.get_temp::<usize>(cle)).unwrap_or(0);
        if ouvre || (rep.changed() && vide) {
            rang = liste.iter().position(actuelle).unwrap_or(0);
        } else if rep.changed() {
            // Le nom exact, sinon la première.
            let exacte = |l: &String| Some(l) == tapee.as_ref();
            let pareille = siennes.iter().any(exacte);
            rang = liste
                .iter()
                .position(exacte)
                .filter(|_| pareille)
                .unwrap_or(0);
        }
        let dernier = liste.len().saturating_sub(1);
        rang = rang
            .min(dernier)
            .saturating_add_signed(pas as isize)
            .min(dernier);

        if liste.is_empty() {
            if pause_finie {
                phrase_du_menu(ui, None, tr("Aucune chaîne trouvée."));
            } else {
                phrase_du_menu(ui, Some(cle), tr("Recherche…"));
            }
            ctx.data_mut(|d| d.insert_temp(cle, rang));
            return None;
        }
        let souris = ctx.input(|i| i.pointer.delta() != Vec2::ZERO || i.pointer.any_pressed());
        let mut choisie = (valider).then(|| liste[rang].clone());
        let h = liste.len() as f32 * H_CHAINE;
        egui::ScrollArea::vertical()
            .id_salt("chaînes")
            .max_height(place)
            // Après une recherche à un résultat, le menu garderait sa petite taille.
            .min_scrolled_height(place.min(h))
            .show(ui, |ui| {
                let (tout, _) = ui.allocate_exact_size(vec2(largeur, h), Sense::hover());
                let place_de = |i: usize| {
                    let haut = tout.min + vec2(0.0, i as f32 * H_CHAINE);
                    Rect::from_min_size(haut, vec2(largeur, H_CHAINE))
                };
                if ouvre || pas != 0 {
                    ui.scroll_to_rect(place_de(rang), None);
                }
                for (i, l) in liste.iter().enumerate() {
                    let r = place_de(i);
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let photo = self.avatars.get(l);
                    let etat = [i == rang, actuelle(l)];
                    let rep = c::chaine_de_menu(ui, r, l, photo, etat);
                    if rep.hovered() && souris {
                        rang = i;
                    }
                    if rep.clicked() {
                        choisie = Some(l.clone());
                    }
                }
            });
        if liste.len() == 1 && !siennes.contains(&liste[0]) {
            phrase_du_menu(ui, None, tr("Entrée pour voir ses vidéos"));
        }
        ctx.data_mut(|d| d.insert_temp(cle, rang));
        choisie
    }

    /// Les vidéos ou les clips de `chaine`, ou pourquoi il n'y en a pas.
    fn liste_ui(&mut self, ui: &mut Ui, chaine: &str, choix: &mut Choix) {
        let clips = self.vod_clips;
        let cle = (chaine.to_owned(), clips);
        // Prise le temps du dessin, plutôt que copiée à chaque image.
        let recue = self.vods.get_mut(&cle).and_then(Option::take);
        let perimes = match &recue {
            None if clips => self.clips_perimes.remove(chaine),
            _ => None,
        };
        match (&recue, &perimes) {
            (None, Some(l)) => {
                ui.disable();
                ui.multiply_opacity(PERIMES);
                self.videos_ui(ui, &cle, l, choix);
            }
            (None, None) => liste_en_attente(ui),
            (Some(None), _) => {
                let t = if clips {
                    tr("Impossible de charger les clips.")
                } else {
                    tr("Impossible de charger les rediffusions.")
                };
                let action = Some((Some(Icone::Actualiser), tr("Réessayer")));
                choix.reessayer = self.message_des_vod(ui, t, action);
            }
            (Some(Some(l)), _) if l.is_empty() => {
                let t = if self.vods_inconnues.contains(chaine) {
                    tr("Cette chaîne n'existe pas.")
                } else if clips {
                    tr("Aucun clip sur cette chaîne pour cette période.")
                } else {
                    tr("Cette chaîne n'a aucune rediffusion.")
                };
                self.message_des_vod(ui, t, None);
            }
            (Some(Some(l)), _) => self.videos_ui(ui, &cle, l, choix),
        }
        if let Some(l) = perimes {
            self.clips_perimes.insert(chaine.to_owned(), l);
        }
        if let (Some(r), Some(place)) = (recue, self.vods.get_mut(&cle)) {
            *place = Some(r);
        }
    }

    fn videos_ui(&mut self, ui: &mut Ui, cle: &(String, bool), liste: &[Vod], choix: &mut Choix) {
        let vue = ui.max_rect();
        let m = Mesures::pour(vue.width());
        let maintenant = u64::from(commun::now_secs());
        let groupes = if cle.1 {
            // Les clips viennent du plus vu au moins vu.
            vec![(tr("Les plus vus"), liste)]
        } else {
            let (semaine, avant) = liste.split_at(de_la_semaine(liste, maintenant));
            vec![(tr("Cette semaine"), semaine), (tr("Avant"), avant)]
        };
        let utile = vue.width() - 2.0 * style::MARGE;
        let (colonnes, l) = colonnes(utile);
        let mut elements: Vec<(Rect, Element)> = Vec::new();
        let mut y = 0.0;
        for (nom, videos) in groupes.into_iter().filter(|g| !g.1.is_empty()) {
            let place = Rect::from_min_size(pos2(0.0, y), vec2(utile, H_GROUPE));
            elements.push((place, Element::Groupe(nom)));
            y += H_GROUPE;
            for rangee in videos.chunks(colonnes) {
                for (i, v) in rangee.iter().enumerate() {
                    let coin = pos2(i as f32 * (l + ENTRE_COLONNES), y);
                    let place = Rect::from_min_size(coin, vec2(l, m.ligne()));
                    elements.push((place, Element::Video(v)));
                }
                y += m.ligne();
            }
        }
        let fin = y + style::MARGE + self.reserve_du_mini(ui.ctx());
        let periode = if cle.1 { self.vod_periode } else { 0 };
        egui::ScrollArea::vertical()
            .id_salt((&cle.0, cle.1, periode))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let (tout, _) = ui.allocate_exact_size(vec2(vue.width(), fin), Sense::hover());
                let coin = tout.min.to_vec2() + vec2(style::MARGE, 0.0);
                for (r, e) in &elements {
                    let r = r.translate(coin);
                    // Un peu au-delà de la vue : au clavier, le focus y va.
                    if !r.expand(m.ligne()).intersects(vue) {
                        continue;
                    }
                    match e {
                        Element::Groupe(nom) => {
                            super::dans(ui, r, |ui| {
                                ui.add_space((H_GROUPE - style::H_BOUTON) / 2.0);
                                c::titre_de_partie(ui, nom, "");
                            });
                        }
                        Element::Video(v) => {
                            self.ligne_de_video_ui(ui, r, &m, v, (&cle.0, maintenant), choix)
                        }
                    }
                }
                if tout.top() < vue.top() - style::TRAIT {
                    let fond = style::palette().fond;
                    c::fondre_les_bords(ui.painter(), vue, [true, false], fond);
                }
            });
    }

    /// Une vidéo : son image, son titre, sa date, où on en est, et ce que fait un clic.
    fn ligne_de_video_ui(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        m: &Mesures,
        v: &Vod,
        (chaine, maintenant): (&str, u64),
        choix: &mut Choix,
    ) {
        let titre = match v.title.trim() {
            "" => chaine,
            t => t,
        };
        let en_lecture = self
            .watch
            .as_ref()
            .and_then(|w| w.vod.as_ref())
            .is_some_and(|w| w.id == v.id);
        let position = if en_lecture {
            self.temps_vod().map(|(p, _)| p as u64).filter(|p| *p > 0)
        } else {
            self.reprises.position(&v.id)
        };
        let commencee = position.filter(|_| !v.clip && !v.subs_only);
        let avance = commencee.and_then(|p| reste(p, v.length_secs));
        let action = if en_lecture {
            tr("Revenir")
        } else if commencee.is_some() {
            tr("Reprendre")
        } else {
            tr("Regarder")
        };
        let date = date_vod(v.created_at, maintenant);
        let precision = if v.subs_only {
            tr("Réservée aux abonnés de la chaîne")
        } else {
            avance.as_ref().map_or("", |(_, t)| t.as_str())
        };

        // Le fond du survol dépasse de la ligne, sans toucher celui de la voisine.
        let place = r.expand2(vec2(style::E12, -style::ENTRE_LIGNES / 2.0));
        let id = ui.scope_id().with(("vidéo", &v.id));
        let sens = if v.subs_only {
            Sense::hover()
        } else {
            Sense::click_and_drag()
        };
        let rep = ui.interact(place, id, sens);
        let actif = ui.is_enabled();
        rep.widget_info(|| {
            if v.subs_only {
                let t = format!("{titre}, {date}, {precision}");
                egui::WidgetInfo::labeled(egui::Role::Label, actif, t)
            } else {
                let t = format!("{action} {titre}, {date}, {precision}");
                egui::WidgetInfo::labeled(egui::Role::Button, actif, t)
            }
        });
        if rep.gained_focus() && c::au_clavier(ui.ctx()) {
            ui.scroll_to_rect(r, None);
        }
        if rep.clicked() {
            choix.ouvrir = Some(v.clone());
        }
        if !v.subs_only {
            c::fond_ligne(ui, &rep, place, c::Ligne::Repos);
        }

        let image = Rect::from_min_size(r.min + vec2(0.0, style::E8), m.image);
        let p = ui.painter().clone();
        let coins = CornerRadius::same(style::R_IMAGE);
        let vignette = (!v.thumb_url.is_empty() && self.settings.show_thumbnails)
            .then(|| self.thumbs.get(&v.thumb_url))
            .flatten();
        c::apercu(&p, image, vignette);
        if v.subs_only {
            p.rect_filled(image, coins, style::voile(FERMEE));
        }
        let etiquette = match v.sorte {
            _ if en_lecture => tr("En lecture"),
            _ if v.subs_only => tr("Abonnés"),
            1 => tr("Temps fort"),
            2 => tr("Vidéo importée"),
            _ => "",
        };
        if !etiquette.is_empty() {
            let cadenas = (v.subs_only && !en_lecture).then_some(Icone::Cadenas);
            c::pastille(&p, image, Align2::LEFT_TOP, cadenas, etiquette);
        }
        let mut dessus = image;
        if let Some((part, _)) = &avance {
            c::avancement(&p, image, *part);
            dessus.max.y -= style::E8;
        }
        if v.length_secs > 0 {
            let duree = format_position(v.length_secs as f64);
            c::pastille(&p, dessus, Align2::RIGHT_BOTTOM, None, &duree);
        }
        if en_lecture {
            let trait_ = egui::Stroke::new(style::TRAIT_FORT, style::palette().texte);
            let coins = CornerRadius::same(style::R_IMAGE + 2);
            let dehors = egui::StrokeKind::Outside;
            p.rect_stroke(image.expand(2.0), coins, trait_, dehors);
        }

        let mut droite = r.right();
        if !m.etroite && !v.subs_only {
            let b = Rect::from_center_size(
                pos2(r.right() - BOUTON / 2.0, r.center().y),
                vec2(BOUTON, style::H_BOUTON),
            );
            // Toute la ligne se clique : il montre l'action, il n'en est pas une autre.
            let encre = c::fond_bouton(ui, &rep, b, Role::Discret);
            let l = BOUTON - 2.0 * style::E8;
            let g = c::mise_en_page(&p, action, Texte::Fort, encre, l, 1);
            p.galley(b.center() - g.size() / 2.0, g, encre);
            droite = b.left() - style::E20;
        }
        let x = image.right() + if m.etroite { style::E16 } else { style::E20 };
        let l = droite - x;
        let g = c::mise_en_page(&p, titre, Texte::Fort, Texte::Fort.couleur(), l, 2);
        let coupe = g.elided;
        let second = Texte::Second.interligne();
        let lignes = 1.0 + f32::from(u8::from(!precision.is_empty()));
        let h = g.size().y + style::E4 + lignes * second;
        let mut y = image.center().y - h / 2.0;
        let h_titre = g.size().y;
        p.galley(pos2(x, y), g, Texte::Fort.couleur());
        y += h_titre + style::E4 + second / 2.0;
        let gris = Texte::Second.couleur();
        for t in [date.as_str(), precision] {
            c::ligne(&p, pos2(x, y), t, Texte::Second, gris, l);
            y += second;
        }
        if coupe {
            c::aide(rep, titre);
        }
    }
}

/// Phrase sous le champ du menu, alignée sur les noms.
/// `attente` : la clé de la recherche en cours.
fn phrase_du_menu(ui: &mut Ui, attente: Option<egui::Id>, t: &str) {
    let marge = egui::Margin::symmetric(style::E8 as i8, style::E8 as i8);
    egui::Frame::NONE
        .inner_margin(marge)
        .show(ui, |ui| match attente {
            Some(cle) => c::attente_ecrite(ui, cle, t, c::Rythme::RECHERCHE),
            None => {
                c::texte(ui, Texte::Second, t);
            }
        });
}

/// Largeur du bouton de la chaîne quand son nom est entier.
fn largeur_de_la_chaine(ui: &Ui, nom: Option<&str>) -> f32 {
    let t = nom.unwrap_or(tr("Rechercher une chaîne"));
    let texte = c::largeur_texte(ui, t, Texte::Section).ceil() + style::TRAIT;
    style::E8 + PHOTO + style::E10 + texte + style::E8 + style::ICONE + style::E12
}

/// Colonnes de la liste et largeur de chacune.
fn colonnes(utile: f32) -> (usize, f32) {
    let n = (utile / COLONNE_MIN).floor().max(1.0);
    let l = (utile - (n - 1.0) * ENTRE_COLONNES) / n;
    (n as usize, l.floor())
}

/// Un titre et des lignes, en gris, aux mêmes places.
fn liste_en_attente(ui: &mut Ui) {
    let vue = ui.max_rect();
    let m = Mesures::pour(vue.width());
    let r = vue.shrink2(vec2(style::MARGE, 0.0));
    let x = r.left();
    let titre = Rect::from_min_size(
        pos2(x, vue.top() + (H_GROUPE - style::E12) / 2.0),
        vec2(L_GROUPE_ATTENTE, style::E12),
    );
    let (colonnes, l) = colonnes(r.width());
    let a = c::page_en_route(ui.ctx(), "vod", c::Rythme::LISTE_DE_VOD);
    c::formes(ui.painter(), r, &a, style::palette().puce, |p, gris| {
        p.rect_filled(titre, style::R_PILULE, gris);
        for i in 0..EN_ATTENTE * colonnes {
            let (rang, colonne) = (i / colonnes, i % colonnes);
            let x = x + colonne as f32 * (l + ENTRE_COLONNES);
            let haut = vue.top() + H_GROUPE + rang as f32 * m.ligne() + style::E8;
            let image = Rect::from_min_size(pos2(x, haut), m.image);
            p.rect_filled(image, CornerRadius::same(style::R_IMAGE), gris);
            let g = pos2(image.right() + style::E20, image.center().y);
            c::deux_lignes_attente(p, g, L_TEXTE_ATTENTE.min(x + l - g.x), gris);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lignes_cote_a_cote_quand_il_y_a_la_place() {
        assert_eq!(colonnes(1266.0), (1, 1266.0));
        assert_eq!(colonnes(1599.0), (1, 1599.0));
        assert_eq!(colonnes(2048.0), (2, 1000.0));
    }

    #[test]
    fn ce_qui_reste_a_voir() {
        let (part, t) = reste(9_000, 15_000).unwrap();
        assert_eq!((part, t.as_str()), (0.6, "Il reste 1 h 40 min"));
        assert_eq!(reste(14_990, 15_000).unwrap().1, "Il reste 1 min");
        assert!(reste(60, 0).is_none(), "durée inconnue");
    }
}
