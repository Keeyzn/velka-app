//! Les lignes des Réglages : où est chacune, ce qu'elle montre, et ce que fait sa commande. Une ligne est désignée par son nom en
//! français, celui de la recherche : la même est dessinée dans sa section et parmi les résultats.
use super::{Etat, FAIT};
use crate::app::interface::composants::{self as c, Clic, Reglage, Role};
use crate::app::interface::icones::Icone;
use crate::app::interface::lecteur::options::{moins_et_plus, nom_de_la_qualite};
use crate::app::interface::style::{self, Texte};
use crate::app::logique::captures::{default_screenshot_dir, SHOT_DIR_LOST, SHOT_DIR_REFUSED};
use crate::app::logique::lecteur::{libelle_vitesse, VITESSES_VOD};
use crate::app::logique::recherche::*;
use crate::app::logique::reglages::{LGPL_SOURCES_URL, QUALITY_ORDER};
use crate::app::logique::soutien::SUPPORT_URL;
use crate::app::*;
use crate::config::MASQUAGES;
use crate::i18n::{os, tr};
use eframe::egui::Ui;

pub(super) struct Groupe {
    pub section: u8,
    pub titre: &'static str,
    pub lignes: &'static [&'static str],
}

const fn groupe(section: u8, titre: &'static str, lignes: &'static [&'static str]) -> Groupe {
    Groupe {
        section,
        titre,
        lignes,
    }
}

const TRAY: &str = "Réduire dans la zone de notification à la fermeture";
const SOURCE: &str = "Code source sur GitHub";
const SOURCES_LGPL: &str = "Code source et compilation";
const BUG: &str = "Signaler un bug";
const ADRESSE: &str = "app.velka@gmail.com";
const LICENCE: &str = "Le lecteur vidéo utilise libmpv (mpv) et FFmpeg, sous licence LGPL version 2.1 ou ultérieure. Vous pouvez remplacer libmpv par votre propre version dans {section}.";
/// Volume au lancement : un cran du curseur au clavier.
const PAS_VOLUME: f32 = 5.0;
const PAS_TAILLE: f32 = 0.05;
const PAS_VITESSE: f32 = 0.1;
const TAILLES: [f32; 2] = [0.8, 1.5];
const VITESSES: [f32; 2] = [0.5, 3.0];
/// Au-delà, les choix sont dans une liste.
const EN_PILULE: usize = 4;

/// Dans l'ordre de l'écran.
#[rustfmt::skip]
pub(super) const GROUPES: &[Groupe] = &[
    groupe(TAB_GENERAL, "Langue", &["Langue"]),
    groupe(TAB_GENERAL, "Démarrage et fenêtre", &[os::STARTUP, TRAY, "Chaîne ouverte au démarrage"]),
    groupe(TAB_GENERAL, "Accueil et barre latérale", &[
        "Actualisation", "Aperçus des lives", "Chaînes suivies sur Twitch", "Chaînes dans la barre latérale", "Chaînes sur l'accueil",
        "Se souvenir du jeu choisi", "Clic sur une carte", "Historique des chaînes",
    ]),
    groupe(TAB_GENERAL, "Recommandations", &["Recommandations de chaînes", "Nombre de recommandations"]),
    groupe(TAB_ACCOUNT, "Compte Twitch", &["Compte Twitch"]),
    groupe(TAB_APPEARANCE, "Thème", &["Thème"]),
    groupe(TAB_APPEARANCE, "Couleur", &["Couleur"]),
    groupe(TAB_APPEARANCE, "Mise à l'échelle", &["Taille de l'interface"]),
    groupe(TAB_PLAYBACK, "Qualité et flux", &[
        "Qualité par défaut", "Faible latence", "Ouverture rapide des lives", "Codecs avancés (jusqu'à 1440p)", "Netteté de l'image",
        "Agrandissement de haute qualité", "Décodage vidéo matériel (GPU)", "Vitesse des VOD",
    ]),
    groupe(TAB_PLAYBACK, "Audio", &[
        "Volume stable", "Périphérique de sortie", "Démarrer en muet", "Cumuler le son des lives en Multistream",
        "Volume fixe au lancement", "Volume au lancement", "Volume maximum",
    ]),
    groupe(TAB_PLAYBACK, "Lecteur et comportement", &[
        "Toujours au premier plan", "Masquage des contrôles", "Fenêtre PiP au format de la vidéo",
        "Molette de la souris sur la vidéo = volume", "Clic sur la vidéo = pause", "Lueur du lecteur", "Minuteur de veille",
        "Durée personnalisée", "Mini-lecteur",
    ]),
    groupe(TAB_PLAYBACK, "Captures d'écran", &["Dossier d'enregistrement"]),
    groupe(TAB_CHAT, "Affichage et lisibilité", &[
        "Taille du texte", "Chat à gauche de la vidéo", "Chat en surimpression en plein écran", "Horodatage des messages",
    ]),
    groupe(TAB_CHAT, "Filtrage et alertes", &["Masquer les bots", "Mots surlignés", "Pseudos ignorés"]),
    groupe(TAB_CHAT, "Émotes et badges", &[
        "Émotes 7TV, BTTV et FFZ", "Émotes animées", "Badges du chat", "Abonnements et raids dans le chat",
    ]),
    groupe(TAB_NOTIFICATIONS, "Notifications", &[os::NOTIFY, "Envoyer une notification de test"]),
    groupe(TAB_SHORTCUTS, "Raccourcis clavier", &[
        "Pause / lecture", "Couper le son", "Volume +", "Volume -", "Plein écran", "Afficher / masquer le chat", "Image dans l'image",
        "Capture d'écran", "Infos techniques", "Rétablir les raccourcis",
    ]),
    groupe(TAB_SHORTCUTS, "Raccourcis non modifiables", &[
        "Quitter le plein écran, le PiP ou le live", "Rechercher une chaîne", "Zoom de l'interface", "Page précédente / suivante",
    ]),
    groupe(TAB_ACCESSIBILITY, "Mouvement et lisibilité", &["Animations", "Contraste élevé"]),
    groupe(TAB_ACCESSIBILITY, "Navigation et souris", &[
        "Focus clavier renforcé", "Boutons Précédent / Suivant de la souris", "Main sur les éléments cliquables", "Vitesse de défilement",
    ]),
    groupe(TAB_SYSTEM, "Stockage et configuration", &[
        "Cache des images", "Ouvrir le dossier de configuration", "Redémarrer l'application",
    ]),
    groupe(TAB_SYSTEM, "Composants externes", &["Streamlink", "libmpv", "Chemins personnalisés (facultatif)"]),
    groupe(TAB_SYSTEM, "Journaux et diagnostic", &[
        "Ouvrir le dossier du journal", "Copier le diagnostic", "Copier le rapport de plantage",
    ]),
    groupe(TAB_SYSTEM, "Zone de réinitialisation", &["Réinitialiser", "Désinstaller"]),
    groupe(TAB_ABOUT, "Version de l'application", &["Version de l'application", SOURCE, BUG, "Soutenir le projet"]),
    groupe(TAB_ABOUT, "Mises à jour", &["Vérification des mises à jour", "Rechercher des mises à jour"]),
    groupe(TAB_ABOUT, "Licences des composants", &["Licences des composants", SOURCES_LGPL]),
];

/// Lignes auxquelles mène un nom de la recherche : lui-même, celles de son groupe, ou celle qui le contient.
pub(super) fn lignes_de(nom: &'static str) -> Vec<&'static str> {
    match nom {
        "Effacer l'historique" => return vec!["Historique des chaînes"],
        "Raccourcis clavier" | "Effacer un raccourci" => return vec!["Rétablir les raccourcis"],
        _ => {}
    }
    if GROUPES.iter().any(|g| g.lignes.contains(&nom)) {
        return vec![nom];
    }
    let g = GROUPES.iter().find(|g| g.titre == nom);
    g.map(|g| g.lignes.to_vec()).unwrap_or_default()
}

/// Une valeur choisie parmi plusieurs : leurs noms, et le rang de celle d'aujourd'hui.
type Choix = (Vec<String>, usize);

/// Une valeur sur un curseur : elle, ses bornes et son pas, et comment elle s'écrit.
type Curseur = (f32, [f32; 3], String);

fn ouvrir_la_page(ctx: &egui::Context, url: impl Into<String>) {
    ctx.open_url(egui::OpenUrl::new_tab(url.into()));
}

/// Instance isolée (`VELKA_DATA_DIR`, développement) : elle ne touche ni au démarrage ni aux fichiers du Velka installé.
pub(super) fn a_part() -> bool {
    crate::logging::isolated_dir().is_some()
}

impl VelkaApp {
    pub(super) fn ligne_visible(&self, nom: &str) -> bool {
        let s = &self.settings;
        match nom {
            _ if hidden_on_this_os(nom) => false,
            "Chaînes dans la barre latérale" | "Chaînes sur l'accueil" => s.show_follows,
            "Nombre de recommandations" => s.recommendations,
            "Volume au lancement" => s.fixed_volume_on,
            "Durée personnalisée" => s.sleep_timer == SLEEP_CUSTOM,
            "Copier le rapport de plantage" => self.crash_report.is_some(),
            _ => true,
        }
    }

    /// Une ligne cachée tant qu'une autre n'est pas activée : la recherche montre cette autre.
    pub(super) fn ligne_ou_parent(&self, nom: &'static str) -> &'static str {
        if self.ligne_visible(nom) {
            return nom;
        }
        match nom {
            "Chaînes dans la barre latérale" | "Chaînes sur l'accueil" => {
                "Chaînes suivies sur Twitch"
            }
            "Nombre de recommandations" => "Recommandations de chaînes",
            "Volume au lancement" => "Volume fixe au lancement",
            "Durée personnalisée" => "Minuteur de veille",
            _ => nom,
        }
    }

    /// Réglage activé ou non : sa valeur.
    fn bascule_de(&mut self, nom: &str) -> Option<&mut bool> {
        let s = &mut self.settings;
        Some(match nom {
            TRAY => &mut s.close_to_tray,
            "Aperçus des lives" => &mut s.show_thumbnails,
            "Chaînes suivies sur Twitch" => &mut s.show_follows,
            "Se souvenir du jeu choisi" => &mut s.remember_game,
            "Recommandations de chaînes" => &mut s.recommendations,
            "Faible latence" => &mut s.low_latency,
            "Ouverture rapide des lives" => &mut s.ouverture_rapide,
            "Codecs avancés (jusqu'à 1440p)" => &mut s.codecs_avances,
            "Agrandissement de haute qualité" => &mut s.video_upscale,
            "Volume stable" => &mut s.normalize_audio,
            "Démarrer en muet" => &mut s.start_muted,
            "Cumuler le son des lives en Multistream" => &mut s.multi_mix_sounds,
            "Volume fixe au lancement" => &mut s.fixed_volume_on,
            "Toujours au premier plan" => &mut s.on_top,
            "Fenêtre PiP au format de la vidéo" => &mut s.pip_fit,
            "Molette de la souris sur la vidéo = volume" => &mut s.wheel_volume,
            "Clic sur la vidéo = pause" => &mut s.click_pause,
            "Mini-lecteur" => &mut s.mini_player,
            "Chat à gauche de la vidéo" => &mut s.chat_left,
            "Chat en surimpression en plein écran" => &mut s.fullscreen_chat_overlay,
            "Horodatage des messages" => &mut s.chat_timestamps,
            "Masquer les bots" => &mut s.chat_hide_bots,
            "Émotes 7TV, BTTV et FFZ" => &mut s.chat_third_party,
            "Émotes animées" => &mut s.chat_animated,
            "Badges du chat" => &mut s.chat_badges,
            "Abonnements et raids dans le chat" => &mut s.chat_annonces,
            os::NOTIFY => &mut s.notify_live,
            "Focus clavier renforcé" => &mut s.focus_strong,
            "Boutons Précédent / Suivant de la souris" => &mut s.mouse_nav,
            "Main sur les éléments cliquables" => &mut s.hand_cursor,
            "Vérification des mises à jour" => &mut s.check_updates,
            _ => return None,
        })
    }

    fn basculer_un_reglage(&mut self, ctx: &egui::Context, nom: &str) {
        let Some(v) = self.bascule_de(nom) else {
            return;
        };
        *v = !*v;
        let on = *v;
        match nom {
            "Faible latence" => self.changer_latence(ctx, on),
            "Agrandissement de haute qualité" => self.apply_video_options(),
            "Volume stable" => self.apply_audio_filter(),
            "Se souvenir du jeu choisi" => self.retenir_jeu(),
            // Celui qui est ouvert s'arrête, et on le dit.
            "Mini-lecteur" if !on && self.mini_visible() => {
                let nom = self.watching_login().map(str::to_owned);
                self.stop_watch(ctx);
                self.dire_arrete(&nom.unwrap_or_default());
            }
            _ => {}
        }
        ctx.request_repaint();
    }

    fn choix_de(&self, nom: &str) -> Option<Choix> {
        let s = &self.settings;
        let v = |noms: &[&str], i: u8| (noms.iter().map(|n| (*n).to_owned()).collect(), i.into());
        Some(match nom {
            "Actualisation" => v(
                &[
                    &tr("{n} s").replace("{n}", "20"),
                    &format_minutes(1),
                    tr("Manuelle"),
                ],
                s.refresh_mode,
            ),
            "Chaînes dans la barre latérale" => v(&["10", "20", "40"], s.sidebar_follow_limit),
            "Chaînes sur l'accueil" => v(&["12", "24", "40"], s.home_follow_limit),
            "Clic sur une carte" => v(&[tr("Ouvrir"), "PiP"], s.card_click),
            "Nombre de recommandations" => v(&["3", "5", "8"], s.recs_count),
            "Qualité par défaut" => {
                let noms = QUALITY_ORDER.map(nom_de_la_qualite);
                let rang = QUALITY_ORDER.iter().position(|q| *q == s.quality);
                v(&noms, rang.unwrap_or(0) as u8)
            }
            "Netteté de l'image" => v(
                &[tr("Désactivée"), tr("Légère"), tr("Moyenne"), tr("Forte")],
                s.video_sharpen,
            ),
            "Décodage vidéo matériel (GPU)" => v(
                &[tr("Automatique"), tr("Activé"), tr("Désactivé")],
                s.hw_decode,
            ),
            "Vitesse des VOD" => {
                let noms = VITESSES_VOD.iter().map(|x| libelle_vitesse(*x));
                (noms.collect(), s.vod_vitesse.into())
            }
            "Volume maximum" => v(&["100 %", "130 %"], u8::from(s.volume_max > 100)),
            "Masquage des contrôles" => v(
                &[
                    tr("1,5 s"),
                    tr("2,5 s"),
                    tr("5 s"),
                    tr("10 s"),
                    tr("Jamais"),
                ],
                MASQUAGES
                    .iter()
                    .position(|i| *i == s.controls_hide)
                    .unwrap_or(0) as u8,
            ),
            "Lueur du lecteur" => v(&[tr("Aucune"), tr("Statique"), tr("Vidéo")], s.player_glow),
            "Minuteur de veille" => (sleep_labels().to_vec(), s.sleep_timer.into()),
            "Animations" => v(
                &[tr("Complet"), tr("Réduit"), tr("Désactivé")],
                s.motion_level(),
            ),
            "Contraste élevé" => v(
                &[tr("Automatique"), tr("Activé"), tr("Désactivé")],
                s.high_contrast,
            ),
            _ => return None,
        })
    }

    fn choisir_un_reglage(&mut self, ctx: &egui::Context, nom: &str, rang: usize) {
        let i = rang as u8;
        let s = &mut self.settings;
        match nom {
            "Actualisation" => s.refresh_mode = i,
            "Chaînes dans la barre latérale" => s.sidebar_follow_limit = i,
            "Chaînes sur l'accueil" => s.home_follow_limit = i,
            "Clic sur une carte" => s.card_click = i,
            "Nombre de recommandations" => s.recs_count = i,
            "Qualité par défaut" => self.changer_qualite(ctx, QUALITY_ORDER[rang]),
            "Netteté de l'image" => {
                s.video_sharpen = i;
                self.apply_video_options();
            }
            "Décodage vidéo matériel (GPU)" => self.changer_decodage(ctx, i),
            "Vitesse des VOD" => {
                s.vod_vitesse = i;
                self.appliquer_vitesse();
            }
            "Volume maximum" => self.changer_volume_max(if i == 0 { 100 } else { 130 }),
            "Masquage des contrôles" => s.controls_hide = MASQUAGES[rang],
            "Lueur du lecteur" => s.player_glow = i,
            "Minuteur de veille" => {
                s.sleep_timer = i;
                self.reset_sleep_timer();
            }
            "Animations" => {
                if s.motion_level() == 0 && i == 2 {
                    style::finir_les_mouvements(ctx);
                }
                s.set_motion_level(i);
                apply_animations(ctx, s);
            }
            "Contraste élevé" => s.high_contrast = i,
            _ => {}
        }
        ctx.request_repaint();
    }

    fn curseur_de(&self, nom: &str) -> Option<Curseur> {
        let s = &self.settings;
        let part = |v: f32| {
            (
                v,
                [TAILLES[0], TAILLES[1], PAS_TAILLE],
                pour_cent(v * 100.0),
            )
        };
        Some(match nom {
            "Taille du texte" => part(s.chat_font_scale),
            "Taille de l'interface" => part(s.ui_zoom),
            "Vitesse de défilement" => {
                let v = s.scroll_speed;
                let ecrite = format!("{} ×", crate::i18n::decimal(f64::from(v), 1));
                (v, [VITESSES[0], VITESSES[1], PAS_VITESSE], ecrite)
            }
            "Volume au lancement" => {
                let v = f32::from(s.fixed_volume);
                (v, [0.0, f32::from(s.volume_max), PAS_VOLUME], pour_cent(v))
            }
            _ => return None,
        })
    }

    fn regler_un_curseur(&mut self, ctx: &egui::Context, nom: &str, v: f32) {
        let s = &mut self.settings;
        match nom {
            "Taille du texte" => s.chat_font_scale = v,
            // Appliquée au relâchement : le curseur ne bouge pas sous la souris (`appliquer_zoom_choisi`).
            "Taille de l'interface" => s.ui_zoom = v,
            "Vitesse de défilement" => {
                s.scroll_speed = v;
                apply_scroll_speed(ctx, v);
            }
            "Volume au lancement" => s.fixed_volume = v.round() as u8,
            _ => {}
        }
        ctx.request_repaint();
    }

    /// Phrase courte sous le nom.
    fn precision_de(&self, nom: &str) -> String {
        let fixe = match nom {
            "Chaînes suivies sur Twitch" if !self.connected() => {
                "Connectez-vous à Twitch pour activer"
            }
            "Périphérique de sortie" if self.audio_dev_lost => {
                crate::app::logique::son::AUDIO_DEVICE_LOST
            }
            "Dossier d'enregistrement" if self.shot_dir_err => SHOT_DIR_REFUSED,
            "Dossier d'enregistrement" if self.shot_dir_lost => SHOT_DIR_LOST,
            "Dossier d'enregistrement" => {
                let choisi = &self.settings.screenshot_dir;
                return if choisi.is_empty() {
                    default_screenshot_dir().display().to_string()
                } else {
                    choisi.clone()
                };
            }
            "Historique des chaînes" => return self.history.items.len().to_string(),
            "Masquer les bots" => return "Nightbot, StreamElements, Streamlabs…".to_owned(),
            "Cache des images" if self.cache_clearing || self.cache_size.is_none() => {
                return "…".to_owned()
            }
            "Cache des images" => return format_bytes(self.cache_size.unwrap_or(0)),
            "Version de l'application" => {
                let (a, b) = (
                    "Logiciel libre sous licence GPL-3.0 ou ultérieure.",
                    "Application non affiliée à Twitch.",
                );
                return format!("{} {}", tr(a), tr(b));
            }
            BUG => return ADRESSE.to_owned(),
            "Licences des composants" => {
                let t = tr(LICENCE);
                return t.replace("{section}", tr("Avancé et Système"));
            }
            _ => phrase_de(nom),
        };
        tr(fixe).to_owned()
    }

    /// Dit après l'action, à la place de la précision.
    fn dit_apres(nom: &str) -> &'static str {
        match nom {
            "Historique des chaînes" => "Historique effacé.",
            "Copier le diagnostic" => "Diagnostic copié.",
            "Copier le rapport de plantage" => "Rapport copié.",
            BUG => "Adresse copiée.",
            _ => "",
        }
    }

    pub(super) fn ligne_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        nom: &'static str,
        e: &mut Etat,
    ) {
        let heure = ctx.input(|i| i.time);
        // Ce qui n'est pas une ligne simple.
        match nom {
            "Thème" => return self.themes_ui(ui, ctx, e),
            "Couleur" => return self.couleurs_ui(ui, ctx, e),
            "Compte Twitch" => return self.compte_ui(ui, ctx, e),
            "Streamlink" => return self.composant_ui(ui, ctx, Tool::Streamlink, e),
            "libmpv" => return self.composant_ui(ui, ctx, Tool::Libmpv, e),
            "Chemins personnalisés (facultatif)" => return self.chemins_ui(ui, e),
            "Mots surlignés" | "Pseudos ignorés" => return self.mots_ui(ui, nom, e),
            "Rechercher des mises à jour" => return self.mises_a_jour_ui(ui, ctx, e),
            "Réinitialiser" | "Désinstaller" if e.confirme == Some(nom) => {
                return self.confirmation_ui(ui, ctx, nom, e);
            }
            "Dossier d'enregistrement" => self.check_screenshot_dir(ctx),
            _ => {}
        }
        let mut precision = self.precision_de(nom);
        if let Some((_, t)) = e.fait.filter(|(l, _)| *l == nom) {
            if heure - t < FAIT {
                precision = tr(Self::dit_apres(nom)).to_owned();
                ctx.request_repaint_after(Duration::from_secs_f64(FAIT - (heure - t)));
            }
        }
        let montree = e.montree(nom);
        let mut r = Reglage {
            precision: &precision,
            aide: crate::help::lookup(tr(nom)),
            montree,
            ..Reglage::new(tr(nom))
        };
        let connecte = self.connected();
        let suivies = nom == "Chaînes suivies sur Twitch";
        r.lien = matches!(nom, "Taille du texte" | "Taille de l'interface") || suivies && !connecte;

        if nom == os::STARTUP {
            let on = self.startup_on.unwrap_or(false);
            r.clic = Clic::Bascule(on);
            let actif = !a_part() && !self.startup_busy && self.startup_on.is_some();
            let clics = ui.add_enabled_ui(actif, |ui| c::ligne_de_reglage(ui, &r, |_| {}));
            if clics.inner.ligne {
                self.regler_demarrage(ctx, !on);
            }
            return;
        }
        if let Some(on) = self.bascule_de(nom).map(|v| *v) {
            let (ligne, lien) = if suivies && !connecte {
                // Sans compte, elle ne change rien : seul le lien vers la connexion sert.
                r.commande = 0.0;
                let clics = c::ligne_de_reglage(ui, &r, |_| {});
                (false, clics.lien)
            } else {
                r.clic = Clic::Bascule(on);
                let clics = c::ligne_de_reglage(ui, &r, |_| {});
                (clics.ligne, false)
            };
            if ligne {
                self.basculer_un_reglage(ctx, nom);
            }
            if lien {
                self.montrer_une_ligne(ctx, "Compte Twitch", e);
            }
            return;
        }
        if let Some((noms, rang)) = self.choix_de(nom) {
            let noms: Vec<&str> = noms.iter().map(String::as_str).collect();
            // Sans effet tant qu'on n'est pas connecté.
            let actif = connecte
                || !matches!(
                    nom,
                    "Chaînes dans la barre latérale" | "Chaînes sur l'accueil"
                );
            let voulu = ui.add_enabled_ui(actif, |ui| choix_ui(ui, &r, &noms, rang));
            if let Some(i) = voulu.inner {
                self.choisir_un_reglage(ctx, nom, i);
            }
            return;
        }
        if let Some((v, bornes, ecrite)) = self.curseur_de(nom) {
            let mut voulue = None;
            r.commande = c::largeur_du_curseur();
            let clics = c::ligne_de_reglage(ui, &r, |ui| {
                voulue = c::curseur_de_reglage(ui, r.nom, v, bornes, &ecrite);
            });
            if let Some(v) = voulue {
                self.regler_un_curseur(ctx, nom, v);
            }
            if clics.lien {
                let autre = if nom == "Taille du texte" {
                    "Taille de l'interface"
                } else {
                    "Taille du texte"
                };
                self.montrer_une_ligne(ctx, autre, e);
            }
            return;
        }
        if let Some((_, _, _)) = SHORTCUTS.iter().find(|(_, l, _)| *l == nom) {
            return self.raccourci_ui(ui, r, nom);
        }
        if let Some(touches) = touches_fixes(nom) {
            r.commande = c::largeur_texte(ui, &touches, Texte::Corps).ceil();
            c::ligne_de_reglage(ui, &r, |ui| {
                c::texte(ui, Texte::Corps, &touches);
            });
            return;
        }
        match nom {
            "Langue" => self.langue_ui(ui, r, e),
            "Chaîne ouverte au démarrage" => self.chaine_du_demarrage_ui(ui, ctx, r),
            "Périphérique de sortie" => self.sortie_ui(ui, r),
            "Durée personnalisée" => self.duree_ui(ui, r),
            "Dossier d'enregistrement" => self.dossier_ui(ui, r),
            _ => self.action_ui(ui, ctx, r, nom, e),
        }
    }

    /// Lignes qui font quelque chose, sans valeur à choisir.
    fn action_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        mut r: Reglage,
        nom: &'static str,
        e: &mut Etat,
    ) {
        let heure = ctx.input(|i| i.time);
        // Un bouton nommé, quand l'action change quelque chose ; sinon, toute la ligne se clique.
        let bouton = match nom {
            "Historique des chaînes" | "Cache des images" => Some(tr("Vider")),
            "Réinitialiser" => Some(tr("Réinitialiser")),
            "Désinstaller" => Some(tr("Désinstaller")),
            _ => None,
        };
        if let Some(t) = bouton {
            let actif = match nom {
                "Historique des chaînes" => !self.history.items.is_empty(),
                "Cache des images" => {
                    !self.cache_clearing && self.cache_size.is_some_and(|n| n > 0)
                }
                "Désinstaller" => !a_part(),
                _ => true,
            };
            r.commande = c::largeur_bouton(ui, Role::Panneau, false, t);
            let mut clic = false;
            c::ligne_de_reglage(ui, &r, |ui| {
                ui.add_enabled_ui(actif, |ui| {
                    clic = c::bouton(ui, Role::Panneau, None, t).clicked();
                });
            });
            if clic {
                match nom {
                    "Historique des chaînes" => {
                        self.effacer_historique();
                        e.fait = Some((nom, heure));
                    }
                    "Cache des images" => self.vider_cache(ctx),
                    _ => e.confirme = Some(nom),
                }
            }
            return;
        }
        // Le titre du groupe dit déjà leur nom.
        let version = format!("Velka {}", crate::update::current());
        let icone = match nom {
            "Version de l'application" => {
                let r = Reglage { nom: &version, ..r };
                c::ligne_de_reglage(ui, &r, |_| {});
                return;
            }
            "Licences des composants" => {
                r.nom = "libmpv, FFmpeg";
                c::ligne_de_reglage(ui, &r, |_| {});
                return;
            }
            "Envoyer une notification de test" => Icone::Cloche,
            "Rétablir les raccourcis" => Icone::Annuler,
            "Ouvrir le dossier de configuration" | "Ouvrir le dossier du journal" => Icone::Dossier,
            "Redémarrer l'application" => Icone::Actualiser,
            "Copier le diagnostic" | "Copier le rapport de plantage" | BUG => Icone::Copier,
            "Soutenir le projet" => Icone::Coeur,
            _ => Icone::ChevronDroite,
        };
        r.clic = Clic::Action(icone);
        let actif = match nom {
            "Rétablir les raccourcis" => !self.settings.shortcuts.is_empty(),
            "Redémarrer l'application" => !self.busy,
            _ => true,
        };
        let clics = ui.add_enabled_ui(actif, |ui| c::ligne_de_reglage(ui, &r, |_| {}));
        // Copié dans un fil : dit seulement quand c'est fait.
        if nom == "Copier le diagnostic" && std::mem::take(&mut self.diag_copied) {
            e.fait = Some((nom, heure));
        }
        if !clics.inner.ligne {
            return;
        }
        match nom {
            "Envoyer une notification de test" => self.notification_de_test(),
            "Rétablir les raccourcis" => {
                self.settings.shortcuts.clear();
                self.capture_shortcut = None;
            }
            "Ouvrir le dossier de configuration" => {
                let f = crate::config::settings_path();
                crate::procs::open_folder(f.parent().unwrap_or(&crate::logging::data_dir()));
            }
            "Ouvrir le dossier du journal" => self.ouvrir_dossier_donnees(),
            "Redémarrer l'application" => self.restart_app(ctx),
            "Copier le diagnostic" => self.copier_diagnostic(ctx),
            "Copier le rapport de plantage" => {
                self.copier_rapport_de_plantage(ctx);
                e.fait = Some((nom, heure));
            }
            // Copiée plutôt que `mailto:` : sans messagerie associée, Windows ouvre une page vide.
            BUG => {
                ctx.copy_text(ADRESSE.to_owned());
                e.fait = Some((nom, heure));
            }
            SOURCE => {
                let depot = crate::update::GITHUB_REPO;
                ouvrir_la_page(ctx, format!("https://github.com/{depot}"));
            }
            SOURCES_LGPL => ouvrir_la_page(ctx, LGPL_SOURCES_URL),
            "Soutenir le projet" => ouvrir_la_page(ctx, SUPPORT_URL),
            _ => {}
        }
    }

    /// La touche, qu'un clic permet de changer, et la croix pour ne plus en avoir.
    fn raccourci_ui(&mut self, ui: &mut Ui, mut r: Reglage, nom: &str) {
        let Some((action, _, _)) = SHORTCUTS.iter().find(|(_, l, _)| *l == nom) else {
            return;
        };
        let touche = self.shortcut_key(action);
        let en_cours = self.capture_shortcut == Some(action);
        let t = if en_cours {
            tr("Appuyez sur une touche…").to_owned()
        } else {
            touche.map_or_else(|| tr("Aucun").to_owned(), key_label)
        };
        let croix = style::E24 + style::E8;
        r.commande = c::largeur_bouton(ui, Role::Panneau, false, &t) + croix;
        let (mut changer, mut effacer) = (false, false);
        c::ligne_de_reglage(ui, &r, |ui| {
            let b = c::bouton(ui, Role::ChoixPanneau(en_cours), None, &t);
            changer = b.clicked();
            if en_cours && (b.clicked_elsewhere() || changer) {
                self.capture_shortcut = None;
            } else if changer {
                self.capture_shortcut = Some(action);
            }
            // Tab et les flèches sont pour la saisie : le focus reste ici.
            if self.capture_shortcut == Some(action) {
                b.request_focus();
                let tout = egui::EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                };
                ui.memory_mut(|m| m.set_focus_lock_filter(b.id, tout));
            }
            let (zone, _) =
                ui.allocate_exact_size(egui::Vec2::splat(style::E24), egui::Sense::hover());
            if touche.is_some() {
                let dit = tr("Effacer un raccourci");
                let b = c::croix(ui, zone.center(), ui.scope_id().with("croix"), dit);
                effacer = c::aide(b, dit).clicked();
            }
        });
        if effacer {
            self.effacer_raccourci(action);
        }
    }

    fn duree_ui(&mut self, ui: &mut Ui, mut r: Reglage) {
        let minutes = self.settings.sleep_custom_min;
        let t = format_minutes(minutes);
        let l = c::largeur_texte(ui, &t, Texte::Corps).ceil();
        r.commande = l + style::E12 + 2.0 * style::H_BOUTON + style::E8;
        let mut voulue = None;
        c::ligne_de_reglage(ui, &r, |ui| {
            c::texte(ui, Texte::Corps, &t);
            ui.add_space(style::E4);
            voulue = moins_et_plus(ui, Role::Panneau, minutes);
        });
        if let Some(v) = voulue {
            self.settings.sleep_custom_min = v;
            self.reset_sleep_timer();
        }
    }

    fn dossier_ui(&mut self, ui: &mut Ui, mut r: Reglage) {
        let noms = [tr("Parcourir…"), tr("Ouvrir le dossier")];
        let l = noms.map(|t| c::largeur_bouton(ui, Role::Panneau, false, t));
        r.commande = l[0] + style::E8 + l[1];
        let mut clics = [false; 2];
        c::ligne_de_reglage(ui, &r, |ui| {
            for (t, clic) in noms.iter().zip(&mut clics) {
                *clic = c::bouton(ui, Role::Panneau, None, t).clicked();
            }
        });
        if clics[0] {
            self.browse_screenshot_dir();
        }
        if clics[1] {
            self.ouvrir_dossier_captures();
        }
    }
}

