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

/// Message numéro `i` : les lignes de `LIGNES` à tour de rôle, heure et surlignage fixes.
fn message(i: usize) -> parse::ChatMessage {
    let brut = LIGNES[i % LIGNES.len()];
    let m = parse::parse_line(brut).unwrap();
    let mut c = parse::to_chat_message(&m, Some("moi")).unwrap();
    c.time = format!("{:02}:{:02}", (i / 60) % 24, i % 60);
    c.highlight = i.is_multiple_of(17);
    c
}

fn chat_fixe(n: usize) -> ChatState {
    let mut s = ChatState::new();
    s.conn = ConnState::Connected;
    for i in 0..n {
        s.push(message(i));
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

/// Empreinte des triangles réellement envoyés à la carte graphique. `uv` : avec la place de chaque lettre dans la
/// réserve de caractères d'egui (elle dépend de l'ordre dans lequel les lettres ont été préparées, pas de l'image).
fn empreinte_image(ctx: &egui::Context, sortie: egui::FullOutput, uv: bool) -> (u64, usize) {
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
                if uv {
                    h.f(v.uv.x);
                    h.f(v.uv.y);
                }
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
    empreinte_image(&ctx, sortie, true)
}

/// Valeurs relevées sur `main` (3.1.0, `475deff`), avant toute optimisation ; empreintes refaites le 17/12/2026 pour
/// le contraste des pseudos (4,6:1, et contre le fond des messages surlignés ; mêmes sommets : seules des couleurs
/// changent).
const ATTENDU: [(u8, bool, u64, usize); 3] = [
    (0, false, 9_458_131_508_243_258_022, 4088),
    (1, true, 1_325_293_262_360_511_775, 3064),
    (2, true, 1_922_763_387_179_399_718, 4056),
];

/// Chat étroit : l'indication du champ (« Jeton requis pour écrire (Réglages) ») est coupée par « … » ; au survol du
/// champ, une infobulle donne le texte entier (audit du 17/12/2026).
#[test]
fn indication_coupee_donnee_en_infobulle() {
    let ctx = contexte();
    ctx.enable_accesskit();
    let mut emotes = Emotes::hors_ligne(&ctx, &["25"]);
    let chat = chat_fixe(3);
    let opts = options(0);
    let indication = crate::i18n::tr("Jeton requis pour écrire (Réglages)");
    let (mut bas, mut saisie, mut rep) = (false, String::new(), None::<Reponse>);
    let mut image = |t: f64, souris: Option<egui::Pos2>| {
        let entree = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(200.0, 400.0),
            )),
            time: Some(t),
            events: souris
                .map(|p| vec![egui::Event::PointerMoved(p)])
                .unwrap_or_default(),
            ..Default::default()
        };
        let mut sortie = ctx.run_ui(entree, |ui| {
            crate::ui::chat::show(
                ui,
                &chat,
                &mut emotes,
                &mut bas,
                &mut saisie,
                &mut rep,
                &opts,
            );
        });
        sortie.textures_delta.clear();
        sortie
    };
    let compte = |sortie: &egui::FullOutput| {
        sortie
            .shapes
            .iter()
            .filter(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.job.text == indication))
            .count()
    };
    let premiere = image(0.0, None);
    let champ = premiere
        .platform_output
        .accesskit_update
        .as_ref()
        .and_then(|a| {
            a.nodes
                .iter()
                .find(|(_, n)| n.role() == egui::accesskit::Role::TextInput)
        })
        .and_then(|(_, n)| n.bounds())
        .expect("champ du chat dans l'arbre AccessKit");
    assert_eq!(
        compte(&premiere),
        1,
        "indication dessinée une fois, sans infobulle"
    );
    let centre = egui::pos2(
        ((champ.x0 + champ.x1) / 2.0) as f32,
        ((champ.y0 + champ.y1) / 2.0) as f32,
    );
    let mut derniere = image(0.1, Some(centre));
    for i in 2..20 {
        derniere = image(f64::from(i) * 0.1, None);
    }
    assert_eq!(
        compte(&derniere),
        2,
        "infobulle avec le texte entier au survol"
    );
}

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

// ---------- Comparaison image par image avec la version 3.1.0 (`ui::chat_ancien`) ----------

/// Un chat dessiné par une version du code : son contexte egui, ses emotes et ce qu'il garde d'une image à l'autre.
struct Banc {
    ctx: egui::Context,
    emotes: Emotes,
    bas: bool,
    saisie: String,
    rep: Option<Reponse>,
    ancien: bool,
    /// L'empreinte compte la place des lettres dans la réserve de caractères (voir `empreinte_image`).
    uv: bool,
}

