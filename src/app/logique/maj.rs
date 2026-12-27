//! Mise à jour automatique : vérification, téléchargement et bandeau.
use crate::app::*;

/// Résultat de la dernière recherche demandée avec le bouton (la recherche automatique ne l'affecte pas).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::app) enum UpdateCheck {
    /// Rien à afficher.
    Idle,
    /// Recherche terminée (nouvelle version ou non : voir `update_info`).
    Done,
    /// Recherche échouée : message de l'erreur.
    Failed(String),
}

impl VelkaApp {
    /// Recherche d'une nouvelle version : au démarrage puis toutes les 6 heures.
    pub(in crate::app) fn tick_update(&mut self, ctx: &egui::Context) {
        let due = self
            .update_checked
            .is_none_or(|t| t.elapsed() > Duration::from_secs(6 * 3600));
        if !self.settings.check_updates || !due || self.update_progress.is_some() {
            return;
        }
        self.request_update_check(ctx, false);
    }

    /// Lance la vérification (la seule : l'automatique et le bouton « Rechercher des mises à jour » passent ici). Un
    /// seul contrôle à la fois : refusé tant qu'un autre est en cours. `manual` : le résultat est affiché dans les
    /// Réglages (À propos).
    pub(in crate::app) fn request_update_check(
        &mut self,
        ctx: &egui::Context,
        manual: bool,
    ) -> bool {
        if self.update_inflight {
            return false;
        }
        self.update_checked = Some(Instant::now());
        self.update_inflight = true;
        self.update_manual = manual;
        if manual {
            self.update_check = UpdateCheck::Idle;
        }
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || {
            let _ = tx.send(Msg::UpdateInfo(crate::update::check()));
            ctx.request_repaint();
        });
        true
    }

    /// Télécharge la version proposée ; à la fin, `Msg::UpdateReady` remplace l'exécutable.
    pub(in crate::app) fn start_update(&mut self, ctx: &egui::Context) {
        // Plateforme sans remplacement automatique : le bandeau ouvre la page de téléchargement.
        // Instance isolée (développement) : jamais remplacée par la version publiée.
        if !crate::update::replaces_itself() || crate::logging::isolated_dir().is_some() {
            ctx.open_url(egui::OpenUrl::new_tab(crate::update::releases_page()));
            return;
        }
        let Some(info) = self.update_info.clone() else {
            return;
        };
        if self.update_progress.is_some() {
            return;
        }
        self.update_progress = Some(0.0);
        self.update_error = None;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || {
            let (txp, ctxp) = (tx.clone(), ctx.clone());
            let res = crate::update::download(&info, &move |f| {
                let _ = txp.send(Msg::UpdateProgress(f));
                ctxp.request_repaint();
            });
            let _ = tx.send(Msg::UpdateReady(res));
            ctx.request_repaint();
        });
    }
}
