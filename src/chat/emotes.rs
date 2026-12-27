//! Emotes (Twitch, 7TV, BTTV, FFZ) et badges du chat : téléchargement en arrière-plan, cache disque et
//! mémoire, animation des GIF (option « Emotes animées »).
use eframe::glow::{self, HasContext};
use eframe::{egui, egui_glow};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

/// Nombre d'images gardées au plus pour une emote animée (les autres sont fusionnées).
const MAX_FRAMES: usize = 60;
/// Images lues au plus dans un GIF.
const MAX_DECODED: usize = 240;

/// Images décodées et durée de chacune (ms ; 0 = image fixe).
type Frames = Vec<(egui::ColorImage, u32)>;

/// Mémoire des textures : au plus `MAX_EMOTES` emotes et `MAX_TEXTURE_BYTES` d'images en mémoire vidéo ;
/// au-delà, les emotes les moins récemment affichées sont libérées (rechargées depuis le cache disque si elles
/// reviennent dans le chat). Une emote affichée à l'image précédente, ou tout près de l'être, n'est jamais libérée.
const MAX_EMOTES: usize = 400;
const MAX_TEXTURE_BYTES: u64 = 128 * 1024 * 1024;

/// Emote que rien n'affiche depuis ce temps : libérée, même sous les plafonds, chat caché ou fenêtre réduite.
const OUBLI: Duration = Duration::from_secs(180);
/// Temps entre deux recherches de ces emotes.
const MENAGE: Duration = Duration::from_secs(30);

struct Anim {
    /// Texture et instant de fin (ms, cumulé) de chaque image.
    frames: Vec<(egui::TextureHandle, u32)>,
    total: u32,
    /// Mémoire occupée par toutes les images (octets).
    bytes: u64,
    /// Dernier usage (valeur de `Emotes::clock`).
    used: u64,
    /// Heure de ce dernier usage.
    vue: Instant,
}

enum Slot {
    /// Demandée ; vrai si son image a déjà été là (voir `Liberee`).
    Loading(bool),
    Ready(Anim),
    /// Heure de l'échec s'il est passager (réseau coupé) : redemandée après `REPRISE`, si elle est encore affichée.
    Failed(Option<Instant>),
    /// Image libérée : sa place reste celle d'une image, rien ne bouge dans le chat quand elle part ou revient.
    Liberee,
}

/// Où est ce qui montre une emote.
#[derive(Clone, Copy, PartialEq)]
pub enum Distance {
    /// À l'écran ou juste à côté : demandée et gardée.
    Proche,
    /// Pas encore placé : gardée, demandée si elle n'est jamais venue.
    Inconnue,
    /// Loin de l'écran : ni demandée ni gardée.
    Loin,
}

/// Ce qu'on montre d'une emote.
pub enum Vue {
    /// Sa texture, et vrai si elle est animée.
    Image(egui::TextureId, bool),
    /// L'image revient : sa place, vide.
    Place,
    /// Pas d'image : son nom.
    Texte,
}

/// Noms OpenGL des textures : fenêtre réduite, egui ne dessine plus et ne supprime donc rien.
#[derive(Default)]
struct Natives {
    /// Textures dont le nom sera connu au prochain dessin.
    attente: Vec<egui::TextureId>,
    noms: HashMap<egui::TextureId, glow::Texture>,
}

/// Emote qu'on n'a pas pu télécharger : redemandée après ce temps.
const REPRISE: Duration = Duration::from_secs(60);

/// Pourquoi une emote n'a pas d'image.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Echec {
    /// Pas de réponse : à redemander.
    Passager,
    /// Elle n'existe pas, ou son image est refusée.
    Definitif,
}

/// Emote, animée ou non, et ses images.
type Recue = (String, bool, Result<Frames, Echec>);

pub struct Emotes {
    slots: HashMap<String, Slot>,
    request: Sender<(String, bool)>,
    done: Receiver<Recue>,
    animate: bool,
    /// Compteur d'usages : chaque emote affichée ou ajoutée y prend un numéro, le plus petit est le plus ancien.
    clock: u64,
    /// Valeur de `clock` au début de l'image précédente : ce qui a servi depuis est protégé de l'éviction.
    floor: u64,
    /// Emotes prêtes, en échec ou libérées depuis le dernier `changees` : la taille des messages qui les montrent peut changer (texte du
    /// message, puis image une fois prête).
    changees: std::collections::HashSet<String>,
    /// Où est ce qu'on dessine en ce moment.
    distance: Distance,
    natives: std::sync::Arc<std::sync::Mutex<Natives>>,
    /// Dernière recherche d'emotes oubliées, et vrai s'il reste des images en mémoire.
    menage: (Instant, bool),
}

