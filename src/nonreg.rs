//! Essais de non-régression et mesures du chat (le seul écran redessiné à chaque image de la vidéo).
//!
//! - `chat_dessin_identique` : 500 messages variés sont dessinés sans fenêtre ; l'empreinte des triangles produits
//!   (positions, couleurs, textures) doit rester exactement celle relevée sur la version 3.1.0. Une seule différence
//!   de pixel la change.
//! - `chat_analyse_identique` : même chose pour l'analyse des messages IRC (pseudo, couleur, morceaux, emotes, liens).
//! - `mesure_chat` (ignoré) : temps et nombre d'allocations mémoire par image. À lancer à la main :
//!   `cargo test --release mesure_ -- --ignored --nocapture --test-threads=1`.
use crate::chat::client::{AuthState, ConnState};
use crate::chat::emotes::Emotes;
use crate::chat::{parse, ChatState};
use crate::ui::chat::{ChatOpts, Reponse};
use eframe::egui;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Compteur d'allocations (programme d'essai seulement, jamais dans l'application) : chaque demande de mémoire est
/// comptée puis confiée à l'allocateur normal du système.
struct Compteur;
static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
static OCTETS: AtomicU64 = AtomicU64::new(0);

// SAFETY : délègue chaque appel tel quel à `System`, qui respecte le contrat de `GlobalAlloc`.
unsafe impl GlobalAlloc for Compteur {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Relaxed);
        OCTETS.fetch_add(l.size() as u64, Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Relaxed);
        OCTETS.fetch_add(l.size() as u64, Relaxed);
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Relaxed);
        OCTETS.fetch_add(n as u64, Relaxed);
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static ALLOCATEUR: Compteur = Compteur;

/// Messages bruts tels que Twitch les envoie : texte, emotes (prête « 25 », absente « 354 »), action, mention,
/// réponse, lien, emoji, texte long replié, couleur absente ou invalide, badges, pseudo sans nom affiché.
const LIGNES: &[&str] = &[
    "@badge-info=subscriber/12;badges=subscriber/12,premium/1;color=#1E90FF;display-name=Alice;emotes=;id=a1;mod=0;room-id=1;subscriber=1;tmi-sent-ts=1;turbo=0;user-id=10;user-type= :alice!alice@alice.tmi.twitch.tv PRIVMSG #chaine :salut tout le monde, ça va ?",
    "@badges=;color=#FF4500;display-name=Bob;emotes=25:0-4,17-21;id=b2 :bob!bob@bob.tmi.twitch.tv PRIVMSG #chaine :Kappa trop drôle Kappa",
    "@color=;display-name=carol;id=c3 :carol!carol@carol.tmi.twitch.tv PRIVMSG #chaine :\u{1}ACTION danse sur la musique\u{1}",
    "@color=#00FF7F;display-name=Dave;id=d4 :dave!dave@dave.tmi.twitch.tv PRIVMSG #chaine :@Moi tu as vu le dernier match ?",
    "@color=#8A2BE2;display-name=Eve;id=e5 :eve!eve@eve.tmi.twitch.tv PRIVMSG #chaine :regardez https://www.twitch.tv/videos/123456 c'est fou",
    "@color=#DAA520;display-name=Frank;id=f6;reply-parent-msg-id=a1;reply-parent-display-name=Alice :frank!frank@frank.tmi.twitch.tv PRIVMSG #chaine :@Alice d'accord avec toi",
    "@color=#2E8B57;display-name=Gaëlle;id=g7 :gaelle!gaelle@gaelle.tmi.twitch.tv PRIVMSG #chaine :GG \u{1F389}\u{1F389} bien joué l'équipe \u{2764}\u{FE0F}",
    "@color=#B22222;display-name=Hugo;id=h8 :hugo!hugo@hugo.tmi.twitch.tv PRIVMSG #chaine :Un message beaucoup plus long que les autres, qui doit forcément passer sur plusieurs lignes dans la colonne du chat, avec des mots variés et de la ponctuation : virgules, points ; et même des « guillemets » !",
    "@color=#zzzzzz;display-name=;id=i9 :ines!ines@ines.tmi.twitch.tv PRIVMSG #chaine :pseudo sans nom affiché et couleur invalide",
    "@badges=moderator/1,partner/1;color=#5F9EA0;display-name=Jules;emotes=354:6-10/25:12-16;id=j10 :jules!jules@jules.tmi.twitch.tv PRIVMSG #chaine :hello 4Head Kappa Καλημέρα",
    "@color=#D2691E;display-name=Kim;id=k11 :kim!kim@kim.tmi.twitch.tv PRIVMSG #chaine :!commande 1234567890 http://exemple.fr/chemin?x=1&y=2",
    "@color=#FF69B4;display-name=Léa;id=l12 :lea!lea@lea.tmi.twitch.tv PRIVMSG #chaine :mot_très_long_sans_espace_qui_ne_peut_pas_être_coupé_proprement_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "@color=#1E90FF;display-name=Moi;id=m13 :moi!moi@moi.tmi.twitch.tv PRIVMSG #chaine :ok",
];