/// « 110 % », avec une espace insécable.
fn pour_cent(v: f32) -> String {
    format!("{}\u{a0}%", v.round())
}

fn touches_fixes(nom: &str) -> Option<String> {
    Some(match nom {
        "Quitter le plein écran, le PiP ou le live" => tr("Échap").to_owned(),
        "Rechercher une chaîne" => "Ctrl K".to_owned(),
        "Zoom de l'interface" => "Ctrl +   Ctrl −   Ctrl 0".to_owned(),
        "Page précédente / suivante" => "Alt ←   Alt →".to_owned(),
        _ => return None,
    })
}

/// Quelques choix courts dans une pilule, sinon une liste. Rend le rang choisi, s'il change.
fn choix_ui(ui: &mut Ui, r: &Reglage, noms: &[&str], rang: usize) -> Option<usize> {
    let en_pilule = c::largeur_segments(ui, noms);
    let pilule = noms.len() <= EN_PILULE && en_pilule <= ui.available_width();
    let valeur = noms.get(rang).copied().unwrap_or_default();
    let l = Reglage {
        commande: if pilule {
            en_pilule
        } else {
            c::largeur_de_liste(ui, valeur)
        },
        ..*r
    };
    let mut voulu = None;
    c::ligne_de_reglage(ui, &l, |ui| {
        if pilule {
            voulu = c::segments_en(ui, noms, rang, Role::ChoixPanneau);
            return;
        }
        let b = c::bouton_de_liste(ui, l.nom, valeur);
        super::listes::menu(ui, &b, super::listes::LARGEUR, |ui| {
            for (i, nom) in noms.iter().enumerate() {
                if c::ligne_menu(ui, None, nom, Some(i == rang)).clicked() {
                    voulu = (i != rang).then_some(i);
                    ui.close();
                }
            }
        });
    });
    voulu
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// Chaque ligne n'est qu'à un endroit, et a sa traduction, comme les titres.
    #[test]
    fn lignes_uniques_et_traduites() {
        let mut vues = HashSet::new();
        for g in GROUPES {
            assert!(crate::i18n::english(g.titre).is_some(), "{}", g.titre);
            for l in g.lignes {
                assert!(vues.insert(*l), "deux fois : {l}");
                let marque = ["Streamlink", "libmpv"].contains(l);
                assert!(marque || crate::i18n::english(l).is_some(), "{l}");
            }
        }
        for t in 0..SETTINGS_TABS.len() as u8 {
            assert!(GROUPES.iter().any(|g| g.section == t), "section vide : {t}");
        }
    }

    /// Tout ce que la recherche connaît mène à une ligne de sa section. Le didacticiel attend son écran.
    #[test]
    fn la_recherche_mene_a_une_ligne() {
        for (nom, section) in SEARCH_INDEX {
            let lignes = lignes_de(nom);
            assert_eq!(lignes.is_empty(), *nom == "Revoir le didacticiel", "{nom}");
            for l in lignes {
                let ici = |g: &&Groupe| g.section == *section && g.lignes.contains(&l);
                assert!(GROUPES.iter().find(ici).is_some(), "{nom} : {l}");
            }
        }
    }

    /// Et chaque ligne se trouve en tapant son nom.
    #[test]
    fn chaque_ligne_se_trouve() {
        for l in GROUPES.iter().flat_map(|g| g.lignes) {
            let connue = SEARCH_INDEX.iter().any(|(n, _)| lignes_de(n).contains(l));
            assert!(connue, "introuvable : {l}");
        }
    }

    /// Phrases courtes : toutes traduites.
    #[test]
    fn precisions_traduites() {
        for l in GROUPES.iter().flat_map(|g| g.lignes) {
            let t = phrase_de(l);
            assert!(t.is_empty() || crate::i18n::english(t).is_some(), "{t}");
        }
    }
}
