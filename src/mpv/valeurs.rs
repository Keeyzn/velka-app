//! Propriétés de mpv, demandées sans attendre. Les lire directement depuis le fil qui dessine peut figer l'appli : mpv finit d'abord son
//! travail en cours, qui peut attendre une image de ce même fil (200 ms, `render.h` de libmpv). On rend donc la dernière réponse
//! connue, et on redemande.
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Entre deux demandes de la même valeur, quand on la lit à chaque image.
const LUE: Duration = Duration::from_millis(30);
/// Valeur qu'on lit de temps en temps : tenue à jour à ce rythme tant qu'elle sert.
const TENUE: Duration = Duration::from_millis(100);
const SERT: Duration = Duration::from_secs(3);

/// Lecture arrivée au bout. Un saut la dément, mais mpv répond encore « yes » tant qu'il ne l'a pas fait.
pub const AU_BOUT: &str = "eof-reached";
const POSITION: &str = "time-pos";
/// Commande de mpv pour un saut.
pub const SEEK: &str = "seek";
/// Commande de mpv qui charge un flux.
pub const CHARGER: &str = "loadfile";
/// Un saut dont mpv n'annonce pas la fin (au-delà du bout) est tenu pour fait après ce temps.
const SAUT: Duration = Duration::from_secs(2);
/// À cette distance de la cible (secondes), la lecture y est ; au bout de ce temps, elle est de toute façon oubliée.
const PROCHE: f64 = 10.0;
const OUBLI: Duration = Duration::from_secs(30);
/// mpv répond en quelques millisecondes, même quand rien ne joue. Au-delà, il est bloqué.
const SANS_REPONSE: Duration = Duration::from_secs(8);
/// Un arrêt dont mpv n'annonce pas la fin (flux arrêté avant d'avoir commencé) est tenu pour fait après ce temps ; 15 ms d'habitude.
const ARRET: Duration = Duration::from_millis(100);

#[derive(Default)]
struct Valeur {
    texte: Option<String>,
    demandee: Option<Instant>,
    en_route: bool,
    lue: Option<Instant>,
}

/// À quoi répond un message de mpv.
enum Attente {
    /// Une valeur, demandée avant ou après le dernier changement de flux.
    Valeur(String, u64),
    /// Un réglage ou une commande : seul un refus compte.
    Ordre(String),
}

#[derive(Default)]
pub struct Valeurs {
    connues: HashMap<String, Valeur>,
    attentes: HashMap<u64, Attente>,
    numero: u64,
    flux: u64,
    /// Saut demandé, pas encore fait.
    saut: Option<Instant>,
    /// Où il va (secondes), et quand il a été demandé : gardé jusqu'à ce que la lecture y soit vraiment.
    cible: Option<(f64, Instant)>,
    /// Dernière demande d'avant le saut : sa réponse sur `AU_BOUT` ne vaut plus.
    avant_le_saut: u64,
    /// Chargement demandé, pas encore pris par mpv : une fin annoncée d'ici là est celle du flux d'avant.
    chargement: Option<u64>,
    en_erreur: bool,
    /// Flux donnés à mpv dont il n'a pas annoncé la fin.
    ouverts: u32,
    /// Arrêt demandé, pas encore fait.
    arret: Option<Instant>,
    /// Ce flux a joué : mpv en a donné la position.
    a_joue: bool,
}

impl Valeurs {
    fn attendre(&mut self, a: Attente) -> u64 {
        // 0 : pas de réponse attendue.
        self.numero += 1;
        self.attentes.insert(self.numero, a);
        self.numero
    }

