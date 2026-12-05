//! Cas relevés par la relecture indépendante de l'optimisation n°2 (messages hors de la vue non refaits) :
//! « Revenir en bas » dans la même image qu'un changement de taille, clavier (Tab, Entrée, flèches, focus gardé
//! pendant un défilement), et un essai par partie de la clé de `ui::chat::Memoire` que rien ne vérifiait (chaîne,
//! polices, heure seule, badges remplacés). Comme `comparer` : mêmes entrées pour l'ancien code (3.1.0) et le
//! nouveau ; le rendu ET l'élément qui a le focus clavier doivent être identiques à chaque image. Seule exception,
//! après « Revenir en bas », dont le défaut de la 3.1.0 est corrigé (voir `retour_en_bas` et `saut`).
use super::*;
use eframe::egui::{Event, Key, Modifiers};

const PRETES: &[&str] = &["25", "b-mod"];
const MAXI: usize = crate::chat::MAX_MESSAGES + 7;
const HAUTEUR: f32 = 720.0;
/// Un point du champ de saisie (en bas du chat).
const SAISIE: egui::Pos2 = egui::pos2(150.0, HAUTEUR - 15.0);

/// Ce qui arrive avant une image.
struct Entree {
    evenements: Vec<Event>,
    largeur: f32,
    opts: ChatOpts,
}

/// Touche `key` appuyée à l'image `debut`, relâchée à la suivante.
fn appui(e: &mut Entree, n: u32, debut: u32, key: Key, modifiers: Modifiers) {
    if n == debut || n == debut + 1 {
        e.evenements.push(Event::Key {
            key,
            physical_key: None,
            pressed: n == debut,
            repeat: false,
            modifiers,
        });
    }
}

/// Clic à l'image `debut` (bouton relâché à la suivante).
fn clic(e: &mut Entree, n: u32, debut: u32, p: egui::Pos2) {
    if n == debut {
        e.evenements
            .extend([Event::PointerMoved(p), bouton(p, true)]);
    } else if n == debut + 1 {
        e.evenements.push(bouton(p, false));
    }
}

fn chat_de(n: usize, fabrique: fn(usize) -> parse::ChatMessage, connecte: bool) -> ChatState {
    let mut c = ChatState::new();
    c.conn = ConnState::Connected;
    for i in 0..n {
        c.push(fabrique(i));
    }
    if connecte {
        c.auth = AuthState::Authenticated("moi".into());
    }
    c
}

/// Un message de plus.
fn suivant(c: &mut ChatState) {
    let i = c.recus as usize;
    c.push(message_scenario(i));
}

/// Déroule `images` images avec l'ancien et le nouveau code ; `etape` prépare chaque image (entrées, chat, et les
/// deux bancs : ancien puis nouveau). Renvoie, pour chaque image, le rendu et le focus de l'ancien code.
fn derouler(
    nom: &str,
    images: u32,
    mut chat: ChatState,
    mut etape: impl FnMut(u32, &mut Entree, &mut ChatState, &mut [Banc; 2]),
) -> Vec<(Rendu, Option<egui::Id>)> {
    let mut bancs = [
        Banc::new(true, PRETES, false),
        Banc::new(false, PRETES, false),
    ];
    let mut e = Entree {
        evenements: Vec::new(),
        largeur: 340.0,
        opts: options(0),
    };
    let mut rendus = Vec::new();
    for n in 0..images {
        e.evenements.clear();
        etape(n, &mut e, &mut chat, &mut bancs);
        let entree = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(e.largeur, HAUTEUR),
            )),
            time: Some(f64::from(n) / 60.0),
            events: e.evenements.clone(),
            ..Default::default()
        };
        let [ancien, actuel] = &mut bancs;
        let a = ancien.image(entree.clone(), &chat, &e.opts);
        let b = actuel.image(entree, &chat, &e.opts);
        let fa = ancien.ctx.memory(|m| m.focused());
        let fb = actuel.ctx.memory(|m| m.focused());
        assert_eq!(
            (&a, fa),
            (&b, fb),
            "{nom}, image {n} : rendu ou focus différent de la version 3.1.0"
        );
        rendus.push((a, fa));
    }
    rendus
}

/// Pour les deux bancs.
fn les_deux(bancs: &mut [Banc; 2], f: impl Fn(&mut Banc)) {
    bancs.iter_mut().for_each(f);
}

