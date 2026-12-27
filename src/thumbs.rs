//! Aperçus des lives (image du direct) et vignettes des VOD et clips : téléchargés en arrière-plan (plusieurs à la
//! fois), gardés en mémoire seulement. Les aperçus des lives sont renouvelés toutes les 5 minutes tant qu'ils sont
//! affichés ; une vignette (image fixe) n'est jamais retéléchargée et quitte la mémoire 2 minutes après son dernier
//! affichage.
use eframe::egui;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

const MAX_BYTES: u64 = 2 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(8);
const REFRESH: Duration = Duration::from_secs(300);
/// Vignette de VOD ou de clip plus affichée depuis ce délai : texture libérée.
const OUBLI_VIGNETTE: Duration = Duration::from_secs(120);
/// Vignette qu'on n'a pas pu télécharger : redemandée après ce temps, tant qu'elle est à l'écran.
const REPRISE: Duration = Duration::from_secs(60);
/// Téléchargements simultanés : une page de 30 vignettes arrive d'un coup au lieu d'une par une.
const TELECHARGEURS: usize = 6;
/// Largeur maximale gardée en mémoire pour une vignette (une carte n'en affiche pas plus).
const LARGEUR_VIGNETTE: u32 = 640;

/// Image réduite à quelques pixels : ses couleurs, sans aucun détail.
const AMBIANCE: [u32; 2] = [8, 4];

/// Deux couleurs vives d'un aperçu (la plus marquée, puis la plus différente d'elle) : lueur du lecteur.
type Vives = [egui::Color32; 2];
/// Aperçu prêt : clé, image, couleurs de la lueur (aucune pour une jaquette, qui ne s'en sert pas).
type Recu = (String, egui::ColorImage, Option<Vives>);

pub struct Thumbs {
    textures: HashMap<String, egui::TextureHandle>,
    vives: HashMap<String, Vives>,
    requested: HashMap<String, Instant>,
    /// Dernier affichage de chaque vignette (clé en `https://`).
    vu: HashMap<String, Instant>,
    request: Sender<String>,
    done: Receiver<Recu>,
    ctx: egui::Context,
}

/// Adresse de l'aperçu d'un live (CDN public de Twitch) ; `None` si le nom est invalide.
pub fn preview_url(login: &str) -> Option<String> {
    // Captures du site (version de développement seulement) : `VELKA_APERCU_HD` demande les aperçus en 1920×1080.
    let taille = if cfg!(debug_assertions) && std::env::var_os("VELKA_APERCU_HD").is_some() {
        "1920x1080"
    } else {
        "440x248"
    };
    (crate::login::normalize(login).as_deref() == Some(login)).then(|| {
        format!("https://static-cdn.jtvnw.net/previews-ttv/live_user_{login}-{taille}.jpg")
    })
}

/// Fin de la clé d'un aperçu en grand (jamais dans un nom de chaîne).
const GRANDE: &str = "@grande";

/// Clé de l'aperçu en grand d'une chaîne, à passer à `Thumbs::get` : le live mis en avant sur l'accueil.
pub fn cle_grande(login: &str) -> String {
    format!("{login}{GRANDE}")
}

/// Adresse à télécharger pour une clé : nom de chaîne (aperçu du live) ou adresse complète d'une vignette de VOD,
/// acceptée seulement sur le CDN public de Twitch.
fn url_of(key: &str) -> Option<String> {
    if let Some(login) = key.strip_suffix(GRANDE) {
        return preview_url(login).map(|u| u.replace("440x248", "1280x720"));
    }
    if key.starts_with("https://static-cdn.jtvnw.net/") && !key.chars().any(char::is_whitespace) {
        Some(key.to_string())
    } else {
        preview_url(key)
    }
}

/// Clé d'une vignette de VOD ou de clip (adresse complète), par opposition au nom d'une chaîne en direct.
fn est_vignette(key: &str) -> bool {
    key.starts_with("https://")
}

/// Jaquette d'une catégorie (3:4) : gardée entière, sans le recadrage 16:9 des aperçus.
fn est_jaquette(key: &str) -> bool {
    est_vignette(key) && key.contains("/ttv-boxart/")
}

