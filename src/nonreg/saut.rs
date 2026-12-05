//! « Revenir en bas » et envoi d'un message sur un live très actif (un message par image, emotes qui arrivent en
//! continu). Défaut de la 3.1.0 corrigé ici : le saut posait le contenu à 1e9 points ; egui gardait alors une vitesse
//! de défilement de plusieurs milliards de points par seconde, le chat restait vide plus d'une seconde, puis ne
//! suivait plus le bas, et la molette restait sans effet. Chaque image est relevée : messages visibles, position et
//! vitesse du défilement, « collé en bas ».
use super::*;
use eframe::egui::{Event, Key, Modifiers};

const PRETES: &[&str] = &["25", "b-mod"];
const HAUTEUR: f32 = 720.0;
const SAISIE: egui::Pos2 = egui::pos2(150.0, HAUTEUR - 15.0);

/// Un message sur deux porte deux fois sa propre emote (« 7<i> »), qui n'arrive que quelques images plus tard.
fn message_actif(i: usize) -> parse::ChatMessage {
    if i.is_multiple_of(2) {
        return message_scenario(i);
    }
    let brut = format!(
        "@color=#1E90FF;display-name=U{i};emotes=7{i}:0-4,12-16;id=x{i} :u{i}!u{i}@u{i}.tmi.twitch.tv PRIVMSG #chaine :Kappa salut Kappa {i}"
    );
    let m = parse::parse_line(&brut).unwrap();
    parse::to_chat_message(&m, Some("moi")).unwrap()
}

/// Ce qu'une image montre.
#[derive(Clone, Copy, Default)]
pub(super) struct Releve {
    /// Messages dont au moins une partie est visible (chaque message a un « : » après le pseudo).
    pub(super) visibles: usize,
    /// Position de défilement (non bornée) et vitesse, en points.
    pub(super) offset: f32,
    pub(super) vitesse: f32,
    /// Hauteur du contenu moins la hauteur visible : position du bas.
    pub(super) max_offset: f32,
    /// egui suit le bas (« collé en bas ») à l'image suivante.
    pub(super) colle: bool,
    /// Centre du bouton « Revenir en bas », s'il est affiché.
    bouton: Option<egui::Pos2>,
    envoye: bool,
    /// Notre message (« bonjour ») est visible.
    bonjour: bool,
}

impl Releve {
    pub(super) fn en_bas(&self) -> bool {
        self.offset >= self.max_offset - 8.0
    }
}

fn textes(s: &egui::Shape, clip: egui::Rect, f: &mut impl FnMut(&str, egui::Rect)) {
    match s {
        egui::Shape::Vec(v) => v.iter().for_each(|s| textes(s, clip, f)),
        egui::Shape::Text(t) => {
            let r = t.visual_bounding_rect().intersect(clip);
            if r.is_positive() {
                f(t.galley.text(), r);
            }
        }
        _ => {}
    }
}

/// Champ `nom` de l'affichage de l'état d'egui (`max_offset` et `scroll_stuck_to_end` n'ont pas d'accesseur).
fn champ<'a>(etat: &'a str, nom: &str, fin: char) -> &'a str {
    let debut = etat.find(nom).unwrap() + nom.len();
    let reste = &etat[debut..];
    &reste[..reste.find(fin).unwrap()]
}

/// État du défilement du chat après la dernière image de `ctx` (sans les champs tirés du dessin).
pub(super) fn defilement(ctx: &egui::Context) -> Releve {
    // Le chat est la seule zone défilante, posée sur l'Ui racine : même identifiant dans tout contexte.
    static ID: std::sync::OnceLock<egui::Id> = std::sync::OnceLock::new();
    let id = *ID.get_or_init(|| {
        let mut id = None;
        let mut sortie = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
            id = Some(ui.make_persistent_id(egui::IdSalt::new("scroll_area")));
        });
        sortie.textures_delta.clear();
        id.unwrap()
    });
    let etat = egui::scroll_area::State::load(ctx, id).expect("état du défilement");
    let dbg = format!("{etat:.4?}");
    Releve {
        offset: etat.unclamped_offset().y,
        vitesse: etat.velocity().y,
        max_offset: champ(&dbg, "max_offset: [", ']')
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap(),
        colle: champ(&dbg, "scroll_stuck_to_end: ", '}').contains("y: true"),
        ..Default::default()
    }
}

fn image(
    b: &mut Banc,
    n: u32,
    evenements: Vec<Event>,
    chat: &ChatState,
    opts: &ChatOpts,
) -> Releve {
    let Banc {
        ctx,
        emotes,
        bas,
        saisie,
        rep,
        ..
    } = b;
    emotes.poll(ctx);
    let entree = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(340.0, HAUTEUR),
        )),
        time: Some(f64::from(n) / 60.0),
        events: evenements,
        ..Default::default()
    };
    let mut envoye = None;
    let mut sortie = ctx.run_ui(entree, |ui| {
        envoye = crate::ui::chat::show(ui, chat, emotes, bas, saisie, rep, opts);
    });
    sortie.textures_delta.clear();
    let mut r = Releve {
        envoye: envoye.is_some(),
        ..defilement(ctx)
    };
    let libelle = crate::i18n::tr("Revenir en bas");
    for c in &sortie.shapes {
        textes(&c.shape, c.clip_rect, &mut |t, rect| {
            if t == libelle {
                r.bouton = Some(rect.center());
            } else if t == ":" {
                r.visibles += 1;
            } else if t == "bonjour" {
                r.bonjour = true;
            }
        });
    }
    r
}

