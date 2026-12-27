//! Parcourir : la catégorie la plus regardée en grand, les suivantes en une rangée, les autres en grille. Ouverte, une catégorie montre
//! ses lives comme l'accueil.
use super::composants::{self as c, Role};
use super::icones::Icone;
use super::style::{self, Texte};
use super::titre::{self, Dessous};
use super::vedette::{self, ChoixDeLive};
use crate::app::*;
use crate::i18n::tr;
use crate::twitch::Categorie;
use eframe::egui::{self, pos2, vec2, Rect, Sense, Ui, Vec2};

/// Catégories de la rangée, après la première.
const SUIVANTES: usize = 10;
/// Catégories ou lives montrés d'abord, puis ajoutés chaque fois qu'on approche du bas : les images ne sont demandées qu'à ce moment.
const PAR_FOIS: usize = 30;
/// Jaquette posée sur l'image ; plus petite si l'image est basse.
const EN_VEDETTE: f32 = 168.0;
const EN_VEDETTE_BASSE: f32 = 132.0;
const IMAGE_BASSE: f32 = 360.0;
/// Largeur assombrie au moins, à côté d'elle.
const TEXTE_MIN: f32 = 170.0;
/// Trait clair autour d'elle : elle se détache d'une image aussi sombre qu'elle.
const CONTOUR: f32 = 0.14;

/// Combien d'éléments de la liste `cle` sont déjà montrés.
fn montres(ctx: &egui::Context, cle: egui::Id) -> usize {
    ctx.data(|d| d.get_temp(cle)).unwrap_or(PAR_FOIS)
}

/// À appeler sous la liste : la suite arrive avant qu'on en voie la fin.
fn montrer_la_suite(ui: &Ui, cle: egui::Id, total: usize) {
    let n = montres(ui.ctx(), cle);
    let vue = ui.clip_rect();
    if n < total && ui.cursor().top() < vue.bottom() + vue.height() {
        ui.data_mut(|d| d.insert_temp(cle, n + PAR_FOIS));
        ui.ctx().request_repaint();
    }
}

#[derive(Default)]
struct Choix {
    live: ChoixDeLive,
    /// Ouvrir une catégorie, ou revenir à toutes.
    categorie: Option<Option<String>>,
    toutes_langues: Option<bool>,
    reessayer: bool,
}

