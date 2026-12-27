//! Outils (Streamlink, libmpv) : installation, détection et contrôle des versions.
use crate::app::*;

#[derive(Debug, Clone)]
pub enum ToolStatus {
    Missing,
    Installing(f32, String),
    Ready,
    Failed(String),
}

pub struct ToolRow {
    pub tool: Tool,
    pub status: ToolStatus,
}

/// Où en est le premier lancement.
#[derive(Debug, Clone, PartialEq)]
pub enum Etape {
    Depart,
    /// Part faite, et si le téléchargement du composant en cours est fini (il reste à le mettre en place).
    EnCours(f32, bool),
    /// `connexion` : pas de réseau ; sinon, `raison` le dit.
    Echec {
        connexion: bool,
        raison: String,
    },
    /// Tout est là, l'accueil s'ouvre.
    Finie,
}

/// Premier lancement : ce que l'installation des composants a besoin de retenir.
#[derive(Default)]
pub struct Installation {
    /// Octets à télécharger, une fois connus.
    tailles: Option<Vec<(Tool, u64)>>,
    tailles_demandees: Option<Instant>,
    /// Celles du départ de l'installation en cours : l'avancement ne change pas de compte en route.
    poids: Vec<(Tool, u64)>,
    lancee: Option<Instant>,
    pub(in crate::app) finie: Option<Instant>,
    /// Le dernier échec est une coupure.
    pub(in crate::app) coupee: bool,
    /// Coupure : dernière sonde, et si sa réponse est attendue.
    sonde: Option<(Instant, bool)>,
    /// Reprises toutes seules depuis le dernier clic.
    reprises: u32,
}

/// Un échec immédiat (pas de réseau) se verrait à peine : l'avancement reste au moins ce temps.
const VISIBLE: Duration = Duration::from_millis(700);
/// « C'est prêt » : le temps de le lire.
const PRETE: Duration = Duration::from_millis(1200);
/// Taille pas obtenue : redemandée après ce temps.
const TAILLES_APRES: Duration = Duration::from_secs(15);
/// Coupure : une sonde après ce temps, le double à chaque reprise qui échoue aussi, sans dépasser `SONDE_MAX`.
const SONDE: Duration = Duration::from_secs(5);
const SONDE_MAX: Duration = Duration::from_secs(60);

fn delai_de_sonde(reprises: u32) -> Duration {
    (SONDE * 2u32.pow(reprises.min(5))).min(SONDE_MAX)
}

/// Avancement de toute l'installation : chaque composant y compte pour ce qu'il pèse, ou autant que les autres si les tailles ne sont pas
/// connues. `true` : celui en cours est téléchargé, il reste à le mettre en place.
fn avancement(rows: &[ToolRow], poids: &[(Tool, u64)]) -> (f32, bool) {
    let (mut fait, mut total, mut pose) = (0.0, 0.0, false);
    for r in rows {
        let sien = poids.iter().find(|(t, _)| *t == r.tool).map(|(_, o)| *o);
        let p = match sien {
            Some(o) => o as f32,
            None if poids.is_empty() => 1.0,
            // Déjà là avant.
            None => 0.0,
        };
        total += p;
        fait += p * match r.status {
            ToolStatus::Ready => 1.0,
            ToolStatus::Installing(f, _) => {
                pose |= f >= tools::TELECHARGE;
                f.clamp(0.0, 1.0)
            }
            _ => 0.0,
        };
    }
    let part = if total > 0.0 { fait / total } else { 0.0 };
    (part.clamp(0.0, 1.0), pose)
}

/// Taille lisible d'un téléchargement : « 52 Mo » (au moins 1).
pub fn mega_octets(octets: u64) -> String {
    format!(
        "{}\u{a0}{}",
        octets.div_ceil(1_000_000).max(1),
        crate::i18n::tr("Mo")
    )
}

/// Une dernière version connue reste valable ce temps (évite d'interroger GitHub à chaque ouverture de « Avancé »).
const LATEST_FRESH_SECS: u64 = 300;

