//! Réglages qui ne sont pas une simple ligne : thèmes, couleurs, compte, composants, mises à jour, et ce qui se confirme.
use super::lignes::a_part;
use super::{Etat, FAIT};
use crate::app::interface::composants::{self as c, Reglage, Role};
use crate::app::interface::style::{self, Texte};
use crate::app::logique::maj::UpdateCheck;
use crate::app::logique::recherche::theme_names;
use crate::app::*;
use crate::i18n::tr;
use crate::tools::{ToolsCheck, UpdateState};
use eframe::egui::{pos2, vec2, Rect, Sense, Ui, Vec2};

const ENTRE_THEMES: f32 = style::E16;
const COULEUR: f32 = 32.0;
const PROGRESSION: f32 = 140.0;
const LARGEUR_CHAMP: f32 = 420.0;
/// Entre deux informations d'une même phrase : l'espace de `cote_a_cote`, qui laisse passer à la ligne.
const ESPACE: &str = "\u{a0}\u{a0}\u{a0}\u{a0} ";

impl Etat {
    /// Heure à laquelle cette ligne a été demandée.
    pub(super) fn montree(&self, nom: &str) -> Option<f64> {
        self.montrer.filter(|(l, _, _)| *l == nom).map(|m| m.1)
    }
}

/// Contenu libre d'un panneau : ses marges, et des éléments l'un sous l'autre.
fn bloc(ui: &mut Ui, contenu: impl FnOnce(&mut Ui)) {
    let marge = egui::Margin::symmetric(0, style::E16 as i8);
    egui::Frame::NONE.inner_margin(marge).show(ui, |ui| {
        ui.set_width(ui.available_width());
        contenu(ui);
    });
}