fn download(agent: &ureq::Agent, login: &str) -> Option<(egui::ColorImage, Option<Vives>)> {
    let url = url_of(login)?;
    let mut resp = agent.get(&url).call().ok()?;
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .ok()?;
    // Dimensions et mémoire bornées (un fichier de 2 Mo peut annoncer une image géante).
    let mut reader = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let mut img = reader.decode().ok()?.to_rgba8();
    // Vignette trop grande : réduite avant d'aller en mémoire (4 fois moins de RAM pour un 1280 → 640).
    if est_vignette(login) && img.width() > LARGEUR_VIGNETTE {
        let h = (img.height() * LARGEUR_VIGNETTE / img.width()).max(1);
        img = image::imageops::resize(
            &img,
            LARGEUR_VIGNETTE,
            h,
            image::imageops::FilterType::Triangle,
        );
    }
    let apercu = if est_jaquette(login) {
        egui::ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize],
            img.as_raw(),
        )
    } else {
        recadrer(&img)
    };
    let amb = ambiance_de(login, &apercu);
    Some((apercu, amb))
}

/// Couleurs de la lueur, pour l'aperçu d'un live ou la vignette d'une VOD ; aucune pour une jaquette.
fn ambiance_de(login: &str, apercu: &egui::ColorImage) -> Option<Vives> {
    (!est_jaquette(login)).then(|| vives(&ambiance(apercu)))
}

/// Couleurs d'une image, si floues qu'on n'y reconnaît plus rien : à étirer derrière un texte.
pub fn couleurs_floues(img: &egui::ColorImage) -> egui::ColorImage {
    crate::couleurs::degrade_oklch(
        &ambiance(img),
        [AMBIANCE[0] as usize * 8, AMBIANCE[1] as usize * 8],
    )
}

/// Aperçu réduit à `AMBIANCE` pixels (moyenne de chaque zone).
fn ambiance(apercu: &egui::ColorImage) -> egui::ColorImage {
    let [w, h] = apercu.resolution();
    let brut: Vec<u8> = apercu.pixels().iter().flat_map(|c| c.to_array()).collect();
    match image::RgbaImage::from_raw(w as u32, h as u32, brut) {
        Some(img) => {
            let petit = image::imageops::resize(
                &img,
                AMBIANCE[0],
                AMBIANCE[1],
                image::imageops::FilterType::Triangle,
            );
            egui::ColorImage::from_rgba_unmultiplied(
                [AMBIANCE[0] as usize, AMBIANCE[1] as usize],
                petit.as_raw(),
            )
        }
        None => egui::ColorImage::filled([1, 1], egui::Color32::BLACK),
    }
}

/// Deux couleurs pour la lueur : le pixel le plus coloré (saturation × luminosité), puis celui dont la teinte s'en
/// éloigne le plus (au moins 40°, sinon la même). Ravivées : saturation 0,55 à 0,9, luminosité 0,95 ; une image grise
/// reste grise.
fn vives(img: &egui::ColorImage) -> [egui::Color32; 2] {
    vives_de(img, None)
}

/// Couleurs de la lueur qui suit la vidéo (`img` : image du live réduite) : comme `vives`, mais leur luminosité suit
/// celle de l'image (scène sombre, lueur sombre ; 0,2 à 0,95), comme l'éclairage d'ambiance d'un téléviseur.
pub fn vives_video(img: &egui::ColorImage) -> [egui::Color32; 2] {
    let n = img.pixels().len().max(1) as f32;
    let moyenne: f32 = img
        .pixels()
        .iter()
        .map(|&c| egui::ecolor::HsvaGamma::from(c).v)
        .sum::<f32>()
        / n;
    vives_de(img, Some((moyenne * 1.6).clamp(0.2, 0.95)))
}

/// `lumiere` : luminosité imposée aux deux couleurs (0,95 sans).
fn vives_de(img: &egui::ColorImage, lumiere: Option<f32>) -> [egui::Color32; 2] {
    use egui::ecolor::HsvaGamma;
    let hsv: Vec<HsvaGamma> = img.pixels().iter().map(|&c| HsvaGamma::from(c)).collect();
    let score = |h: &HsvaGamma| h.s * h.v;
    let Some(a) = hsv
        .iter()
        .copied()
        .max_by(|x, y| score(x).total_cmp(&score(y)))
    else {
        return [egui::Color32::GRAY; 2];
    };
    let ecart = |h: &HsvaGamma| {
        let d = (h.h - a.h).abs();
        d.min(1.0 - d)
    };
    let b = hsv
        .iter()
        .copied()
        .filter(|h| ecart(h) >= 40.0 / 360.0 && h.s > 0.15)
        .max_by(|x, y| score(x).total_cmp(&score(y)))
        .unwrap_or(a);
    let raviver = |mut h: HsvaGamma| {
        if h.s > 0.12 {
            h.s = h.s.clamp(0.55, 0.9);
        }
        h.v = lumiere.unwrap_or(0.95);
        h.a = 1.0;
        egui::Color32::from(h)
    };
    [raviver(a), raviver(b)]
}