fn chat_fixe(n: usize) -> ChatState {
    let mut s = ChatState::new();
    s.conn = ConnState::Connected;
    for i in 0..n {
        let brut = LIGNES[i % LIGNES.len()];
        let m = parse::parse_line(brut).unwrap();
        let mut c = parse::to_chat_message(&m, Some("moi")).unwrap();
        c.time = format!("{:02}:{:02}", (i / 60) % 24, i % 60);
        c.highlight = i % 17 == 0;
        s.push(c);
    }
    s
}

fn contexte() -> egui::Context {
    let ctx = egui::Context::default();
    crate::ui::theme::install_fonts(&ctx);
    ctx
}

fn entree(image: u32) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(340.0, 720.0),
        )),
        time: Some(f64::from(image) / 60.0),
        ..Default::default()
    }
}

/// Dessine une image du chat et renvoie ce qu'egui produit.
fn image_du_chat(
    ctx: &egui::Context,
    numero: u32,
    chat: &ChatState,
    emotes: &mut Emotes,
    opts: &ChatOpts,
) -> egui::FullOutput {
    let (mut bas, mut saisie, mut rep) = (false, String::new(), None::<Reponse>);
    let mut sortie = ctx.run_ui(entree(numero), |ui| {
        crate::ui::chat::show(ui, chat, emotes, &mut bas, &mut saisie, &mut rep, opts);
    });
    // Pas de carte graphique : les textures (polices, emotes) ne sont envoyées nulle part.
    sortie.textures_delta.clear();
    sortie
}