/// Tout ce qu'une image produit et que l'utilisateur peut voir ou recevoir.
#[derive(Debug, PartialEq)]
struct Rendu {
    empreinte: u64,
    sommets: usize,
    /// Commandes envoyées au système (texte copié, lien ouvert…).
    commandes: Vec<String>,
    curseur: String,
    /// Délai avant la prochaine image demandée (emotes animées, défilement en cours).
    prochaine_image: String,
    envoye: Option<String>,
    reponse: Option<Reponse>,
    retour_en_bas: bool,
    /// Une sélection de texte existe après cette image.
    selection: bool,
    /// Empreinte de l'arbre d'accessibilité envoyé au lecteur d'écran (0 s'il n'est pas actif).
    accessibilite: u64,
}

impl Banc {
    fn new(ancien: bool, pretes: &[&str], lecteur_d_ecran: bool) -> Self {
        let ctx = contexte();
        if lecteur_d_ecran {
            ctx.enable_accesskit();
        }
        let emotes = Emotes::hors_ligne(&ctx, pretes);
        Self {
            ctx,
            emotes,
            bas: false,
            saisie: String::new(),
            rep: None,
            ancien,
            uv: true,
        }
    }

    fn image(&mut self, entree: egui::RawInput, chat: &ChatState, opts: &ChatOpts) -> Rendu {
        let Self {
            ctx,
            emotes,
            bas,
            saisie,
            rep,
            ancien,
            uv,
        } = self;
        // Comme l'application (`tick_all`) : les emotes arrivées sont prises en compte avant chaque image.
        emotes.poll(ctx);
        let mut envoye = None;
        let mut sortie = ctx.run_ui(entree, |ui| {
            envoye = if *ancien {
                crate::ui::chat_ancien::show(ui, chat, emotes, bas, saisie, rep, opts)
            } else {
                crate::ui::chat::show(ui, chat, emotes, bas, saisie, rep, opts)
            };
        });
        sortie.textures_delta.clear();
        let commandes = sortie
            .platform_output
            .commands
            .iter()
            .map(|c| format!("{c:?}"))
            .collect();
        let curseur = format!("{:?}", sortie.platform_output.cursor_icon);
        let prochaine_image = format!(
            "{:?}",
            sortie
                .viewport_output
                .values()
                .map(|v| v.repaint_delay)
                .collect::<Vec<_>>()
        );
        let selection = ctx
            .plugin::<egui::text_selection::LabelSelectionState>()
            .lock()
            .has_selection();
        let accessibilite = sortie
            .platform_output
            .accesskit_update
            .as_ref()
            .map_or(0, |arbre| {
                let mut h = Empreinte::new();
                h.octets(format!("{arbre:?}").as_bytes());
                h.0
            });
        let (empreinte, sommets) = empreinte_image(ctx, sortie, *uv);
        Rendu {
            selection,
            accessibilite,
            empreinte,
            sommets,
            commandes,
            curseur,
            prochaine_image,
            envoye,
            reponse: rep.clone(),
            retour_en_bas: *bas,
        }
    }
}

/// Ce qui arrive avant une image : souris, molette, copie, taille de la fenêtre, options, messages reçus, emotes
/// qui finissent de se charger.
struct Etape {
    evenements: Vec<egui::Event>,
    largeur: f32,
    variante: u8,
    nouveaux: usize,
    charger: Vec<&'static str>,
    /// Mise à l'échelle de l'écran (Windows : 100 %, 125 %, 150 %…), gardée d'une image à l'autre.
    zoom: f32,
}

const POINTEUR: egui::Pos2 = egui::pos2(150.0, 300.0);

fn molette(dy: f32) -> [egui::Event; 2] {
    [
        egui::Event::PointerMoved(POINTEUR),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, dy),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        },
    ]
}

fn bouton(pos: egui::Pos2, appuye: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: appuye,
        modifiers: egui::Modifiers::NONE,
    }
}

/// Nina : un message fait d'une seule emote, prête plus tard (« 354 ») ; sa hauteur change quand l'image arrive.
const LIGNE_EMOTE_SEULE: &str = "@badges=subscriber/12;color=#9ACD32;display-name=Nina;emotes=354:0-4;id=n14 :nina!nina@nina.tmi.twitch.tv PRIVMSG #chaine :4Head";