/// Écart maximal (par canal) pour qu'une colonne compte comme une bande unie.
const BANDE_ECART: i16 = 10;

/// Colonnes du contenu (début inclus, fin exclue), sans les bandes unies de gauche et de droite qu'ajoutent les lives
/// qui ne sont pas en 16:9. Au plus 30 % de la largeur de chaque côté ; une image entièrement unie reste entière.
fn colonnes_utiles(img: &image::RgbaImage) -> (u32, u32) {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return (0, w);
    }
    let unie = |x: u32| {
        let r = img.get_pixel(x, 0).0;
        (0..h).all(|y| {
            let p = img.get_pixel(x, y).0;
            (0..3).all(|c| (p[c] as i16 - r[c] as i16).abs() <= BANDE_ECART)
        })
    };
    let max = w * 3 / 10;
    let gauche = (0..max).take_while(|&x| unie(x)).count() as u32;
    let droite = (0..max).take_while(|&i| unie(w - 1 - i)).count() as u32;
    if gauche == max && droite == max {
        return (0, w);
    }
    (gauche, w - droite)
}

/// Aperçu sans bandes latérales, ramené en 16:9 (centré) pour que les cartes et la vedette le coupent sans le
/// déformer ni montrer de bord gris.
fn recadrer(img: &image::RgbaImage) -> egui::ColorImage {
    let (x0, x1) = colonnes_utiles(img);
    let (w, h) = (x1 - x0, img.height());
    let h_utile = ((w * 9 + 8) / 16).clamp(1, h.max(1));
    let y0 = (h - h_utile) / 2;
    let vue = image::imageops::crop_imm(img, x0, y0, w, h_utile).to_image();
    egui::ColorImage::from_rgba_unmultiplied(
        [vue.width() as usize, vue.height() as usize],
        vue.as_raw(),
    )
}

impl Thumbs {
    pub fn new(ctx: &egui::Context) -> Self {
        let (request, req_rx) = channel::<String>();
        let (done_tx, done) = channel();
        let req_rx = std::sync::Arc::new(std::sync::Mutex::new(req_rx));
        for _ in 0..TELECHARGEURS {
            let (req_rx, done_tx, thread_ctx) = (req_rx.clone(), done_tx.clone(), ctx.clone());
            crate::fils::lancer(move || {
                let agent = crate::net::agent_https(TIMEOUT);
                // Verrou relâché dès la demande reçue (consommé dans `and_then`) : les autres fils prennent les
                // suivantes pendant ce téléchargement.
                while let Ok(login) = req_rx
                    .lock()
                    .map_err(drop)
                    .and_then(|r| r.recv().map_err(drop))
                {
                    if let Some((img, amb)) = download(&agent, &login) {
                        if done_tx.send((login, img, amb)).is_err() {
                            break;
                        }
                        thread_ctx.request_repaint();
                    }
                }
            });
        }
        Self {
            textures: HashMap::new(),
            vives: HashMap::new(),
            requested: HashMap::new(),
            vu: HashMap::new(),
            request,
            done,
            ctx: ctx.clone(),
        }
    }