impl VelkaApp {
    pub(super) fn themes_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, _e: &mut Etat) {
        let noms = theme_names();
        let mut voulu = None;
        bloc(ui, |ui| {
            let n = noms.len() as f32;
            let large = ui.available_width();
            let l = (large - (n - 1.0) * ENTRE_THEMES) / n;
            let h = c::hauteur_d_apercu(l);
            let (r, _) = ui.allocate_exact_size(vec2(large, h), Sense::hover());
            for (i, nom) in (0u8..).zip(noms) {
                let x = r.left() + f32::from(i) * (l + ENTRE_THEMES);
                let place = Rect::from_min_size(pos2(x, r.top()), vec2(l, h));
                let ici = self.settings.theme == i;
                if c::apercu_de_theme(ui, place, nom, i, ici).clicked() && !ici {
                    voulu = Some(i);
                }
            }
        });
        if let Some(i) = voulu {
            self.settings.theme = i;
            apply_access(ctx, &self.settings);
            ctx.request_repaint();
        }
    }

    pub(super) fn couleurs_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, _e: &mut Etat) {
        let nom_de = |n: u8| {
            let couleur = usize::from(n).checked_sub(1);
            let couleur = couleur.and_then(|i| style::COULEURS.get(i));
            tr(couleur.map_or("Neutre", |c| c.0))
        };
        bloc(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(style::E12);
                for n in 0..=style::COULEURS.len() as u8 {
                    let ici = self.settings.couleur == n;
                    if c::pastille_de_couleur(ui, COULEUR, nom_de(n), n, ici).clicked() {
                        self.settings.couleur = n;
                        ctx.request_repaint();
                    }
                }
            });
            ui.add_space(style::E12);
            c::texte(ui, Texte::Second, nom_de(self.settings.couleur));
        });
    }

    /// Question à la place de la ligne : « Annuler » d'abord. Rend vrai si on confirme.
    fn question_ui(ui: &mut Ui, question: &str, action: &str, e: &mut Etat) -> bool {
        let mut oui = false;
        bloc(ui, |ui| {
            c::texte(ui, Texte::Corps, question);
            ui.add_space(style::E12);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(style::E8);
                if c::bouton(ui, Role::Panneau, None, tr("Annuler")).clicked() {
                    e.confirme = None;
                }
                if c::bouton(ui, Role::Principal, None, action).clicked() {
                    e.confirme = None;
                    oui = true;
                }
            });
        });
        oui
    }

    pub(super) fn confirmation_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        nom: &str,
        e: &mut Etat,
    ) {
        if nom == "Réinitialiser" {
            let t = tr("Tout remettre à zéro ? Réglages, favoris et historique seront perdus.");
            if Self::question_ui(ui, t, tr("Oui, réinitialiser"), e) {
                self.reset_all(ctx);
            }
        } else {
            let t = tr("Tout supprimer ? Outils, réglages, historique et cache seront effacés définitivement.");
            if Self::question_ui(ui, t, tr("Oui, désinstaller"), e) && !a_part() {
                self.uninstall(ctx);
            }
        }
    }

    // ---------- Compte ----------

    pub(super) fn compte_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, e: &mut Etat) {
        const COMPTE: &str = "Compte Twitch";
        let montree = e.montree(COMPTE);
        if self.connected() {
            let nom = format!(
                "{} {}",
                tr("Connecté en tant que"),
                self.settings.account_login
            );
            let sortir = tr("Se déconnecter");
            if e.confirme == Some(COMPTE) {
                let t = tr("Confirmer la déconnexion");
                if Self::question_ui(ui, t, sortir, e) {
                    self.logout();
                }
                return;
            }
            let suivies = match self.follows_state {
                FollowsState::Ready => {
                    let n = c::nombre(self.followed.len() as u64);
                    format!("{n} {}", tr("chaînes suivies sur Twitch chargées."))
                }
                FollowsState::NeedsReconnect => {
                    tr("Pour charger vos chaînes suivies, déconnectez-vous puis reconnectez-vous.")
                        .to_owned()
                }
                FollowsState::Failed => {
                    tr("Impossible de charger vos chaînes suivies pour le moment.").to_owned()
                }
                _ if !self.settings.show_follows => String::new(),
                _ => tr("Chargement de vos chaînes suivies…").to_owned(),
            };
            let mut precision = format!("{} {suivies}", tr("Vous pouvez écrire dans le chat."));
            if crate::config::secrets_unsaved() {
                let t = tr("La connexion Twitch n'a pas pu être enregistrée de façon sécurisée (trousseau du système indisponible) : elle sera perdue à la fermeture de Velka.");
                precision = format!("{precision}\n{t}");
            }
            let attend = self.settings.show_follows
                && matches!(
                    self.follows_state,
                    FollowsState::Idle | FollowsState::Loading
                );
            let place = if attend {
                PROGRESSION + style::E16
            } else {
                0.0
            };
            let r = Reglage {
                precision: precision.trim_end(),
                commande: c::largeur_bouton(ui, Role::Panneau, false, sortir) + place,
                montree,
                ..Reglage::new(&nom)
            };
            c::ligne_de_reglage(ui, &r, |ui| {
                if attend {
                    estimee(ui, "chaînes suivies");
                    ui.add_space(place - PROGRESSION - ui.spacing().item_spacing.x);
                }
                if c::bouton(ui, Role::Panneau, None, sortir).clicked() {
                    e.confirme = Some(COMPTE);
                }
            });
            return;
        }
        if let Some(code) = self.auth_code.clone() {
            let (mut rouvrir, mut annuler) = (false, false);
            bloc(ui, |ui| {
                let t = tr("Une page Twitch s'est ouverte. Vérifiez ce code, puis cliquez sur « Autoriser » :");
                c::texte(ui, Texte::Corps, t);
                ui.add_space(style::E12);
                c::texte(ui, Texte::Vedette, &code.user_code);
                ui.add_space(style::E12);
                c::texte(
                    ui,
                    Texte::Second,
                    tr("En attente de votre accord sur Twitch…"),
                );
                ui.add_space(style::E16);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(style::E8);
                    let t = tr("Rouvrir la page Twitch");
                    rouvrir = c::bouton(ui, Role::Panneau, None, t).clicked();
                    annuler = c::bouton(ui, Role::Panneau, None, tr("Annuler")).clicked();
                });
            });
            if rouvrir {
                ctx.open_url(egui::OpenUrl::new_tab(code.verification_uri));
            }
            if annuler {
                self.cancel_login();
            }
            return;
        }
        // Le bouton répond tout de suite, et un échec dit pourquoi, sous la phrase.
        let en_cours = self.auth_cancel.is_some();
        let avis = self.login_notice(ctx).map(|(t, _)| t).unwrap_or_default();
        let (nom, precision, bouton, role) = if !crate::auth::available() {
            let t = tr("La connexion Twitch n'est pas disponible dans cette version.");
            (
                tr("Connectez-vous pour écrire dans le chat."),
                t,
                "",
                Role::Panneau,
            )
        } else if en_cours {
            (tr("Connexion à Twitch…"), "", tr("Annuler"), Role::Panneau)
        } else {
            (
                tr("Connectez-vous pour écrire dans le chat."),
                avis.as_str(),
                tr("Se connecter avec Twitch"),
                Role::Principal,
            )
        };
        let r = Reglage {
            precision,
            commande: if bouton.is_empty() {
                0.0
            } else {
                c::largeur_bouton(ui, role, false, bouton)
            },
            montree,
            ..Reglage::new(nom)
        };
        let mut clic = false;
        c::ligne_de_reglage(ui, &r, |ui| {
            clic = c::bouton(ui, role, None, bouton).clicked();
        });
        if clic && en_cours {
            self.cancel_login();
        } else if clic {
            self.start_login(ctx);
        }
    }

    // ---------- Composants ----------

    /// Un composant : sa version, ce qui est disponible, et l'action qui convient à son état.
    pub(super) fn composant_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        tool: Tool,
        e: &mut Etat,
    ) {
        // À l'ouverture de la section, et quand un chemin a changé.
        if self.tools_check == ToolsCheck::Idle {
            self.start_tools_check(ctx, false);
        }
        #[derive(PartialEq)]
        enum Faire {
            Installer,
            Verifier,
            Redemarrer,
        }
        let statut = self.rows.iter().find(|r| r.tool == tool);
        let statut = statut.map_or(ToolStatus::Missing, |r| r.status.clone());
        let rapport = match &self.tools_check {
            ToolsCheck::Done(v) => v.iter().find(|r| r.tool == tool).cloned(),
            _ => None,
        };
        let verifie = matches!(self.tools_check, ToolsCheck::Idle | ToolsCheck::Checking);
        let echec = self.tool_errors.iter().find(|(t, _)| *t == tool);
        let echec = echec.map(|(_, m)| m.clone());
        let mut avance = None;
        let mut faire: Option<(&str, Role, Faire)> = None;
        let mut morceaux: Vec<String> = Vec::new();
        let versions = rapport.as_ref().filter(|r| r.state != UpdateState::Custom);
        if let Some(r) = versions.filter(|_| !matches!(statut, ToolStatus::Missing)) {
            let ici = r.installed.as_deref().unwrap_or(tr("Version inconnue"));
            morceaux.push(format!("{} {ici}", tr("Installée :")));
            if r.state == UpdateState::Outdated {
                morceaux.push(format!("{} {}", tr("Disponible :"), r.latest));
            }
        }
        if tool == Tool::Streamlink && self.maj_streamlink.essai {
            morceaux.push(tr("À l'essai").to_owned());
        }
        let etat = rapport.as_ref().map(|r| r.state);
        match &statut {
            ToolStatus::Installing(f, m) => {
                morceaux = vec![m.clone()];
                avance = Some(*f);
            }
            ToolStatus::Missing | ToolStatus::Failed(_) => {
                morceaux = vec![match &statut {
                    ToolStatus::Failed(m) => m.clone(),
                    _ => tr("Non installé").to_owned(),
                }];
                faire = Some((tr("Installer"), Role::Principal, Faire::Installer));
            }
            ToolStatus::Ready if verifie => morceaux.push(tr("Vérification…").to_owned()),
            ToolStatus::Ready => match etat {
                Some(UpdateState::Outdated | UpdateState::Missing) => {
                    let occupee = tool == Tool::Libmpv && self.libmpv_utilisee();
                    faire = Some(if occupee {
                        let t = tr("Utilisée en ce moment : redémarrez l'application pour la mettre à jour.");
                        morceaux = vec![morceaux.join(ESPACE), t.to_owned()];
                        let t = tr("Redémarrer l'application");
                        (t, Role::Panneau, Faire::Redemarrer)
                    } else {
                        (tr("Mettre à jour"), Role::Principal, Faire::Installer)
                    });
                }
                Some(UpdateState::UpToDate) => morceaux.push(tr("À jour").to_owned()),
                Some(UpdateState::Custom) => morceaux.push(tr("Chemin personnalisé").to_owned()),
                None => {
                    if let ToolsCheck::Failed(m) = &self.tools_check {
                        morceaux.push(m.clone());
                    }
                    faire = Some((tr("Réessayer"), Role::Panneau, Faire::Verifier));
                }
            },
        }
        if let Some(m) = echec.filter(|_| avance.is_none()) {
            let pret = matches!(statut, ToolStatus::Ready);
            morceaux = vec![if pret {
                let t = tr("Échec de la mise à jour, version précédente conservée :");
                format!("{t} {m}")
            } else {
                m
            }];
            if faire.as_ref().is_some_and(|f| f.2 == Faire::Installer) {
                faire = Some((tr("Réessayer"), Role::Panneau, Faire::Installer));
            }
        }
        let precision = morceaux.join(ESPACE);
        let cherche = verifie && avance.is_none() && faire.is_none();
        let r = Reglage {
            precision: &precision,
            commande: match (&avance, &faire) {
                (Some(_), _) => PROGRESSION,
                _ if cherche => PROGRESSION,
                (None, Some((t, role, _))) => c::largeur_bouton(ui, *role, false, t),
                _ => 0.0,
            },
            montree: e.montree(tool.label()),
            ..Reglage::new(tool.label())
        };
        let mut clic = false;
        let libre = !self.busy;
        c::ligne_de_reglage(ui, &r, |ui| {
            if let Some(f) = avance {
                reelle(ui, tool.label(), f);
            } else if cherche {
                estimee(ui, tool.label());
            } else if let Some((t, role, _)) = &faire {
                ui.add_enabled_ui(libre, |ui| {
                    clic = c::bouton(ui, *role, None, t).clicked();
                });
            }
        });
        match faire.filter(|_| clic) {
            Some((_, _, Faire::Installer)) => self.mettre_a_jour_outil(ctx, tool),
            Some((_, _, Faire::Verifier)) => self.start_tools_check(ctx, true),
            Some((_, _, Faire::Redemarrer)) => self.restart_to_update_tools(ctx),
            None => {}
        }
    }

    /// Pris en compte en quittant le champ, pas à chaque lettre.
    pub(super) fn chemins_ui(&mut self, ui: &mut Ui, e: &mut Etat) {
        const NOM: &str = "Chemins personnalisés (facultatif)";
        let precision = self.chemins_ignores();
        let r = Reglage {
            precision: &precision,
            aide: crate::help::lookup(tr("Composants externes")),
            commande: LARGEUR_CHAMP,
            dessous: true,
            hauteur: 2.0 * style::H_BOUTON + style::E8,
            montree: e.montree(NOM),
            ..Reglage::new(tr(NOM))
        };
        let s = &mut self.settings;
        let mut changes = false;
        c::ligne_de_reglage(ui, &r, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = style::E8;
                for (tool, chemin) in [
                    (Tool::Streamlink, &mut s.streamlink_path),
                    (Tool::Libmpv, &mut s.libmpv_path),
                ] {
                    let id = egui::Id::unique(("chemin", tool.label()));
                    changes |= champ_de_texte(ui, id, chemin, tool.file_name());
                }
            });
        });
        if changes {
            self.chemins_changes();
        }
    }

    /// Un chemin sans fichier est ignoré : on le dit, et ce qui sert à la place.
    fn chemins_ignores(&self) -> String {
        let dire = |t: &Tool| {
            let mut dit = format!("{} : {}", t.label(), tr("Fichier introuvable."));
            let pret = |r: &&ToolRow| r.tool == *t && matches!(r.status, ToolStatus::Ready);
            if self.rows.iter().any(|r| pret(&r)) {
                dit = format!(
                    "{dit} {}",
                    tr("La version de Velka est utilisée à la place.")
                );
            }
            dit
        };
        let dits: Vec<String> = self.chemins_faux.iter().map(dire).collect();
        dits.join("\n")
    }

    pub(super) fn mots_ui(&mut self, ui: &mut Ui, nom: &'static str, e: &mut Etat) {
        let r = Reglage {
            aide: crate::help::lookup(tr(nom)),
            commande: LARGEUR_CHAMP,
            dessous: true,
            montree: e.montree(nom),
            ..Reglage::new(tr(nom))
        };
        let id = egui::Id::unique(("mots", nom));
        let s = &mut self.settings;
        let (texte, exemple) = if nom == "Mots surlignés" {
            let t = tr("mot, pseudo… (séparés par des virgules)");
            (&mut s.chat_words, t)
        } else {
            let t = tr("pseudo, pseudo… (séparés par des virgules)");
            (&mut s.chat_ignores, t)
        };
        c::ligne_de_reglage(ui, &r, |ui| {
            champ_de_texte(ui, id, texte, exemple);
        });
    }

    // ---------- Mises à jour ----------

    pub(super) fn mises_a_jour_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, e: &mut Etat) {
        const NOM: &str = "Rechercher des mises à jour";
        let heure = ctx.input(|i| i.time);
        let chercher = tr("Rechercher");
        let mut installer = false;
        let (precision, bouton, role) = if let Some(f) = self.update_progress {
            let t = tr("Téléchargement de la mise à jour…");
            (format!("{t} {} %", (f * 100.0).round()), "", Role::Panneau)
        } else if self.update_inflight {
            (tr("Vérification…").to_owned(), "", Role::Panneau)
        } else if let Some(info) = &self.update_info {
            installer = true;
            match &self.update_error {
                Some(m) => {
                    let t = format!("{} {m}", tr("Mise à jour impossible :"));
                    (t, tr("Réessayer"), Role::Panneau)
                }
                None => {
                    let t = tr("Mise à jour {version} disponible");
                    let t = t.replace("{version}", &info.version);
                    (t, tr("Mettre à jour"), Role::Principal)
                }
            }
        } else {
            let t = match &self.update_check {
                UpdateCheck::Idle => "",
                UpdateCheck::Done => tr("Vous utilisez la dernière version."),
                UpdateCheck::Failed(m) if m.starts_with("réseau") => {
                    tr("Impossible de se connecter. Vérifiez votre connexion internet.")
                }
                UpdateCheck::Failed(_) => tr("La recherche de mise à jour a échoué."),
            };
            (t.to_owned(), chercher, Role::Panneau)
        };
        let avance = self.update_progress;
        let cherche = self.update_inflight;
        let r = Reglage {
            precision: &precision,
            commande: match avance {
                Some(_) => PROGRESSION,
                None if cherche => PROGRESSION,
                None if bouton.is_empty() => 0.0,
                None => c::largeur_bouton(ui, role, false, bouton),
            },
            montree: e.montree(NOM),
            ..Reglage::new(tr(NOM))
        };
        let mut clic = false;
        c::ligne_de_reglage(ui, &r, |ui| match avance {
            Some(f) => reelle(ui, NOM, f),
            None if cherche => estimee(ui, NOM),
            None => clic = c::bouton(ui, role, None, bouton).clicked(),
        });
        if clic && installer {
            self.start_update(ctx);
        } else if clic {
            e.fait = e.fait.filter(|(_, t)| heure - t < FAIT);
            self.request_update_check(ctx, true);
        }
    }
}