/// Messages des scénarios : ceux de `message`, et un message « emote seule » tous les 7.
fn message_scenario(i: usize) -> parse::ChatMessage {
    if i % 7 != 3 {
        return message(i);
    }
    let m = parse::parse_line(LIGNE_EMOTE_SEULE).unwrap();
    let mut c = parse::to_chat_message(&m, Some("moi")).unwrap();
    c.time = format!("{:02}:{:02}", (i / 60) % 24, i % 60);
    c
}

/// Badges du chat (variante 3) : abonné (image chargée plus tard : « b-sub »), modérateur (prête : « b-mod »).
fn badges() -> std::sync::Arc<crate::chat::extra::ChatExtras> {
    let mut x = crate::chat::extra::ChatExtras::default();
    x.badges.insert("subscriber/12".into(), "b-sub".into());
    x.badges.insert("moderator/1".into(), "b-mod".into());
    x.badges.insert("premium/1".into(), "b-prime".into());
    std::sync::Arc::new(x)
}

/// Déroule `images` images avec l'ancien et le nouveau code, sur les mêmes entrées, et exige un rendu identique à
/// chacune. Renvoie les rendus (de l'ancien code) pour des vérifications propres au scénario.
fn comparer(nom: &str, images: u32, etape: impl FnMut(u32, &mut Etape)) -> Vec<Rendu> {
    comparer_avec(
        nom,
        images,
        message_scenario,
        &["25", "b-mod"],
        false,
        etape,
    )
}

/// `comparer` avec ses propres messages (`fabrique`), ses emotes prêtes au départ et, au choix, un lecteur d'écran
/// actif.
fn comparer_avec(
    nom: &str,
    images: u32,
    fabrique: fn(usize) -> parse::ChatMessage,
    pretes: &[&str],
    lecteur_d_ecran: bool,
    mut etape: impl FnMut(u32, &mut Etape),
) -> Vec<Rendu> {
    let mut ancien = Banc::new(true, pretes, lecteur_d_ecran);
    let mut actuel = Banc::new(false, pretes, lecteur_d_ecran);
    let badges = badges();
    let mut suivant = crate::chat::MAX_MESSAGES + 7;
    let mut chat = ChatState::new();
    chat.conn = ConnState::Connected;
    for i in 0..suivant {
        chat.push(fabrique(i));
    }
    chat.auth = AuthState::Authenticated("moi".into());
    let mut e = Etape {
        evenements: Vec::new(),
        largeur: 340.0,
        variante: 0,
        nouveaux: 0,
        charger: Vec::new(),
        zoom: 1.0,
    };
    let mut rendus = Vec::new();
    for n in 0..images {
        e.evenements.clear();
        e.nouveaux = 0;
        e.charger.clear();
        etape(n, &mut e);
        for _ in 0..e.nouveaux {
            chat.push(fabrique(suivant));
            suivant += 1;
        }
        for id in &e.charger {
            ancien.emotes.charger_plus_tard(&ancien.ctx, id);
            actuel.emotes.charger_plus_tard(&actuel.ctx, id);
        }
        let mut opts = options(e.variante % 3);
        if e.variante == 3 {
            opts.badges = Some(badges.clone());
        }
        let entree = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(e.largeur, 720.0),
            )),
            time: Some(f64::from(n) / 60.0),
            events: e.evenements.clone(),
            viewports: std::iter::once((
                egui::ViewportId::ROOT,
                egui::ViewportInfo {
                    native_pixels_per_point: Some(e.zoom),
                    ..Default::default()
                },
            ))
            .collect(),
            ..Default::default()
        };
        let a = ancien.image(entree.clone(), &chat, &opts);
        let b = actuel.image(entree, &chat, &opts);
        assert_eq!(
            a, b,
            "{nom}, image {n} : rendu différent de la version 3.1.0"
        );
        rendus.push(a);
    }
    rendus
}

/// Défilement collé en bas : messages qui arrivent, souris sur le chat, emote « 4Head » chargée en cours de route.
#[test]
fn chat_identique_en_bas() {
    comparer("en bas", 60, |n, e| {
        e.nouveaux = usize::from(n % 2 == 0);
        e.evenements
            .push(egui::Event::PointerMoved(egui::pos2(60.0, 640.0)));
        if n == 30 {
            e.charger.push("354");
        }
    });
}

/// Défilement tout en haut (puis messages qui arrivent hors de la vue, emote chargée hors de la vue).
#[test]
fn chat_identique_en_haut() {
    let r = comparer("en haut", 70, |n, e| {
        if n == 3 {
            e.evenements.extend(molette(100_000.0));
        }
        e.nouveaux = usize::from(n % 3 == 0);
        if n == 40 {
            e.charger.push("354");
        }
    });
    assert_ne!(r[2].empreinte, r[69].empreinte, "le chat n'a pas défilé");
}

