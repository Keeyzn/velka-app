//! Où vont les lives et le chat du multistream. Rien que des calculs. Focus : maquette « Grand à gauche, façon Apple TV ».
use super::barre;
use crate::app::interface::style;
use eframe::egui::{pos2, vec2, Rect, Vec2};

pub(super) const FORMAT: f32 = 16.0 / 9.0;
/// Deux lives sont côte à côte, sauf dans une zone plus étroite que ça (largeur sur hauteur).
const COTE_A_COTE: f32 = 1.2;
/// Autour des lives et du chat.
pub(super) const BORD: f32 = style::E12;
/// Chat : sa largeur au moins, et sa plus grande part de la fenêtre.
const CHAT_MIN: f32 = 280.0;
const CHAT_PART: f32 = 0.4;
/// Entre deux lives, dans les deux sens.
pub(super) const ENTRE: f32 = style::E8;

/// Ce que demande la page.
#[derive(Clone, Copy)]
pub(super) struct Demande {
    pub(super) zone: Rect,
    /// Sous les boutons de la fenêtre.
    pub(super) haut: f32,
    /// Rien en haut de la fenêtre (plein écran) : la Grille va d'un bord à l'autre.
    pub(super) bord_a_bord: bool,
    /// Lives montrés.
    pub(super) n: usize,
    pub(super) focus: bool,
    /// Largeur choisie pour le chat, s'il est ouvert.
    pub(super) chat: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Places {
    pub(super) lives: Vec<Rect>,
    pub(super) chat: Option<Rect>,
    /// Là où la barre est centrée, et ce qu'elle peut prendre en largeur.
    pub(super) barre: Rect,
}

fn au_format(place: Vec2) -> Vec2 {
    let l = place.x.min(place.y * FORMAT).max(1.0);
    vec2(l, l / FORMAT)
}

impl Demande {
    pub(super) fn places(&self) -> Places {
        if self.focus && self.n > 1 {
            self.en_focus()
        } else {
            self.en_grille()
        }
    }

    /// Le chat à sa largeur choisie, de haut en bas, à droite.
    fn chat_a_droite(&self) -> Option<Rect> {
        let l = self.chat?.max(CHAT_MIN).min(self.zone.width() * CHAT_PART);
        let coin = pos2(self.zone.right() - BORD - l, self.haut);
        Some(Rect::from_min_max(coin, self.zone.max - Vec2::splat(BORD)))
    }

    /// Haut de la barre, avec un peu d'air au-dessus : rien n'y descend.
    fn bas(&self) -> f32 {
        self.zone.bottom() - barre::PLACE
    }

    /// Tous à la même taille, à `ENTRE` les uns des autres, au milieu. Chat fermé : bord à bord, jusqu'en bas s'il le faut. Ouvert : du haut du
    /// chat à la barre.
    fn en_grille(&self) -> Places {
        let chat = self.chat_a_droite();
        let mut zone = self.zone;
        let mut place = self.zone;
        if !self.bord_a_bord {
            place.min.y = self.haut;
        }
        if let Some(c) = chat {
            // La même marge des deux côtés.
            zone.max.x = c.left();
            place = Rect::from_min_max(
                pos2(zone.left() + BORD, self.haut),
                pos2(zone.right() - BORD, self.bas()),
            );
        }
        let n = self.n;
        let colonnes = match n {
            0 | 1 => 1,
            2 if place.width() < place.height() * COTE_A_COTE => 1,
            _ => 2,
        };
        let rangs = n.div_ceil(colonnes).max(1);
        let nombre = vec2(colonnes as f32, rangs as f32);
        let vides = (nombre - Vec2::splat(1.0)) * ENTRE;
        let t = au_format((place.size() - vides) / nombre);
        let pas = t + Vec2::splat(ENTRE);
        // Au milieu de la place laissée par la barre ; trop hauts pour ça, ils partent du haut.
        let h = pas.y * rangs as f32 - ENTRE;
        let haut = ((place.top() + self.bas() - h) / 2.0).max(place.top());
        let lives = (0..n).map(|i| {
            let (rang, col) = (i / colonnes, i % colonnes);
            // Dernier rang incomplet : centré.
            let ici = (n - rang * colonnes).min(colonnes) as f32;
            let gauche = place.center().x - (pas.x * ici - ENTRE) / 2.0;
            let coin = pos2(gauche + col as f32 * pas.x, haut + rang as f32 * pas.y);
            Rect::from_min_size(coin, t)
        });
        Places {
            lives: lives.collect(),
            chat,
            barre: zone,
        }
    }