    /// Dernière valeur connue de `nom`, et le numéro de la demande à envoyer s'il en faut une.
    pub fn lire(&mut self, nom: &str, ici: Instant) -> (Option<String>, Option<u64>) {
        let v = self.connues.entry(nom.to_owned()).or_default();
        v.lue = Some(ici);
        let perimee = v.demandee.is_none_or(|t| ici.duration_since(t) >= LUE);
        let demander = perimee && !v.en_route;
        let en_saut = self.saut.is_some_and(|t| ici.duration_since(t) < SAUT);
        let texte = v.texte.clone().filter(|_| !(en_saut && nom == AU_BOUT));
        (texte, demander.then(|| self.demander(nom, ici)))
    }

    fn demander(&mut self, nom: &str, ici: Instant) -> u64 {
        if let Some(v) = self.connues.get_mut(nom) {
            v.demandee = Some(ici);
            v.en_route = true;
        }
        self.attendre(Attente::Valeur(nom.to_owned(), self.flux))
    }

    /// Valeurs qui servent, à redemander pour qu'elles soient fraîches à la prochaine lecture.
    pub fn a_rafraichir(&mut self, ici: Instant) -> Vec<(String, u64)> {
        let noms: Vec<String> = self
            .connues
            .iter()
            .filter(|(_, v)| {
                let age = |t: Option<Instant>| t.map(|t| ici.duration_since(t));
                !v.en_route
                    && age(v.lue).is_some_and(|a| a < SERT)
                    && age(v.demandee).is_none_or(|a| a >= TENUE)
            })
            .map(|(n, _)| n.clone())
            .collect();
        noms.into_iter()
            .map(|n| {
                let id = self.demander(&n, ici);
                (n, id)
            })
            .collect()
    }

    /// Bloqué avant d'avoir joué : une valeur demandée depuis longtemps n'est jamais arrivée. Après, une longue absence de réponse peut
    /// être une veille de l'ordinateur.
    pub fn sans_reponse(&self, ici: Instant) -> bool {
        let perdue = |v: &Valeur| {
            v.en_route
                && v.demandee
                    .is_some_and(|t| ici.duration_since(t) >= SANS_REPONSE)
        };
        !self.a_joue && self.connues.values().any(perdue)
    }

    /// Un réglage ou une commande est parti : le numéro à lui donner.
    pub fn ordre(&mut self, quoi: String) -> u64 {
        let charger = quoi == CHARGER;
        let id = self.attendre(Attente::Ordre(quoi));
        if charger {
            self.chargement = Some(id);
            self.en_erreur = false;
            self.ouverts += 1;
        }
        id
    }

    /// Un arrêt est demandé.
    pub fn arret(&mut self, ici: Instant) {
        self.arret = (self.ouverts > 0).then_some(ici);
    }

    /// mpv a fini un flux.
    pub fn fin(&mut self) {
        self.ouverts = self.ouverts.saturating_sub(1);
        if self.ouverts == 0 {
            self.arret = None;
        }
    }

    /// L'arrêt demandé est fait : mpv a lâché l'image du flux d'avant.
    pub fn arrete(&mut self, ici: Instant) -> bool {
        if self
            .arret
            .is_some_and(|t| ici.saturating_duration_since(t) >= ARRET)
        {
            (self.arret, self.ouverts) = (None, 0);
        }
        self.arret.is_none()
    }

    /// Le flux qui joue s'est arrêté sur une erreur.
    pub fn fin_en_erreur(&mut self) {
        if self.chargement.is_none() {
            self.en_erreur = true;
        }
    }

    pub fn en_erreur(&self) -> bool {
        self.en_erreur
    }