/// Script du live : molette vers le haut (3000 points) 25 images avant chaque clic sur « Revenir en bas » (après la
/// fin du coup de molette), un clic puis dix à la suite ; puis envoi d'un message en étant remonté ; petite molette
/// vers le haut juste après le premier saut (images 47 à 61) et plus de 4 s après l'envoi (710 à 724).
const CLICS: [u32; 11] = [40, 100, 135, 170, 205, 240, 275, 310, 345, 380, 415];
const ENVOI: u32 = 455;
const MOLETTE_APRES: [u32; 2] = [47, 710];
const IMAGES: u32 = 730;

/// Déroule le script. Renvoie chaque image, les images de saut (celle qui suit le clic validé, ou l'envoi) et le
/// nombre de clics tombés sans bouton affiché.
fn jouer() -> (Vec<Releve>, Vec<usize>, usize) {
    let mut b = Banc::new(false, PRETES, false);
    let mut chat = ChatState::new();
    chat.conn = ConnState::Connected;
    chat.auth = AuthState::Authenticated("moi".into());
    for i in 0..crate::chat::MAX_MESSAGES + 7 {
        chat.push(message_actif(i));
    }
    let opts = options(0);
    let (mut releves, mut sauts) = (Vec::<Releve>::new(), Vec::new());
    let (mut appui, mut absents) = (None, 0);
    for n in 0..IMAGES {
        // Un message par image ; toutes les 4 images, l'emote du message reçu 5 images plus tôt arrive.
        chat.push(message_actif(chat.recus as usize));
        let k = chat.recus as usize - 5;
        if n % 4 == 0 && k % 2 == 1 {
            b.emotes.charger_plus_tard(&b.ctx, &format!("7{k}"));
        }
        let mut ev = Vec::new();
        if CLICS.iter().any(|&c| n + 25 == c) || n + 30 == ENVOI {
            ev.extend(molette(3000.0));
        }
        if MOLETTE_APRES.iter().any(|&m| (m..m + 15).contains(&n)) {
            ev.extend(molette(150.0));
        }
        if let Some(p) = appui.take() {
            ev.push(bouton(p, false));
        }
        if CLICS.contains(&n) {
            match releves.last().and_then(|r| r.bouton) {
                Some(p) => {
                    ev.extend([Event::PointerMoved(p), bouton(p, true)]);
                    appui = Some(p);
                    sauts.push(n as usize + 2);
                }
                None => absents += 1,
            }
        }
        // Envoi : clic dans la saisie, texte, Entrée.
        if n == ENVOI {
            ev.extend([Event::PointerMoved(SAISIE), bouton(SAISIE, true)]);
            appui = Some(SAISIE);
        }
        if n == ENVOI + 2 {
            ev.push(Event::Text("bonjour".into()));
        }
        if n == ENVOI + 4 || n == ENVOI + 5 {
            ev.push(Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: n == ENVOI + 4,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        let r = image(&mut b, n, ev, &chat, &opts);
        if r.envoye {
            // Comme l'application (`messages.rs`) : notre message est ajouté, puis retour en bas.
            chat.push(parse::ChatMessage {
                id: String::new(),
                user: "moi".into(),
                color: None,
                segments: vec![parse::Segment::Text("bonjour".into())],
                is_action: false,
                is_reply: false,
                is_mention: false,
                highlight: false,
                time: String::new(),
                badges: Vec::new(),
            });
            b.bas = true;
            sauts.push(n as usize + 1);
        }
        releves.push(r);
    }
    (releves, sauts, absents)
}

/// Chaque clic sur « Revenir en bas » et l'envoi posent le chat sur le dernier message dès l'image du saut, et il
/// suit ensuite les nouveaux messages ; jamais de chat vide ni de vitesse de défilement ; la molette répond juste
/// après le saut et 4 s plus tard. En 3.1.0, le chat restait vide dès le premier saut (image 42).
#[test]
fn revenir_en_bas_et_envoi_sur_un_live_actif() {
    let (r, sauts, absents) = jouer();
    for (n, x) in r.iter().enumerate() {
        assert!(x.visibles > 0, "image {n} : chat vide");
        assert!(
            x.vitesse == 0.0,
            "image {n} : vitesse de défilement {}",
            x.vitesse
        );
    }
    assert_eq!(
        absents, 0,
        "clics tombés sans bouton « Revenir en bas » affiché"
    );
    assert_eq!(
        sauts.len(),
        CLICS.len() + 1,
        "un saut par clic et un par envoi"
    );
    for &j in &sauts {
        for (n, x) in r.iter().enumerate().skip(j).take(5) {
            assert!(
                x.en_bas() && x.colle,
                "image {n} : chat pas posé en bas après le saut de l'image {j} (position {}, bas {}, collé {})",
                x.offset,
                x.max_offset,
                x.colle
            );
        }
        assert!(
            r[j + 1].bouton.is_none(),
            "image {} : bouton encore affiché",
            j + 1
        );
    }
    let envoi = *sauts.last().unwrap();
    assert!(
        r[envoi + 1].bonjour,
        "image {} : notre message n'est pas visible",
        envoi + 1
    );
    for m in MOLETTE_APRES {
        let (avant, apres) = (&r[m as usize - 1], &r[m as usize + 2]);
        assert!(
            apres.offset < avant.offset - 50.0 && !apres.en_bas(),
            "image {m} : molette sans effet (position {} puis {})",
            avant.offset,
            apres.offset
        );
    }
}
