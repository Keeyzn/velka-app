//! Photos de profil des chaînes : téléchargement en arrière-plan, cache disque (7 jours) et textures.
//! Les adresses viennent de `twitch.rs` ; une photo n'est demandée qu'une fois par session.
use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime};

const SIZE: u32 = 64;
/// Photo en grand (prochain live du Planning).
const GRANDE: u32 = 256;
const MAX_BYTES: u64 = 2 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(8);
/// Photo qu'on n'a pas pu demander (réseau coupé) : redemandée après ce temps.
const REPRISE: Duration = Duration::from_secs(20);
const VALIDITY: Duration = Duration::from_secs(7 * 24 * 3600);

pub struct Avatars {
    textures: HashMap<String, egui::TextureHandle>,
    requested: HashSet<String>,
    /// Demandes ratées : celles qui arrivent, puis celles qui attendent, avec leur heure.
    ratees_recues: Receiver<Vec<String>>,
    ratees: Vec<(Instant, Vec<String>)>,
    pending: Vec<String>,
    request: Sender<Vec<String>>,
    done: Receiver<(String, egui::ColorImage)>,
    ctx: egui::Context,
    /// Photo en niveaux de gris de la dernière chaîne hors ligne affichée (une seule gardée).
    gris: Option<(String, Option<egui::TextureHandle>)>,
    /// Photo en grand de la dernière chaîne demandée ainsi (une seule gardée), et ses couleurs floues.
    grande: Option<(String, Option<[egui::TextureHandle; 2]>)>,
    grande_recue: (Sender<Grande>, Receiver<Grande>),
}

/// Chaîne, photo en grand, couleurs floues.
type Grande = (String, [egui::ColorImage; 2]);

fn cache_dir() -> PathBuf {
    crate::logging::data_dir().join("cache").join("avatars")
}

fn cache_path(login: &str) -> PathBuf {
    cache_dir().join(format!("{login}.png"))
}

/// « - » : absent des noms de chaîne, le fichier n'est celui d'aucune autre.
fn grande_path(login: &str) -> PathBuf {
    cache_dir().join(format!("{login}-grande.png"))
}

/// Décode une photo (PNG ou JPEG) et la réduit à `cote`×`cote`.
/// Image reçue du réseau : dimensions et mémoire bornées (un fichier de 2 Mo peut annoncer une image géante).
fn decode(bytes: &[u8], cote: u32) -> Option<image::RgbaImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    Some(
        img.resize_to_fill(cote, cote, image::imageops::FilterType::Triangle)
            .to_rgba8(),
    )
}

fn to_color_image(img: &image::RgbaImage) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    )
}

fn read_cache(login: &str) -> Option<egui::ColorImage> {
    let bytes = fs::read(cache_path(login)).ok()?;
    decode(&bytes, SIZE).map(|i| to_color_image(&i))
}

/// Niveaux de gris (luminance), transparence gardée.
fn en_gris(img: &mut egui::ColorImage) {
    for p in img.pixels_mut() {
        let l = (0.299 * f32::from(p.r()) + 0.587 * f32::from(p.g()) + 0.114 * f32::from(p.b()))
            .round() as u8;
        *p = egui::Color32::from_rgba_premultiplied(l, l, l, p.a());
    }
}

fn est_frais(chemin: PathBuf) -> bool {
    fs::metadata(chemin)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < VALIDITY)
}

fn download(agent: &ureq::Agent, url: &str, cote: u32) -> Option<image::RgbaImage> {
    if !url.starts_with("https://") {
        return None;
    }
    let mut resp = agent.get(url).call().ok()?;
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .ok()?;
    decode(&bytes, cote)
}