    /// Réponse à la demande `id`. Rend l'ordre refusé, s'il l'a été.
    pub fn recevoir(
        &mut self,
        id: u64,
        texte: Option<String>,
        refus: bool,
        ici: Instant,
    ) -> Option<String> {
        match self.attentes.remove(&id)? {
            Attente::Ordre(quoi) => {
                if self.chargement == Some(id) {
                    self.chargement = None;
                    self.en_erreur = refus;
                }
                // Saut refusé : on reste où l'on est.
                if refus && quoi == SEEK {
                    (self.saut, self.cible) = (None, None);
                }
                refus.then_some(quoi)
            }
            Attente::Valeur(nom, flux) => {
                // Demandée avant le changement de flux : elle parle de l'ancien.
                if flux == self.flux {
                    let bout = nom == AU_BOUT;
                    self.a_joue |= nom == POSITION && texte.is_some();
                    let perimee = bout && id <= self.avant_le_saut;
                    let v = self.connues.entry(nom).or_default();
                    v.texte = texte.filter(|_| !perimee);
                    v.en_route = false;
                    let joue = bout && v.texte.as_deref() == Some("no");
                    if joue {
                        self.arrivee(ici);
                    }
                }
                None
            }
        }
    }

    /// Un saut est demandé, vers `cible` si elle est connue (secondes).
    pub fn saut(&mut self, cible: Option<f64>, ici: Instant) {
        self.saut = Some(ici);
        self.cible = cible.map(|c| (c, ici));
        self.oublier_le_bout();
    }

    /// La lecture a repris après un saut.
    pub fn saut_fait(&mut self) {
        if self.saut.take().is_some() {
            self.oublier_le_bout();
        }
    }

    /// Où va le saut en cours. Réseau coupé, mpv s'arrête au bout de la vidéo et se dit à sa fin : la vraie place est ici.
    pub fn cible(&self) -> Option<f64> {
        self.cible.map(|(c, _)| c)
    }

    /// mpv n'est pas au bout, et aucun saut n'est en route : la lecture est-elle à la cible ? D'un saut encore plus ancien, non.
    fn arrivee(&mut self, ici: Instant) {
        let Some((cible, depuis)) = self.cible.filter(|_| self.saut.is_none()) else {
            return;
        };
        let position = self.connues.get(POSITION).and_then(|v| v.texte.as_ref());
        let position = position.and_then(|t| t.parse::<f64>().ok());
        let proche = position.is_some_and(|p| (p - cible).abs() < PROCHE);
        if proche || ici.duration_since(depuis) >= OUBLI {
            self.cible = None;
        }
    }

    fn oublier_le_bout(&mut self) {
        self.avant_le_saut = self.numero;
        if let Some(v) = self.connues.get_mut(AU_BOUT) {
            v.texte = None;
        }
    }

