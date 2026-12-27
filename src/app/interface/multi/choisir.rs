//! Multistream sans live, ou avec ses lives en fond : choisir jusqu'à quatre chaînes en direct, relancer un groupe, ou chercher une chaîne.
use super::groupes::Demande;
use crate::app::interface::composants::{self as c, Role};
use crate::app::interface::icones::Icone;
use crate::app::interface::recherche;
use crate::app::interface::style::{self, Texte};
use crate::app::logique::accueil::LiveInfo;
use crate::app::logique::multi::MULTI_MAX;
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{vec2, Ui, Vec2};

/// Chaînes en direct proposées au plus.
const PROPOSEES: usize = 24;
const LARGEUR_GROUPE: f32 = 260.0;
/// Place de « Ajouter », en bas de la page.
const PIED: f32 = style::H_BOUTON + 2.0 * style::E12;

/// Coche ou décoche `login` ; une fois quatre chaînes cochées, les autres ne se cochent plus.
fn cocher(choisies: &mut Vec<String>, login: &str) {
    if let Some(i) = choisies.iter().position(|l| l == login) {
        choisies.remove(i);
    } else if choisies.len() < MULTI_MAX {
        choisies.push(login.to_owned());
    }
}

impl VelkaApp {
    pub(in crate::app::interface) fn multi_vide_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let cle = egui::Id::unique("multistream_a_ajouter");
        // Ce qui joue est coché d'avance : sinon il s'arrêterait sans prévenir.
        let direct = |w: &&Watch| w.vod.is_none() && !matches!(w.state, WatchState::Error(_));
        let regarde = self.watch.as_ref().filter(direct).map(|w| w.login.clone());
        let en_fond = self.multi_nombre() > 0;
        let mut jouent: Vec<String> = if self.multi.is_empty() {
            self.multi_saved.clone()
        } else {
            self.multi.iter().map(|s| s.login.clone()).collect()
        };
        jouent.extend(regarde.clone().filter(|l| !jouent.contains(l)));
        jouent.truncate(MULTI_MAX);
        let (mut choisies, vus): (Vec<String>, Vec<String>) =
            ctx.data(|d| d.get_temp(cle)).unwrap_or_default();
        if super::vient_de_s_ouvrir(ctx, "choix") || vus != jouent {
            choisies.retain(|l| !vus.contains(l) && !jouent.contains(l));
            choisies.splice(0..0, jouent.iter().cloned());
            choisies.truncate(MULTI_MAX);
        }
        let mut noms = self.multi_suggestions(PROPOSEES);
        for l in &jouent {
            if !noms.contains(l) {
                noms.push(l.clone());
            }
        }
        let mut lives = self.live_infos(noms, true);
        // Personne d'autre de connu en direct : dessous, les lives populaires, comme à l'accueil.
        let mut populaires = Vec::new();
        if lives.iter().all(|v| jouent.contains(&v.login)) && !self.lives_en_attente() {
            populaires = self.live_populaires(ctx);
            populaires.retain(|v| !lives.iter().any(|l| l.login == v.login));
        }
        for l in [&mut lives, &mut populaires] {
            l.sort_by_key(|v| std::cmp::Reverse(v.viewers));
        }
        let la = |l: &String| lives.iter().chain(&populaires).any(|v| v.login == *l);
        choisies.retain(la);
        // Un live qui joue et n'est pas proposé (son statut n'est pas encore connu) n'a pas de coche à comparer.
        let coches: Vec<String> = jouent.iter().filter(|l| la(l)).cloned().collect();