/// Entrée d'une image : taille de `e`, événements donnés.
fn brut(e: &Entree, n: u32, evenements: Vec<Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(e.largeur, HAUTEUR),
        )),
        time: Some(f64::from(n) / 60.0),
        events: evenements,
        ..Default::default()
    }
}

/// Remonté (image 3), puis « Revenir en bas » à l'image `SAUT`, avec `au_saut` dans la même image (emote qui arrive,
/// largeur qui change : les places gardées sont oubliées), puis la molette vers le haut pendant 5 s. Le saut de la
/// 3.1.0 (contenu posé à 1e9 points : chat vide, molette sans effet, puis chat projeté en haut) est le défaut corrigé :
/// la référence est la 3.1.0 remontée de la même façon, puis redescendue à la molette avant le saut, avec le même
/// `au_saut` et la même molette ensuite. Jusqu'à sa descente, rendu et focus identiques ; le saut doit poser le chat en
/// bas, collé, sans vitesse ; puis, à partir de la deuxième image après le saut (la première est redemandée par egui
/// après tout défilement imposé), rendu et focus identiques à ceux de la référence : c'est là que de fausses places
/// gardées se verraient. Seule la place des lettres dans la réserve de caractères d'egui n'est plus comparée : l'image
/// du saut, qui n'existe pas en 3.1.0, en prépare certaines dans un autre ordre (mêmes lettres, mêmes pixels).
fn retour_en_bas(nom: &str, au_saut: impl Fn(&mut Entree, &mut Banc)) {
    const DESCENTE: u32 = 25;
    const SAUT: u32 = 60;
    let r = derouler_saut(nom, SAUT + 320, DESCENTE, SAUT, |n, e, bancs| {
        if n == 3 {
            e.evenements.extend(molette(2000.0));
        }
        if n == SAUT {
            for b in bancs.iter_mut() {
                au_saut(e, b);
            }
        }
        if n >= SAUT + 10 {
            e.evenements.extend(molette(150.0));
        }
    });
    assert_ne!(
        r[SAUT as usize + 5].empreinte,
        r.last().unwrap().empreinte,
        "le chat n'a pas défilé après le saut"
    );
}

/// Comme `derouler`, mais l'ancien code (3.1.0) redescend à la molette à l'image `descente` et le nouveau revient en
/// bas par « Revenir en bas » à l'image `saut` (voir `retour_en_bas`). Renvoie les rendus du nouveau code.
fn derouler_saut(
    nom: &str,
    images: u32,
    descente: u32,
    saut: u32,
    mut etape: impl FnMut(u32, &mut Entree, &mut [Banc; 2]),
) -> Vec<Rendu> {
    let chat = chat_de(MAXI, message_scenario, true);
    let mut bancs = [
        Banc::new(true, PRETES, false),
        Banc::new(false, PRETES, false),
    ];
    let mut e = Entree {
        evenements: Vec::new(),
        largeur: 340.0,
        opts: options(0),
    };
    let mut rendus = Vec::new();
    for n in 0..images {
        e.evenements.clear();
        etape(n, &mut e, &mut bancs);
        let mut ev_ancien = e.evenements.clone();
        if n == descente {
            ev_ancien.extend(molette(-20_000.0));
        }
        if n == saut {
            bancs[1].bas = true;
            les_deux(&mut bancs, |b| b.uv = false);
        }
        let [ancien, actuel] = &mut bancs;
        let a = ancien.image(brut(&e, n, ev_ancien), &chat, &e.opts);
        let b = actuel.image(brut(&e, n, e.evenements.clone()), &chat, &e.opts);
        let fa = ancien.ctx.memory(|m| m.focused());
        let fb = actuel.ctx.memory(|m| m.focused());
        if n == saut {
            let d = super::saut::defilement(&actuel.ctx);
            assert!(
                d.en_bas() && d.colle && d.vitesse == 0.0,
                "{nom} : saut pas posé en bas (position {}, bas {}, collé {}, vitesse {})",
                d.offset,
                d.max_offset,
                d.colle,
                d.vitesse
            );
        }
        if n < descente || n > saut + 1 {
            assert_eq!(
                (&a, fa),
                (&b, fb),
                "{nom}, image {n} : rendu ou focus différent de la version 3.1.0"
            );
        }
        rendus.push(b);
    }
    rendus
}