    /// À appeler à chaque image : charge les aperçus arrivés.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((login, img, amb)) = self.done.try_recv() {
            let tex = ctx.load_texture(format!("thumb-{login}"), img, egui::TextureOptions::LINEAR);
            if let Some(vives) = amb {
                self.vives.insert(login.clone(), vives);
            }
            self.textures.insert(login, tex);
        }
        // Aperçu plus demandé depuis deux renouvellements (chaîne hors ligne ou plus affichée), ou vignette plus
        // affichée depuis `OUBLI_VIGNETTE` : texture libérée (et retéléchargée si elle revient à l'écran).
        self.vu.retain(|_, t| t.elapsed() < OUBLI_VIGNETTE);
        let vu = &self.vu;
        self.requested.retain(|k, t| {
            if est_vignette(k) {
                vu.contains_key(k)
            } else {
                t.elapsed() < 2 * REFRESH
            }
        });
        let requested = &self.requested;
        self.textures.retain(|l, _| requested.contains_key(l));
        self.vives.retain(|l, _| requested.contains_key(l));
    }

    /// Couleurs de la lueur, si l'aperçu est prêt (même cycle de vie que lui).
    pub fn vives(&self, cle: &str) -> Option<Vives> {
        self.vives.get(cle).copied()
    }

    /// Texture de l'aperçu s'il est prêt (`login` : nom de chaîne, ou adresse de la vignette d'une VOD ; l'ancien reste affiché pendant le renouvellement).
    pub fn get(&mut self, login: &str) -> Option<egui::TextureId> {
        // Vignette : image fixe, demandée une seule fois tant qu'elle reste à l'écran.
        let vignette = est_vignette(login);
        if vignette {
            self.vu.insert(login.to_string(), Instant::now());
        }
        let stale = self.requested.get(login).is_none_or(|t| {
            let manque = vignette && !self.textures.contains_key(login);
            (!vignette && t.elapsed() >= REFRESH) || (manque && t.elapsed() >= REPRISE)
        });
        if stale && url_of(login).is_some() {
            self.requested.insert(login.to_string(), Instant::now());
            let _ = self.request.send(login.to_string());
            if !vignette {
                self.ctx.request_repaint_after(REFRESH);
            }
        }
        self.textures.get(login).map(|t| t.id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn couleurs_de_la_lueur() {
        // Moitié rouge, moitié bleue : les deux teintes ressortent, ravivées.
        let mut img = egui::ColorImage::filled([8, 4], egui::Color32::from_rgb(150, 40, 40));
        for (i, p) in img.pixels_mut().iter_mut().enumerate() {
            if i % 8 >= 4 {
                *p = egui::Color32::from_rgb(30, 50, 140);
            }
        }
        let [a, b] = vives(&img);
        assert!(a.r() > a.b() && b.b() > b.r(), "{a:?} {b:?}");
        // Vidéo : une scène sombre donne une lueur sombre, une scène claire une lueur vive.
        let sombre = egui::ColorImage::filled([8, 6], egui::Color32::from_rgb(20, 8, 8));
        let claire = egui::ColorImage::filled([8, 6], egui::Color32::from_rgb(230, 90, 90));
        assert!(vives_video(&sombre)[0].r() < vives_video(&claire)[0].r() / 2);
        // Image grise : pas de couleur inventée.
        let [g, _] = vives(&egui::ColorImage::filled(
            [8, 4],
            egui::Color32::from_gray(90),
        ));
        assert!(g.r().abs_diff(g.b()) < 8, "{g:?}");
    }

    #[test]
    fn adresse_vignette_vod() {
        let u = "https://static-cdn.jtvnw.net/cf_vods/d2/x/thumb/thumb0-640x360.jpg";
        assert_eq!(url_of(u).as_deref(), Some(u));
        assert_eq!(url_of("https://exemple.com/x.jpg"), None);
        assert_eq!(url_of("https://static-cdn.jtvnw.net/a b.jpg"), None);
        assert!(url_of("xqc").is_some());
        let grande = url_of(&cle_grande("xqc")).unwrap_or_default();
        assert!(grande.ends_with("live_user_xqc-1280x720.jpg"), "{grande}");
    }

    #[test]
    fn jaquette_sans_recadrage() {
        assert!(est_jaquette(
            "https://static-cdn.jtvnw.net/ttv-boxart/509658-144x192.jpg"
        ));
        assert!(!est_jaquette(
            "https://static-cdn.jtvnw.net/cf_vods/x/thumb/thumb0-320x180.jpg"
        ));
        assert!(!est_jaquette("ttv-boxart"));
    }

    #[test]
    fn adresse_apercu() {
        assert_eq!(
            preview_url("xqc").as_deref(),
            Some("https://static-cdn.jtvnw.net/previews-ttv/live_user_xqc-440x248.jpg")
        );
        assert!(preview_url("../x").is_none());
        assert!(preview_url("Mauvais Nom").is_none());
    }

    /// Image 16:9 avec des bandes unies à gauche et à droite (live diffusé en 4:3) : les bandes sont coupées et
    /// l'image reste en 16:9 (le haut et le bas du contenu sont recadrés).
    #[test]
    fn bandes_laterales_coupees() {
        let (w, h) = (160u32, 90u32);
        let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba([35, 35, 35, 255]));
        // Contenu de x = 20 à 139, avec du relief (pas uni).
        for x in 20..140 {
            for y in 0..h {
                img.put_pixel(x, y, image::Rgba([(x * 2) as u8, (y * 2) as u8, 90, 255]));
            }
        }
        assert_eq!(colonnes_utiles(&img), (20, 140));
        let c = recadrer(&img);
        assert_eq!(c.resolution(), [120, 68]);
        // Aucune colonne grise de bord ne reste.
        assert_ne!(c.pixels()[0], egui::Color32::from_rgb(35, 35, 35));
        assert_ne!(c.pixels()[119], egui::Color32::from_rgb(35, 35, 35));
        // Image sans bandes : inchangée ; image entièrement unie : inchangée.
        let plein = image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([x as u8, y as u8, 0, 255]));
        assert_eq!(colonnes_utiles(&plein), (0, w));
        let uni = image::RgbaImage::from_pixel(w, h, image::Rgba([0, 0, 0, 255]));
        assert_eq!(colonnes_utiles(&uni), (0, w));
    }

    /// Un aperçu qui n'est plus affiché depuis deux renouvellements quitte la mémoire ; un aperçu affiché reste.
    #[test]
    fn apercus_plus_affiches_liberes() {
        let ctx = egui::Context::default();
        let mut t = Thumbs::new(&ctx);
        let image = || egui::ColorImage::filled([2, 2], egui::Color32::BLACK);
        for login in ["ancien", "recent"] {
            let tex = ctx.load_texture(login, image(), egui::TextureOptions::LINEAR);
            t.textures.insert(login.to_string(), tex);
        }
        let old = Instant::now().checked_sub(2 * REFRESH + Duration::from_secs(1));
        t.requested.insert("ancien".into(), old.unwrap());
        t.requested.insert("recent".into(), Instant::now());
        t.poll(&ctx);
        assert!(!t.textures.contains_key("ancien") && !t.requested.contains_key("ancien"));
        assert!(t.textures.contains_key("recent"));
    }

    /// Une vignette n'est jamais redemandée tant qu'elle est affichée, et quitte la mémoire une fois plus affichée.
    #[test]
    fn vignettes_fixes_puis_liberees() {
        let ctx = egui::Context::default();
        let mut t = Thumbs::new(&ctx);
        let (vieille, fraiche) = (
            "https://static-cdn.jtvnw.net/a.jpg",
            "https://static-cdn.jtvnw.net/b.jpg",
        );
        let longtemps = Instant::now().checked_sub(3 * REFRESH).unwrap();
        for k in [vieille, fraiche] {
            let tex = ctx.load_texture(
                k,
                egui::ColorImage::filled([2, 2], egui::Color32::BLACK),
                egui::TextureOptions::LINEAR,
            );
            t.textures.insert(k.to_string(), tex);
            t.requested.insert(k.to_string(), longtemps);
        }
        t.vu.insert(
            vieille.into(),
            Instant::now().checked_sub(OUBLI_VIGNETTE * 2).unwrap(),
        );
        // Affichée : pas de nouvelle demande malgré une première demande ancienne.
        assert!(t.get(fraiche).is_some());
        assert_eq!(t.requested[fraiche], longtemps);
        t.poll(&ctx);
        assert!(t.textures.contains_key(fraiche));
        assert!(!t.textures.contains_key(vieille) && !t.requested.contains_key(vieille));
    }

    /// La lueur d'une VOD vient de sa vignette ; une jaquette de catégorie n'en donne pas.
    #[test]
    fn lueur_d_une_vod() {
        let img = egui::ColorImage::filled([64, 36], egui::Color32::RED);
        let [a, _] = ambiance_de("https://static-cdn.jtvnw.net/cf_vods/x.jpg", &img).unwrap();
        assert!(a.r() > a.g() && a.r() > a.b(), "{a:?}");
        assert!(ambiance_de("xqc", &img).is_some());
        assert!(ambiance_de(
            "https://static-cdn.jtvnw.net/ttv-boxart/1-144x192.jpg",
            &img
        )
        .is_none());
    }

    /// L'image réduite garde ses couleurs à leur place : rouge à gauche, bleu à droite.
    #[test]
    fn ambiance_aux_couleurs_du_live() {
        let mut img = egui::ColorImage::filled([160, 90], egui::Color32::from_rgb(200, 0, 0));
        for y in 0..90 {
            for x in 80..160 {
                img.pixels_mut()[y * 160 + x] = egui::Color32::from_rgb(0, 0, 200);
            }
        }
        let a = ambiance(&img);
        assert_eq!(a.resolution(), [8, 4]);
        assert!(a.pixels()[0].r() > 150 && a.pixels()[0].b() < 50);
        assert!(a.pixels()[7].b() > 150 && a.pixels()[7].r() < 50);
    }
}
