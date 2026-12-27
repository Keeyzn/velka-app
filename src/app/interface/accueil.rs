//! Accueil : un live en grand derrière la barre du haut, puis les autres en cartes.
use super::composants::{self as c, Role};
use super::icones::Icone;
use super::style::{self, Texte};
use super::titre::Dessous;
use super::vedette::{self, ChoixDeLive};
use crate::app::logique::accueil::{games_of, sort_infos, LiveInfo};
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{vec2, Rect, Sense, Ui, Vec2};

/// Menu des autres jeux.
const LARGEUR_BARRE: f32 = 260.0;
/// Redémarrage : durée avant la fermeture (celle du moteur), et force de la piste.
const FERMETURE: f32 = 1.4;
#[derive(Default)]
struct Choix {
    live: ChoixDeLive,
    jeu: Option<Option<String>>,
    trier: bool,
    actualiser: bool,
}

fn id_gardee() -> egui::Id {
    egui::Id::unique("vedette_gardee")
}

/// La chaîne à garder en grand, tant qu'on n'a pas quitté l'accueil.
fn vedette_gardee(ctx: &egui::Context) -> Option<String> {
    let (login, passe): (String, u64) = ctx.data(|d| d.get_temp(id_gardee()))?;
    if ctx.cumulative_pass_nr().saturating_sub(passe) > 2 {
        return None;
    }
    garder_la_vedette(ctx, login.clone());
    Some(login)
}

fn garder_la_vedette(ctx: &egui::Context, login: String) {
    let passe = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(id_gardee(), (login, passe)));
}

