//! Un chat sans message : des lignes grises à la place des premiers, puis, si rien ne vient, une phrase qui dit pourquoi. Tout est
//! peint sous les messages : rien ne bouge quand ils arrivent, et aucun ne les attend.
use super::{c, Options};
use crate::app::interface::style::{self, Texte};
use crate::chat::client::ConnState;
use crate::chat::ChatState;
use crate::i18n::tr;
use eframe::egui::{self, pos2, vec2, Id, Rect, Sense, Ui};
use std::time::Duration;

/// Secondes avant que la phrase remplace les lignes : connexion lente, ou chat calme une fois connecté.
const PATIENCE: f64 = 3.0;
/// Une rangée grise par message : largeur de son pseudo, puis de son texte, en parts de la ligne.
const PSEUDOS: [f32; 7] = [0.20, 0.26, 0.18, 0.24, 0.28, 0.19, 0.22];
const TEXTES: [f32; 7] = [0.54, 0.37, 0.65, 0.45, 0.30, 0.58, 0.41];
/// Le gris du pseudo sur la surface du chat ; celui du message est plus léger.
const GRIS: f32 = 0.1;
const MESSAGE: f32 = 0.6;

/// Ce qu'un chat vide montre.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Vue {
    Rien,
    Lignes,
    /// Connexion lente : la phrase, et la barre dessous.
    Connexion,
    /// L'essai a échoué ; le prochain est dans tant de secondes (0 : il est en cours).
    Reconnexion(u64),
    Calme,
}

#[derive(Clone)]
struct Suivi {
    numero: u64,
    debut: f64,
    connecte: Option<f64>,
    /// Une phrase a déjà pris la place des lignes : elles ne reviennent pas.
    ecrit: bool,
    /// Ce que la phrase disait, gardé pendant qu'elle s'efface.
    phrase: String,
    barre: bool,
}

/// `age` : depuis l'ouverture du chat ; `calme` : depuis sa connexion ; `ecrit` : une phrase a déjà été montrée.
fn vue(conn: &ConnState, age: f64, calme: f64, ecrit: bool) -> Vue {
    match conn {
        ConnState::Reconnecting(s) => Vue::Reconnexion(*s),
        ConnState::Connected if calme >= PATIENCE => Vue::Calme,
        ConnState::Connected if ecrit => Vue::Rien,
        ConnState::Connecting if ecrit || age >= PATIENCE => Vue::Connexion,
        _ => Vue::Lignes,
    }
}

/// « Reconnexion du chat (4 s)… » ; sans compte à rebours pendant l'essai.
pub(super) fn reconnexion(s: u64) -> String {
    let t = tr("Reconnexion du chat");
    if s == 0 {
        format!("{t}…")
    } else {
        format!("{t} ({s} s)…")
    }
}

/// À appeler à chaque image, messages ou pas. `zone` : où sont les messages ; `haut` : où ils commencent sans message épinglé, qui
/// couvre les lignes au lieu de les pousser ; `occupe` : la hauteur que les messages prennent déjà.
pub(super) fn dessiner(ui: &Ui, chat: &ChatState, o: &Options, zone: Rect, haut: f32, occupe: f32) {
    let ctx = ui.ctx();
    let cle = Id::unique("chat sans message");
    let t = ctx.input(|i| i.time);
    let vide = chat.messages.is_empty();
    let avant: Option<Suivi> = ctx.data(|d| d.get_temp(cle));
    let mut s = match avant.filter(|s| s.numero == chat.numero) {
        Some(s) => s,
        None if vide => Suivi {
            numero: chat.numero,
            debut: t,
            connecte: None,
            ecrit: false,
            phrase: String::new(),
            barre: false,
        },
        None => return,
    };
    if matches!(chat.conn, ConnState::Connected) {
        s.connecte.get_or_insert(t);
    } else {
        s.connecte = None;
    }
    let (age, calme) = (t - s.debut, s.connecte.map_or(0.0, |c| t - c));
    let v = if vide {
        vue(&chat.conn, age, calme, s.ecrit)
    } else {
        Vue::Rien
    };
    let phrase = match v {
        Vue::Rien | Vue::Lignes => None,
        Vue::Connexion => Some(tr("Connexion au chat…").to_owned()),
        Vue::Reconnexion(s) => Some(reconnexion(s)),
        Vue::Calme => Some(tr("En attente de messages…").to_owned()),
    };
    let ecrite = phrase.is_some();
    if let Some(phrase) = phrase {
        (s.ecrit, s.barre, s.phrase) = (true, v == Vue::Connexion, phrase);
    }
    let id = cle.with(chat.numero);
    let lignes = style::ouvre(ctx, id.with("lignes"), v == Vue::Lignes);
    let ecrit = style::ouvre(ctx, id.with("phrase"), ecrite);
    // Rien ne se redessine tout seul devant un chat calme : la barre et les lignes s'arrêtent avec leur dernière image.
    let avance = (lignes > 0.0 || (s.barre && ecrit > 0.0))
        .then(|| c::chargement(ctx, id, c::Etat::EnCours(c::Rythme::CHAT)))
        .flatten();
    if vide && !ecrite {
        let reste = PATIENCE - if s.connecte.is_some() { calme } else { age };
        ctx.request_repaint_after(Duration::from_secs_f64(reste.max(0.0)));
    }
    if let Some(a) = avance.filter(|_| lignes > 0.0) {
        let a = c::Avance {
            vu: a.vu * lignes,
            ..a
        };
        lignes_grises(ui, o, zone, [haut, zone.top() + occupe], &a);
        if vide {
            dire(ui, zone, id, tr("Connexion au chat…"));
        }
    }
    if ecrit > 0.0 && !s.phrase.is_empty() {
        let barre = avance.filter(|_| s.barre);
        ecrire(ui, zone, &s.phrase, ecrit, barre);
        if ecrite {
            dire(ui, zone, id, &s.phrase);
        }
    }
    if vide || lignes > 0.0 || ecrit > 0.0 {
        ctx.data_mut(|d| d.insert_temp(cle, s));
    } else {
        ctx.data_mut(|d| d.remove::<Suivi>(cle));
    }
}

