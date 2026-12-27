//! Ouverture rapide d'un live. Entre le clic et l'image, il fallait 1,7 s (mesuré le 26/12/2026) : 0,6 pour démarrer Streamlink, 0,9 pour
//! les réponses de Twitch, 0,2 pour la première image. Deux avances :
//! - un Streamlink déjà démarré attend sa chaîne (environ 50 Mo) ;
//! - le live sous la souris est préparé : adresses demandées à Twitch, aucune vidéo téléchargée avant le clic.
//!
//! Rien n'en dépend : sans elles, ou si elles échouent, le live s'ouvre comme avant.
use crate::app::*;
use std::collections::VecDeque;
use std::time::SystemTime;

/// La souris passe souvent sur une carte sans s'y arrêter.
const ARRET: Duration = Duration::from_millis(150);
/// Un live préparé sert encore ce temps (essayé en vrai jusqu'à 90 s).
const FRAICHEUR: Duration = Duration::from_secs(60);
/// Préparations sans qu'aucun live ne s'ouvre, au plus, en `PERIODE` : promener la souris ne doit pas harceler Twitch.
const SANS_SUITE: usize = 12;
const PERIODE: Duration = Duration::from_secs(60);
/// Le lancement, ou le live qui vient de s'ouvrir, d'abord.
const APRES: Duration = Duration::from_secs(2);
/// Personne devant l'écran depuis ce temps : la mémoire est rendue (comme `reserve.rs`).
const ABSENT: Duration = Duration::from_secs(180);

struct Prepare {
    login: String,
    args: Vec<String>,
    flux: Stream,
    depuis: Instant,
    /// Heure murale : elle avance aussi pendant une veille du système.
    heure: SystemTime,
}

impl Prepare {
    fn frais(&self) -> bool {
        let veille = self.heure.elapsed().map_or(true, |d| d >= FRAICHEUR);
        self.depuis.elapsed() < FRAICHEUR && !veille && !self.flux.echoue()
    }
}

#[derive(Default)]
pub(in crate::app) struct Avance {
    /// Streamlink démarré, qui attend sa chaîne.
    pret: Option<Stream>,
    /// Il s'est arrêté tout seul : plus d'essai jusqu'au prochain changement de composant.
    rate: bool,
    /// Pas d'autre avant cet instant.
    pas_avant: Option<Instant>,
    live: Option<Prepare>,
    /// Live sous la souris, depuis quand.
    vise: Option<(String, Instant)>,
    /// Déjà préparé (ou essayé) pendant que la souris y est : pas deux fois.
    essaye: Option<String>,
    demandes: VecDeque<Instant>,
}

impl Avance {
    /// Tout est arrêté et la mémoire rendue.
    pub(in crate::app) fn vider(&mut self) {
        if self.pret.is_some() {
            self.pas_avant = Some(Instant::now() + APRES);
        }
        self.pret = None;
        self.live = None;
    }

    pub(in crate::app) fn vide(&self) -> bool {
        self.pret.is_none() && self.live.is_none()
    }

    /// Composants changés : un nouvel essai est permis.
    pub(in crate::app) fn oublier(&mut self) {
        *self = Self::default();
    }

    /// Un flux pour ces arguments, le plus avancé possible.
    fn flux(&mut self, exe: &std::path::Path, args: &[String]) -> Stream {
        self.pas_avant = Some(Instant::now() + APRES);
        if let Some(s) = self.pret.take().filter(|s| s.exe() == exe) {
            if s.lancer(args) {
                return s;
            }
        }
        Stream::ouvrir(exe, args)
    }
}

/// Le live sous la souris change-t-il ? Rend celui qu'elle montre depuis assez longtemps, ou le temps qu'il lui manque.
fn arretee(
    vise: &mut Option<(String, Instant)>,
    dessous: Option<String>,
    maintenant: Instant,
) -> Option<Result<String, Duration>> {
    let Some(login) = dessous else {
        *vise = None;
        return None;
    };
    let depuis = match vise {
        Some((l, t)) if *l == login => *t,
        _ => {
            *vise = Some((login.clone(), maintenant));
            maintenant
        }
    };
    let passe = maintenant.saturating_duration_since(depuis);
    Some(if passe >= ARRET {
        Ok(login)
    } else {
        Err(ARRET - passe)
    })
}

/// Encore une préparation sans harceler Twitch ? Celles d'il y a plus de `PERIODE` sont oubliées.
fn encore(demandes: &mut VecDeque<Instant>, maintenant: Instant) -> bool {
    while demandes
        .front()
        .is_some_and(|t| maintenant.saturating_duration_since(*t) >= PERIODE)
    {
        demandes.pop_front();
    }
    let oui = demandes.len() < SANS_SUITE;
    if oui {
        demandes.push_back(maintenant);
    }
    oui
}

fn id_vise() -> egui::Id {
    egui::Id::unique("live_sous_la_souris")
}

/// À appeler pour chaque carte ou ligne qui ouvre un live : la souris dessus le fait préparer.
pub(in crate::app) fn viser(r: &egui::Response, login: &str) {
    if r.contains_pointer() {
        r.ctx
            .data_mut(|d| d.insert_temp(id_vise(), login.to_owned()));
    }
}

impl VelkaApp {
    /// Flux d'un live pour le lecteur principal : celui préparé sous la souris s'il correspond, sinon le Streamlink démarré d'avance.
    /// Le booléen : préparé avant le clic.
    pub(in crate::app) fn ouvrir_flux(
        &mut self,
        exe: &std::path::Path,
        args: &[String],
    ) -> (Stream, bool) {
        self.avance.demandes.clear();
        let live = self.avance.live.take();
        if let Some(p) = live.filter(|p| p.args == args && p.flux.exe() == exe && p.frais()) {
            return (p.flux, true);
        }
        (self.avance.flux(exe, args), false)
    }