impl VelkaApp {
    /// Rend ce qui est sous les boutons de la fenêtre.
    pub(super) fn parcourir_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) -> Dessous {
        let mut choix = Choix::default();
        self.demander_categories(ctx);
        let dessous = match self.parcourir.categorie.clone() {
            Some(jeu) => self.categorie_ui(ui, ctx, &jeu, &mut choix),
            None => self.categories_ui(ui, ctx, &mut choix),
        };
        match choix.categorie {
            Some(Some(j)) => self.ouvrir_categorie(ctx, j),
            Some(None) => self.go_back(ctx),
            None => {}
        }
        if let Some(t) = choix.toutes_langues {
            self.parcourir.toutes_langues = t;
        }
        if choix.reessayer {
            match &self.parcourir.categorie {
                Some(j) => {
                    let cle = (j.clone(), self.parcourir.toutes_langues);
                    self.parcourir.lives.remove(&cle);
                }
                None => self.parcourir.categories = None,
            }
        }
        self.appliquer_choix_de_live(ctx, choix.live);
        dessous
    }

    fn categories_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, choix: &mut Choix) -> Dessous {
        // Prises le temps du dessin, plutôt que copiées à chaque image.
        let categories = self.parcourir.categories.take();
        let attente = categories.is_none();
        let liste: &[Categorie] = match &categories {
            Some((_, Some(l))) => l,
            _ => &[],
        };
        let premiere = liste.first();
        let apercu = premiere.and_then(|p| self.apercu_de_la_categorie(ctx, &p.nom));
        let vue = ui.max_rect().height();
        let defile = self.page_sur_image(
            ui,
            ctx,
            "categories",
            attente || premiere.is_some(),
            choix,
            |app, ui, r, choix| match premiere {
                Some(p) => app.categorie_en_vedette(ui, r, p, apercu, Some(choix)),
                None => vedette::image_attente(ui, r),
            },
            |app, ui, choix| {
                if liste.is_empty() && !attente {
                    let phrase = tr("Impossible de charger les catégories.");
                    let action = (Some(Icone::Actualiser), tr("Réessayer"));
                    let reserve = app.reserve_du_mini(ui.ctx());
                    choix.reessayer |= c::message(ui, phrase, "", Some(action), reserve);
                    return;
                }
                let suite = liste.get(1..).unwrap_or_default();
                let (rangee, reste) = suite.split_at(suite.len().min(SUIVANTES));
                if attente || !rangee.is_empty() {
                    app.rangee_ui(ui, rangee, attente, choix);
                }
                if attente || reste.is_empty() {
                    return;
                }
                ui.add_space(style::MARGE);
                c::titre_de_partie(ui, tr("Toutes les catégories"), "");
                ui.add_space(style::E16);
                let cle = egui::Id::unique("categories_montrees");
                let n = montres(ui.ctx(), cle).min(reste.len());
                c::grille_de_jaquettes(ui, n, |ui, l, i| {
                    app.jaquette_ui(ui, l, &reste[i], choix);
                });
                montrer_la_suite(ui, cle, reste.len());
            },
        );
        self.parcourir.categories = categories;
        Dessous {
            k: vedette::sur_la_page(vue, defile),
            image: apercu.is_some(),
        }
    }

    /// Aperçu du live le plus regardé d'une catégorie : dans la langue choisie, sinon dans toutes.
    fn apercu_de_la_categorie(
        &mut self,
        ctx: &egui::Context,
        jeu: &str,
    ) -> Option<egui::TextureId> {
        for toutes in [self.parcourir.toutes_langues, true] {
            self.demander_lives_categorie(ctx, jeu, toutes);
            let lives = self.parcourir.lives.get(&(jeu.to_owned(), toutes));
            let premier = lives?.1.as_ref().and_then(|l| l.first()).cloned();
            if let Some(l) = premier {
                let petite = |app: &mut Self| {
                    let montre = app.settings.show_thumbnails;
                    montre.then(|| app.thumbs.get(&l)).flatten()
                };
                return self.grande_image(&l).or_else(|| petite(self));
            }
        }
        None
    }

    /// Une catégorie en grand : sa jaquette, son nom et ses spectateurs, sur l'image de son premier live. Sans `choix` : elle est déjà
    /// ouverte, et n'a pas de live à montrer.
    fn categorie_en_vedette(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        cat: &Categorie,
        apercu: Option<egui::TextureId>,
        choix: Option<&mut Choix>,
    ) {
        let large = ui.interact(r, ui.scope_id().with("categorie"), Sense::CLICK);
        let l = if r.height() < IMAGE_BASSE {
            EN_VEDETTE_BASSE
        } else {
            EN_VEDETTE
        };
        let bas = vedette::bas_du_texte(r);
        let taille = vec2(l, c::hauteur_jaquette(l));
        let place = Rect::from_min_size(pos2(r.left() + style::MARGE, bas - taille.y), taille);
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        let x = place.right() + style::E24;
        let largeur = vedette::largeur_du_texte(r, x);
        let l_nom = c::largeur_texte(ui, &cat.affiche, Texte::Vedette);
        let l_texte = l_nom.max(TEXTE_MIN).min(largeur);
        let texte = Rect::from_min_max(place.min, pos2(x + l_texte, bas));
        vedette::image_de_tete(ui, r, apercu, texte);
        c::ombre_portee(&p, place, style::R_IMAGE, 1.0);
        c::image_de_jaquette(&p, place, self.image_de(cat), 0.0);
        let trait_ = egui::Stroke::new(style::TRAIT, style::BLANC.gamma_multiply(CONTOUR));
        let dedans = egui::StrokeKind::Inside;
        p.rect_stroke(place, style::R_IMAGE, trait_, dedans);

        // Du bas vers le haut, comme un live en grand.
        let y_nb = bas - style::H_PRINCIPAL - style::E20 - Texte::Corps.interligne() / 2.0;
        let y_nom =
            y_nb - Texte::Corps.interligne() / 2.0 - style::E8 - Texte::Vedette.interligne() / 2.0;
        let y_dessus = y_nom - Texte::Vedette.interligne() / 2.0 - style::E8;
        let y_dessus = y_dessus - Texte::Fort.interligne() / 2.0;
        let blanc = style::BLANC;
        if choix.is_some() {
            let t = tr("La plus regardée");
            c::ligne(&p, pos2(x, y_dessus), t, Texte::Fort, blanc, largeur);
        }
        let g = pos2(x, y_nom);
        let (_, coupe) = c::ligne(&p, g, &cat.affiche, Texte::Vedette, blanc, largeur);
        let nb = c::spectateurs(cat.spectateurs);
        let g = pos2(x, y_nb);
        c::ligne(&p, g, &nb, Texte::Corps, style::BLANC_DISCRET, largeur);
        let Some(choix) = choix else {
            return;
        };
        let boutons = Rect::from_min_size(
            pos2(x, bas - style::H_PRINCIPAL),
            vec2(largeur, style::H_PRINCIPAL),
        );
        let mut ouvrir = false;
        c::rangee(ui, boutons, false, |ui| {
            let t = tr("Voir les lives");
            ouvrir = c::bouton(ui, Role::PrincipalImage, None, t).clicked();
        });
        let large = if coupe {
            c::aide(large, &cat.affiche)
        } else {
            large
        };
        if ouvrir || large.clicked() {
            choix.categorie = Some(Some(cat.nom.clone()));
        }
    }

    pub(super) fn image_de(&mut self, cat: &Categorie) -> Option<egui::TextureId> {
        let montre = self.settings.show_thumbnails && !cat.jaquette.is_empty();
        montre.then(|| self.thumbs.get(&cat.jaquette)).flatten()
    }

    fn jaquette_ui(&mut self, ui: &mut Ui, l: f32, cat: &Categorie, choix: &mut Choix) {
        let image = self.image_de(cat);
        if c::jaquette(ui, l, image, &cat.affiche, cat.spectateurs).clicked() {
            choix.categorie = Some(Some(cat.nom.clone()));
        }
    }

    /// Les suivantes, en une rangée qui va jusqu'aux bords de la page : deux boutons, Maj et la molette, ou Tab la font avancer.
    fn rangee_ui(&mut self, ui: &mut Ui, cats: &[Categorie], attente: bool, choix: &mut Choix) {
        let dispo = ui.available_width();
        // Les colonnes de la grille dessous : les deux sont alignées.
        let (par_vue, l, ecart) = c::colonnes_de_jaquettes(dispo);
        let pas = l + ecart;
        // Où en était la rangée, et sa course : les boutons sont dessinés avant elle.
        let cle = egui::Id::unique("rangee_des_categories");
        let n = if attente { SUIVANTES } else { cats.len() };
        let course = (n as f32 * pas - ecart - dispo).max(0.0);
        let ou = ui.data(|d| d.get_temp::<f32>(cle)).unwrap_or(0.0);
        let mut sens = 0.0;
        let (r, _) = ui.allocate_exact_size(vec2(dispo, style::H_BOUTON), Sense::hover());
        let boutons = if course > 0.0 && !attente {
            c::rangee(ui, r, true, |ui| {
                let suite = [
                    (Icone::ChevronDroite, tr("Suivant"), ou < course - 1.0, -1.0),
                    (Icone::ChevronGauche, tr("Précédent"), ou > 1.0, 1.0),
                ];
                for (icone, nom, possible, s) in suite {
                    ui.add_enabled_ui(possible, |ui| {
                        if c::bouton_rond(ui, Role::Discret, icone, false, nom).clicked() {
                            sens = s;
                        }
                    });
                }
            })
        } else {
            Rect::from_min_max(r.right_top(), r.max)
        };
        let titre = Rect::from_min_max(r.min, pos2(boutons.left() - style::E16, r.bottom()));
        super::dans(ui, titre, |ui| {
            c::titre_de_partie(ui, tr("Les plus regardées ensuite"), "");
        });
        ui.add_space(style::E16);

        // Elle déborde des marges de la page ; en haut et en bas, la place d'un contour.
        let h = c::hauteur_de_jaquette_avec_texte(l);
        let ici = ui.available_rect_before_wrap();
        let vue = Rect::from_min_size(
            ici.min - vec2(style::MARGE, style::E8),
            vec2(dispo + 2.0 * style::MARGE, h + 2.0 * style::E8),
        );
        let mut dedans = ui.new_child(egui::UiBuilder::new().max_rect(vue));
        dedans.set_clip_rect(vue.intersect(ui.clip_rect()));
        let zone = egui::ScrollArea::horizontal()
            .id_salt("rangee")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(&mut dedans, |ui| {
                let marge = egui::Margin::symmetric(style::MARGE as i8, style::E8 as i8);
                egui::Frame::NONE.inner_margin(marge).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(ecart, 0.0);
                        for i in 0..n {
                            match cats.get(i) {
                                Some(cat) => {
                                    ui.push_id(i, |ui| self.jaquette_ui(ui, l, cat, choix));
                                }
                                None => {
                                    let a =
                                        c::page_en_route(ui.ctx(), "catégories", c::Rythme::PAGE);
                                    c::jaquette_attente(ui, l, &a);
                                }
                            }
                        }
                    });
                });
                if sens != 0.0 {
                    // Une largeur visible, en jaquettes entières.
                    let saut = par_vue as f32 * pas;
                    let mouvement = ui.style().scroll_animation;
                    ui.scroll_with_delta_animation(vec2(sens * saut, 0.0), mouvement);
                }
            });
        let ou = zone.state.clamped_offset().x;
        ui.data_mut(|d| d.insert_temp(cle, ou));
        ui.add_space(h);
    }

    /// Une catégorie : son live le plus regardé en grand, puis les autres.
    fn categorie_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        jeu: &str,
        choix: &mut Choix,
    ) -> Dessous {
        let page = ui.max_rect();
        let toutes = self.parcourir.toutes_langues;
        self.demander_lives_categorie(ctx, jeu, toutes);
        // L'autre langue vient d'être choisie : la liste d'avant reste jusqu'à la réponse, rien ne clignote.
        let lives = &self.parcourir.lives;
        let de = |toutes| lives.get(&(jeu.to_owned(), toutes));
        let avant = || de(!toutes).filter(|(_, l)| l.as_ref().is_some_and(|l| !l.is_empty()));
        let recus = de(toutes).or_else(avant);
        let attente = recus.is_none();
        let noms = recus.and_then(|(_, l)| l.clone());
        let erreur = noms.is_none() && !attente;
        let mut noms = noms.unwrap_or_default();
        let total = noms.len();
        // Une catégorie rouverte repart du début, comme son défilement.
        let cle = egui::Id::unique(("lives_montres", self.parcourir.ouverture));
        noms.truncate(montres(ctx, cle));
        let lives = self.live_infos(noms, true);
        let premier = lives.first();
        let fiche = self.parcourir.fiche(jeu).cloned();
        let defile = self.page_sur_image(
            ui,
            ctx,
            // Rouverte, elle repart du haut ; au retour d'un live, elle est où on l'a laissée. Changer de langue ne la bouge pas.
            &format!("{jeu} {}", self.parcourir.ouverture),
            true,
            choix,
            |app, ui, r, choix| match premier {
                Some(v) => app.vedette_ui(ui, r, v, false, &mut choix.live),
                // Rien à montrer : la catégorie prend la place, pour que le reste ne bouge pas.
                None => match fiche.as_ref().filter(|_| !attente) {
                    Some(f) => app.categorie_en_vedette(ui, r, f, None, None),
                    None => vedette::image_attente(ui, r),
                },
            },
            |app, ui, choix| {
                let autres = lives.get(1..).unwrap_or_default();
                let t = if attente || !autres.is_empty() {
                    tr("Autres lives")
                } else {
                    ""
                };
                choix.toutes_langues = langues_ui(ui, t, toutes);
                ui.add_space(style::E16);
                let reserve = app.reserve_du_mini(ui.ctx());
                if attente {
                    let a = c::page_en_route(ctx, jeu, c::Rythme::PAGE);
                    c::grille(ui, 6, |ui, l, _| c::carte_attente(ui, l, &a));
                } else if erreur {
                    let phrase = tr("Impossible de charger les lives de cette catégorie.");
                    let action = (Some(Icone::Actualiser), tr("Réessayer"));
                    choix.reessayer |= c::message(ui, phrase, "", Some(action), reserve);
                } else if premier.is_none() && toutes {
                    let phrase = tr("Aucun live pour ce jeu en ce moment.");
                    c::message(ui, phrase, "", None, reserve);
                } else if premier.is_none() {
                    let phrase = tr("Aucun live dans cette catégorie pour cette langue.");
                    let action = (None, tr("Toutes les langues"));
                    if c::message(ui, phrase, "", Some(action), reserve) {
                        choix.toutes_langues = Some(true);
                    }
                } else {
                    app.cartes(ui, autres, false, &mut choix.live);
                    montrer_la_suite(ui, cle, total);
                }
            },
        );
        let dessous = Dessous {
            k: vedette::sous_une_tete(page.height(), defile, titre::HAUTEUR),
            image: premier.is_some_and(|v| self.a_une_image(v)),
        };
        self.tete_de_categorie(ui, ctx, page, jeu, dessous, choix);
        dessous
    }

    /// Retour et nom de la catégorie : ils restent en haut, sur l'image puis sur la couleur de la page quand les cartes passent dessous.
    fn tete_de_categorie(
        &self,
        ui: &mut Ui,
        ctx: &egui::Context,
        page: Rect,
        jeu: &str,
        dessous: Dessous,
        choix: &mut Choix,
    ) {
        let k = dessous.k;
        let pal = style::palette();
        let mut bande = page;
        bande.max.y = page.top() + titre::HAUTEUR;
        if k > 0.0 {
            // Les cartes cachées dessous ne se cliquent plus.
            titre::zone_de_deplacement(ui, ctx, bande, "categorie");
            let fond = pal.fond.gamma_multiply(k);
            ui.painter().rect_filled(bande, 0.0, fond);
            let mut fondu = bande.translate(vec2(0.0, bande.height()));
            fondu.set_height(style::E16);
            c::fondre_les_bords(ui.painter(), fondu, [true, false], fond);
        }
        let y = bande.center().y;
        let gauche = page.left() + style::MARGE;
        let rond = Rect::from_center_size(
            pos2(gauche + style::H_BOUTON / 2.0, y),
            Vec2::splat(style::H_BOUTON),
        );
        let role = if k > 0.5 { Role::Discret } else { Role::Image };
        let connue = self
            .parcourir
            .fiche(jeu)
            .map_or(jeu, |c| c.affiche.as_str());
        let x = rond.right() + style::E12;
        let l = page.right() - titre::largeur_des_boutons() - style::E16 - x;
        if k < 1.0 {
            let mut place = bande;
            place.max.x = x + c::largeur_texte(ui, connue, Texte::Section).min(l);
            let voile = style::voile(dessous.voile());
            c::voile_de_coin(ui.painter(), place, voile, true);
        }
        let encre = style::melange(style::BLANC, pal.texte, k);
        c::ligne(ui.painter(), pos2(x, y), connue, Texte::Section, encre, l);
        let id = ui.scope_id().with("retour aux catégories");
        if c::bouton_rond_ici(ui, rond, id, role, Icone::Retour, tr("Retour")).clicked() {
            choix.categorie = Some(None);
        }
    }
}

/// Titre de la partie à gauche, « Ma langue » et « Toutes les langues » à droite, plus court s'il n'y a pas la place. Rend le nouveau choix.
fn langues_ui(ui: &mut Ui, titre: &str, toutes: bool) -> Option<bool> {
    let (r, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), style::H_BOUTON), Sense::hover());
    let mienne = tr("Ma langue");
    let pris = c::largeur_texte(ui, titre, Texte::Section) + style::E16 + style::E8;
    let pris = pris + c::largeur_choix(ui, mienne);
    let long = tr("Toutes les langues");
    let tient = pris + c::largeur_choix(ui, long) <= r.width();
    let toutes_t = if tient { long } else { tr("Toutes") };
    let mut voulu = None;
    let boutons = c::rangee(ui, r, true, |ui| {
        voulu = c::choix(ui, &[toutes_t, mienne], usize::from(!toutes)).map(|i| i == 0);
    });
    let gauche = Rect::from_min_max(r.min, pos2(boutons.left() - style::E16, r.bottom()));
    if !titre.is_empty() {
        super::dans(ui, gauche, |ui| c::titre_de_partie(ui, titre, ""));
    }
    voulu
}
