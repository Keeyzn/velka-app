//! Nouvelle version de Streamlink reçue par manifeste signé (`crate::streamlink_maj`) : préparée en arrière-plan, mise
//! en place quand aucun live ne tourne, abandonnée si l'ancienne ouvre un live qu'elle ne sait pas ouvrir.
use crate::app::*;
use crate::streamlink_maj;

#[derive(Default)]
pub(in crate::app) struct MajStreamlink {
    /// Prochain relevé du manifeste (`None` : tout de suite).
    prochain: Option<Instant>,
    /// Relevé, ou comparaison des deux versions, en cours dans un fil.
    occupe: bool,
    /// Version préparée, à mettre en place dès que possible (et pas avant cet instant, après un échec).
    prete: Option<Instant>,
    /// Version en place pas encore confirmée par une image : l'ancienne est gardée.
    pub(in crate::app) essai: bool,
}

/// Même rythme que la recherche de nouvelle version de Velka (`tick_update`) ; plus tôt après un échec.
const RELEVE: Duration = Duration::from_secs(6 * 3600);
const RELEVE_APRES_ECHEC: Duration = Duration::from_secs(3600);
/// Nouvel essai de mise en place, quand un fichier est encore utilisé.
const NOUVEL_ESSAI: Duration = Duration::from_secs(30);
/// Fin d'un processus arrêté.
const FICHIERS_RENDUS: Duration = Duration::from_secs(1);

impl MajStreamlink {
    /// Démarrage : répare une mise en place interrompue. À appeler avant la recherche des composants.
    pub(in crate::app) fn au_demarrage() -> Self {
        tools::recover_interrupted(&tools::tools_dir(), Tool::Streamlink);
        Self {
            essai: streamlink_maj::a_l_essai(),
            ..Default::default()
        }
    }

    /// Une version préparée attend d'être mise en place.
    pub(in crate::app) fn en_attente(&self) -> bool {
        self.prete.is_some()
    }
}

impl VelkaApp {
    /// À chaque image : relève le manifeste au démarrage puis toutes les 6 heures, et met en place la version préparée.
    pub(in crate::app) fn tick_streamlink(&mut self, ctx: &egui::Context) {
        if self.busy || self.maj_streamlink.occupe || crate::smoke::enabled() {
            return;
        }
        let now = Instant::now();
        // Le Streamlink démarré d'avance tient ses fichiers : arrêté d'abord, l'échange se fait juste après.
        if self.maj_streamlink.prete.is_some_and(|t| now >= t) && !self.avance.vide() {
            self.avance.vider();
            self.maj_streamlink.prete = Some(now + FICHIERS_RENDUS);
            ctx.request_repaint_after(FICHIERS_RENDUS);
            return;
        }
        if self.maj_streamlink.prete.is_some_and(|t| now >= t) && !self.streamlink_tourne() {
            match streamlink_maj::mettre_en_service() {
                Ok(()) => {
                    self.maj_streamlink.prete = None;
                    self.streamlink_change(ctx);
                }
                Err(e) => {
                    crate::logging::log(&format!("Streamlink : mise en place remise : {e}"));
                    self.maj_streamlink.prete = Some(now + NOUVEL_ESSAI);
                    ctx.request_repaint_after(NOUVEL_ESSAI);
                }
            }
            return;
        }
        let du = self.maj_streamlink.prochain.is_none_or(|t| now >= t);
        if !self.settings.check_updates || !du || self.view == View::FirstRun {
            return;
        }
        self.maj_streamlink.prochain = Some(now + RELEVE);
        self.maj_streamlink.occupe = true;
        let custom = self.settings.streamlink_path.clone();
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || {
            let _ = tx.send(Msg::StreamlinkPret(streamlink_maj::preparer(&custom)));
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn on_streamlink_pret(&mut self, res: Result<bool, String>) {
        self.maj_streamlink.occupe = false;
        let now = Instant::now();
        match res {
            Ok(prete) => self.maj_streamlink.prete = prete.then_some(now),
            Err(e) => {
                crate::logging::log(&format!(
                    "Streamlink : nouvelle version non installée : {e}"
                ));
                self.maj_streamlink.prochain = Some(now + RELEVE_APRES_ECHEC);
            }
        }
    }

    /// Un Streamlink lancé par Velka tourne (ou une VOD est ouverte) : ses fichiers ne doivent pas bouger.
    fn streamlink_tourne(&self) -> bool {
        self.stream.is_some()
            || self.vod_resolve_stop.is_some()
            || self.multi.iter().any(|s| s.stream.is_some())
    }

    /// Version en place changée : état des composants à refaire, et live en erreur relancé.
    fn streamlink_change(&mut self, ctx: &egui::Context) {
        self.maj_streamlink.essai = streamlink_maj::a_l_essai();
        self.chemins_changes();
        let live_en_erreur = self
            .watch
            .as_ref()
            .is_some_and(|w| w.vod.is_none() && matches!(w.state, WatchState::Error(_)));
        if live_en_erreur {
            self.reessayer(ctx);
        }
    }

    /// Un live n'a pas pu s'ouvrir. Pendant l'essai d'une nouvelle version, l'ancienne est essayée sur le même live.
    pub(in crate::app) fn comparer_streamlink(
        &mut self,
        ctx: &egui::Context,
        login: &str,
        qualite: u8,
        erreur: &StreamError,
    ) {
        if !self.maj_streamlink.essai
            || self.maj_streamlink.occupe
            || matches!(erreur, StreamError::Network | StreamError::NoInternet)
        {
            return;
        }
        self.maj_streamlink.occupe = true;
        let s = &self.settings;
        let args = stream::build_args(login, qualite, s.low_latency, s.codecs_avances);
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || {
            let _ = tx.send(Msg::StreamlinkCompare(streamlink_maj::ancienne_meilleure(
                &args,
            )));
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn on_streamlink_compare(
        &mut self,
        ctx: &egui::Context,
        ancienne_meilleure: bool,
    ) {
        self.maj_streamlink.occupe = false;
        // Un autre live s'est ouvert entre-temps : la nouvelle version marche, ou le prochain échec tranchera.
        if !ancienne_meilleure || self.busy || self.streamlink_tourne() {
            return;
        }
        match streamlink_maj::revenir() {
            Ok(()) => self.streamlink_change(ctx),
            Err(e) => crate::logging::log(&format!("Streamlink : retour impossible : {e}")),
        }
    }

    /// Première image d'un live : la version à l'essai est bonne.
    pub(in crate::app) fn confirmer_streamlink(&mut self) {
        // Pas pendant une comparaison : elle se sert encore de l'ancienne version.
        if self.maj_streamlink.essai && !self.maj_streamlink.occupe {
            self.maj_streamlink.essai = false;
            streamlink_maj::confirmer();
        }
    }
}