#[test]
fn retour_en_bas_et_emote_dans_la_meme_image() {
    retour_en_bas("retour en bas + emote", |_, b| {
        b.emotes.charger_plus_tard(&b.ctx, "354");
    });
}

#[test]
fn retour_en_bas_et_largeur_dans_la_meme_image() {
    retour_en_bas("retour en bas + largeur", |e, _| e.largeur = 330.0);
}

/// Compte connecté : clic dans la saisie, Tab, Entrée. En 3.1.0, Tab va au pseudo du plus ancien message (hors de la
/// vue) et Entrée y répond. Puis encore Tab, Tab, Tab, Entrée.
#[test]
fn clavier_tab_puis_entree() {
    let chat = chat_de(MAXI, message_scenario, true);
    let plus_ancien = chat.messages.front().unwrap().user.clone();
    let r = derouler("Tab puis Entrée", 40, chat, |n, e, _, _| {
        clic(e, n, 5, SAISIE);
        appui(e, n, 10, Key::Tab, Modifiers::NONE);
        appui(e, n, 14, Key::Enter, Modifiers::NONE);
        for t in [20, 24, 28] {
            appui(e, n, t, Key::Tab, Modifiers::NONE);
        }
        appui(e, n, 32, Key::Enter, Modifiers::NONE);
    });
    let reponse = r[16].0.reponse.as_ref().map(|x| x.user.clone());
    assert_eq!(
        reponse,
        Some(plus_ancien),
        "Entrée n'a pas répondu au plus ancien message"
    );
}

/// Maj+Tab depuis la saisie (dernier pseudo, visible), remontée d'un écran à la molette, retour en bas, puis Entrée et
/// Tab : le pseudo garde le focus pendant qu'il est hors de la vue. Jusqu'au retour en bas, rendu et focus identiques à
/// ceux de la 3.1.0. Ensuite, le défilement diffère (le saut de la 3.1.0 est le défaut corrigé) : focus, réponse et
/// envoi doivent rester ceux de la 3.1.0, et le chat rester dans sa zone, sans vitesse de défilement.
#[test]
fn clavier_focus_garde_pendant_le_defilement() {
    const SAUT: u32 = 25;
    let chat = chat_de(MAXI, message_scenario, true);
    let mut bancs = [
        Banc::new(true, PRETES, false),
        Banc::new(false, PRETES, false),
    ];
    let mut focus = Vec::new();
    for n in 0..45 {
        let mut e = Entree {
            evenements: Vec::new(),
            largeur: 340.0,
            opts: options(0),
        };
        clic(&mut e, n, 5, SAISIE);
        appui(&mut e, n, 9, Key::Tab, Modifiers::SHIFT);
        if (15..18).contains(&n) {
            e.evenements.extend(molette(600.0));
        }
        if n == SAUT {
            les_deux(&mut bancs, |b| b.bas = true);
        }
        appui(&mut e, n, 32, Key::Enter, Modifiers::NONE);
        appui(&mut e, n, 38, Key::Tab, Modifiers::NONE);
        let [ancien, actuel] = &mut bancs;
        let a = ancien.image(brut(&e, n, e.evenements.clone()), &chat, &e.opts);
        let b = actuel.image(brut(&e, n, e.evenements.clone()), &chat, &e.opts);
        let fa = ancien.ctx.memory(|m| m.focused());
        let fb = actuel.ctx.memory(|m| m.focused());
        if n < SAUT {
            assert_eq!(
                (&a, fa),
                (&b, fb),
                "focus et molette, image {n} : rendu ou focus différent de la version 3.1.0"
            );
        } else {
            assert_eq!(
                (fa, &a.reponse, &a.envoye),
                (fb, &b.reponse, &b.envoye),
                "focus et molette, image {n} : focus, réponse ou envoi différent de la version 3.1.0"
            );
            let d = super::saut::defilement(&actuel.ctx);
            assert!(
                d.vitesse == 0.0 && (0.0..=d.max_offset).contains(&d.offset),
                "focus et molette, image {n} : chat hors de sa zone (position {}, bas {}, vitesse {})",
                d.offset,
                d.max_offset,
                d.vitesse
            );
        }
        focus.push(fa);
    }
    assert!(
        focus[20].is_some(),
        "le pseudo a perdu le focus en défilant"
    );
}