/// Pour un lecteur d'écran : ce qui est peint n'a pas de texte à lire.
fn dire(ui: &Ui, zone: Rect, id: Id, t: &str) {
    let rep = ui.interact(zone, id.with("dit"), Sense::hover());
    rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, t));
}

/// Les rangées, à la place exacte des premiers messages d'une ligne. Celles que de vrais messages occupent ne se voient plus.
fn lignes_grises(ui: &Ui, o: &Options, zone: Rect, [haut, libre]: [f32; 2], a: &c::Avance) {
    let p = ui
        .painter()
        .with_clip_rect(zone.with_min_y(libre).intersect(ui.clip_rect()));
    let r = zone.with_min_y(haut).shrink2(vec2(style::E16, 0.0));
    let h = Texte::Corps.interligne() * o.echelle + 2.0 * style::E4;
    let gris = style::melange(o.fond, style::palette().texte, GRIS);
    c::formes(&p, r, a, gris, |p, gris| {
        for (i, (nom, message)) in PSEUDOS.into_iter().zip(TEXTES).enumerate() {
            let y = r.top() + (i as f32 + 0.5) * h;
            if y + h / 2.0 > r.bottom() {
                break;
            }
            let barre = |x: f32, part: f32, gris| {
                let g = pos2(x, y - style::E4);
                let b = Rect::from_min_size(g, vec2(part * r.width(), style::E8));
                p.rect_filled(b, style::R_PILULE, gris);
            };
            barre(r.left(), nom, gris);
            let x = r.left() + nom * r.width() + style::E8;
            barre(x, message, gris.gamma_multiply(MESSAGE));
        }
    });
}

/// Au milieu de la place, lignes centrées.
fn ecrire(ui: &Ui, zone: Rect, t: &str, vu: f32, barre: Option<c::Avance>) {
    let mut p = ui.painter().with_clip_rect(zone.intersect(ui.clip_rect()));
    p.multiply_opacity(vu);
    let encre = style::palette().discret;
    let place = zone.width() - 2.0 * style::E16;
    let g = c::mise_en_page(&p, t, Texte::Second, encre, place, 3);
    let g = c::au_milieu(&p, &g);
    let bas = zone.center().y + g.size().y / 2.0;
    p.galley(pos2(zone.center().x, bas - g.size().y), g, encre);
    if let Some(a) = barre {
        let taille = vec2(c::BARRE.x.min(place), c::BARRE.y);
        let centre = pos2(zone.center().x, bas + style::E8 + taille.y / 2.0);
        c::barre(&p, Rect::from_center_size(centre, taille), &a, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_chat_vide_dit_toujours_pourquoi() {
        use ConnState::{Connected, Connecting, Reconnecting};
        // Une connexion habituelle, puis un premier message avant trois secondes : les lignes, sans interruption.
        assert_eq!(vue(&Connecting, 0.0, 0.0, false), Vue::Lignes);
        assert_eq!(vue(&Connected, 0.7, 0.0, false), Vue::Lignes);
        assert_eq!(vue(&Connected, 3.5, 2.8, false), Vue::Lignes);
        assert_eq!(vue(&Connected, 3.7, 3.0, false), Vue::Calme);
        // Connexion lente : la phrase ne redevient pas des lignes, et « En attente » ne passe pas en coup de vent.
        assert_eq!(vue(&Connecting, 3.0, 0.0, false), Vue::Connexion);
        assert_eq!(vue(&Connected, 5.0, 0.1, true), Vue::Rien);
        assert_eq!(vue(&Connected, 8.0, 3.0, true), Vue::Calme);
        // Un échec se dit tout de suite.
        assert_eq!(vue(&Reconnecting(4), 0.5, 0.0, false), Vue::Reconnexion(4));
        assert_eq!(vue(&Reconnecting(0), 0.5, 0.0, true), Vue::Reconnexion(0));
    }

    #[test]
    fn les_rangees_tiennent_dans_la_ligne() {
        for (nom, message) in PSEUDOS.into_iter().zip(TEXTES) {
            assert!(nom + message < 0.9);
        }
    }
}
