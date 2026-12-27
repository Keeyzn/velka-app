//! Réglages : une fenêtre au centre, posée sur la page assombrie, qui continue derrière. À gauche les sections, à droite celle qui est
//! ouverte, ou les réglages trouvés par la recherche. Les lignes : `lignes` ; ce qui n'en est pas une : `blocs` ; les listes : `listes`.
use super::composants::{self as c, Role};
use super::icones::Icone;
use super::recherche::{DEPART, GLISSE};
use super::style::{self, Texte};
use super::titre;
use crate::app::logique::fenetre::id_echap_pris;
use crate::app::logique::recherche::{search, SETTINGS_TABS, TAB_GENERAL};
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{pos2, vec2, CornerRadius, Rect, Sense, Ui, Vec2};

mod blocs;
mod lignes;
mod listes;

const TAILLE: Vec2 = vec2(920.0, 660.0);
const COLONNE: f32 = 232.0;
/// Au-dessus d'elle.
const BANDE: f32 = style::H_PRINCIPAL + style::E8;
/// Fenêtre plus étroite : les sections passent dans un menu, la recherche derrière sa loupe.
const ETROITE: f32 = 720.0;
/// Ligne fixe du haut : le nom de la section et la croix.
const TETE: f32 = style::H_LIGNE_HAUTE;
const ENTRE_GROUPES: f32 = style::E20;
const LARGEUR_MENU: f32 = 260.0;
/// Une confirmation (« Diagnostic copié. ») reste ce temps à la place de la précision (secondes).
const FAIT: f64 = 3.0;
/// Images pendant lesquelles le menu redemande le focus, une fois la fenêtre refermée.
const IMAGES_FOCUS: u8 = 3;

/// Même ordre que `SETTINGS_TABS`.
const ICONES: [Icone; SETTINGS_TABS.len()] = [
    Icone::Reglages,
    Icone::Compte,
    Icone::Palette,
    Icone::TvLecture,
    Icone::Chat,
    Icone::Cloche,
    Icone::Clavier,
    Icone::Accessibilite,
    Icone::Processeur,
    Icone::Info,
];