/// FNV-1a : empreinte stable d'une suite d'octets (même résultat à chaque exécution et sur chaque PC).
struct Empreinte(u64);
impl Empreinte {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
    fn octets(&mut self, b: &[u8]) {
        for &x in b {
            self.0 = (self.0 ^ u64::from(x)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    fn f(&mut self, v: f32) {
        self.octets(&v.to_bits().to_le_bytes());
    }
}

/// Empreinte des triangles réellement envoyés à la carte graphique.
fn empreinte_image(ctx: &egui::Context, sortie: egui::FullOutput) -> (u64, usize) {
    let prims = ctx.tessellate(sortie.shapes, sortie.pixels_per_point);
    let mut h = Empreinte::new();
    let mut sommets = 0;
    for p in &prims {
        for v in [
            p.clip_rect.min.x,
            p.clip_rect.min.y,
            p.clip_rect.max.x,
            p.clip_rect.max.y,
        ] {
            h.f(v);
        }
        if let egui::epaint::Primitive::Mesh(m) = &p.primitive {
            h.octets(format!("{:?}", m.texture_id).as_bytes());
            for v in &m.vertices {
                h.f(v.pos.x);
                h.f(v.pos.y);
                h.f(v.uv.x);
                h.f(v.uv.y);
                h.octets(&v.color.to_array());
            }
            for i in &m.indices {
                h.octets(&i.to_le_bytes());
            }
            sommets += m.vertices.len();
        }
    }
    (h.0, sommets)
}

fn options(variante: u8) -> ChatOpts {
    ChatOpts {
        scale: if variante == 1 { 1.25 } else { 1.0 },
        timestamps: variante == 1,
        badges: None,
        followers_locked: variante == 2,
    }
}

/// Empreinte de la 4e image (la mise en page est stable après les premières) pour une variante d'options.
fn empreinte_chat(variante: u8, connecte: bool) -> (u64, usize) {
    let ctx = contexte();
    let mut emotes = Emotes::hors_ligne(&ctx, &["25"]);
    let mut chat = chat_fixe(crate::chat::MAX_MESSAGES + 7);
    if connecte {
        chat.auth = AuthState::Authenticated("moi".into());
    }
    let opts = options(variante);
    for n in 0..3 {
        let _ = image_du_chat(&ctx, n, &chat, &mut emotes, &opts);
    }
    let sortie = image_du_chat(&ctx, 3, &chat, &mut emotes, &opts);
    empreinte_image(&ctx, sortie)
}

/// Valeurs relevées sur `main` (3.1.0, `475deff`), avant toute optimisation.
const ATTENDU: [(u8, bool, u64, usize); 3] = [
    (0, false, 11_447_230_575_703_158_774, 4088),
    (1, true, 11_516_008_337_308_369_815, 3064),
    (2, true, 16_469_146_776_801_407_326, 4056),
];

#[test]
fn chat_dessin_identique() {
    let obtenu = ATTENDU.map(|(v, c, _, _)| {
        let (e, s) = empreinte_chat(v, c);
        (v, c, e, s)
    });
    assert_eq!(obtenu, ATTENDU, "le dessin du chat a changé");
}

#[test]
fn chat_analyse_identique() {
    let chat = chat_fixe(LIGNES.len());
    let mut h = Empreinte::new();
    for m in &chat.messages {
        h.octets(format!("{m:?}").as_bytes());
        h.octets(crate::twitch::strip_emoji(&m.user).as_bytes());
        for s in &m.segments {
            if let parse::Segment::Text(t) = s {
                h.octets(crate::twitch::strip_emoji(t).as_bytes());
            }
        }
    }
    assert_eq!(
        h.0, 5_877_593_298_399_514_220,
        "l'analyse des messages a changé"
    );
}

/// Temps et allocations par image du chat avec `messages` messages, après mise en page.
fn mesurer_chat(messages: usize) {
    let ctx = contexte();
    let mut emotes = Emotes::hors_ligne(&ctx, &["25"]);
    let mut chat = chat_fixe(messages);
    chat.auth = AuthState::Authenticated("moi".into());
    let opts = options(0);
    for n in 0..20 {
        let _ = image_du_chat(&ctx, n, &chat, &mut emotes, &opts);
    }
    const N: u32 = 300;
    let (a0, o0) = (ALLOCATIONS.load(Relaxed), OCTETS.load(Relaxed));
    let t0 = std::time::Instant::now();
    for n in 20..20 + N {
        let sortie = image_du_chat(&ctx, n, &chat, &mut emotes, &opts);
        let _ = ctx.tessellate(sortie.shapes, sortie.pixels_per_point);
    }
    let duree = t0.elapsed();
    let (a1, o1) = (ALLOCATIONS.load(Relaxed), OCTETS.load(Relaxed));
    println!(
        "MESURE chat {messages} messages : {:.3} ms par image, {} allocations par image, {} Ko alloués par image",
        duree.as_secs_f64() * 1000.0 / f64::from(N),
        (a1 - a0) / u64::from(N),
        (o1 - o0) / u64::from(N) / 1024
    );
}

/// Mesure : chat plein (500 messages) et chat presque vide (40 messages, à peu près ce qui tient à l'écran) ; l'écart
/// est le coût des messages hors de la vue.
#[test]
#[ignore]
fn mesure_chat() {
    mesurer_chat(crate::chat::MAX_MESSAGES);
    mesurer_chat(40);
}

/// Mesure : part de deux calculs refaits pour chaque message à chaque image (retrait des emoji, couleur lisible).
#[test]
#[ignore]
fn mesure_calculs_par_message() {
    let chat = chat_fixe(crate::chat::MAX_MESSAGES);
    let fond = crate::ui::style::palette().surface;
    const N: u32 = 300;
    let a0 = ALLOCATIONS.load(Relaxed);
    let t0 = std::time::Instant::now();
    let mut total = 0usize;
    for _ in 0..N {
        for m in &chat.messages {
            for s in &m.segments {
                if let parse::Segment::Text(t) = s {
                    total += crate::twitch::strip_emoji(t).len();
                }
            }
        }
    }
    let t_emoji = t0.elapsed();
    let a1 = ALLOCATIONS.load(Relaxed);
    let t0 = std::time::Instant::now();
    for _ in 0..N {
        for m in &chat.messages {
            let c = m.color.map_or(egui::Color32::GRAY, |(r, g, b)| {
                egui::Color32::from_rgb(r, g, b)
            });
            total += usize::from(crate::ui::theme::readable_on(c, fond).r());
        }
    }
    let t_couleur = t0.elapsed();
    assert!(total > 0);
    println!(
        "MESURE par image (500 messages) : retrait des emoji {:.3} ms et {} allocations, couleur lisible {:.3} ms",
        t_emoji.as_secs_f64() * 1000.0 / f64::from(N),
        (a1 - a0) / u64::from(N),
        t_couleur.as_secs_f64() * 1000.0 / f64::from(N)
    );
}

/// Mesure : analyse de 10 000 messages IRC (réception du chat).
#[test]
#[ignore]
fn mesure_analyse() {
    const N: usize = 10_000;
    let a0 = ALLOCATIONS.load(Relaxed);
    let t0 = std::time::Instant::now();
    let chat = chat_fixe(N);
    let duree = t0.elapsed();
    let a1 = ALLOCATIONS.load(Relaxed);
    assert_eq!(chat.messages.len(), crate::chat::MAX_MESSAGES);
    println!(
        "MESURE analyse IRC : {:.2} µs par message, {} allocations par message",
        duree.as_secs_f64() * 1e6 / N as f64,
        (a1 - a0) / N as u64
    );
}
