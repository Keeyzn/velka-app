//! Lecteurs vidéo créés d'avance. En créer un arrête le dessin : 80 ms pour le premier, 35 pour les suivants, et jusqu'à 2,5 s quand le
//! PC est très occupé (mesuré le 25/12/2026). Créé pendant que rien ne bouge, il est prêt au clic qui en a besoin.
use crate::app::*;

/// Rien ne bouge à l'écran : ni la souris ni le clavier depuis ce temps.
const CALME: Duration = Duration::from_millis(500);
/// Personne devant l'écran depuis ce temps : rien n'est préparé, et ce qui l'était est rendu (environ 250 Mo par lecteur).
const ABSENT: Duration = Duration::from_secs(180);
/// Un lecteur d'avance qui ne sert plus (page du multistream quittée) reste ce temps : on y revient souvent, et le détruire arrête aussi
/// le dessin.
const GARDER: Duration = Duration::from_secs(60);
/// Le lancement d'abord : lives, photos et aperçus arrivent.
const APRES_LE_LANCEMENT: Duration = Duration::from_secs(3);

impl VelkaApp {
    /// Un arrêt de quelques images ne se verrait pas.
    pub(in crate::app) fn au_calme(&self, ctx: &egui::Context) -> bool {
        self.last_activity.elapsed() >= CALME && !ctx.input(|i| i.pointer.any_down())
    }

    /// La page où l'on coche les lives du multistream est montrée.
    pub(in crate::app) fn choix_des_lives(&self) -> bool {
        self.view == View::Multi && (self.multi_choix || self.multi.is_empty())
    }

    /// Lecteurs à avoir d'avance : un tant qu'aucun live n'a été ouvert ; au multistream, un par live coché, ou un pendant qu'on cherche
    /// celui à ajouter.
    fn reserve_voulue(&self) -> usize {
        if self.multi_a_creer > 0 {
            let arretes = self.multi_dying.iter().filter(|a| a.vignette).count();
            return self.multi_a_creer.saturating_sub(arretes);
        }
        // Un live joue : pas d'arrêt de sa vidéo sans raison.
        usize::from(self.player.is_none() && self.multi.is_empty())
    }

    /// Au plus un lecteur par image, et seulement au calme.
    pub(in crate::app) fn tick_reserve(&mut self, ctx: &egui::Context) {
        // Un composant peut être en train d'être remplacé : Windows refuse de toucher à une libmpv chargée.
        let occupe = self.busy
            || self.tools_update_after_check
            || matches!(self.tools_check, tools::ToolsCheck::Checking)
            || self.reserve_ratee
            || self.view == View::FirstRun
            || crate::cli::current().diag
            || crate::smoke::enabled();
        let voulue = if self.last_activity.elapsed() < ABSENT {
            self.reserve_voulue()
        } else {
            0
        };
        if self.reserve.len() <= voulue {
            self.reserve_utile_a = Instant::now();
        } else if self.reserve_utile_a.elapsed() >= GARDER && self.au_calme(ctx) {
            self.reserve.pop();
            return;
        }
        // Une fenêtre derrière une autre ne prépare rien.
        if occupe || self.reserve.len() >= voulue || !ctx.input(|i| i.focused) {
            return;
        }
        let avant = APRES_LE_LANCEMENT.saturating_sub(self.lancee_a.elapsed());
        if !avant.is_zero() || !self.au_calme(ctx) {
            ctx.request_repaint_after(avant.max(CALME));
            return;
        }
        match self.nouveau_lecteur(ctx, None, &crate::mpv::default_options()) {
            Ok(p) => self.reserve.push(p),
            // Celui qu'on demandera dira pourquoi.
            Err(_) => self.reserve_ratee = true,
        }
        ctx.request_repaint_after(CALME);
    }
}
