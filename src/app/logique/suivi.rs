//! Retour au direct d'un live après un blocage du flux.
use crate::app::*;

/// Avance du cache au-delà de laquelle un live repris après un blocage saute vers le direct, et ce qu'il en garde.
const RETARD_MAX: f64 = 8.0;

const RETARD_GARDE: f64 = 2.0;

/// Sauts au plus par blocage : le cache de mpv se remplit de nouveau tant que Streamlink a du retard en réserve
/// (cache plein à 16 Mio, environ 15 s de 1080p60 ; 30 s de retard en tout après un blocage de 30 s).
const SAUTS_MAX: u8 = 4;

/// Image en retard de plus que cela sur le son (secondes) à `RELEVES_EN_RETARD` relevés de suite : le dessin ne suit pas le live. Un
/// ordinateur assez rapide reste sous 0,1 s.
const RETARD_DE_L_IMAGE: f64 = 0.5;
const RELEVES_EN_RETARD: u8 = 3;
/// Sans aucune sortie audio, il n'y a pas de son à comparer : l'avance reçue (secondes) grossit à la place. Un live qui suit en garde
/// moins de 3 s.
const AVANCE_QUI_GROSSIT: f64 = 4.0;

/// Suivi d'un live qui joue : image arrêtée (attente de données) et retour au direct après un blocage. Quand les
/// données reviennent, Streamlink livre d'un coup tout ce qu'il a reçu entre-temps et le live reprenait d'autant en
/// retard sur le direct, jusqu'à la fin (mesuré le 18/12/2026 : 15 s de retard après un flux bloqué 30 s ou 2 min).
#[derive(Default)]
pub(in crate::app) struct SuiviDirect {
    pos: Option<String>,
    at: Option<Instant>,
    /// Heure murale du relevé : elle avance aussi pendant une veille du système ou une appli suspendue.
    vu: Option<std::time::SystemTime>,
    fige: bool,
    /// Depuis quand l'image est arrêtée hors pause.
    fige_a: Option<Instant>,
    /// Image arrêtée hors pause constatée ; reste vrai jusqu'à quelques relevés fluides sans retard ou `SAUTS_MAX`.
    apres_blocage: bool,
    fluides: u8,
    sauts: u8,
    /// Relevés de suite avec l'image en retard sur le son.
    en_retard: u8,
}

impl SuiviDirect {
    /// Depuis combien de temps l'image est arrêtée, hors pause.
    pub(in crate::app) fn fige_depuis(&self) -> Option<Duration> {
        self.fige_a.map(|t| t.elapsed())
    }