    /// Autre flux, ou plus de flux : ce qu'on savait de l'ancien ne vaut plus.
    pub fn autre_flux(&mut self) {
        self.flux += 1;
        self.a_joue = false;
        self.saut = None;
        self.cible = None;
        self.connues.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un mpv bloqué ne répond plus à rien ; un mpv lent finit par répondre.
    #[test]
    fn mpv_bloque() {
        let t0 = Instant::now();
        let s = |n| t0 + Duration::from_secs(n);
        let mut v = Valeurs::default();
        assert!(!v.sans_reponse(s(60)), "rien de demandé");
        let (_, id) = v.lire("vo-configured", t0);
        assert!(!v.sans_reponse(s(7)) && v.sans_reponse(s(8)));
        v.recevoir(id.unwrap(), None, false, s(9));
        assert!(!v.sans_reponse(s(60)), "il a répondu");
        v.lire("vo-configured", s(60));
        v.autre_flux();
        assert!(!v.sans_reponse(s(90)), "demande d'un flux d'avant");
        // Le live jouait : l'ordinateur sort de veille.
        let (_, id) = v.lire(POSITION, s(90));
        v.recevoir(id.unwrap(), Some("3.0".into()), false, s(90));
        v.lire(POSITION, s(91));
        assert!(!v.sans_reponse(s(900)));
    }

    #[test]
    fn derniere_valeur_sans_attendre() {
        let (mut v, t) = (Valeurs::default(), Instant::now());
        let (rien, id) = v.lire("time-pos", t);
        assert_eq!(rien, None);
        // Une seule demande à la fois.
        assert_eq!(v.lire("time-pos", t + LUE).1, None);
        assert_eq!(v.recevoir(id.unwrap(), Some("12".into()), false, t), None);
        let (douze, encore) = v.lire("time-pos", t + LUE);
        assert_eq!(douze.as_deref(), Some("12"));
        assert!(encore.is_some());
    }

    #[test]
    fn tenues_a_jour_tant_qu_elles_servent() {
        let (mut v, t) = (Valeurs::default(), Instant::now());
        let id = v.lire("eof-reached", t).1.unwrap();
        v.recevoir(id, None, false, t);
        assert!(v.a_rafraichir(t + TENUE / 2).is_empty());
        let r = v.a_rafraichir(t + TENUE);
        assert_eq!(r.len(), 1);
        assert!(v.a_rafraichir(t + TENUE * 2).is_empty(), "déjà en route");
        v.recevoir(r[0].1, None, false, t);
        assert!(v.a_rafraichir(t + SERT + TENUE).is_empty(), "plus lue");
    }

    /// La fin d'une vidéo n'arrête pas la suivante.
    #[test]
    fn rien_de_l_ancien_flux() {
        let (mut v, t) = (Valeurs::default(), Instant::now());
        let vieux = v.lire("eof-reached", t).1.unwrap();
        v.autre_flux();
        let neuf = v.lire("eof-reached", t).1.unwrap();
        v.recevoir(vieux, Some("yes".into()), false, t);
        assert_eq!(v.lire("eof-reached", t).0, None);
        v.recevoir(neuf, Some("no".into()), false, t);
        assert_eq!(v.lire("eof-reached", t).0.as_deref(), Some("no"));
    }

    /// Une adresse que mpv ne sait pas ouvrir se dit ; l'erreur du flux d'avant n'est pas celle du nouveau.
    #[test]
    fn flux_en_erreur() {
        let (mut v, t) = (Valeurs::default(), Instant::now());
        let id = v.ordre(CHARGER.into());
        v.fin_en_erreur();
        assert!(!v.en_erreur(), "fin du flux d'avant");
        v.recevoir(id, None, false, t);
        assert!(!v.en_erreur());
        v.fin_en_erreur();
        assert!(v.en_erreur());
        let id = v.ordre(CHARGER.into());
        assert!(!v.en_erreur(), "nouvel essai");
        v.recevoir(id, None, true, t);
        assert!(v.en_erreur(), "chargement refusé");
    }

    /// Le flux suivant attend la fin du précédent, jamais plus de `ARRET`.
    #[test]
    fn arret_avant_le_flux_suivant() {
        let (mut v, t) = (Valeurs::default(), Instant::now());
        v.arret(t);
        assert!(v.arrete(t), "rien ne jouait");
        v.ordre(CHARGER.into());
        assert!(v.arrete(t), "aucun arrêt demandé");
        v.arret(t);
        assert!(!v.arrete(t));
        v.fin();
        assert!(v.arrete(t));
        // Remplacé sans arrêt : la fin annoncée est celle du premier, le second joue encore.
        v.ordre(CHARGER.into());
        v.ordre(CHARGER.into());
        v.fin();
        v.arret(t);
        assert!(!v.arrete(t));
        v.fin();
        assert!(v.arrete(t));
        // Arrêté avant d'avoir commencé : mpv n'annonce rien.
        v.ordre(CHARGER.into());
        v.arret(t);
        assert!(!v.arrete(t + ARRET / 2));
        assert!(v.arrete(t + ARRET));
        v.ordre(CHARGER.into());
        v.arret(t + ARRET);
        v.fin();
        assert!(v.arrete(t + ARRET), "l'oubli ne compte pas pour le suivant");
    }

    /// Une VOD relancée depuis sa fin joue : ni la valeur gardée, ni une réponse d'avant le saut ne disent le contraire.
    #[test]
    fn un_saut_quitte_le_bout() {
        let (mut v, t) = (Valeurs::default(), Instant::now());
        let id = v.lire(AU_BOUT, t).1.unwrap();
        v.recevoir(id, Some("yes".into()), false, t);
        assert_eq!(v.lire(AU_BOUT, t).0.as_deref(), Some("yes"));
        let en_route = v.lire(AU_BOUT, t + LUE).1.unwrap();
        v.saut(None, t + LUE);
        v.recevoir(en_route, Some("yes".into()), false, t);
        assert_eq!(v.lire(AU_BOUT, t + LUE).0, None);
        // Demandée après, mais mpv n'a pas encore sauté.
        let id = v.lire(AU_BOUT, t + LUE * 2).1.unwrap();
        v.recevoir(id, Some("yes".into()), false, t);
        assert_eq!(v.lire(AU_BOUT, t + LUE * 2).0, None);
        let en_route = v.lire(AU_BOUT, t + LUE * 3).1.unwrap();
        v.saut_fait();
        v.recevoir(en_route, Some("yes".into()), false, t);
        assert_eq!(v.lire(AU_BOUT, t + LUE * 3).0, None);
        // De nouveau au bout : dit tout de suite.
        let id = v.lire(AU_BOUT, t + LUE * 5).1.unwrap();
        v.recevoir(id, Some("yes".into()), false, t);
        assert_eq!(v.lire(AU_BOUT, t + LUE * 5).0.as_deref(), Some("yes"));
        // Saut au-delà du bout : mpv n'annonce rien.
        v.saut(None, t);
        let id = v.lire(AU_BOUT, t + SAUT).1.unwrap();
        v.recevoir(id, Some("yes".into()), false, t);
        assert_eq!(v.lire(AU_BOUT, t + SAUT).0.as_deref(), Some("yes"));
    }

    /// La cible d'un saut vaut position jusqu'à ce qu'on y soit : réseau coupé, mpv se dit à la fin de la vidéo.
    #[test]
    fn cible_gardee_jusqu_a_l_arrivee() {
        let (mut v, t0) = (Valeurs::default(), Instant::now());
        let mut t = t0;
        let mut dire = |v: &mut Valeurs, bout: &str, position: &str| {
            t += LUE;
            for (nom, texte) in [("time-pos", position), (AU_BOUT, bout)] {
                let id = v.lire(nom, t).1.unwrap();
                v.recevoir(id, Some(texte.into()), false, t);
            }
        };
        // Coupure, deux sauts, puis mpv s'arrête au bout.
        v.saut(Some(8000.0), t0);
        v.saut(Some(12000.0), t0);
        dire(&mut v, "no", "12000");
        assert_eq!(v.cible(), Some(12000.0), "pas encore sauté");
        v.saut_fait();
        dire(&mut v, "yes", "43657");
        assert_eq!(v.cible(), Some(12000.0));
        // Le réseau marche : elle y est, la cible ne compte plus.
        v.saut(Some(100.0), t0);
        v.saut_fait();
        dire(&mut v, "no", "43657");
        assert_eq!(v.cible(), Some(100.0), "position d'avant le saut");
        dire(&mut v, "no", "100.2");
        assert_eq!(v.cible(), None);
        v.saut(Some(5.0), t0);
        let refuse = v.ordre(SEEK.into());
        v.recevoir(refuse, None, true, t0);
        assert_eq!(v.cible(), None);
        v.saut(Some(5.0), t0);
        v.autre_flux();
        assert_eq!(v.cible(), None);
    }

    #[test]
    fn seul_un_refus_se_dit() {
        let (mut v, t) = (Valeurs::default(), Instant::now());
        let (a, b) = (v.ordre("scale".into()), v.ordre("hwdec".into()));
        assert_eq!(v.recevoir(a, None, false, t), None);
        assert_eq!(v.recevoir(b, None, true, t).as_deref(), Some("hwdec"));
        assert_eq!(v.recevoir(b, None, true, t), None);
    }
}