/// Ce qui passe d'une image à l'autre, tant qu'ils sont ouverts.
#[derive(Clone, Default)]
struct Etat {
    /// Déjà dessinés : à la première image, tout repart de zéro.
    ouverts: bool,
    /// Le contenu remonte en haut : autre section, autre recherche.
    en_haut: bool,
    /// Ligne à montrer, et à quelle heure elle a été demandée ; `true` : il reste à y défiler.
    montrer: Option<(&'static str, f64, bool)>,
    /// Action à confirmer, à la place de sa ligne.
    confirme: Option<&'static str>,
    /// Action faite, dite un instant dans sa ligne.
    fait: Option<(&'static str, f64)>,
    /// Fenêtre étroite : le champ de recherche est ouvert.
    chercher: bool,
    /// Le champ de recherche avait le clavier à l'image d'avant.
    au_champ: bool,
    /// Filtre de la liste des langues.
    langue: String,
}

fn id() -> egui::Id {
    egui::Id::unique("reglages")
}

fn id_champ() -> egui::Id {
    id().with("recherche")
}

/// Sous les Réglages, la page n'existe plus pour un lecteur d'écran : à appeler en tête de chaque partie de la page.
pub(super) fn taire(ui: &Ui, couverte: bool) {
    if couverte {
        ui.ctx()
            .accesskit_node_builder(ui.unique_id(), |n| n.set_hidden());
    }
}

/// Refermés au clavier : la ligne « Réglages » du menu reprend le focus.
pub(super) fn rendre_le_focus(ctx: &egui::Context, rep: &egui::Response) {
    let cle = id().with("focus");
    let Some(reste) = ctx.data_mut(|d| d.remove_temp::<u8>(cle)) else {
        return;
    };
    rep.request_focus();
    // Redemandé : la fenêtre retient encore le clavier à la première image.
    if reste > 1 {
        ctx.data_mut(|d| d.insert_temp(cle, reste - 1));
        ctx.request_repaint();
    }
}

/// Au milieu, à `E24` des bords. En haut, elle laisse une bande : les boutons de la fenêtre de Velka, et les messages brefs entre eux.
fn place(ecran: Rect) -> Rect {
    let mut dans = ecran.shrink(style::E24);
    dans.min.y = ecran.top() + BANDE;
    let taille = TAILLE.min(dans.size());
    // Au milieu de l'écran, si la bande le permet.
    let haut = (ecran.center().y - taille.y / 2.0).max(dans.top());
    Rect::from_min_size(pos2(ecran.center().x - taille.x / 2.0, haut), taille)
}

/// Milieu de la bande, où se posent les messages brefs ; `None` : les Réglages sont fermés.
pub(super) fn bande(ctx: &egui::Context) -> Option<f32> {
    let passe: u64 = ctx.data(|d| d.get_temp(id().with("dessinés")))?;
    (passe + 1 >= ctx.cumulative_pass_nr()).then_some(ctx.content_rect().top() + BANDE / 2.0)
}

impl VelkaApp {
    pub(super) fn reglages_ui(&mut self, ctx: &egui::Context) {
        let ouverts = self.view == View::Settings;
        let k = style::ouvre(ctx, id().with("ouverture"), ouverts);
        let mut e: Etat = ctx.data(|d| d.get_temp(id())).unwrap_or_default();
        if k <= 0.0 && !ouverts {
            if e.ouverts {
                ctx.data_mut(|d| d.remove::<Etat>(id()));
                self.capture_shortcut = None;
                self.audio_dev_voulus = false;
                self.settings_query.clear();
                // La raison d'un échec de connexion y est restée jusqu'ici.
                self.auth_error = None;
            }
            return;
        }
        if ouverts && !e.ouverts {
            e = Etat {
                ouverts: true,
                ..Default::default()
            };
            self.settings_query.clear();
            self.cache_size = None;
            self.tools_check =
                match std::mem::replace(&mut self.tools_check, tools::ToolsCheck::Idle) {
                    // Une vérification en route répondra.
                    tools::ToolsCheck::Checking => tools::ToolsCheck::Checking,
                    _ => tools::ToolsCheck::Idle,
                };
        }
        // Rien n'a le focus (ouverture, clic) : Tab part du début de la fenêtre, pas des boutons de celle de Velka.
        if ouverts && ctx.memory(|m| m.focused().is_none()) && !egui::Popup::is_any_open(ctx) {
            ctx.memory_mut(|m| m.request_focus(id().with("debut")));
        }
        if ouverts {
            self.settings_prepare(ctx);
            self.touches_des_reglages(ctx, &mut e);
        }
        let ecran = ctx.content_rect();
        let panneau = place(ecran);
        self.voile_des_reglages(ctx, ecran, k, ouverts);
        let rep = egui::Area::new(id().with("panneau"))
            .order(egui::Order::Foreground)
            .fixed_pos(panneau.min)
            .constrain(false)
            .interactable(ouverts)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_opacity(k);
                if !ouverts {
                    ui.disable();
                    ui.set_opacity(k);
                }
                ui.allocate_exact_size(panneau.size(), Sense::CLICK | Sense::DRAG);
                self.fenetre_des_reglages(ui, ctx, panneau, &mut e);
            });
        // Elle grandit un peu en arrivant, comme la recherche ; en mouvement réduit, elle apparaît seulement.
        if k < 1.0 && !self.settings.reduced_motion {
            let s = DEPART + (1.0 - DEPART) * k;
            let origine = panneau.center().to_vec2();
            let recul = vec2(0.0, -GLISSE * (1.0 - k));
            let t = egui::emath::TSTransform::new(origine * (1.0 - s) + recul, s);
            ctx.transform_layer_shapes(rep.response.layer_id, t);
        }
        e.au_champ = ctx.memory(|m| m.has_focus(id_champ()));
        ctx.data_mut(|d| d.insert_temp(id(), e));
    }

    /// La page assombrie. Un clic à côté ferme ; en haut, la fenêtre de Velka se déplace et ses boutons servent toujours.
    fn voile_des_reglages(&mut self, ctx: &egui::Context, ecran: Rect, k: f32, ouverts: bool) {
        let voile = id().with("voile");
        if ouverts {
            // Ni Tab ni la souris n'atteignent la page.
            ctx.memory_mut(|m| m.set_modal_layer(egui::LayerId::new(egui::Order::Middle, voile)));
        }
        egui::Area::new(voile)
            .order(egui::Order::Middle)
            .fixed_pos(ecran.min)
            .constrain(false)
            .interactable(ouverts)
            .fade_in(false)
            .show(ctx, |ui| {
                let (r, clic) = ui.allocate_exact_size(ecran.size(), Sense::CLICK | Sense::DRAG);
                let p = ui.painter();
                p.rect_filled(r, 0.0, style::voile(style::VOILE_PAGE * k));
                if !ouverts {
                    return;
                }
                let haut = r.with_max_y(r.top() + titre::HAUTEUR);
                let mut a_cote = clic.clicked();
                a_cote |= titre::zone_de_deplacement(ui, ctx, haut, "reglages");
                titre::boutons_de_fenetre(ui, ctx, r, style::BLANC.gamma_multiply(k));
                if a_cote && self.capture_shortcut.take().is_none() {
                    self.fermer_les_reglages(ctx, false);
                }
            });
    }