/// Photo en grand : du disque si elle est récente, sinon de Twitch ; à défaut l'ancienne, puis la petite.
fn lire_la_grande(login: &str) -> Option<egui::ColorImage> {
    let chemin = grande_path(login);
    let du_disque = || {
        let img = decode(&fs::read(grande_path(login)).ok()?, GRANDE)?;
        Some(to_color_image(&img))
    };
    if est_frais(grande_path(login)) {
        if let Some(img) = du_disque() {
            return Some(img);
        }
    }
    let agent = crate::net::agent_https(TIMEOUT);
    let recue = crate::twitch::fetch_grande_photo(login).and_then(|u| download(&agent, &u, GRANDE));
    let Some(img) = recue else {
        return du_disque().or_else(|| read_cache(login));
    };
    let _ = fs::create_dir_all(cache_dir());
    if let Err(e) = img.save_with_format(chemin, image::ImageFormat::Png) {
        crate::logging::log(&format!("Photo de {login} non enregistrée : {e}"));
    }
    Some(to_color_image(&img))
}

fn worker(
    rx: Receiver<Vec<String>>,
    tx: Sender<(String, egui::ColorImage)>,
    ratees_tx: Sender<Vec<String>>,
    ctx: egui::Context,
) {
    let agent = crate::net::agent_https(TIMEOUT);
    let send = |login: &str, img: egui::ColorImage| {
        let ok = tx.send((login.to_string(), img)).is_ok();
        ctx.request_repaint();
        ok
    };
    while let Ok(batch) = rx.recv() {
        let mut stale: Vec<String> = Vec::new();
        for login in batch {
            // Photo en cache : affichée tout de suite, même périmée (on la garde si le réseau échoue).
            if let Some(img) = read_cache(&login) {
                if !send(&login, img) {
                    return;
                }
            }
            if !est_frais(cache_path(&login)) {
                stale.push(login);
            }
        }
        if stale.is_empty() {
            continue;
        }
        let (urls, mut ratees) = crate::twitch::fetch_avatar_urls(&stale);
        for login in &stale {
            // Sans adresse : la chaîne n'existe pas, ou elle est déjà dans `ratees`.
            let Some(url) = urls.get(login) else {
                continue;
            };
            let Some(img) = download(&agent, url, SIZE) else {
                ratees.push(login.clone());
                continue;
            };
            let _ = fs::create_dir_all(cache_dir());
            if let Err(e) = img.save_with_format(cache_path(login), image::ImageFormat::Png) {
                crate::logging::log(&format!("Photo de {login} non enregistrée : {e}"));
            }
            if !send(login, to_color_image(&img)) {
                return;
            }
        }
        if !ratees.is_empty() {
            let _ = ratees_tx.send(ratees);
            ctx.request_repaint();
        }
    }
}

impl Avatars {
    pub fn new(ctx: &egui::Context) -> Self {
        let (request, req_rx) = channel::<Vec<String>>();
        let (done_tx, done) = channel();
        let (ratees_tx, ratees_recues) = channel();
        let thread_ctx = ctx.clone();
        crate::fils::lancer(move || worker(req_rx, done_tx, ratees_tx, thread_ctx));
        Self {
            textures: HashMap::new(),
            requested: HashSet::new(),
            ratees_recues,
            ratees: Vec::new(),
            pending: Vec::new(),
            request,
            done,
            ctx: ctx.clone(),
            gris: None,
            grande: None,
            grande_recue: channel(),
        }
    }

    /// Demande la photo d'une chaîne (une seule fois par session).
    pub fn request(&mut self, login: &str) {
        if crate::login::normalize(login).as_deref() == Some(login)
            && self.requested.insert(login.to_string())
        {
            self.pending.push(login.to_string());
            self.ctx.request_repaint();
        }
    }