impl VelkaApp {
    /// Rend ce qui est sous les boutons de la fenêtre.
    pub(super) fn accueil_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) -> Dessous {
        let mut lives = self.live_followed_infos();
        lives.extend(self.live_favorites());
        // Un favori retiré pendant qu'on le regarde ici reste en grand : une autre chaîne prendrait sa place sous la souris.
        let gardee = vedette_gardee(ctx);
        if let Some(l) = gardee
            .as_ref()
            .filter(|l| lives.iter().all(|v| v.login != **l))
        {
            lives.extend(self.live_infos(vec![l.clone()], true));
        }
        let jeux = games_of(&[&lives]);
        let jeu = self
            .home_game
            .clone()
            .filter(|g| jeux.iter().any(|(j, _)| j.eq_ignore_ascii_case(g)));
        if let Some(g) = &jeu {
            lives.retain(|l| l.game.eq_ignore_ascii_case(g));
        }
        sort_infos(&mut lives, self.settings.home_sort, None);
        let mut attente = lives.is_empty() && self.lives_en_attente() && !self.twitch_injoignable;
        // Populaires : quand il n'y a rien d'autre, ou un seul live (déjà en grand).
        let populaires = if lives.len() > 1 || attente || self.twitch_injoignable || jeu.is_some() {
            Vec::new()
        } else {
            let mut v = self.live_populaires(ctx);
            v.retain(|p| lives.iter().all(|l| l.login != p.login));
            attente = lives.is_empty() && v.is_empty() && self.populaires_en_attente();
            v
        };
        let mut choix = Choix::default();
        // En grand : la chaîne la plus regardée (la première avec le tri croissant serait la moins regardée).
        let vedette = lives
            .iter()
            .find(|l| gardee.as_ref() == Some(&l.login))
            .or_else(|| lives.iter().max_by_key(|l| l.viewers))
            .or(populaires.first())
            .cloned();
        // Filtrée par jeu, la liste montre aussi le live du haut : sinon elle semble vide quand il est seul.
        if let Some(v) = vedette.as_ref().filter(|_| jeu.is_none()) {
            lives.retain(|l| l.login != v.login);
        }

        let avec_image = vedette.is_some() || attente;
        let vue = ui.max_rect().height();
        let defile = self.page_sur_image(
            ui,
            ctx,
            "accueil",
            avec_image,
            &mut choix,
            |app, ui, r, choix| match &vedette {
                Some(v) => app.vedette_ui(ui, r, v, true, &mut choix.live),
                None => vedette::image_attente(ui, r),
            },
            |app, ui, choix| {
                app.bandeaux_ui(ui, ctx);
                let populaires: Vec<_> = populaires
                    .into_iter()
                    .filter(|p| vedette.as_ref().is_none_or(|v| v.login != p.login))
                    .collect();
                if attente {
                    entete(
                        ui,
                        tr("Vos chaînes en direct"),
                        None,
                        &[],
                        None,
                        [false; 2],
                        choix,
                    );
                    let a = c::page_en_route(ctx, "lives", c::Rythme::PAGE);
                    c::grille(ui, 6, |ui, l, _| c::carte_attente(ui, l, &a));
                } else if !lives.is_empty() {
                    let n = lives.len() + usize::from(jeu.is_none());
                    let tri = [app.settings.home_sort != 0, app.actualise()];
                    entete(
                        ui,
                        tr("Vos chaînes en direct"),
                        Some(n),
                        &jeux,
                        jeu.as_deref(),
                        tri,
                        choix,
                    );
                    app.cartes(ui, &lives, true, &mut choix.live);
                } else {
                    app.sans_suite(ui, &populaires, choix);
                }
            },
        );
        if let Some(l) = choix.live.favori.clone() {
            garder_la_vedette(ctx, l);
        }
        self.appliquer_choix(ctx, choix);
        Dessous {
            k: vedette::sur_la_page(vue, defile),
            image: vedette.is_some_and(|v| self.a_une_image(&v)),
        }
    }

    /// Pas d'autre live que celui montré en grand : Twitch injoignable, rien en direct, populaires.
    fn sans_suite(&mut self, ui: &mut Ui, populaires: &[LiveInfo], choix: &mut Choix) {
        let reserve = self.reserve_du_mini(ui.ctx());
        if self.twitch_injoignable {
            let phrase = tr("Impossible de joindre Twitch. Vérifiez votre connexion.");
            choix.actualiser |= c::message(
                ui,
                phrase,
                "",
                Some((Some(Icone::Actualiser), tr("Réessayer"))),
                reserve,
            );
            return;
        }
        if !populaires.is_empty() {
            let tri = [false, self.actualise()];
            entete(
                ui,
                tr("Populaires en ce moment"),
                None,
                &[],
                None,
                tri,
                choix,
            );
            self.cartes(ui, populaires, true, &mut choix.live);
            return;
        }
        if self.settings.favorites.is_empty() && !self.connected() {
            let phrase = tr(
                "Aucun favori pour le moment. Cherchez une chaîne puis choisissez « Ajouter aux favoris ».",
            );
            c::message(ui, phrase, "", None, reserve);
        } else {
            let phrase = tr("Aucun favori en direct pour le moment.");
            choix.actualiser |= c::message(
                ui,
                phrase,
                "",
                Some((Some(Icone::Actualiser), tr("Actualiser"))),
                reserve,
            );
        }
    }

    fn appliquer_choix(&mut self, ctx: &egui::Context, choix: Choix) {
        if let Some(j) = choix.jeu {
            self.choisir_jeu(j);
        }
        if choix.trier {
            self.settings.home_sort = u8::from(self.settings.home_sort == 0);
        }
        if choix.actualiser {
            self.actualiser_lives();
        }
        self.appliquer_choix_de_live(ctx, choix.live);
    }

    /// Réglages non lus, mise à jour disponible, soutien au projet : une ligne en haut de la page.
    fn bandeaux_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if self.settings.non_lus {
            let t = tr("Vos réglages n'ont pas pu être lus : vos changements ne seront pas enregistrés. Fermez Velka, puis rouvrez-le.");
            bandeau(ui, t, None, None, None);
        }
        if let Some(info) = &self.update_info {
            let t = match (self.update_progress, &self.update_error) {
                (Some(f), _) => format!(
                    "{} {:.0} %",
                    tr("Téléchargement de la mise à jour…"),
                    f * 100.0
                ),
                (None, Some(e)) => format!("{} {e}", tr("Mise à jour impossible :")),
                _ => format!("{} {}", tr("Nouvelle version disponible :"), info.version),
            };
            let action = if self.update_error.is_some() {
                tr("Réessayer")
            } else {
                tr("Mettre à jour")
            };
            let action = self.update_progress.is_none().then_some(action);
            if bandeau(ui, &t, action, None, self.update_progress).0 {
                self.start_update(ctx);
            }
        }
        if self.support_visible {
            let t = tr(
                "Velka est gratuit et le restera. Si l'application vous plaît, un petit don aide à la faire vivre.",
            );
            let plus_tard = Some(tr("Plus tard"));
            let (oui, non) = bandeau(ui, t, Some(tr("Soutenir le projet")), plus_tard, None);
            if oui {
                ctx.open_url(egui::OpenUrl::new_tab(logique::soutien::SUPPORT_URL));
            }
            if oui || non {
                self.support_visible = false;
            }
        }
    }

    /// Redémarrage demandé : voile et barre qui se remplit jusqu'à la fermeture (faite par le moteur).
    pub(super) fn voile_de_redemarrage(&self, ctx: &egui::Context) {
        let Some(debut) = self.restarting else {
            return;
        };
        let id = egui::Id::unique("redemarrage");
        ctx.memory_mut(|m| m.set_modal_layer(egui::LayerId::new(egui::Order::Tooltip, id)));
        let ecran = ctx.content_rect();
        egui::Area::new(id)
            .order(egui::Order::Tooltip)
            .fixed_pos(ecran.min)
            .show(ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(ecran.size(), Sense::click_and_drag());
                ui.painter()
                    .rect_filled(r, 0.0, style::voile(style::VOILE_FENETRE));
                let piste = Rect::from_center_size(r.center(), vec2(LARGEUR_BARRE, c::BARRE.y));
                let k = (debut.elapsed().as_secs_f32() / FERMETURE).min(1.0);
                let a = c::avancement_reel(ctx, id, k);
                c::barre(ui.painter(), piste, &a, true);
            });
    }
}