/// Flèche haut répétée (navigation par direction) depuis le dernier pseudo.
#[test]
fn clavier_fleches() {
    derouler(
        "flèches",
        40,
        chat_de(MAXI, message_scenario, true),
        |n, e, _, _| {
            clic(e, n, 5, SAISIE);
            appui(e, n, 9, Key::Tab, Modifiers::SHIFT);
            for t in [14, 17, 20, 23, 26, 29, 32] {
                appui(e, n, t, Key::ArrowUp, Modifiers::NONE);
            }
        },
    );
}

/// Sans compte (saisie inactive, seuls les liens prennent le focus) : Maj+Tab va au dernier lien, puis Tab quitte le
/// dernier élément de la page ; egui donne le focus à la passe suivante au premier élément (plus ancien message).
#[test]
fn clavier_tab_au_bout_de_la_page() {
    let r = derouler(
        "Tab au bout de la page",
        30,
        chat_de(MAXI, message_scenario, false),
        |n, e, _, _| {
            appui(e, n, 5, Key::Tab, Modifiers::SHIFT);
            appui(e, n, 10, Key::Tab, Modifiers::NONE);
            appui(e, n, 15, Key::Tab, Modifiers::NONE);
        },
    );
    assert!(r[12].1.is_some(), "aucun lien n'a reçu le focus");
}

/// Changement de chaîne (nouveau chat, autres messages aux mêmes numéros) en étant remonté.
#[test]
fn changement_de_chaine() {
    derouler(
        "changement de chaîne",
        60,
        chat_de(MAXI, message_scenario, true),
        |n, e, c, _| {
            match n {
                3 | 33 => e.evenements.extend(molette(1500.0)),
                15 | 45 => *c = chat_de(MAXI, |i| message(i + 5), true),
                30 => *c = chat_de(MAXI, message_scenario, true),
                _ => {}
            }
            if n % 3 == 1 {
                suivant(c);
            }
        },
    );
}

/// Polices changées (celles d'egui, puis celles de Velka) en étant remonté.
#[test]
fn polices_changees() {
    derouler(
        "polices",
        50,
        chat_de(MAXI, message_scenario, true),
        |n, e, c, bancs| {
            match n {
                3 | 30 => e.evenements.extend(molette(1500.0)),
                10 => les_deux(bancs, |b| b.ctx.set_fonts(egui::FontDefinitions::default())),
                25 => les_deux(bancs, |b| crate::ui::theme::install_fonts(&b.ctx)),
                _ => {}
            }
            if n % 4 == 2 {
                suivant(c);
            }
        },
    );
}

/// Options changées une par une en étant remonté : taille du texte seule, heure seule, chat réservé seul.
#[test]
fn options_une_par_une() {
    derouler(
        "options une par une",
        70,
        chat_de(MAXI, message_scenario, true),
        |n, e, c, _| {
            if n == 3 {
                e.evenements.extend(molette(1500.0));
            }
            e.opts.scale = if (15..30).contains(&n) { 1.25 } else { 1.0 };
            e.opts.timestamps = (35..50).contains(&n);
            e.opts.followers_locked = (55..65).contains(&n);
            if n % 3 == 1 {
                suivant(c);
            }
        },
    );
}

/// Badges remplacés par d'autres (nouvelle liste de la chaîne) en étant remonté, chat étroit : les badges d'Alice
/// (abonnée, prime) et de Jules (partenaire) reçoivent une image prête, et leurs messages passent à la ligne.
#[test]
fn badges_remplaces() {
    let premiers = badges();
    let mut x = (*premiers).clone();
    for b in ["subscriber/12", "premium/1", "partner/1"] {
        x.badges.insert(b.into(), "b-mod".into());
    }
    let autres = std::sync::Arc::new(x);
    derouler(
        "badges remplacés",
        50,
        chat_de(MAXI, message_scenario, true),
        |n, e, c, _| {
            e.largeur = 240.0;
            if n == 3 || n == 30 {
                e.evenements.extend(molette(1500.0));
            }
            e.opts.badges = Some(if n < 15 { &premiers } else { &autres }.clone());
            if n % 3 == 1 {
                suivant(c);
            }
        },
    );
}