    /// À appeler à chaque image : envoie les demandes groupées, charge les photos arrivées.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(l) = self.ratees_recues.try_recv() {
            self.ratees.push((Instant::now(), l));
            ctx.request_repaint_after(REPRISE);
        }
        self.redemander(REPRISE);
        if !self.pending.is_empty() {
            let _ = self.request.send(std::mem::take(&mut self.pending));
        }
        while let Ok((login, img)) = self.done.try_recv() {
            let tex =
                ctx.load_texture(format!("avatar-{login}"), img, egui::TextureOptions::LINEAR);
            self.textures.insert(login, tex);
        }
        while let Ok((login, images)) = self.grande_recue.1.try_recv() {
            if let Some((l, place)) = self.grande.as_mut().filter(|(l, _)| *l == login) {
                let [photo, couleurs] = images;
                let charger = |quoi: &str, img| {
                    ctx.load_texture(format!("{quoi}-{l}"), img, egui::TextureOptions::LINEAR)
                };
                *place = Some([
                    charger("grande", photo),
                    charger("grande-couleurs", couleurs),
                ]);
            }
        }
    }

    /// Le réseau est revenu : les photos ratées depuis au moins `age` sont à redemander.
    pub fn redemander(&mut self, age: Duration) {
        let (pretes, attendent) = std::mem::take(&mut self.ratees)
            .into_iter()
            .partition(|(t, _)| t.elapsed() >= age);
        self.ratees = attendent;
        for (_, logins) in pretes {
            for l in &logins {
                self.request_encore(l);
            }
        }
        // Celle du Planning, si elle manque.
        if age.is_zero() && self.grande.as_ref().is_some_and(|(_, t)| t.is_none()) {
            self.grande = None;
        }
    }

    fn request_encore(&mut self, login: &str) {
        self.requested.remove(login);
        self.request(login);
    }

    /// Texture de la photo si elle est prête ; sinon la demande et renvoie `None` (lettre de la chaîne).
    pub fn get(&mut self, login: &str) -> Option<egui::TextureId> {
        self.request(login);
        self.textures.get(login).map(|t| t.id())
    }

    /// Photo en grand et ses couleurs floues, si elles sont prêtes ; sinon les demande.
    pub fn grande(&mut self, login: &str) -> Option<[egui::TextureId; 2]> {
        if self.grande.as_ref().is_none_or(|(l, _)| l != login) {
            self.grande = Some((login.to_string(), None));
            let (tx, ctx, l) = (
                self.grande_recue.0.clone(),
                self.ctx.clone(),
                login.to_string(),
            );
            crate::fils::lancer(move || {
                if let Some(img) = lire_la_grande(&l) {
                    let couleurs = crate::thumbs::couleurs_floues(&img);
                    let _ = tx.send((l, [img, couleurs]));
                    ctx.request_repaint();
                }
            });
        }
        let (_, t) = self.grande.as_ref()?;
        t.as_ref().map(|t| [t[0].id(), t[1].id()])
    }

    /// Photo en niveaux de gris (chaîne hors ligne), tirée du cache disque une fois la photo arrivée.
    pub fn get_gris(&mut self, login: &str) -> Option<egui::TextureId> {
        self.get(login)?;
        if self.gris.as_ref().is_none_or(|(l, _)| l != login) {
            let tex = read_cache(login).map(|mut img| {
                en_gris(&mut img);
                self.ctx.load_texture(
                    format!("avatar-gris-{login}"),
                    img,
                    egui::TextureOptions::LINEAR,
                )
            });
            self.gris = Some((login.to_string(), tex));
        }
        self.gris
            .as_ref()
            .and_then(|(_, t)| t.as_ref().map(|t| t.id()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::png;

    #[test]
    fn photo_en_gris() {
        let mut img = egui::ColorImage::new([2, 1], vec![egui::Color32::from_rgb(200, 40, 10); 2]);
        en_gris(&mut img);
        let p = img.pixels()[0];
        assert!(p.r() == p.g() && p.g() == p.b() && p.a() == 255);
        assert_eq!(p.r(), 84);
    }

    /// Une photo ordinaire est décodée ; une image aux dimensions géantes (fichier pourtant petit) est refusée.
    #[test]
    fn decodage_borne() {
        assert_eq!(
            decode(&png(300, 300), SIZE).map(|i| i.dimensions()),
            Some((SIZE, SIZE))
        );
        assert!(decode(&png(5000, 1), SIZE).is_none(), "largeur hors limite");
        assert!(decode(b"pas une image", SIZE).is_none());
    }
}