impl VelkaApp {
    /// Premier lancement, à chaque image : demande ce qu'il y a à télécharger, reprend seul après une coupure, puis ouvre l'accueil.
    pub(in crate::app) fn tick_installation(&mut self, ctx: &egui::Context) {
        if self.view != View::FirstRun {
            return;
        }
        let i = &self.installation;
        if let Some(t) = i.finie {
            match PRETE.checked_sub(t.elapsed()) {
                Some(reste) => ctx.request_repaint_after(reste),
                None => {
                    self.installation = Installation::default();
                    self.view = View::Home;
                }
            }
            return;
        }
        if let Some(reste) = i.lancee.and_then(|t| VISIBLE.checked_sub(t.elapsed())) {
            ctx.request_repaint_after(reste);
        }
        if self.busy || crate::app::apercu_outils() {
            return;
        }
        let passe = |t: Option<Instant>| t.is_none_or(|t| t.elapsed() >= TAILLES_APRES);
        if i.tailles.is_none() && passe(i.tailles_demandees) {
            self.demander_tailles(ctx);
        }
        let i = &mut self.installation;
        let (depuis, attendue) = *i.sonde.get_or_insert((Instant::now(), false));
        if i.coupee && !attendue && depuis.elapsed() >= delai_de_sonde(i.reprises) {
            i.sonde = Some((Instant::now(), true));
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            crate::fils::lancer(move || {
                let _ = tx.send(Msg::GithubRepond(tools::github_repond()));
                ctx.request_repaint();
            });
        }
    }

    pub(in crate::app) fn on_github_repond(&mut self, ctx: &egui::Context, oui: bool) {
        let i = &mut self.installation;
        i.sonde = Some((Instant::now(), false));
        if oui && i.coupee && !self.busy && self.view == View::FirstRun {
            i.reprises += 1;
            self.lancer_l_installation(ctx);
        }
    }

    pub(in crate::app) fn on_tailles(&mut self, t: Option<Vec<(Tool, u64)>>) {
        if t.is_some() {
            self.installation.tailles = t;
        }
    }

    pub(in crate::app) fn etape_de_l_installation(&self) -> Etape {
        let i = &self.installation;
        if i.finie.is_some() {
            return Etape::Finie;
        }
        if self.busy || i.lancee.is_some_and(|t| t.elapsed() < VISIBLE) {
            let (part, pose) = avancement(&self.rows, &i.poids);
            return Etape::EnCours(part, pose);
        }
        let raison = self.rows.iter().find_map(|r| match &r.status {
            ToolStatus::Failed(e) => Some(e.clone()),
            _ => None,
        });
        raison.map_or(Etape::Depart, |raison| Etape::Echec {
            connexion: i.coupee,
            raison,
        })
    }

    /// Ce qu'il reste à télécharger, en octets, si GitHub l'a dit.
    pub(in crate::app) fn reste_a_telecharger(&self) -> Option<u64> {
        let manque = |t: &Tool| {
            let mut rows = self.rows.iter();
            rows.any(|r| r.tool == *t && !matches!(r.status, ToolStatus::Ready))
        };
        let tailles = self.installation.tailles.as_ref()?.iter();
        let total: u64 = tailles.filter(|(t, _)| manque(t)).map(|(_, o)| o).sum();
        (total > 0).then_some(total)
    }

    /// L'opération est terminée, réussie ou non.
    pub(in crate::app) fn fin_de_l_installation(&mut self) {
        let pret = |r: &ToolRow| matches!(r.status, ToolStatus::Ready);
        if self.rows.iter().all(pret) {
            self.installation.finie = Some(Instant::now());
        } else {
            self.installation.sonde = Some((Instant::now(), false));
        }
    }