fn cache_dir() -> PathBuf {
    crate::logging::data_dir().join("cache").join("emotes")
}

/// Une clé n'est faite que de caractères sûrs (pas de chemin ni d'URL arbitraire).
fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Adresse de l'image et nom du fichier de cache pour une clé (voir `chat::extra`) ; sans préfixe = emote Twitch.
fn source(key: &str, animate: bool) -> (String, String) {
    let (kind, id) = match key.split_once('_') {
        Some((k, id)) if matches!(k, "bttv" | "bttva" | "ffz" | "7tv" | "7tva" | "badge") => {
            (k, id)
        }
        _ => ("", key),
    };
    match kind {
        "bttv" | "bttva" => (
            format!("https://cdn.betterttv.net/emote/{id}/2x"),
            format!("{key}.img"),
        ),
        "ffz" => (
            format!("https://cdn.betterttv.net/frankerfacez_emote/{id}/2"),
            format!("{key}.img"),
        ),
        // Les emotes 7TV animées n'existent pas en PNG : sans animation, seule la première image est gardée.
        "7tva" => (
            format!("https://cdn.7tv.app/emote/{id}/2x.gif"),
            format!("{key}.gif"),
        ),
        "7tv" => (
            format!("https://cdn.7tv.app/emote/{id}/2x.png"),
            format!("{key}.png"),
        ),
        "badge" => (
            format!("https://static-cdn.jtvnw.net/badges/v1/{id}/2"),
            format!("{key}.png"),
        ),
        // « default » renvoie le GIF si l'emote Twitch est animée, sinon l'image fixe.
        _ if animate => (
            format!("https://static-cdn.jtvnw.net/emoticons/v2/{key}/default/dark/2.0"),
            format!("{key}.anim"),
        ),
        _ => (
            format!("https://static-cdn.jtvnw.net/emoticons/v2/{key}/static/dark/2.0"),
            format!("{key}.png"),
        ),
    }
}

/// Limites de décodage : les emotes 7TV/BTTV/FFZ sont téléversées par n'importe qui. Une image géante
/// ou une « bombe » de décompression ne doit pas faire exploser la mémoire de tous les spectateurs d'une chaîne.
const MAX_SIDE: u32 = 512;
const MAX_ALLOC: u64 = 32 * 1024 * 1024;
/// Mémoire totale des images décodées d'un GIF animé.
const MAX_GIF_BYTES: u64 = 64 * 1024 * 1024;
/// Taille maximale d'un fichier d'emote téléchargé.
const MAX_DOWNLOAD: u64 = 2 * 1024 * 1024;

fn limits() -> image::Limits {
    let mut l = image::Limits::default();
    l.max_image_width = Some(MAX_SIDE);
    l.max_image_height = Some(MAX_SIDE);
    l.max_alloc = Some(MAX_ALLOC);
    l
}

fn still(bytes: &[u8]) -> Option<Frames> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    reader.limits(limits());
    let img = reader.decode().ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(vec![(
        egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()),
        0,
    )])
}

/// Décode une image ; un GIF animé donne plusieurs images si `animate`.
fn decode(bytes: &[u8], animate: bool) -> Option<Frames> {
    if !(animate && bytes.starts_with(b"GIF")) {
        return still(bytes);
    }
    use image::AnimationDecoder;
    use image::ImageDecoder;
    let Ok(mut dec) = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)) else {
        return still(bytes);
    };
    let (w, h) = dec.dimensions();
    if w > MAX_SIDE || h > MAX_SIDE || dec.set_limits(limits()).is_err() {
        return None;
    }
    let per_frame = u64::from(w) * u64::from(h) * 4;
    let max_frames = (MAX_GIF_BYTES / per_frame.max(1)).max(1) as usize;
    let mut frames: Frames = Vec::new();
    for f in dec.into_frames().take(MAX_DECODED.min(max_frames)) {
        let Ok(f) = f else { break };
        let (n, d) = f.delay().numer_denom_ms();
        let ms = n.checked_div(d).unwrap_or(0);
        // Comme les navigateurs : une durée trop courte vaut 100 ms.
        let ms = if ms < 20 { 100 } else { ms };
        let buf = f.into_buffer();
        let size = [buf.width() as usize, buf.height() as usize];
        frames.push((
            egui::ColorImage::from_rgba_unmultiplied(size, buf.as_raw()),
            ms,
        ));
    }
    if frames.len() <= 1 {
        return still(bytes);
    }
    if frames.len() > MAX_FRAMES {
        let step = frames.len().div_ceil(MAX_FRAMES);
        let mut merged: Frames = Vec::new();
        for (i, (img, ms)) in frames.into_iter().enumerate() {
            if i % step == 0 {
                merged.push((img, ms));
            } else if let Some(last) = merged.last_mut() {
                last.1 += ms;
            }
        }
        frames = merged;
    }
    Some(frames)
}