    /// Relevé (au plus une fois par seconde) ; vrai si l'image n'avance plus hors pause. Saute vers le direct après
    /// un blocage si le cache dépasse `RETARD_MAX` (live seulement : une VOD télécharge en avance normalement).
    pub(in crate::app) fn releve(&mut self, p: &Player, en_pause: bool, direct: bool) -> bool {
        if self
            .at
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            return self.fige;
        }
        self.at = Some(Instant::now());
        // Plus de 5 s entre deux relevés (au plus une seconde d'habitude pendant un live) : veille ou appli figée.
        let now = std::time::SystemTime::now();
        let reveil = self
            .vu
            .replace(now)
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|d| d > Duration::from_secs(5));
        let cache = p
            .get_property("demuxer-cache-duration")
            .and_then(|s| s.parse::<f64>().ok());
        if let Some(saut) = self.decide(p.get_property("time-pos"), cache, en_pause, direct, reveil)
        {
            crate::logging::log(&format!(
                "Live repris après un blocage : {saut:.0} s de retard rattrapées"
            ));
            let _ = p.command(&["seek", &format!("{saut:.1}"), "relative"]);
        }
        let ecart = p.get_property("avsync").and_then(|s| s.parse().ok());
        if direct && self.dessin_trop_lent(ecart, cache, en_pause) {
            crate::logging::log("Live : dessin trop lent, des images sont sautées pour suivre");
            p.sauter_les_images_en_retard();
        }
        self.fige
    }

    /// `ecart` : avance du son sur l'image (secondes). Vrai une seule fois, au relevé qui le confirme.
    fn dessin_trop_lent(&mut self, ecart: Option<f64>, cache: Option<f64>, en_pause: bool) -> bool {
        let en_retard = match (ecart, cache) {
            (Some(e), _) => e > RETARD_DE_L_IMAGE,
            (None, Some(c)) => c > AVANCE_QUI_GROSSIT,
            (None, None) => false,
        };
        let tard = !en_pause && !self.fige && en_retard;
        self.en_retard = if tard {
            self.en_retard.saturating_add(1)
        } else {
            0
        };
        self.en_retard == RELEVES_EN_RETARD
    }

    /// Partie testable de `releve` : saut à faire (secondes), ou rien. `reveil` : long écart depuis le relevé précédent.
    fn decide(
        &mut self,
        pos: Option<String>,
        cache: Option<f64>,
        en_pause: bool,
        direct: bool,
        reveil: bool,
    ) -> Option<f64> {
        if en_pause {
            *self = Self {
                at: self.at,
                vu: self.vu,
                ..Self::default()
            };
            return None;
        }
        self.fige = pos.is_some() && pos == self.pos;
        self.fige_a = self.fige.then(|| self.fige_a.unwrap_or_else(Instant::now));
        self.pos = pos;
        if self.fige || reveil {
            self.apres_blocage = true;
            self.fluides = 0;
            self.sauts = 0;
            return None;
        }
        if !self.apres_blocage {
            return None;
        }
        match cache {
            Some(c) if direct && c > RETARD_MAX => {
                self.sauts += 1;
                self.fluides = 0;
                self.apres_blocage = self.sauts < SAUTS_MAX;
                Some(c - RETARD_GARDE)
            }
            _ => {
                // Données revenues sans grand retard : au bout de quelques relevés, plus rien à rattraper.
                self.fluides += 1;
                if self.fluides >= 5 {
                    self.apres_blocage = false;
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un retard d'un instant, une pause ou un ordinateur assez rapide ne changent rien.
    #[test]
    fn dessin_trop_lent() {
        let mut s = SuiviDirect::default();
        let mut vu = |e: f64, pause: bool| s.dessin_trop_lent(Some(e), Some(9.0), pause);
        assert!((0..20).all(|_| !vu(0.09, false)));
        assert!(!vu(2.0, false) && !vu(2.0, false) && !vu(0.0, false));
        assert!(!vu(2.0, false) && !vu(2.0, false) && !vu(2.0, true));
        assert!(!vu(1.0, false) && !vu(2.0, false) && vu(3.0, false));
        assert!(!vu(4.0, false), "dit une fois");
        assert!(!s.dessin_trop_lent(None, None, false));
        // Aucune sortie audio.
        let mut vu = |c: f64| s.dessin_trop_lent(None, Some(c), false);
        assert!((0..20).all(|_| !vu(2.7)));
        assert!(!vu(4.5) && !vu(5.0) && vu(5.5));
    }

    #[test]
    fn retour_au_direct_apres_un_blocage() {
        let p = |s: &str| Some(s.to_string());
        let mut s = SuiviDirect::default();
        assert_eq!(s.decide(p("10.0"), Some(0.5), false, true, false), None);
        assert_eq!(
            s.decide(p("11.0"), Some(15.0), false, true, false),
            None,
            "sans blocage : rien"
        );
        assert_eq!(s.decide(p("11.0"), Some(0.0), false, true, false), None);
        assert!(s.fige, "image arrêtée hors pause");
        assert_eq!(s.decide(p("11.0"), Some(0.0), false, true, false), None);
        // Données revenues : le cache se remplit, puis saut en gardant 2 s.
        assert_eq!(s.decide(p("11.5"), Some(5.0), false, true, false), None);
        assert!(!s.fige);
        assert_eq!(
            s.decide(p("12.5"), Some(15.5), false, true, false),
            Some(13.5)
        );
        // Streamlink avait encore du retard en réserve : le cache s'est rempli de nouveau.
        assert_eq!(
            s.decide(p("26.5"), Some(14.8), false, true, false),
            Some(12.8)
        );
        assert_eq!(s.decide(p("40.0"), Some(2.5), false, true, false), None);
        for i in 0..5 {
            s.decide(Some(format!("4{i}.5")), Some(2.5), false, true, false);
        }
        assert_eq!(
            s.decide(p("46.0"), Some(9.0), false, true, false),
            None,
            "retard rattrapé : fini"
        );
        // Au plus `SAUTS_MAX` sauts par blocage.
        let mut s = SuiviDirect::default();
        s.decide(p("1.0"), Some(0.0), false, true, false);
        s.decide(p("1.0"), Some(0.0), false, true, false);
        let sauts = (0..10)
            .filter(|i| {
                s.decide(Some(format!("{i}.5")), Some(15.0), false, true, false)
                    .is_some()
            })
            .count();
        assert_eq!(sauts, 4);

        // Pause de l'utilisateur : ni blocage ni saut au retour.
        let mut s = SuiviDirect::default();
        assert_eq!(s.decide(p("10.0"), Some(0.5), false, true, false), None);
        assert_eq!(s.decide(p("10.0"), Some(9.0), true, true, false), None);
        assert_eq!(s.decide(p("10.0"), Some(20.0), true, true, false), None);
        assert!(!s.fige);
        assert_eq!(s.decide(p("11.0"), Some(20.0), false, true, false), None);

        // VOD : blocage vu, jamais de saut.
        let mut s = SuiviDirect::default();
        s.decide(p("5.0"), Some(1.0), false, false, false);
        s.decide(p("5.0"), Some(0.0), false, false, false);
        assert!(s.fige);
        assert_eq!(s.decide(p("6.0"), Some(60.0), false, false, false), None);

        // Rien de chargé (`time-pos` absente) : pas un blocage.
        let mut s = SuiviDirect::default();
        s.decide(None, None, false, true, false);
        assert_eq!(s.decide(None, None, false, true, false), None);
        assert!(!s.fige);

        // Veille du système ou appli figée : l'image avance au réveil, mais le cache déborde (trou de 90 s).
        let mut s = SuiviDirect::default();
        s.decide(p("100.0"), Some(1.0), false, true, false);
        assert_eq!(
            s.decide(p("104.0"), Some(105.5), false, true, true),
            None,
            "le cache se remplit"
        );
        assert_eq!(
            s.decide(p("105.0"), Some(105.5), false, true, false),
            Some(103.5)
        );
    }
}