/// Défilement au milieu, par petits coups de molette (animation), avec une emote qui finit de se charger pendant
/// qu'on remonte, puis redescente partielle.
#[test]
fn chat_identique_au_milieu_emote_en_defilant() {
    let r = comparer("au milieu", 90, |n, e| {
        if (3..13).contains(&n) {
            e.evenements.extend(molette(450.0));
        }
        if (30..36).contains(&n) {
            e.evenements.extend(molette(120.0));
        }
        if n == 33 {
            e.charger.push("354");
        }
        if (60..64).contains(&n) {
            e.evenements.extend(molette(-200.0));
        }
        e.nouveaux = usize::from(n % 4 == 0);
    });
    assert_ne!(r[2].empreinte, r[89].empreinte, "le chat n'a pas défilé");
}

/// Points survolés pour trouver du texte sélectionnable : une grille sur la zone des messages, du bas vers le haut.
fn grille() -> Vec<egui::Pos2> {
    (0..29)
        .flat_map(|j| [100.0, 150.0, 200.0, 250.0].map(|x| egui::pos2(x, 620.0 - 20.0 * j as f32)))
        .collect()
}

/// Rejoue `avant` pendant `depuis` images puis survole `points` un par un (survol lui aussi comparé : curseurs,
/// infobulles) ; renvoie le premier point où la souris est sur du texte sélectionnable.
fn texte_sous_la_souris(
    nom: &str,
    depuis: u32,
    points: &[egui::Pos2],
    avant: impl Fn(u32, &mut Etape),
) -> egui::Pos2 {
    let r = comparer(nom, depuis + points.len() as u32, |n, e| {
        avant(n, e);
        if let Some(p) = n.checked_sub(depuis).and_then(|i| points.get(i as usize)) {
            e.evenements.push(egui::Event::PointerMoved(*p));
        }
    });
    (depuis as usize..r.len())
        .find(|&i| r[i].curseur == "Text" && r[i - 1].curseur != "Text")
        .map(|i| points[i - depuis as usize])
        .expect("aucun texte sous la souris")
}

/// Sélection la plus longue possible, du bas au haut de l'écran en glissant, puis copie : le texte copié doit être le
/// même au caractère près. Puis défilement de plus d'un écran, nouvelle copie, messages qui arrivent, deuxième
/// sélection. Dans la version 3.1.0, egui annule une sélection dès qu'une de ses extrémités sort de l'écran : une
/// sélection plus longue que l'écran n'existe pas ; ce comportement doit rester le même.
#[test]
fn chat_identique_selection_longue_et_copie() {
    let debut = |n: u32, e: &mut Etape| {
        if n == 1 {
            e.evenements.extend(molette(2_000.0));
        }
    };
    let mut points = grille();
    let bas = texte_sous_la_souris("survol du bas", 30, &points, debut);
    points.reverse();
    let haut = texte_sous_la_souris("survol du haut", 30, &points, debut);
    let r = comparer("sélection", 100, |n, e| {
        debut(n, e);
        match n {
            29 | 79 => e.evenements.push(egui::Event::PointerMoved(bas)),
            30 | 80 => e.evenements.push(bouton(bas, true)),
            31..=45 | 81..=95 => {
                let k = (n % 50 - 30) as f32 / 15.0;
                e.evenements
                    .push(egui::Event::PointerMoved(bas + (haut - bas) * k));
            }
            46 | 96 => e.evenements.push(bouton(haut, false)),
            50 | 70 | 98 => e.evenements.push(egui::Event::Copy),
            60..=63 => e.evenements.extend(molette(-350.0)),
            _ => {}
        }
        e.nouveaux = usize::from(n > 75 && n % 3 == 0);
    });
    let copies: Vec<(usize, &String)> = r
        .iter()
        .enumerate()
        .flat_map(|(i, x)| x.commandes.iter().map(move |c| (i, c)))
        .filter(|(_, c)| c.starts_with("CopyText"))
        .collect();
    let premiere = copies
        .iter()
        .find(|(i, _)| *i == 50)
        .map(|(_, c)| *c)
        .unwrap_or_else(|| panic!("aucun texte copié à l'image 50 : {copies:?}"));
    // Une ligne par message (`\n` dans le texte affiché ici) : au moins 10 = la sélection couvre l'écran.
    let lignes = premiere.matches("\\n").count();
    assert!(
        lignes >= 10,
        "sélection trop courte ({lignes}) : {premiere}"
    );
    assert!(r[45].selection, "pas de sélection en glissant");
    assert!(
        !r[66].selection,
        "3.1.0 : la sélection sortie de l'écran est annulée"
    );
}