    /// `clavier` : le bouton « Réglages » du menu reprend le focus.
    fn fermer_les_reglages(&mut self, ctx: &egui::Context, clavier: bool) {
        if self.view != View::Settings {
            return;
        }
        if clavier {
            ctx.data_mut(|d| d.insert_temp(id().with("focus"), IMAGES_FOCUS));
        }
        ctx.memory_mut(|m| m.stop_text_input());
        self.go_back(ctx);
    }

    /// Échap ferme d'abord une liste, puis vide la recherche, puis ferme. Ctrl K : la recherche. La touche du son sert toujours.
    fn touches_des_reglages(&mut self, ctx: &egui::Context, e: &mut Etat) {
        use egui::{Key, Modifiers};
        if self.capture_shortcut.is_some() {
            self.saisir_un_raccourci(ctx, e);
            return;
        }
        if egui::Popup::is_any_open(ctx) {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
            e.chercher = true;
            ctx.memory_mut(|m| m.request_focus(id_champ()));
        }
        let muet = self.shortcut_key("mute");
        if !ctx.text_edit_focused()
            && muet.is_some_and(|m| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, m)))
        {
            self.couper_ce_qui_joue();
        }
        if !ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            return;
        }
        // Un autre champ, ou un curseur qu'on glisse : Échap était pour lui.
        let pris = ctx.data(|d| d.get_temp(id_echap_pris())).unwrap_or(false);
        if pris && !e.au_champ {
            return;
        }
        if !self.settings_query.is_empty() || e.chercher {
            self.settings_query.clear();
            (e.chercher, e.en_haut) = (false, true);
        } else if e.confirme.take().is_none() {
            self.fermer_les_reglages(ctx, c::mode_clavier());
        }
    }

    /// La prochaine touche devient le raccourci ; Échap garde l'ancien. Rien d'autre ne la reçoit.
    fn saisir_un_raccourci(&mut self, ctx: &egui::Context, e: &mut Etat) {
        let touche = ctx.input_mut(|i| {
            let mut touche = None;
            i.events.retain(|ev| {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = ev
                {
                    if !modifiers.ctrl && !modifiers.alt && !modifiers.command {
                        touche = touche.or(Some(*key));
                    }
                }
                !matches!(ev, egui::Event::Key { .. } | egui::Event::Text(_))
            });
            touche
        });
        let Some(touche) = touche else { return };
        // Elles passent d'un bouton à l'autre et les pressent : on attend une autre touche.
        if matches!(touche, egui::Key::Tab | egui::Key::Enter) {
            self.dire(tr("Cette touche sert déjà à se déplacer dans Velka."));
            return;
        }
        let Some(action) = self.capture_shortcut.take() else {
            return;
        };
        if touche == egui::Key::Escape {
            return;
        }
        // Celle qui la perd se montre : sa ligne dit « Aucun ».
        let perdue = SHORTCUTS
            .iter()
            .find(|(autre, _, _)| *autre != action && self.shortcut_key(autre) == Some(touche));
        if let Some((_, nom, _)) = perdue {
            e.montrer = Some((nom, ctx.input(|i| i.time), false));
        }
        self.affecter_raccourci(action, touche);
    }

    fn fenetre_des_reglages(&mut self, ui: &mut Ui, ctx: &egui::Context, r: Rect, e: &mut Etat) {
        let pal = style::palette();
        let coins = CornerRadius::same(style::R_PAGE);
        let p = ui.painter().clone();
        p.add(style::ombre().as_shape(r, coins));
        p.rect_filled(r, coins, pal.fond);
        // Tab commence ici, pas aux boutons de la fenêtre.
        ui.interact(
            Rect::from_min_size(r.min, Vec2::ZERO),
            id().with("debut"),
            Sense::focusable_noninteractive(),
        )
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Dialog, true, tr("Réglages")));
        let etroite = r.width() < ETROITE;
        let mut page = r;
        if !etroite {
            let (colonne, reste) = r.split_left_right_at_x(r.left() + COLONNE);
            page = reste;
            let gauche = CornerRadius {
                ne: 0,
                se: 0,
                ..coins
            };
            p.rect_filled(colonne, gauche, pal.cote);
            super::dans(ui, colonne, |ui| self.colonne_des_reglages(ui, colonne, e));
        }
        if !style::clair() || style::contraste_eleve() {
            let trait_ = egui::Stroke::new(style::TRAIT, pal.trait_);
            p.rect_stroke(r, coins, trait_, egui::StrokeKind::Outside);
        }
        let (tete, corps) = page.split_top_bottom_at_y(page.top() + TETE);
        let passe = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(id().with("dessinés"), passe));
        super::dans(ui, tete, |ui| {
            self.tete_des_reglages(ui, ctx, tete, etroite, e);
        });
        super::dans(ui, corps, |ui| self.corps_des_reglages(ui, ctx, corps, e));
    }

    /// Titre, recherche et sections.
    fn colonne_des_reglages(&mut self, ui: &mut Ui, r: Rect, e: &mut Etat) {
        let dedans = r.shrink2(vec2(style::E12, style::E20));
        let titre = pos2(dedans.left() + style::E10, dedans.top() + style::E16);
        let l = dedans.width() - style::E20;
        let encre = style::palette().texte;
        c::ligne(
            ui.painter(),
            titre,
            tr("Réglages"),
            Texte::Section,
            encre,
            l,
        );
        let champ = Rect::from_min_size(
            pos2(dedans.left(), titre.y + style::E24 + style::E4),
            vec2(dedans.width(), style::H_BOUTON),
        );
        self.champ_des_reglages(ui, champ, style::survol(1.0), e);
        let liste = Rect::from_min_max(pos2(r.left(), champ.bottom() + style::E10), r.max);
        super::dans(ui, liste, |ui| {
            let cherche = !self.settings_query.trim().is_empty();
            egui::ScrollArea::vertical()
                .id_salt("sections")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let marge = egui::Margin {
                        left: style::E12 as i8,
                        right: style::E12 as i8,
                        top: 0,
                        bottom: style::E12 as i8,
                    };
                    egui::Frame::NONE.inner_margin(marge).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = style::ENTRE_LIGNES;
                        for (i, icone) in (0u8..).zip(ICONES) {
                            let nom = tr(SETTINGS_TABS[usize::from(i)]);
                            let ouverte = !cherche && self.settings_tab == i;
                            let rep = c::ligne_nav(ui, icone, nom, ouverte, false);
                            if rep.gained_focus() {
                                rep.scroll_to_me(None);
                            }
                            if rep.clicked() {
                                self.ouvrir_une_section(i, e);
                            }
                        }
                    });
                });
        });
    }

    fn ouvrir_une_section(&mut self, i: u8, e: &mut Etat) {
        self.settings_tab = i;
        self.settings_query.clear();
        self.capture_shortcut = None;
        (e.confirme, e.montrer) = (None, None);
        (e.chercher, e.en_haut) = (false, true);
    }

    fn champ_des_reglages(&mut self, ui: &mut Ui, r: Rect, fond: egui::Color32, e: &mut Etat) {
        let avant = self.settings_query.clone();
        let nom = tr("Rechercher un réglage");
        c::champ_de_recherche(ui, r, id_champ(), &mut self.settings_query, nom, fond);
        if avant != self.settings_query {
            e.en_haut = true;
            e.confirme = None;
            self.capture_shortcut = None;
        }
    }

    /// Le nom de la section et la croix. Fenêtre étroite : le menu des sections, ou le champ de recherche.
    fn tete_des_reglages(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        r: Rect,
        etroite: bool,
        e: &mut Etat,
    ) {
        let mut ligne = r;
        ligne.min += vec2(style::MARGE, style::E12);
        ligne.max.x -= style::E12;
        let cherche = !self.settings_query.trim().is_empty();
        let champ = etroite && (e.chercher || cherche);
        let mut fermer = false;
        let boutons = c::rangee(ui, ligne, true, |ui| {
            fermer =
                c::bouton_rond(ui, Role::Discret, Icone::Fermer, false, tr("Fermer")).clicked();
            let nom = tr("Rechercher un réglage");
            if etroite
                && !champ
                && c::bouton_rond(ui, Role::Discret, Icone::Recherche, false, nom).clicked()
            {
                e.chercher = true;
                ctx.memory_mut(|m| m.request_focus(id_champ()));
            }
        });
        if fermer {
            self.capture_shortcut = None;
            self.fermer_les_reglages(ctx, c::mode_clavier());
        }
        let mut place = ligne;
        place.max.x = boutons.left() - style::E12;
        if champ {
            let zone = Rect::from_center_size(place.center(), vec2(place.width(), style::H_BOUTON));
            self.champ_des_reglages(ui, zone, style::palette().puce, e);
            // Vidé et quitté : le nom de la section revient.
            let au_champ = ctx.memory(|m| m.has_focus(id_champ()));
            if e.au_champ && !au_champ && self.settings_query.is_empty() {
                e.chercher = false;
            }
            return;
        }
        let section = usize::from(self.settings_tab).min(SETTINGS_TABS.len() - 1);
        if !etroite {
            let t = if cherche {
                tr("Résultats de la recherche")
            } else {
                tr(SETTINGS_TABS[section])
            };
            let encre = style::palette().texte;
            let g = place.left_center();
            c::ligne(ui.painter(), g, t, Texte::Section, encre, place.width());
            return;
        }
        c::rangee(ui, place, false, |ui| {
            let nom = tr(SETTINGS_TABS[section]);
            let b = c::bouton_de_section(ui, ICONES[section], nom);
            let mut choisie = None;
            c::menu_de(
                &b,
                LARGEUR_MENU,
                false,
                egui::RectAlign::BOTTOM_START,
                |ui| {
                    let h = ctx.content_rect().bottom() - b.rect.bottom() - 2.0 * style::E24;
                    egui::ScrollArea::vertical().max_height(h).show(ui, |ui| {
                        for (i, icone) in (0u8..).zip(ICONES) {
                            let nom = tr(SETTINGS_TABS[usize::from(i)]);
                            let ici = usize::from(i) == section;
                            if c::ligne_menu(ui, Some(icone), nom, Some(ici)).clicked() {
                                choisie = Some(i);
                            }
                        }
                    });
                },
            );
            if let Some(i) = choisie {
                self.ouvrir_une_section(i, e);
            }
        });
    }

    /// La section ouverte, ou les résultats : ce qui défile.
    fn corps_des_reglages(&mut self, ui: &mut Ui, ctx: &egui::Context, r: Rect, e: &mut Etat) {
        let requete = self.settings_query.trim().to_owned();
        let mut zone = egui::ScrollArea::vertical()
            .id_salt("corps des réglages")
            .scroll_bar_rect(style::defilement_dans(r, style::R_PAGE))
            .auto_shrink([false, false]);
        if std::mem::take(&mut e.en_haut) {
            zone = zone.vertical_scroll_offset(0.0);
            ctx.request_repaint();
        }
        let sortie = zone.show(ui, |ui| {
            let marge = egui::Margin {
                left: style::MARGE as i8,
                right: style::MARGE as i8,
                top: 0,
                bottom: style::E24 as i8,
            };
            egui::Frame::NONE.inner_margin(marge).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if requete.is_empty() {
                    self.section_ui(ui, ctx, e);
                } else {
                    self.resultats_ui(ui, ctx, &requete, e);
                }
            });
        });
        let y = sortie.state.clamped_offset().y;
        let reste = sortie.content_size.y - sortie.inner_rect.height() - y;
        let fond = style::palette().fond;
        // Sans mordre sur les coins ronds de la fenêtre.
        let vue = r.shrink2(vec2(style::MARGE - style::E4, 0.0));
        c::fondre_les_bords(ui.painter(), vue, [y > 0.0, reste > 1.0], fond);
    }

    fn section_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, e: &mut Etat) {
        let section = self.settings_tab;
        let groupes = lignes::GROUPES.iter().filter(|g| g.section == section);
        for (n, g) in groupes.enumerate() {
            let haut = if n == 0 { style::E8 } else { ENTRE_GROUPES };
            ui.add_space(haut);
            // Déjà dit, juste au-dessus par la section ou juste dessous par la ligne.
            let repete = g.titre == SETTINGS_TABS[usize::from(section)] || g.lignes == [g.titre];
            if n > 0 || !repete {
                c::titre_de_reglages(ui, tr(g.titre), false);
                ui.add_space(style::E8);
            }
            self.groupe_ui(ui, ctx, g.lignes, e);
        }
    }

    /// Les vraies lignes, groupées par section, la mieux trouvée d'abord. Le nom d'une section y mène.
    fn resultats_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, requete: &str, e: &mut Etat) {
        let mut sections: Vec<(u8, Vec<&'static str>)> = Vec::new();
        for (nom, section) in search(requete) {
            let rang = sections.iter().position(|(s, _)| *s == section);
            let rang = rang.unwrap_or_else(|| {
                sections.push((section, Vec::new()));
                sections.len() - 1
            });
            for l in lignes::lignes_de(nom) {
                let l = self.ligne_ou_parent(l);
                let (_, vues) = &mut sections[rang];
                if self.ligne_visible(l) && !vues.contains(&l) {
                    vues.push(l);
                }
            }
        }
        sections.retain(|(_, l)| !l.is_empty());
        if sections.is_empty() {
            let phrase = tr("Essayez un autre mot, comme « son » ou « chat ».");
            c::message(ui, tr("Aucun réglage trouvé."), phrase, None, 0.0);
            return;
        }
        let mut choisie = None;
        for (n, (section, noms)) in sections.iter().enumerate() {
            ui.add_space(if n == 0 { style::E8 } else { ENTRE_GROUPES });
            let titre = tr(SETTINGS_TABS[usize::from(*section)]);
            if c::titre_de_reglages(ui, titre, true) {
                choisie = Some((*section, noms[0]));
            }
            ui.add_space(style::E8);
            self.groupe_ui(ui, ctx, noms, e);
        }
        // Une fois les résultats dessinés : sinon c'est ici que la ligne serait montrée, pas dans sa section.
        if let Some((section, nom)) = choisie {
            self.ouvrir_une_section(section, e);
            e.en_haut = false;
            e.montrer = Some((nom, ctx.input(|i| i.time), true));
        }
    }

    fn groupe_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, noms: &[&'static str], e: &mut Etat) {
        c::panneau(ui, |ui| {
            let visibles = noms.iter().filter(|l| self.ligne_visible(l));
            let visibles: Vec<&'static str> = visibles.copied().collect();
            for (i, nom) in visibles.into_iter().enumerate() {
                if i > 0 {
                    c::separer(ui);
                }
                let haut = ui.cursor().min;
                ui.push_id(nom, |ui| self.ligne_ui(ui, ctx, nom, e));
                if let Some((l, _, defiler)) = &mut e.montrer {
                    if *l == nom && std::mem::take(defiler) {
                        let bas = pos2(ui.max_rect().right(), ui.cursor().top());
                        let ligne = Rect::from_min_max(haut, bas);
                        ui.scroll_to_rect(ligne, Some(egui::Align::Center));
                    }
                }
            }
        });
    }

    /// « Se connecter » d'ailleurs, ou un lien d'une ligne à une autre.
    fn montrer_une_ligne(&mut self, ctx: &egui::Context, nom: &'static str, e: &mut Etat) {
        let g = lignes::GROUPES.iter().find(|g| g.lignes.contains(&nom));
        self.ouvrir_une_section(g.map_or(TAB_GENERAL, |g| g.section), e);
        e.en_haut = false;
        e.montrer = Some((nom, ctx.input(|i| i.time), true));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Au milieu, jamais sous les boutons de la fenêtre, à toutes les tailles.
    #[test]
    fn place_de_la_fenetre() {
        for (l, h) in [
            (1200.0, 709.0),
            (671.0, 438.0),
            (1007.0, 480.0),
            (1745.0, 982.0),
        ] {
            let ecran = Rect::from_min_size(egui::Pos2::ZERO, vec2(l, h));
            let r = place(ecran);
            assert!(r.width() <= TAILLE.x && r.height() <= TAILLE.y, "{l} x {h}");
            assert!(
                ecran.shrink(style::E24 - 0.1).contains_rect(r),
                "{l} x {h} : {r:?}"
            );
            assert!((r.center().x - ecran.center().x).abs() < 0.6);
            let boutons = Rect::from_min_max(
                pos2(l - titre::largeur_des_boutons(), 0.0),
                pos2(l, style::H_PRINCIPAL),
            );
            assert!(crate::cadre::MACOS || !r.intersects(boutons), "{l} x {h}");
        }
    }
}