    fn demander_tailles(&mut self, ctx: &egui::Context) {
        self.installation.tailles_demandees = Some(Instant::now());
        let manquants: Vec<Tool> = self
            .rows
            .iter()
            .filter(|r| !matches!(r.status, ToolStatus::Ready))
            .map(|r| r.tool)
            .collect();
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || {
            let _ = tx.send(Msg::Tailles(tools::tailles(&manquants)));
            ctx.request_repaint();
        });
    }

    /// Installe les composants qui manquent (écran de premier lancement).
    pub(in crate::app) fn start_install(&mut self, ctx: &egui::Context) {
        self.installation.reprises = 0;
        self.lancer_l_installation(ctx);
    }

    fn lancer_l_installation(&mut self, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        let i = &mut self.installation;
        (i.lancee, i.coupee) = (Some(Instant::now()), false);
        i.poids = i.tailles.clone().unwrap_or_default();
        self.tool_errors.clear();
        let todo: Vec<Tool> = self
            .rows
            .iter()
            .filter(|r| !matches!(r.status, ToolStatus::Ready))
            .map(|r| r.tool)
            .collect();
        self.run_installs(ctx, todo);
    }

    /// Met à jour TOUS les composants qui en ont besoin (d'après la dernière vérification), l'un après l'autre.
    pub(in crate::app) fn start_tools_update(&mut self, ctx: &egui::Context) {
        if self.busy {
            return; // pas de mises à jour simultanées ni de double clic
        }
        let todo = tools::update_targets(&self.tools_check, self.libmpv_utilisee());
        self.tool_errors.clear();
        self.run_installs(ctx, todo);
    }

    /// Installe ou met à jour un seul composant ; l'erreur d'avant est oubliée, celles des autres restent.
    pub(in crate::app) fn mettre_a_jour_outil(&mut self, ctx: &egui::Context, tool: Tool) {
        if self.busy {
            return;
        }
        self.tool_errors.retain(|(t, _)| *t != tool);
        self.run_installs(ctx, vec![tool]);
    }

    fn run_installs(&mut self, ctx: &egui::Context, todo: Vec<Tool>) {
        if self.busy || todo.is_empty() {
            return;
        }
        self.busy = true;
        // Windows refuse de remplacer une libmpv chargée : les lecteurs d'avance, qui n'ont pas servi, la rendent.
        self.reserve.clear();
        self.avance.vider();
        for r in &mut self.rows {
            if todo.contains(&r.tool) {
                r.status = ToolStatus::Installing(0.0, crate::i18n::tr("Préparation…").into());
            }
        }
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        if crate::app::apercu_outils() {
            // Aperçu du design : progression simulée (environ 6 s par composant), aucun téléchargement, aucun fichier
            // écrit ; chaque composant se termine par un échec factice, l'écran reste donc affiché.
            crate::fils::lancer(move || {
                for tool in todo {
                    for step in 0..=60u32 {
                        let f = step as f32 / 60.0;
                        let _ = tx.send(Msg::Progress(
                            tool,
                            f,
                            crate::i18n::tr("Préparation…").to_string(),
                        ));
                        ctx.request_repaint();
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    let _ = tx.send(Msg::Done(
                        tool,
                        Err("Aperçu : rien n'a été téléchargé".into()),
                    ));
                }
                let _ = tx.send(Msg::Finished);
                ctx.request_repaint();
            });
            return;
        }
        crate::fils::lancer(move || {
            // Chaque composant est indépendant : l'échec de l'un n'empêche pas la mise à jour de l'autre, et garde
            // sa version précédente (voir `tools::install`).
            // Sans réseau, inutile d'attendre un second échec.
            let mut coupure: Option<tools::Echec> = None;
            for tool in todo {
                if let Some(e) = &coupure {
                    let _ = tx.send(Msg::Done(tool, Err(e.clone())));
                    continue;
                }
                let (txp, ctxp) = (tx.clone(), ctx.clone());
                let res = tools::install(tool, &move |f, m| {
                    let _ = txp.send(Msg::Progress(tool, f, m.to_string()));
                    ctxp.request_repaint();
                });
                if let Err(e) = &res {
                    crate::logging::log(&format!("Installation {tool:?} échouée : {e}"));
                    if matches!(e, tools::Echec::Connexion(_)) {
                        coupure = Some(e.clone());
                    }
                }
                let _ = tx.send(Msg::Done(tool, res));
                ctx.request_repaint();
            }
            let _ = tx.send(Msg::Finished);
            ctx.request_repaint();
        });
    }

    /// Vérifie l'état des composants : version installée (relue sur le disque) et dernière version disponible.
    /// `force` : interroge GitHub même si une version récente est déjà connue.
    pub(in crate::app) fn start_tools_check(&mut self, ctx: &egui::Context, force: bool) {
        if self.busy || matches!(self.tools_check, tools::ToolsCheck::Checking) {
            return;
        }
        self.tools_check = tools::ToolsCheck::Checking;
        let fresh = self
            .tools_latest_at
            .is_some_and(|t| t.elapsed().as_secs() < LATEST_FRESH_SECS);
        let known = if force || !fresh {
            Vec::new()
        } else {
            self.tools_latest.clone()
        };
        let customs: Vec<(Tool, String)> = Tool::ALL
            .iter()
            .map(|&t| (t, custom_path(&self.settings, t).to_string()))
            .collect();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        crate::fils::lancer(move || {
            let res = tools::check_all(&customs, &known, &tools::latest_tag);
            if let Err(e) = &res {
                crate::logging::log(&format!("Vérification des composants échouée : {e}"));
            }
            let _ = tx.send(Msg::ToolsChecked(res));
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn on_tools_checked(
        &mut self,
        ctx: &egui::Context,
        res: Result<Vec<tools::ToolReport>, String>,
    ) {
        match res {
            Ok(reports) => {
                self.tools_latest = reports.iter().map(|r| (r.tool, r.latest.clone())).collect();
                self.tools_latest_at = Some(Instant::now());
                self.tools_check = tools::ToolsCheck::Done(reports);
                // Redémarrage demandé pour mettre à jour : libmpv n'est plus chargée, on met tout à jour maintenant.
                if std::mem::take(&mut self.tools_update_after_check) {
                    self.start_tools_update(ctx);
                }
            }
            Err(e) => {
                self.tools_update_after_check = false;
                self.tools_check = tools::ToolsCheck::Failed(e);
            }
        }
    }

    /// Bouton « Redémarrage nécessaire » : note la mise à jour à faire, ferme l'application et la relance ; la mise à
    /// jour se fait au démarrage suivant. En cas d'impossibilité, on le dit et on ne ferme rien.
    pub(in crate::app) fn restart_to_update_tools(&mut self, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        let res = tools::mark_update_pending().and_then(|()| crate::update::relaunch());
        match res {
            Ok(()) => {
                crate::logging::log("Redémarrage pour mettre à jour les composants.");
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => {
                let _ = tools::take_update_pending(); // pas de relance prévue : on retire la marque
                self.tool_errors.clear();
                self.tool_errors.push((
                    Tool::Libmpv,
                    format!("{} {e}", crate::i18n::tr("Installation impossible :")),
                ));
            }
        }
    }

    pub(in crate::app) fn redetect_tools(&mut self) {
        self.chemins_faux = chemins_faux(&self.settings);
        for r in &mut self.rows {
            if matches!(r.status, ToolStatus::Installing(..)) {
                continue;
            }
            r.status = match tools::detect(r.tool, custom_path(&self.settings, r.tool)) {
                Some(_) => ToolStatus::Ready,
                None => ToolStatus::Missing,
            };
        }
    }

    pub(in crate::app) fn set_tool(&mut self, tool: Tool, status: ToolStatus) {
        if let Some(r) = self.rows.iter_mut().find(|r| r.tool == tool) {
            r.status = status;
        }
    }
}

/// Composants dont le chemin personnalisé ne mène à rien.
pub(in crate::app) fn chemins_faux(s: &Settings) -> Vec<Tool> {
    let faux = |t: &Tool| tools::chemin_introuvable(*t, custom_path(s, *t));
    Tool::ALL.iter().copied().filter(faux).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avancement_et_taille() {
        let rows = [
            ToolRow {
                tool: Tool::Streamlink,
                status: ToolStatus::Ready,
            },
            ToolRow {
                tool: Tool::Libmpv,
                status: ToolStatus::Installing(0.5, "Téléchargement".into()),
            },
        ];
        let part = |poids: &[(Tool, u64)]| avancement(&rows, poids).0;
        assert!((part(&[]) - 0.75).abs() < 1e-6, "tailles inconnues");
        // Selon ce que chacun pèse ; celui qui était déjà là ne compte pas.
        assert!((part(&[(Tool::Streamlink, 30), (Tool::Libmpv, 10)]) - 0.875).abs() < 1e-6);
        assert!((part(&[(Tool::Libmpv, 10)]) - 0.5).abs() < 1e-6);
        assert!(!avancement(&rows, &[]).1);
        // Unité dans la langue choisie (un autre test peut la changer pendant celui-ci).
        let mo = |o| mega_octets(o).replace('\u{a0}', " ");
        assert!(["53 Mo", "53 MB"].contains(&mo(52_400_000).as_str()));
        assert!(["1 Mo", "1 MB"].contains(&mo(10).as_str()));
    }

    #[test]
    fn sondes_de_plus_en_plus_espacees() {
        let s: Vec<u64> = (0..6).map(|n| delai_de_sonde(n).as_secs()).collect();
        assert_eq!(s, [5, 10, 20, 40, 60, 60]);
        assert_eq!(delai_de_sonde(u32::MAX), SONDE_MAX);
    }
}