    /// Le grand à gauche, les autres empilés à côté, à `ENTRE`, le tout au milieu de la hauteur, entre le haut de la fenêtre et la barre. Le chat garde
    /// sa largeur : lives et chat ont la même place à deux, trois ou quatre.
    fn en_focus(&self) -> Places {
        let z = self.zone;
        let chat = self.chat_a_droite();
        let gauche = z.left() + BORD;
        let droite = chat.map_or(z.right(), |c| c.left()) - BORD;
        let petits = (self.n - 1) as f32;
        let haute = (self.bas() - self.haut).max(1.0);
        // Le grand a la hauteur de deux petits et de l'espace entre eux. Ni lui ni la pile ne passent sous la barre.
        let large = (droite - gauche - ENTRE - ENTRE * FORMAT) / 3.0;
        let pile = petits.max(2.0);
        let h = (large / FORMAT)
            .min((haute - (pile - 1.0) * ENTRE) / pile)
            .max(1.0);
        let petit = vec2(h * FORMAT, h);
        let h = 2.0 * h + ENTRE;
        let grand = vec2(h * FORMAT, h);
        let milieu = (self.haut + self.bas()) / 2.0;
        let x = (gauche + droite - grand.x - ENTRE - petit.x) / 2.0;
        let premier = Rect::from_min_size(pos2(x, milieu - grand.y / 2.0), grand);
        let pas = petit.y + ENTRE;
        let haut = milieu - (petits * pas - ENTRE) / 2.0;
        let suite = (0..self.n - 1).map(|i| {
            let coin = pos2(premier.right() + ENTRE, haut + i as f32 * pas);
            Rect::from_min_size(coin, petit)
        });
        let mut barre = z;
        barre.max.x = droite + BORD;
        Places {
            lives: std::iter::once(premier).chain(suite).collect(),
            chat,
            barre,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::multi::MULTI_MAX;

    const HAUT: f32 = super::super::HAUT_DES_LIVES;

    fn demande(taille: Vec2, n: usize, focus: bool, chat: bool) -> Demande {
        let zone = Rect::from_min_size(pos2(10.0, 20.0), taille);
        Demande {
            zone,
            haut: zone.top() + HAUT,
            bord_a_bord: false,
            n,
            focus,
            chat: chat.then_some(340.0),
        }
    }

    /// Dans toute fenêtre : au format, dans la zone, sans se recouvrir, rien sous le chat ; rien sous les
    /// boutons de la fenêtre ; en Focus, ou avec le chat, rien sous la barre.
    #[test]
    fn rien_ne_se_recouvre() {
        for taille in [
            vec2(1007.0, 657.0),
            vec2(1200.0, 709.0),
            vec2(1236.0, 885.0),
            vec2(1745.0, 982.0),
            vec2(2560.0, 1080.0),
            vec2(2560.0, 1440.0),
            vec2(700.0, 900.0),
            // La plus petite fenêtre, au zoom 150 %.
            vec2(671.0, 438.0),
        ] {
            for n in 0..=MULTI_MAX {
                for (focus, chat) in [(false, false), (false, true), (true, false), (true, true)] {
                    let d = demande(taille, n, focus, chat);
                    let p = d.places();
                    let cas = format!("{taille:?} n{n} focus {focus} chat {chat} : {p:?}");
                    assert_eq!((p.lives.len(), p.chat.is_some()), (n, chat), "{cas}");
                    let zone = d.zone.expand(0.1);
                    for (i, r) in p.lives.iter().enumerate() {
                        assert!(zone.contains_rect(*r), "{cas}");
                        assert!((r.width() / r.height() - FORMAT).abs() < 0.01, "{cas}");
                        for autre in p.lives[i + 1..].iter().chain(&p.chat) {
                            assert!(!r.shrink(0.1).intersects(*autre), "{cas}");
                        }
                        assert!(r.top() >= d.haut - 0.1, "{cas}");
                        if chat || (focus && n > 1) {
                            assert!(r.bottom() <= d.bas() + 0.1, "{cas}");
                        }
                    }
                    if let Some(c) = p.chat {
                        assert!(zone.contains_rect(c) && c.width() >= 260.0, "{cas}");
                        assert!(c.height() > 240.0, "{cas}");
                    }
                }
            }
        }
    }

    /// Les mesures de la maquette choisie, dans une fenêtre de 2327 × 1265 points.
    #[test]
    fn grand_a_gauche() {
        let p = |n, chat| demande(vec2(2327.0, 1265.0), n, true, chat).places();
        let l = |r: Rect| r.width().round();
        for chat in [true, false] {
            for n in [2, 3, 4] {
                let v = p(n, chat);
                let (grand, pile) = (v.lives[0], &v.lives[1..]);
                let (haut, bas) = (pile[0].top(), pile[n - 2].bottom());
                assert!(
                    (grand.center().y - (haut + bas) / 2.0).abs() < 0.1,
                    "au milieu"
                );
                let ecart = |a: f32, b: f32| (b - a - ENTRE).abs() < 0.1;
                assert!(pile.iter().all(|r| ecart(grand.right(), r.left())));
                assert!(pile.windows(2).all(|p| ecart(p[0].bottom(), p[1].top())));
                assert!((grand.height() - 2.0 * pile[0].height() - ENTRE).abs() < 0.1);
                if n == 3 {
                    assert!((grand.height() - (bas - haut)).abs() < 0.1, "même hauteur");
                }
                // La même place aux deux bords.
                let droite = v.chat.map_or(2337.0, |c| c.left());
                let (g, d) = (grand.left() - 10.0, droite - pile[0].right());
                assert!((g - d).abs() < 0.1 && g >= BORD - 0.1, "{g} {d}");
                if let Some(c) = v.chat {
                    assert_eq!((l(grand), l(c), c.top()), (1300.0, 340.0, 20.0 + HAUT));
                    assert!(
                        (c.bottom() - (1285.0 - BORD)).abs() < 0.1,
                        "toute la hauteur"
                    );
                } else {
                    assert!(grand.width() > 1300.0, "agrandi");
                }
            }
        }
    }

    #[test]
    fn grille() {
        let p = |t, n, chat| demande(t, n, false, chat).places();
        let mut d = demande(vec2(1200.0, 675.0), 4, false, false);
        assert_eq!(d.places().lives[0].top(), d.haut, "sous le bouton Retour");
        d.bord_a_bord = true;
        let v = d.places();
        let bords = (v.lives[0].left(), v.lives[1].right());
        assert!(bords.0 < 24.0 && bords.1 > 1196.0, "bord à bord {bords:?}");
        let (a, b, c) = (v.lives[0], v.lives[1], v.lives[2]);
        assert!((b.left() - a.right() - ENTRE).abs() < 0.1);
        assert!(
            (c.top() - a.bottom() - ENTRE).abs() < 0.1,
            "le même dans les deux sens"
        );
        assert_eq!(v.lives[0].top(), 20.0);
        assert_eq!(p(vec2(1200.0, 675.0), 3, false).lives[2].center().x, 610.0);
        // Au milieu de la place qu'il y a au-dessus de la barre, et entre les deux bords, quel que soit leur nombre.
        for taille in [
            vec2(1745.0, 982.0),
            vec2(1000.0, 900.0),
            vec2(2560.0, 1080.0),
        ] {
            for (n, chat) in [
                (1, true),
                (2, true),
                (3, true),
                (4, true),
                (1, false),
                (2, false),
            ] {
                let d = demande(taille, n, false, chat);
                let v = d.places();
                let tous = v.lives.iter().fold(v.lives[0], |a, r| a.union(*r));
                let (dessus, dessous) = (tous.top() - d.haut, d.bas() - tous.bottom());
                let milieu = (dessus - dessous).abs() < 0.1;
                assert!(
                    milieu || dessus < 0.1 && dessous < 0.0,
                    "{n} {dessus} {dessous}"
                );
                let droite = v.chat.map_or(d.zone.right(), |c| c.left());
                let (a, b) = (tous.left() - d.zone.left(), droite - tous.right());
                assert!((a - b).abs() < 0.1, "{n} {a} {b}");
            }
        }
    }
}