    /// Flux d'un live du multistream : jamais préparé sous la souris, sa qualité est à part.
    pub(in crate::app) fn ouvrir_flux_multi(
        &mut self,
        exe: &std::path::Path,
        args: &[String],
    ) -> Stream {
        self.avance.flux(exe, args)
    }

    /// À chaque image, fenêtre montrée.
    pub(in crate::app) fn tick_avance(&mut self, ctx: &egui::Context) {
        let dessous = ctx.data_mut(|d| d.remove_temp::<String>(id_vise()));
        // Un composant va être remplacé : Windows refuse de toucher à des fichiers qui servent.
        let occupe = self.busy
            || self.tools_update_after_check
            || self.maj_streamlink.en_attente()
            || self.view == View::FirstRun
            || self.uninstalling
            || self.restarting.is_some()
            || crate::cli::current().diag
            || crate::smoke::enabled();
        // Réglage « Ouverture rapide des lives » coupé : tout s'arrête aussitôt, le live ouvert continue.
        if !self.settings.ouverture_rapide || occupe || self.last_activity.elapsed() >= ABSENT {
            self.avance.vider();
            return;
        }
        let maintenant = Instant::now();
        let a = &mut self.avance;
        if a.live.as_ref().is_some_and(|p| !p.frais()) {
            a.live = None;
        }
        if a.pret.as_ref().is_some_and(Stream::mort) {
            a.pret = None;
            a.rate = true;
        }
        // Une fenêtre derrière une autre ne prépare rien.
        if !ctx.input(|i| i.focused) {
            a.vise = None;
            return;
        }
        let montre = arretee(&mut a.vise, dessous, maintenant);
        if a.essaye.is_some() && a.vise.as_ref().map(|v| &v.0) != a.essaye.as_ref() {
            a.essaye = None;
        }
        match montre {
            Some(Ok(login)) => self.preparer_live(login, maintenant),
            Some(Err(reste)) => ctx.request_repaint_after(reste),
            None => {}
        }
        self.demarrer_d_avance(ctx, maintenant);
    }

    fn preparer_live(&mut self, login: String, maintenant: Instant) {
        let connu = self.status_cache.get(&login).map(|(_, s)| s);
        let eteint = matches!(connu, Some(LiveStatus::Offline | LiveStatus::Missing));
        let deja = self.avance.essaye.as_ref() == Some(&login)
            || self.avance.live.as_ref().is_some_and(|p| p.login == login)
            || self.watching_login() == Some(login.as_str());
        if eteint || deja || !encore(&mut self.avance.demandes, maintenant) {
            return;
        }
        let Some(exe) = tools::detect(Tool::Streamlink, &self.settings.streamlink_path) else {
            return;
        };
        let s = &self.settings;
        let args = stream::build_args(&login, s.quality, s.low_latency, s.codecs_avances);
        self.avance.essaye = Some(login.clone());
        // Celui d'avant est arrêté : un seul à la fois.
        self.avance.live = None;
        let flux = self.avance.flux(&exe, &args);
        self.avance.live = Some(Prepare {
            login,
            args,
            flux,
            depuis: maintenant,
            heure: SystemTime::now(),
        });
    }

    fn demarrer_d_avance(&mut self, ctx: &egui::Context, maintenant: Instant) {
        if self.avance.pret.is_some() || self.avance.rate {
            return;
        }
        let quand = self.avance.pas_avant.unwrap_or(self.lancee_a + APRES);
        let reste = quand.saturating_duration_since(maintenant);
        if !reste.is_zero() {
            ctx.request_repaint_after(reste);
            return;
        }
        let exe = tools::detect(Tool::Streamlink, &self.settings.streamlink_path);
        self.avance.pret = exe.as_deref().and_then(Stream::en_attente);
        if self.avance.pret.is_none() {
            // Rien à chercher sur le disque à chaque image.
            self.avance.pas_avant = Some(maintenant + PERIODE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_souris_doit_s_arreter() {
        let t = Instant::now();
        let a = |ms| t + Duration::from_millis(ms);
        let mut v = None;
        let sur = |l: &str| Some(l.to_owned());
        assert_eq!(arretee(&mut v, sur("a"), t), Some(Err(ARRET)));
        // Elle balaie les cartes : jamais assez longtemps sur aucune.
        for (i, l) in ["b", "c", "d", "e"].iter().enumerate() {
            let r = arretee(&mut v, sur(l), a(100 * (i as u64 + 1)));
            assert_eq!(r, Some(Err(ARRET)));
        }
        assert_eq!(arretee(&mut v, sur("e"), a(550)), Some(Ok("e".into())));
        // Partie puis revenue : le temps repart de zéro.
        assert_eq!(arretee(&mut v, None, a(560)), None);
        assert_eq!(arretee(&mut v, sur("e"), a(570)), Some(Err(ARRET)));
    }

    #[test]
    fn twitch_n_est_pas_harcele() {
        let t = Instant::now();
        let mut d = VecDeque::new();
        for _ in 0..SANS_SUITE {
            assert!(encore(&mut d, t));
        }
        assert!(!encore(&mut d, t + Duration::from_secs(1)));
        assert!(encore(&mut d, t + PERIODE), "une minute plus tard");
    }
}