/// Emotes à libérer parmi `entries` (clé, dernier usage, octets) : les plus anciennes d'abord, jusqu'à repasser sous
/// les deux plafonds. Tout ce qui a servi après `floor` reste, même si les plafonds sont dépassés.
fn eviction(
    mut entries: Vec<(&str, u64, u64)>,
    max_count: usize,
    max_bytes: u64,
    floor: u64,
) -> Vec<String> {
    let mut count = entries.len();
    let mut bytes: u64 = entries.iter().map(|e| e.2).sum();
    entries.sort_by_key(|e| e.1);
    let mut out = Vec::new();
    for (key, used, size) in entries {
        if (count <= max_count && bytes <= max_bytes) || used > floor {
            break;
        }
        out.push(key.to_string());
        count -= 1;
        bytes = bytes.saturating_sub(size);
    }
    out
}

/// Téléchargements d'emotes en même temps. Mesure du 19/12/2026 (`mesure_emotes`, 30 emotes Twitch sans cache) :
/// 1,45 s à la suite sur un seul fil, 0,35 s sur 6 fils (le choix d'emotes en demande des dizaines d'un coup).
const TELECHARGEURS: usize = 6;

fn fetch(agent: &ureq::Agent, key: &str, animate: bool) -> Result<Frames, Echec> {
    let (url, file) = source(key, animate);
    let path = cache_dir().join(file);
    if let Ok(bytes) = fs::read(&path) {
        if let Some(img) = decode(&bytes, animate) {
            return Ok(img);
        }
    }
    let echec = |e: ureq::Error| match e {
        ureq::Error::StatusCode(c) if crate::net::refus_definitif(c) => Echec::Definitif,
        ureq::Error::BodyExceedsLimit(_) => Echec::Definitif,
        _ => Echec::Passager,
    };
    let mut resp = agent.get(&url).call().map_err(echec)?;
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(MAX_DOWNLOAD)
        .read_to_vec()
        .map_err(echec)?;
    let img = decode(&bytes, animate).ok_or(Echec::Definitif)?;
    let _ = fs::create_dir_all(cache_dir());
    let _ = fs::write(&path, &bytes);
    Ok(img)
}

