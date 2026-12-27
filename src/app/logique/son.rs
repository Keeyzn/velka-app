//! Son du lecteur : volume, muet, égalisation, périphérique de sortie.
use crate::app::*;

/// Volume d'avant une descente jusqu'à zéro, pour le rendre quand on remet le son. Un geste (curseur tiré, molette, touche répétée) passe
/// par toutes les valeurs : seule compte celle d'où il est parti.
#[derive(Default, Clone, Copy)]
pub(in crate::app) struct AvantZero {
    volume: u8,
    change: Option<Instant>,
}

/// Plus long que ça entre deux changements : un autre geste.
const GESTE: Duration = Duration::from_secs(1);

impl AvantZero {
    /// Le volume va quitter `volume`.
    pub(in crate::app) fn noter(&mut self, volume: u8, t: Instant) {
        let nouveau = self.change.is_none_or(|c| t.duration_since(c) > GESTE);
        if volume > 0 && (nouveau || self.volume == 0) {
            self.volume = volume;
        }
        self.change = Some(t);
    }

    /// Volume à rendre ; `defaut` si on ne l'a jamais vu au-dessus de zéro (déjà à zéro au lancement).
    pub(in crate::app) fn rendre(&self, defaut: u8, max: u8) -> u8 {
        let v = if self.volume > 0 { self.volume } else { defaut };
        v.min(max)
    }
}

impl VelkaApp {
    /// On n'entend pas le lecteur : son coupé, ou volume à zéro.
    pub(in crate::app) fn son_coupe(&self) -> bool {
        self.muted || self.settings.volume == 0
    }

    /// Change le volume général, au plus le maximum choisi.
    pub(in crate::app) fn changer_general(&mut self, v: u8) {
        let v = v.min(self.settings.volume_max);
        if v != self.settings.volume {
            self.volume_avant
                .noter(self.settings.volume, Instant::now());
        }
        self.settings.volume = v;
        self.apply_volume();
    }

    /// Volume général à zéro : il reprend sa valeur d'avant.
    pub(in crate::app) fn rendre_le_general(&mut self) {
        if self.settings.volume == 0 {
            let defaut = Settings::default().volume;
            let v = self.volume_avant.rendre(defaut, self.settings.volume_max);
            self.changer_general(v);
        }
    }

    /// Volume général : le lecteur, et chaque live du multistream à sa part.
    pub(in crate::app) fn apply_volume(&self) {
        if let Some(p) = &self.player {
            p.set_volume(self.settings.volume);
        }
        self.multi_appliquer_volumes();
    }

    /// Le lecteur principal, sinon celui d'un live du multistream.
    fn un_lecteur(&self) -> Option<&Player> {
        let du_multi = || self.multi.iter().find_map(|s| s.player.as_ref());
        self.player.as_ref().or_else(du_multi)
    }

    /// Relit la liste des périphériques de sortie connus de mpv ; `false` si le lecteur n'existe pas ou ne répond pas.
    fn refresh_audio_devices(&mut self) -> bool {
        let Some(list) = self
            .un_lecteur()
            .and_then(|p| p.get_property("audio-device-list"))
        else {
            return false;
        };
        self.audio_devices = parse_audio_devices(&list);
        self.audio_dev_check = Instant::now();
        true
    }

    /// Applique le périphérique de sortie choisi (Réglages > Lecture vidéo > Audio). Vide = périphérique par défaut :
    /// rien n'est touché tant que l'utilisateur n'a rien choisi (comportement d'origine), puis `auto` est remis si besoin.
    /// Un périphérique absent de la liste (casque débranché) est abandonné : retour au choix par défaut et message discret.
    pub(in crate::app) fn apply_audio_device(&mut self) {
        if self.settings.audio_device.is_empty() && !self.audio_dev_set {
            return;
        }
        if !self.settings.audio_device.is_empty()
            && self.refresh_audio_devices()
            && !self
                .audio_devices
                .iter()
                .any(|(n, _)| *n == self.settings.audio_device)
        {
            self.abandonner_la_sortie();
        }
        let Some(p) = &self.player else {
            return;
        };
        let name = if self.settings.audio_device.is_empty() {
            "auto"
        } else {
            self.settings.audio_device.as_str()
        };
        match p.set_property("audio-device", name) {
            Ok(()) => self.audio_dev_set = !self.settings.audio_device.is_empty(),
            Err(e) => crate::logging::log(&format!("Périphérique audio : {e}")),
        }
    }