/// Bandeau : phrase, action, et « plus tard », ou l'avancement d'un téléchargement. Rend (action, plus tard).
fn bandeau(
    ui: &mut Ui,
    t: &str,
    action: Option<&str>,
    refus: Option<&str>,
    avancement: Option<f32>,
) -> (bool, bool) {
    let mut clics = (false, false);
    egui::Frame::NONE
        .fill(style::palette().puce)
        .corner_radius(style::R_LISTE)
        .inner_margin(egui::Margin::symmetric(style::E16 as i8, style::E12 as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(style::E8);
                ui.set_min_height(style::H_BOUTON);
                let encre = style::palette().texte;
                let g = c::mise_en_page(
                    ui.painter(),
                    t,
                    Texte::Corps,
                    encre,
                    ui.available_width(),
                    usize::MAX,
                );
                ui.add(egui::Label::new(g));
                if let Some(a) = action {
                    clics.0 = c::bouton(ui, Role::Principal, None, a).clicked();
                }
                if let Some(a) = refus {
                    clics.1 = c::bouton(ui, Role::Discret, None, a).clicked();
                }
                if let Some(f) = avancement {
                    let a = c::avancement_reel(ui.ctx(), egui::Id::unique("mise à jour"), f);
                    c::progression(ui, c::BARRE.x, &a);
                }
            });
        });
    ui.add_space(style::E20);
    clics
}

/// Titre de la partie et nombre de chaînes, filtres par jeu, puis tri et actualisation à droite, sur une ligne. Les jeux qui
/// ne tiennent pas sont dans un menu au bout.
fn entete(
    ui: &mut Ui,
    titre: &str,
    nombre: Option<usize>,
    jeux: &[(String, usize)],
    choisi: Option<&str>,
    [tri, actualise]: [bool; 2],
    choix: &mut Choix,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = style::E8;
        ui.set_min_height(style::H_BOUTON);
        let n = nombre.map(|n| n.to_string()).unwrap_or_default();
        c::titre_de_partie(ui, titre, &n);
        let droite = 2.0 * style::H_BOUTON + 3.0 * style::E8;
        if jeux.len() > 1 || choisi.is_some() {
            ui.add_space(style::E8);
            filtres(ui, jeux, choisi, droite, choix);
        }
        if nombre.is_none() {
            return;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let role = Role::Discret;
            if c::bouton_actualiser(ui, actualise).clicked() {
                choix.actualiser = true;
            }
            // L'infobulle dit l'ordre en cours, l'icône le montre.
            let (i, t) = if !tri {
                (
                    Icone::TriDecroissant,
                    tr("Affiche d'abord les lives qui ont le plus de spectateurs."),
                )
            } else {
                (
                    Icone::TriCroissant,
                    tr("Affiche d'abord les lives qui ont le moins de spectateurs."),
                )
            };
            if c::bouton_rond(ui, role, i, false, t).clicked() {
                choix.trier = true;
            }
        });
    });
    ui.add_space(style::E16);
}

fn filtres(
    ui: &mut Ui,
    jeux: &[(String, usize)],
    choisi: Option<&str>,
    droite: f32,
    choix: &mut Choix,
) {
    let est = |g: &str| choisi.is_some_and(|c| c.eq_ignore_ascii_case(g));
    // Le jeu choisi reste visible : juste après « Tous » s'il n'est pas dans les premiers.
    let mut ordre: Vec<&str> = jeux.iter().map(|(g, _)| g.as_str()).collect();
    if let Some(i) = ordre.iter().position(|g| est(g)).filter(|i| *i > 2) {
        let g = ordre.remove(i);
        ordre.insert(0, g);
    }
    let tous = std::iter::once((tr("Tous"), choisi.is_none()));
    let noms: Vec<(&str, bool)> = tous.chain(ordre.iter().map(|g| (*g, est(g)))).collect();
    if let Some(i) = c::filtres(ui, &noms, droite) {
        let (g, actif) = noms[i];
        choix.jeu = Some((i > 0 && !actif).then(|| g.to_owned()));
    }
}