/// Fenêtre redimensionnée et options changées (heure, taille du texte, chat réservé, badges seuls) pendant qu'on est
/// au milieu. Toutes les images de badges sont prêtes : les afficher fait passer des messages sur deux lignes.
#[test]
fn chat_identique_largeur_et_options() {
    let pretes = ["25", "b-mod", "b-sub", "b-prime"];
    comparer_avec(
        "largeur et options",
        70,
        message_scenario,
        &pretes,
        false,
        |n, e| {
            if n == 3 {
                e.evenements.extend(molette(3_000.0));
            }
            // Chat étroit avant l'arrivée des badges : les messages d'Alice (deux badges) passent alors à la ligne.
            e.largeur = match n {
                0..15 => 340.0,
                15..50 => 300.0,
                _ => 240.0,
            };
            e.variante = match n {
                0..25 => 0,
                25..40 => 1,
                40..50 => 2,
                50..55 => 0,
                _ => 3, // seuls les badges changent
            };
            e.nouveaux = usize::from(n % 3 == 0);
        },
    );
}

/// Badges affichés, puis l'image d'un badge et celle d'une emote seule qui arrivent pendant qu'on est remonté (la
/// hauteur des messages concernés change, au-dessus et en dessous de la vue).
#[test]
fn chat_identique_badges_et_images_tardives() {
    comparer("badges", 70, |n, e| {
        e.variante = 3;
        if (3..8).contains(&n) {
            e.evenements.extend(molette(500.0));
        }
        match n {
            20 => e.charger.push("b-sub"),
            30 => e.charger.push("354"),
            40..=43 => e.evenements.extend(molette(-150.0)),
            45 => e.charger.push("b-prime"),
            _ => {}
        }
        e.nouveaux = usize::from(n % 4 == 1);
    });
}

/// Écran à 125 % puis 150 % (réglage courant sous Windows ; changement comme en passant la fenêtre d'un écran à
/// l'autre, largeur en points inchangée), en défilant, avec une emote qui arrive.
#[test]
fn chat_identique_zoom() {
    comparer("zoom", 60, |n, e| {
        e.zoom = if n < 30 { 1.25 } else { 1.5 };
        if (3..8).contains(&n) || (33..36).contains(&n) {
            e.evenements.extend(molette(400.0));
        }
        if n == 40 {
            e.charger.push("354");
        }
        e.nouveaux = usize::from(n % 3 == 1);
    });
}

/// Lecteur d'écran actif : l'arbre d'accessibilité (tous les messages, même hors de la vue) doit rester le même.
#[test]
fn chat_identique_lecteur_d_ecran() {
    comparer_avec(
        "lecteur d'écran",
        40,
        message_scenario,
        &["25", "b-mod"],
        true,
        |n, e| {
            if n == 3 {
                e.evenements.extend(molette(2_500.0));
            }
            if n == 20 {
                e.charger.push("354");
            }
            e.nouveaux = usize::from(n % 5 == 0);
        },
    );
}

/// Message `i` avec sa propre emote « e`i` » (toutes prêtes au départ).
fn message_emote_unique(i: usize) -> parse::ChatMessage {
    let brut = format!(
        "@display-name=U{i};emotes=e{i}:0-4;id=u{i} :u{i}!u{i}@u.tmi.twitch.tv PRIVMSG #chaine :Emote numéro {i}"
    );
    let m = parse::parse_line(&brut).unwrap();
    parse::to_chat_message(&m, None).unwrap()
}

/// Plus de 400 emotes différentes (au-delà du plafond de mémoire) : les emotes libérées doivent être les mêmes
/// qu'avant. Celles des messages hors de la vue restent « en usage » : en remontant, leurs images sont toujours là.
#[test]
fn chat_identique_emotes_au_dela_du_plafond() {
    let ids: Vec<String> = (0..crate::chat::MAX_MESSAGES + 7)
        .map(|i| format!("e{i}"))
        .collect();
    let pretes: Vec<&str> = ids.iter().map(String::as_str).collect();
    let r = comparer_avec(
        "plafond d'emotes",
        50,
        message_emote_unique,
        &pretes,
        false,
        |n, e| {
            match n {
                10 => e.charger.push("x1"),
                12 => e.evenements.extend(molette(100_000.0)),
                30 => e.charger.push("x2"),
                _ => {}
            }
            e.nouveaux = usize::from(n == 20);
        },
    );
    assert_ne!(r[5].empreinte, r[45].empreinte, "le chat n'a pas défilé");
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

mod relecture;
mod saut;