    /// Surveille la liste des périphériques toutes les 2 s, seulement si un périphérique précis est choisi ou si leur liste
    /// est ouverte dans les Réglages (à jour au branchement). Aucun réveil en fond pour le choix par défaut.
    pub(in crate::app) fn tick_audio_device(&mut self, ctx: &egui::Context) {
        let settings_open = self.view == View::Settings && self.audio_dev_voulus;
        let chosen = !self.settings.audio_device.is_empty();
        if self.un_lecteur().is_none() {
            self.sorties_sans_lecteur(ctx, settings_open);
            return;
        }
        if !(chosen || settings_open) {
            return;
        }
        const EVERY: Duration = Duration::from_secs(2);
        if self.audio_dev_check.elapsed() < EVERY {
            ctx.request_repaint_after(EVERY - self.audio_dev_check.elapsed());
            return;
        }
        if !self.refresh_audio_devices() {
            // Demandée, pas encore reçue.
            ctx.request_repaint_after(Duration::from_millis(50));
            return;
        }
        if chosen
            && !self
                .audio_devices
                .iter()
                .any(|(n, _)| *n == self.settings.audio_device)
        {
            self.apply_audio_device();
        }
        ctx.request_repaint_after(EVERY);
    }

    /// Aucun live ouvert : la liste vient d'un lecteur sans image, créé et détruit dans un fil. Une fois par ouverture de la liste.
    fn sorties_sans_lecteur(&mut self, ctx: &egui::Context, voulues: bool) {
        if !voulues {
            self.audio_dev_tried = false;
        } else if !self.audio_dev_tried {
            self.audio_dev_tried = true;
            let (tx, rx) = std::sync::mpsc::channel();
            let (chemin, ctx) = (self.settings.libmpv_path.clone(), ctx.clone());
            crate::fils::lancer(move || {
                let dll = tools::detect(Tool::Libmpv, &chemin);
                let _ = tx.send(dll.and_then(|d| crate::mpv::sorties_audio(&d)));
                ctx.request_repaint();
            });
            self.audio_dev_rx = Some(rx);
        }
        let reponse = self.audio_dev_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        let Some(liste) = reponse else { return };
        self.audio_dev_rx = None;
        let Some(liste) = liste else { return };
        self.audio_devices = parse_audio_devices(&liste);
        let choisi = &self.settings.audio_device;
        if !choisi.is_empty() && !self.audio_devices.iter().any(|(n, _)| n == choisi) {
            self.abandonner_la_sortie();
        }
    }

    /// Le périphérique choisi a disparu (casque débranché) : retour à celui du système, avec un message.
    fn abandonner_la_sortie(&mut self) {
        self.settings.audio_device.clear();
        self.audio_dev_lost = true;
        self.dire(crate::i18n::tr(AUDIO_DEVICE_LOST));
        self.multi_appliquer_sortie();
    }

    /// Applique (ou retire) la normalisation du son sur le flux en cours.
    pub(in crate::app) fn apply_audio_filter(&self) {
        let du_multi = self.multi.iter().filter_map(|s| s.player.as_ref());
        for p in self.player.iter().chain(du_multi) {
            if let Err(e) = p.set_property("af", audio_filter(self.settings.normalize_audio)) {
                crate::logging::log(&format!("Filtre audio : {e}"));
            }
        }
    }

    /// Change le volume (molette, flèches) et affiche l'indication sur la vidéo.
    pub(in crate::app) fn change_volume(&mut self, delta: f32) {
        // Monter le son le remet, comme le curseur.
        if delta > 0.0 && self.muted {
            self.mettre_muet(false);
        }
        self.volume_acc += delta;
        let whole = self.volume_acc.trunc();
        if whole != 0.0 {
            self.volume_acc -= whole;
            let v = (f32::from(self.settings.volume) + whole)
                .clamp(0.0, f32::from(self.settings.volume_max));
            self.changer_general(v as u8);
        }
        self.volume_toast = Some(Instant::now());
    }