        let mut page = ui.max_rect();
        // Les mêmes qu'en fond : rien à ajouter, le menu y ramène.
        let pareil = choisies.len() == coches.len() && choisies.iter().all(|l| coches.contains(l));
        let montrer = if pareil {
            !en_fond && !coches.is_empty()
        } else {
            true
        };
        let pied = montrer.then(|| {
            let (haut, bas) = page.split_top_bottom_at_y(page.bottom() - PIED);
            page = haut;
            bas
        });
        let mut groupe: Option<Demande> = None;
        crate::app::interface::dans(ui, page, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("multistream")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let marge = egui::Margin {
                        left: style::MARGE as i8,
                        right: style::MARGE as i8,
                        top: style::MARGE as i8,
                        bottom: style::MARGE as i8,
                    };
                    egui::Frame::NONE.inner_margin(marge).show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        c::texte(ui, Texte::Vedette, tr("Multistream"));
                        ui.add_space(style::E4);
                        let t = tr("Regardez jusqu'à 4 lives en même temps.");
                        c::texte(ui, Texte::Second, t);
                        ui.add_space(style::E16);
                        let t = tr("Ajouter une chaîne");
                        if c::bouton(ui, Role::Discret, Some(Icone::Plus), t).clicked() {
                            recherche::ouvrir(ctx, true);
                        }
                        groupe = self.groupes_de_la_page(ui);
                        ui.add_space(style::MARGE);
                        self.chaines_a_cocher(ui, [&lives, &populaires], &mut choisies);
                    });
                    ui.add_space(self.reserve_du_mini(ctx));
                });
        });
        self.servir_le_groupe(ctx, groupe);
        // Celui qui joue dans le lecteur est coché d'avance : rien n'est à préparer tant qu'on n'en coche pas un autre.
        let neufs = choisies
            .iter()
            .filter(|l| !self.multi.iter().any(|s| s.login == **l))
            .count();
        let coche = choisies.iter().any(|l| !jouent.contains(l));
        self.multi_a_creer = if coche { neufs } else { 0 };
        if pied.is_some() {
            let fond = style::palette().fond;
            c::fondre_les_bords(ui.painter(), page, [false, true], fond);
        }
        if let Some(r) = pied {
            let n = choisies.len();
            // Des lives jouent déjà : on change ce qu'on regarde, on n'ajoute pas forcément.
            let (icone, t) = if en_fond {
                (Icone::Lecture, format!("{} ({n})", tr("Regarder")))
            } else {
                let t = tr("Ajouter ({n})").replace("{n}", &n.to_string());
                (Icone::Plus, t)
            };
            let r = r.shrink2(vec2(style::MARGE, 0.0));
            c::rangee(ui, r, false, |ui| {
                if n > 0 && c::bouton(ui, Role::Principal, Some(icone), &t).clicked() {
                    // Décoché, le live en cours ne revient pas dans le multistream.
                    if regarde.as_ref().is_some_and(|l| !choisies.contains(l)) {
                        self.stop_watch(ctx);
                    }
                    // Les lives en fond qui restent cochés continuent, les autres s'arrêtent.
                    self.multi_saved.clear();
                    self.multi_saved_audio.clear();
                    let decoches = |s: &&multi::Slot| !choisies.contains(&s.login);
                    let decoches: Vec<u64> =
                        self.multi.iter().filter(decoches).map(|s| s.id).collect();
                    for id in decoches {
                        self.multi_remove(id);
                    }
                    choisies.retain(|l| !self.multi.iter().any(|s| s.login == *l));
                    self.multi_ajouter_tous(std::mem::take(&mut choisies));
                }
                // Ce qui joue reste coché.
                if !pareil && c::bouton(ui, Role::Discret, None, tr("Annuler")).clicked() {
                    choisies = coches;
                }
            });
        }
        ctx.data_mut(|d| d.insert_temp(cle, (choisies, jouent)));
    }

    fn groupes_de_la_page(&mut self, ui: &mut Ui) -> Option<Demande> {
        let n = self.settings.multi_groupes.len();
        if n == 0 {
            return None;
        }
        let mut demande = None;
        ui.add_space(style::MARGE);
        c::texte(ui, Texte::Section, tr("Groupes"));
        ui.add_space(style::E16);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(style::E8);
            for i in 0..n {
                let d = self.ligne_du_groupe(ui, LARGEUR_GROUPE, i, true);
                demande = demande.or(d);
            }
        });
        demande
    }

    fn chaines_a_cocher(
        &mut self,
        ui: &mut Ui,
        [siens, populaires]: [&[LiveInfo]; 2],
        choisies: &mut Vec<String>,
    ) {
        let attente = self.lives_en_attente() || self.populaires_en_attente();
        let attente =
            siens.is_empty() && populaires.is_empty() && attente && !self.twitch_injoignable;
        let reserve = self.reserve_du_mini(ui.ctx());
        let rien = siens.is_empty() && populaires.is_empty();
        if rien && self.twitch_injoignable {
            let t = tr("Impossible de joindre Twitch. Vérifiez votre connexion.");
            let action = (Some(Icone::Actualiser), tr("Réessayer"));
            if c::message(ui, t, "", Some(action), reserve) {
                self.actualiser_lives();
            }
            return;
        }
        if rien && !attente {
            let t = tr("Aucun favori en direct pour le moment.");
            let suite = tr("Ajoutez une chaîne pour commencer.");
            c::message(ui, t, suite, None, reserve);
            return;
        }
        let (a_soi, en_ce_moment) = (tr("Vos chaînes en direct"), tr("Populaires en ce moment"));
        let premier = if !siens.is_empty() || attente {
            a_soi
        } else {
            en_ce_moment
        };
        c::texte(ui, Texte::Section, premier);
        ui.add_space(style::E4);
        let t = tr("Choisissez jusqu'à {n} lives.").replace("{n}", &MULTI_MAX.to_string());
        c::texte(ui, Texte::Second, &t);
        ui.add_space(style::E16);
        if attente {
            let a = c::page_en_route(ui.ctx(), "lives", c::Rythme::PAGE);
            c::grille(ui, 6, |ui, l, _| c::carte_attente(ui, l, &a));
            return;
        }
        if siens.is_empty() {
            return grille_a_cocher(ui, populaires, choisies);
        }
        grille_a_cocher(ui, siens, choisies);
        if !populaires.is_empty() {
            ui.add_space(style::MARGE);
            c::texte(ui, Texte::Section, en_ce_moment);
            ui.add_space(style::E16);
            ui.push_id("populaires", |ui| grille_a_cocher(ui, populaires, choisies));
        }
    }
}

fn grille_a_cocher(ui: &mut Ui, lives: &[LiveInfo], choisies: &mut Vec<String>) {
    let complet = choisies.len() >= MULTI_MAX;
    c::grille(ui, lives.len(), |ui, l, i| {
        let v = &lives[i];
        let choisie = choisies.contains(&v.login);
        let carte = c::Carte {
            apercu: v.thumb,
            photo: v.avatar,
            titre: &v.title,
            nom: &v.login,
            jeu: &v.game,
            spectateurs: v.viewers,
            contour: if choisie {
                c::Contour::Toujours
            } else {
                c::Contour::SousLaSouris
            },
        };
        // Quatre chaînes cochées : les autres attendent qu'une place se libère.
        ui.add_enabled_ui(choisie || !complet, |ui| {
            let r = c::carte(ui, l, &carte);
            c::case(ui, &r, choisie, &v.login);
            if r.clicked() {
                cocher(choisies, &v.login);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quatre_chaines_au_plus() {
        let mut v = Vec::new();
        for l in ["a", "b", "c", "d", "e"] {
            cocher(&mut v, l);
        }
        assert_eq!(v, ["a", "b", "c", "d"]);
        cocher(&mut v, "b");
        cocher(&mut v, "e");
        assert_eq!(v, ["a", "c", "d", "e"], "une place libérée se reprend");
    }
}