impl Emotes {
    pub fn new(ctx: &egui::Context) -> Self {
        let (request, req_rx) = channel::<(String, bool)>();
        let (done_tx, done) = channel();
        let req_rx = std::sync::Arc::new(std::sync::Mutex::new(req_rx));
        for _ in 0..TELECHARGEURS {
            let (req_rx, done_tx, ctx) = (req_rx.clone(), done_tx.clone(), ctx.clone());
            crate::fils::lancer(move || {
                let agent = crate::net::agent(std::time::Duration::from_secs(10));
                // Verrou relâché dès la demande reçue : les autres fils prennent les suivantes pendant ce
                // téléchargement (même schéma que `thumbs`).
                while let Ok((id, animate)) = req_rx
                    .lock()
                    .map_err(drop)
                    .and_then(|r| r.recv().map_err(drop))
                {
                    let img = fetch(&agent, &id, animate);
                    if done_tx.send((id, animate, img)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        }
        Self::vide(request, done)
    }

    fn vide(request: Sender<(String, bool)>, done: Receiver<Recue>) -> Self {
        Self {
            slots: HashMap::new(),
            request,
            done,
            animate: false,
            clock: 0,
            floor: 0,
            changees: Default::default(),
            distance: Distance::Proche,
            natives: Default::default(),
            menage: (Instant::now(), false),
        }
    }

    /// Essais sans réseau ni fil : rien n'est téléchargé ; les emotes `pretes` ont une petite image blanche.
    #[cfg(test)]
    pub(crate) fn hors_ligne(ctx: &egui::Context, pretes: &[&str]) -> Self {
        let (request, _) = channel::<(String, bool)>();
        let (done_tx, done) = channel();
        for id in pretes {
            let image = egui::ColorImage::filled([2, 2], egui::Color32::WHITE);
            let _ = done_tx.send((id.to_string(), false, Ok(vec![(image, 0)])));
        }
        let mut e = Self::vide(request, done);
        e.poll(ctx);
        e
    }

    /// Essais : les demandes de téléchargement arrivent ici.
    #[cfg(test)]
    pub(crate) fn brancher(&mut self) -> Receiver<(String, bool)> {
        let (request, demandes) = channel();
        self.request = request;
        demandes
    }

    /// Essais : emotes dont l'image est en mémoire.
    #[cfg(test)]
    pub(crate) fn pretes(&self) -> std::collections::HashSet<String> {
        let pretes = self
            .slots
            .iter()
            .filter(|(_, s)| matches!(s, Slot::Ready(_)));
        pretes.map(|(id, _)| id.clone()).collect()
    }

    /// Essais : l'emote `id` finit de se charger maintenant (comme à l'arrivée d'un téléchargement).
    #[cfg(test)]
    pub(crate) fn charger_plus_tard(&mut self, ctx: &egui::Context, id: &str) {
        let (done_tx, done) = channel();
        self.done = done;
        let image = egui::ColorImage::filled([2, 2], egui::Color32::WHITE);
        let _ = done_tx.send((id.to_string(), false, Ok(vec![(image, 0)])));
        self.poll(ctx);
    }

    /// Active ou coupe l'animation (option « Emotes animées ») ; les images sont alors rechargées.
    pub fn set_animate(&mut self, on: bool) {
        if on != self.animate {
            self.animate = on;
            self.changees.extend(self.slots.drain().map(|(id, _)| id));
            if let Ok(mut n) = self.natives.lock() {
                *n = Natives::default();
            }
        }
    }

    /// Emotes dont la taille a pu changer depuis le dernier appel.
    pub fn changees(&mut self) -> std::collections::HashSet<String> {
        std::mem::take(&mut self.changees)
    }

    /// À appeler à chaque image : transforme les téléchargements terminés en textures.
    pub fn poll(&mut self, ctx: &egui::Context) {
        // Ce qui a servi depuis le début de l'image précédente (et ce qui arrive maintenant) n'est pas libérable.
        let floor = std::mem::replace(&mut self.floor, self.clock);
        let mut added = false;
        while let Ok((id, animate, img)) = self.done.try_recv() {
            // Image libérée qui revient : même place, rien n'est à refaire.
            if img.is_err() || !matches!(self.slots.get(&id), Some(Slot::Loading(true))) {
                self.changees.insert(id.clone());
            }
            if animate != self.animate {
                self.slots.remove(&id); // demandé avant un changement d'option : redemandé au besoin
                continue;
            }
            let slot = match img {
                Ok(frames) => {
                    let (mut end, mut bytes) = (0, 0u64);
                    let frames: Vec<(egui::TextureHandle, u32)> = frames
                        .into_iter()
                        .enumerate()
                        .map(|(i, (img, ms))| {
                            end += ms;
                            bytes += (img.resolution()[0] * img.resolution()[1] * 4) as u64;
                            (
                                ctx.load_texture(
                                    format!("emote-{id}-{i}"),
                                    img,
                                    egui::TextureOptions::LINEAR,
                                ),
                                end,
                            )
                        })
                        .collect();
                    self.clock += 1;
                    added = true;
                    if let Ok(mut n) = self.natives.lock() {
                        n.attente.extend(frames.iter().map(|(t, _)| t.id()));
                    }
                    Slot::Ready(Anim {
                        frames,
                        total: end,
                        bytes,
                        used: self.clock,
                        vue: Instant::now(),
                    })
                }
                Err(e) => Slot::Failed((e == Echec::Passager).then(Instant::now)),
            };
            self.slots.insert(id, slot);
        }
        self.menage.1 |= added;
        if self.menage(ctx).is_some() || added {
            self.evict(floor);
        }
        self.nommer(ctx);
    }

    /// Fenêtre réduite, rien n'est dessiné : libère les emotes oubliées. egui ne supprimera leurs textures qu'au prochain
    /// dessin : elles sont vidées tout de suite. `gl` : contexte OpenGL courant.
    pub fn poll_fond(&mut self, ctx: &egui::Context, gl: Option<&glow::Context>) {
        let (Some(noms), Some(gl)) = (self.menage(ctx), gl) else {
            return;
        };
        if noms.is_empty() {
            return;
        }
        // SAFETY : contexte OpenGL courant ; ces textures existent jusqu'au prochain dessin et plus rien ne les montre.
        unsafe {
            for t in noms {
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as i32,
                    1,
                    1,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(None),
                );
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
    }

    /// Libère les emotes que rien n'affiche depuis `OUBLI`, toutes les `MENAGE` ; rend alors les textures libérées.
    fn menage(&mut self, ctx: &egui::Context) -> Option<Vec<glow::Texture>> {
        let (dernier, reste) = self.menage;
        if !reste {
            return None;
        }
        // Rien d'autre ne redessine forcément : sans cela, tout resterait en mémoire.
        if let Some(attente) = MENAGE.checked_sub(dernier.elapsed()) {
            ctx.request_repaint_after(attente);
            return None;
        }
        let mut pretes = 0;
        let mut oubliees = Vec::new();
        for (id, s) in &self.slots {
            if let Slot::Ready(a) = s {
                pretes += 1;
                if a.vue.elapsed() >= OUBLI {
                    oubliees.push(id.clone());
                }
            }
        }
        self.menage = (Instant::now(), pretes > oubliees.len());
        if self.menage.1 {
            ctx.request_repaint_after(MENAGE);
        }
        Some(oubliees.iter().flat_map(|id| self.liberer(id)).collect())
    }

    /// Libère l'image d'une emote, redemandée si on la revoit. Rend ses textures OpenGL.
    fn liberer(&mut self, id: &str) -> Vec<glow::Texture> {
        let Some(slot) = self.slots.get_mut(id) else {
            return Vec::new();
        };
        let Slot::Ready(a) = std::mem::replace(slot, Slot::Liberee) else {
            return Vec::new();
        };
        let Ok(mut n) = self.natives.lock() else {
            return Vec::new();
        };
        let noms = a.frames.iter().filter_map(|(t, _)| n.noms.remove(&t.id()));
        noms.collect()
    }

    /// Note au prochain dessin les noms OpenGL des textures arrivées.
    fn nommer(&self, ctx: &egui::Context) {
        if self.natives.lock().map_or(true, |n| n.attente.is_empty()) {
            return;
        }
        let natives = self.natives.clone();
        let noter = egui_glow::CallbackFn::new(move |_, painter| {
            if let Ok(mut n) = natives.lock() {
                for id in std::mem::take(&mut n.attente) {
                    if let Some(t) = painter.texture(id) {
                        n.noms.insert(id, t);
                    }
                }
            }
        });
        ctx.layer_painter(egui::LayerId::background())
            .add(egui::PaintCallback {
                rect: ctx.content_rect(),
                callback: std::sync::Arc::new(noter),
            });
    }

    /// Libère les emotes les moins récemment affichées si les plafonds sont dépassés.
    fn evict(&mut self, floor: u64) {
        let ready: Vec<(&str, u64, u64)> = self
            .slots
            .iter()
            .filter_map(|(k, s)| match s {
                Slot::Ready(a) => Some((k.as_str(), a.used, a.bytes)),
                _ => None,
            })
            .collect();
        for key in eviction(ready, MAX_EMOTES, MAX_TEXTURE_BYTES, floor) {
            self.liberer(&key);
        }
    }

    /// Où est ce qui est dessiné ensuite ; `Proche` sauf pendant le dessin des messages.
    pub fn a_distance(&mut self, d: Distance) {
        self.distance = d;
    }

    /// Texture à afficher maintenant (`time` en secondes) et `true` si l'image est animée ;
    /// sinon la demande (une seule fois).
    pub fn get(&mut self, id: &str, time: f64) -> Option<(egui::TextureId, bool)> {
        match self.voir(id, time) {
            Vue::Image(t, anime) => Some((t, anime)),
            Vue::Place | Vue::Texte => None,
        }
    }

    /// Comme `get`, en distinguant une image qui revient d'une image absente.
    pub fn voir(&mut self, id: &str, time: f64) -> Vue {
        let d = self.distance;
        let demander = match self.slots.get(id) {
            None => d != Distance::Loin,
            Some(Slot::Failed(Some(t))) => d != Distance::Loin && t.elapsed() >= REPRISE,
            Some(Slot::Liberee) => d == Distance::Proche,
            _ => false,
        };
        if demander {
            if !safe_id(id) {
                self.slots.insert(id.to_string(), Slot::Failed(None));
            } else {
                let deja_vue = matches!(self.slots.get(id), Some(Slot::Liberee));
                self.slots.insert(id.to_string(), Slot::Loading(deja_vue));
                let _ = self.request.send((id.to_string(), self.animate));
            }
        }
        self.clock += 1;
        let clock = self.clock;
        let anim = match self.slots.get_mut(id) {
            Some(Slot::Ready(anim)) => anim,
            Some(Slot::Loading(true) | Slot::Liberee) => return Vue::Place,
            _ => return Vue::Texte,
        };
        if d != Distance::Loin {
            anim.used = clock;
            anim.vue = Instant::now();
        }
        let montrer = |t: Option<&(egui::TextureHandle, u32)>, anime| {
            t.map_or(Vue::Texte, |(t, _)| Vue::Image(t.id(), anime))
        };
        if anim.total == 0 || anim.frames.len() < 2 {
            return montrer(anim.frames.first(), false);
        }
        let t = ((time * 1000.0) as u64 % u64::from(anim.total)) as u32;
        let frame = anim
            .frames
            .iter()
            .find(|(_, end)| t < *end)
            .or(anim.frames.last());
        montrer(frame, true)
    }
}

#[allow(clippy::disallowed_methods)] // fils des essais
#[cfg(test)]
mod tests {
    /// Mesure (réseau) : `cargo test --release mesure_emotes -- --ignored --nocapture`. 30 emotes Twitch
    /// téléchargées et décodées sans cache, d'abord une à une (un seul fil), puis par 6 fils.
    #[test]
    #[ignore]
    fn mesure_emotes() {
        use std::sync::{Arc, Mutex};
        use std::time::Instant;
        const IDS: [&str; 30] = [
            "25",
            "41",
            "86",
            "88",
            "245",
            "354",
            "425618",
            "305954156",
            "1902",
            "81274",
            "160401",
            "120232",
            "112291",
            "191762",
            "196892",
            "28087",
            "33",
            "58765",
            "69",
            "30259",
            "81248",
            "81997",
            "111700",
            "115234",
            "116245",
            "300737210",
            "304822798",
            "22639",
            "55338",
            "64138",
        ];
        let un = |agent: &ureq::Agent, id: &str| -> bool {
            let (url, _) = source(id, false);
            agent
                .get(&url)
                .call()
                .ok()
                .and_then(|mut r| {
                    r.body_mut()
                        .with_config()
                        .limit(MAX_DOWNLOAD)
                        .read_to_vec()
                        .ok()
                })
                .and_then(|b| decode(&b, false))
                .is_some()
        };
        let agent = crate::net::agent(std::time::Duration::from_secs(10));
        let t = Instant::now();
        let ok = IDS.iter().filter(|id| un(&agent, id)).count();
        let seq = t.elapsed();
        let file = Arc::new(Mutex::new(IDS.to_vec()));
        let t = Instant::now();
        let fils: Vec<_> = (0..6)
            .map(|_| {
                let file = file.clone();
                std::thread::spawn(move || {
                    let agent = crate::net::agent(std::time::Duration::from_secs(10));
                    let mut n = 0;
                    while let Some(id) = file.lock().unwrap().pop() {
                        n += usize::from(un(&agent, id));
                    }
                    n
                })
            })
            .collect();
        let ok6: usize = fils.into_iter().map(|f| f.join().unwrap()).sum();
        let par = t.elapsed();
        println!("MESURE emotes : 1 fil {seq:?} ({ok} ok) ; 6 fils {par:?} ({ok6} ok)");
    }

    use super::*;
    use crate::testutil::png;

    /// une image trop grande est refusée au décodage (pas d'allocation géante).
    #[test]
    fn image_geante_refusee() {
        assert!(decode(&png(64, 64), false).is_some());
        assert!(decode(&png(64, 64), true).is_some());
        assert!(decode(&png(4000, 4000), false).is_none());
        assert!(decode(&png(MAX_SIDE + 1, 8), true).is_none());
        assert!(decode(b"GIF89a pas une image", true).is_none());
    }

    /// les plus anciennes sont libérées d'abord, jusqu'à repasser sous les deux plafonds ; ce qui a servi
    /// depuis `floor` reste, même au-delà des plafonds.
    #[test]
    fn eviction_des_plus_anciennes() {
        // (clé, dernier usage, octets) dans le désordre : l'ordre d'insertion ne compte pas.
        let e = vec![
            ("c", 30, 10),
            ("a", 10, 10),
            ("e", 50, 10),
            ("b", 20, 10),
            ("d", 40, 10),
        ];
        assert!(
            eviction(e.clone(), 5, 1000, 100).is_empty(),
            "sous les plafonds : rien à libérer"
        );
        assert_eq!(
            eviction(e.clone(), 3, 1000, 100),
            ["a", "b"],
            "trop d'emotes"
        );
        assert_eq!(
            eviction(e.clone(), 100, 30, 100),
            ["a", "b"],
            "trop d'octets (50 > 30 : deux libérées suffisent)"
        );
        assert_eq!(
            eviction(e.clone(), 3, 1000, 15),
            ["a"],
            "b, c, d, e ont servi après le seuil : gardées"
        );
        assert!(
            eviction(e, 0, 0, 0).is_empty(),
            "tout a servi après le seuil : rien n'est libéré"
        );
    }

    /// Réseau coupé pendant un téléchargement : l'emote est redemandée plus tard. Introuvable : jamais.
    #[test]
    fn emote_ratee_redemandee() {
        let ctx = egui::Context::default();
        let (request, req_rx) = channel::<(String, bool)>();
        let (done_tx, done) = channel();
        let mut e = Emotes::hors_ligne(&ctx, &[]);
        (e.request, e.done) = (request, done);
        done_tx
            .send(("a".into(), false, Err(Echec::Passager)))
            .unwrap();
        done_tx
            .send(("b".into(), false, Err(Echec::Definitif)))
            .unwrap();
        e.poll(&ctx);
        assert!(
            e.get("a", 0.0).is_none() && req_rx.try_recv().is_err(),
            "trop tôt"
        );
        let Some(avant) = Instant::now().checked_sub(REPRISE) else {
            return; // machine démarrée depuis moins d'une minute
        };
        if let Some(Slot::Failed(Some(t))) = e.slots.get_mut("a") {
            *t = avant;
        }
        assert!(e.get("a", 0.0).is_none() && e.get("b", 0.0).is_none());
        assert_eq!(
            req_rx.try_iter().collect::<Vec<_>>(),
            [("a".to_string(), false)]
        );
        assert!(crate::net::refus_definitif(404) && !crate::net::refus_definitif(429));
    }

    fn emote_prete(id: &str) -> Recue {
        (
            id.to_string(),
            false,
            Ok(vec![(
                egui::ColorImage::filled([2, 2], egui::Color32::WHITE),
                0,
            )]),
        )
    }

    /// De bout en bout (sans réseau ni fenêtre) : au-delà de `MAX_EMOTES`, les emotes qui ne servent plus
    /// sont libérées, celles qui sont affichées restent, et une libérée est redemandée si elle revient.
    #[test]
    fn emotes_liberees_au_dela_du_plafond() {
        let ctx = egui::Context::default();
        let (request, req_rx) = channel::<(String, bool)>();
        let (done_tx, done) = channel();
        let mut e = Emotes::vide(request, done);
        let ready = |e: &Emotes| e.pretes().len();

        for i in 0..MAX_EMOTES + 10 {
            done_tx.send(emote_prete(&format!("e{i}"))).unwrap();
        }
        e.poll(&ctx);
        assert_eq!(
            ready(&e),
            MAX_EMOTES + 10,
            "tout vient d'arriver : rien n'est libéré"
        );

        // Les emotes e200 à e409 restent affichées ; chaque image apporte une nouvelle emote.
        for round in 1..=2 {
            for i in 200..MAX_EMOTES + 10 {
                assert!(e.get(&format!("e{i}"), 0.0).is_some());
            }
            done_tx.send(emote_prete(&format!("n{round}"))).unwrap();
            e.poll(&ctx);
        }
        assert_eq!(ready(&e), MAX_EMOTES, "ramené au plafond");
        assert!(
            !e.pretes().contains("e0") && !e.pretes().contains("e11") && e.pretes().contains("e12"),
            "les plus anciennes d'abord, seulement ce qu'il faut"
        );
        assert!(
            (200..MAX_EMOTES + 10).all(|i| e.pretes().contains(&format!("e{i}"))),
            "les emotes affichées restent"
        );
        assert!(e.pretes().contains("n2"));

        // Une emote libérée qui revient dans le chat est redemandée (cache disque).
        while req_rx.try_recv().is_ok() {}
        assert!(e.get("e0", 0.0).is_none());
        assert_eq!(req_rx.try_recv().unwrap(), ("e0".to_string(), false));
    }

    /// Chat caché : ce qui n'a pas servi depuis `OUBLI` est libéré sans qu'aucune emote n'arrive, fenêtre réduite aussi. L'image qui
    /// revient reprend sa place : aucun message n'est à refaire.
    #[test]
    fn emotes_oubliees_liberees() {
        let ctx = egui::Context::default();
        let mut e = Emotes::hors_ligne(&ctx, &["a", "b"]);
        let demandes = e.brancher();
        e.changees();
        let maintenant = Instant::now();
        let (Some(avant), Some(ancien)) = (
            maintenant.checked_sub(MENAGE),
            maintenant.checked_sub(OUBLI),
        ) else {
            return; // machine démarrée depuis moins de trois minutes
        };
        let vieillir = |e: &mut Emotes, id: &str| {
            e.menage.0 = avant;
            if let Some(Slot::Ready(a)) = e.slots.get_mut(id) {
                a.vue = ancien;
            }
        };
        vieillir(&mut e, "a");
        e.poll(&ctx);
        assert_eq!(e.pretes(), ["b".to_string()].into());
        e.a_distance(Distance::Loin);
        assert!(matches!(e.voir("a", 0.0), Vue::Place));
        e.a_distance(Distance::Inconnue);
        assert!(matches!(e.voir("a", 0.0), Vue::Place));
        assert!(
            demandes.try_recv().is_err(),
            "loin de l'écran : pas redemandée"
        );
        e.a_distance(Distance::Proche);
        assert!(matches!(e.voir("a", 0.0), Vue::Place));
        assert!(e.get("a", 0.0).is_none());
        assert_eq!(demandes.try_iter().count(), 1, "redemandée une seule fois");
        e.charger_plus_tard(&ctx, "a");
        assert!(e.get("a", 0.0).is_some() && e.changees().is_empty());

        vieillir(&mut e, "b");
        e.poll_fond(&ctx, None);
        assert_eq!(e.pretes(), ["a".to_string()].into());
        vieillir(&mut e, "a");
        e.poll_fond(&ctx, None);
        assert!(
            e.pretes().is_empty() && !e.menage.1,
            "plus rien à surveiller"
        );
    }

    #[test]
    fn identifiants() {
        assert!(safe_id("25"));
        assert!(safe_id("emotesv2_abc123"));
        assert!(safe_id("badge_e804d310-f35d"));
        assert!(!safe_id("../x"));
        assert!(!safe_id("a/b"));
        assert!(!safe_id(""));
    }

    #[test]
    fn adresses() {
        // Sans l'option d'animation, une emote Twitch garde l'adresse et le cache d'origine.
        assert_eq!(
            source("25", false),
            (
                "https://static-cdn.jtvnw.net/emoticons/v2/25/static/dark/2.0".to_string(),
                "25.png".to_string()
            )
        );
        assert!(source("emotesv2_ab", true)
            .0
            .ends_with("/emotesv2_ab/default/dark/2.0"));
        assert_eq!(
            source("bttv_5e41", false).0,
            "https://cdn.betterttv.net/emote/5e41/2x"
        );
        assert_eq!(
            source("ffz_9", false).0,
            "https://cdn.betterttv.net/frankerfacez_emote/9/2"
        );
        assert!(source("7tva_01G", true).0.ends_with("/01G/2x.gif"));
        assert!(source("7tva_01G", false).0.ends_with("/01G/2x.gif"));
        assert!(source("7tv_01G", false).0.ends_with("/01G/2x.png"));
        assert_eq!(
            source("badge_e8-04", false).0,
            "https://static-cdn.jtvnw.net/badges/v1/e8-04/2"
        );
    }
}