    /// Volume choisi au curseur : le son revient s'il était coupé.
    pub(in crate::app) fn regler_volume(&mut self, v: u8) {
        if self.muted {
            self.mettre_muet(false);
        }
        self.changer_general(v);
    }

    /// Bouton et touche du son. Volume à zéro : il est rendu.
    pub(in crate::app) fn toggle_mute(&mut self) {
        if self.son_coupe() {
            self.rendre_le_general();
            self.mettre_muet(false);
        } else {
            self.mettre_muet(true);
        }
    }

    fn mettre_muet(&mut self, muet: bool) {
        self.muted = muet;
        if let Some(p) = &self.player {
            let _ = p.set_property("mute", if self.muted { "yes" } else { "no" });
        }
    }
}

/// Texte du message (bulle et Réglages) quand le périphérique audio choisi a disparu.
pub(in crate::app) const AUDIO_DEVICE_LOST: &str =
    "Le périphérique audio choisi n'est plus disponible : retour au périphérique par défaut.";

/// Périphériques réels (nom mpv, description) d'après la propriété `audio-device-list` (JSON). L'entrée `auto` (choix
/// par défaut de mpv) est écartée : elle correspond à « Périphérique par défaut du système ». JSON illisible : liste vide.
pub(in crate::app) fn parse_audio_devices(json: &str) -> Vec<(String, String)> {
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(json)
    else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|d| {
            let name = d.get("name")?.as_str()?;
            if name.is_empty() || name == "auto" {
                return None;
            }
            let desc = d
                .get("description")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(name);
            Some((name.to_string(), desc.to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `dynaudnorm` retient environ `f × g` ms d'audio avant sa première sortie, et la première image n'apparaît qu'ensuite
    /// (mesuré : `f=250:g=31` = 6 à 7 s de vidéo figée à chaque live). Ce garde-fou empêche d'y revenir sans le voir.
    #[test]
    fn normalisation_audio_sans_attente_au_demarrage() {
        let filtre = crate::app::NORMALIZE_FILTER;
        let valeur = |cle: &str| -> u32 {
            let debut = filtre.find(cle).expect(cle) + cle.len();
            filtre[debut..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .expect(cle)
        };
        let (f, g) = (valeur("f="), valeur(":g="));
        assert!(f * g <= 2000, "retenue d'environ {} ms : {filtre}", f * g);
    }

    /// Remettre le son rend le volume d'avant le geste qui l'a amené à zéro, pas la dernière valeur traversée.
    #[test]
    fn volume_rendu_apres_zero() {
        let t0 = Instant::now();
        let t = |ms| t0 + Duration::from_millis(ms);
        let mut a = AvantZero::default();
        assert_eq!(a.rendre(30, 100), 30, "jamais au-dessus de zéro");
        for (i, v) in [80, 60, 35, 10, 1].into_iter().enumerate() {
            a.noter(v, t(100 * i as u64));
        }
        assert_eq!(a.rendre(30, 100), 80);
        // Remis à 50, laissé là, puis ramené à zéro.
        a.noter(0, t(5000));
        a.noter(50, t(9000));
        a.noter(20, t(9050));
        assert_eq!(a.rendre(30, 100), 50);
        assert_eq!(a.rendre(30, 40), 40, "jamais plus que le maximum");
    }

    #[test]
    fn liste_des_peripheriques_audio() {
        let json = r#"[{"name":"auto","description":"Autoselect device"},
            {"name":"wasapi/{1}","description":"Haut-parleurs (Realtek)"},
            {"name":"wasapi/{2}","description":""},
            {"description":"sans nom"}]"#;
        let l = parse_audio_devices(json);
        assert_eq!(
            l,
            vec![
                (
                    "wasapi/{1}".to_string(),
                    "Haut-parleurs (Realtek)".to_string()
                ),
                ("wasapi/{2}".to_string(), "wasapi/{2}".to_string())
            ]
        );
        assert!(parse_audio_devices("pas du json").is_empty());
        assert!(parse_audio_devices("{}").is_empty());
        assert!(parse_audio_devices("[]").is_empty());
    }
}