/// Téléchargement : son vrai avancement.
fn reelle(ui: &mut Ui, quoi: &str, part: f32) {
    let a = c::avancement_reel(ui.ctx(), egui::Id::unique(("réglages", quoi)), part);
    c::progression(ui, PROGRESSION, &a);
}

/// Réponse attendue : la barre avance au rythme habituel.
fn estimee(ui: &mut Ui, quoi: &str) {
    let cle = egui::Id::unique(("réglages", quoi));
    let etat = c::Etat::EnCours(c::Rythme::VERIFICATION);
    if let Some(a) = c::chargement(ui.ctx(), cle, etat) {
        c::progression(ui, PROGRESSION, &a);
    }
}

/// Champ sous le nom d'une ligne. Rend vrai quand on le quitte après l'avoir changé.
fn champ_de_texte(ui: &mut Ui, id: egui::Id, texte: &mut String, exemple: &str) -> bool {
    let l = LARGEUR_CHAMP.min(ui.available_width());
    let (r, _) = ui.allocate_exact_size(vec2(l, style::H_BOUTON), Sense::hover());
    let rep = c::champ(ui, r, id, texte, exemple);
    let cle = id.with("changé");
    if rep.changed() {
        ui.data_mut(|d| d.insert_temp(cle, true));
    }
    rep.lost_focus() && ui.data_mut(|d| d.remove_temp::<bool>(cle)).is_some()
}
