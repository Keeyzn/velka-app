//! D'une disposition du multistream à l'autre : les lives et le chat glissent ensemble de là où ils sont. Un live qui passerait sur un
//! autre, ou qui arrive, est déjà à sa place dessous : les autres le découvrent en se retirant.
use super::places::{Places, BORD};
use crate::app::interface::style;
use eframe::egui::{self, vec2, Rect};

const DUREE: f32 = style::GLISSEMENT;

/// Ce qui est montré, et d'où on vient. Gardé d'une image à l'autre.
#[derive(Clone)]
struct Passage {
    zone: Rect,
    ids: Vec<u64>,
    cible: Places,
    depuis: f64,
    de: Vec<(u64, Rect)>,
    de_chat: Option<Rect>,
    dessous: Vec<u64>,
    montres: Vec<(u64, Rect)>,
    chat: Option<Rect>,
    passe: u64,
}

/// Les places à cette image.
pub(super) struct Montre {
    /// Dans l'ordre où les dessiner.
    pub(super) lives: Vec<(u64, Rect)>,
    pub(super) chat: Option<Rect>,
    /// Où va chaque live.
    pub(super) arrivees: Vec<(u64, Rect)>,
}

fn cle() -> egui::Id {
    egui::Id::unique("passage_du_multistream")
}

fn trouver(l: &[(u64, Rect)], id: u64) -> Option<Rect> {
    l.iter().find(|(i, _)| *i == id).map(|(_, r)| *r)
}

fn entre(a: Rect, b: Rect, k: f32) -> Rect {
    Rect::from_min_max(a.min.lerp(b.min, k), a.max.lerp(b.max, k))
}

fn meme_taille([a, b]: [Rect; 2]) -> bool {
    (a.size() - b.size()).length() < style::TRAIT
}

/// L'un prend la place de l'autre : ils se croisent, celui qui passe devant au-dessus.
fn echangent(a: [Rect; 2], b: [Rect; 2]) -> bool {
    let pareil = |a: Rect, b: Rect| meme_taille([a, b]) && (a.min - b.min).length() < style::TRAIT;
    pareil(a[0], b[1]) && pareil(a[1], b[0])
}

/// Deux trajets se croisent en route. Deux lives qui gardent leur taille, ou qui s'échangent, le peuvent.
fn se_croisent(a: [Rect; 2], b: [Rect; 2]) -> bool {
    const ETAPES: u8 = 8;
    if meme_taille(a) && meme_taille(b) || echangent(a, b) {
        return false;
    }
    (0..ETAPES).any(|i| {
        let k = f32::from(i) / f32::from(ETAPES);
        let croise = entre(a[0], a[1], k).intersect(entre(b[0], b[1], k));
        croise.width() > style::TRAIT_FORT && croise.height() > style::TRAIT_FORT
    })
}

/// Les lives qui ne glissent pas : nouveaux, ou en travers d'un autre.
fn dessous(ids: &[u64], cible: &Places, de: &[(u64, Rect)]) -> Vec<u64> {
    let mut glissent: Vec<[Rect; 2]> = Vec::new();
    let mut dessous = Vec::new();
    for (id, vers) in ids.iter().zip(&cible.lives) {
        match trouver(de, *id).map(|r| [r, *vers]) {
            Some(t) if !glissent.iter().any(|g| se_croisent(*g, t)) => glissent.push(t),
            _ => dessous.push(*id),
        }
    }
    dessous
}

impl Passage {
    /// Les places à la part `k` (0 à 1) du passage.
    fn a(&self, k: f32) -> Montre {
        let tous = self
            .ids
            .iter()
            .copied()
            .zip(self.cible.lives.iter().copied());
        let (mut lives, glissent): (Vec<_>, Vec<_>) =
            tous.partition(|(id, _)| self.dessous.contains(id));
        // Le premier de tous est dessiné en dernier : il passe devant.
        let glissent = glissent.into_iter().rev().map(|(id, vers)| {
            let de = trouver(&self.de, id).unwrap_or(vers);
            (id, entre(de, vers, k))
        });
        let glissent: Vec<(u64, Rect)> = glissent.collect();
        let chat = self.cible.chat.map(|vers| {
            let mut r = match self.de_chat {
                Some(de) => entre(de, vers, k),
                // Il entre par la droite, à mesure que les lives lui laissent la place.
                None => vers.translate(vec2((self.zone.right() - vers.left()) * (1.0 - k), 0.0)),
            };
            // Sa place ne change pas : il ne bouge pas, un live qui le croise passe dessous.
            if self.de_chat == Some(vers) {
                return vers;
            }
            // Un live sur son chemin : dessous, il s'arrête au-dessus de lui ; à côté, il attend qu'il s'écarte.
            for (_, l) in &glissent {
                if !l.intersects(r) {
                    continue;
                }
                if l.top() > r.center().y {
                    r.max.y = l.top() - BORD;
                } else {
                    r = r.translate(vec2(l.right() + BORD - r.left(), 0.0));
                }
            }
            r
        });
        lives.extend(glissent);
        let arrivees = self.ids.iter().copied();
        let arrivees = arrivees.zip(self.cible.lives.iter().copied()).collect();
        Montre {
            lives,
            chat,
            arrivees,
        }
    }
}

/// Où dessiner chaque live de `ids` et le chat, pour arriver à `cible`. `bouge` : les animations sont permises.
pub(super) fn montrer(
    ctx: &egui::Context,
    zone: Rect,
    ids: Vec<u64>,
    cible: Places,
    bouge: bool,
) -> Montre {
    let (t, passe) = (ctx.input(|i| i.time), ctx.cumulative_pass_nr());
    let avant: Option<Passage> = ctx.data(|d| d.get_temp(cle()));
    // Fenêtre redimensionnée, page qui vient de s'ouvrir : tout est tout de suite à sa place.
    let avant = avant.filter(|a| bouge && a.zone == zone && a.passe + 1 >= passe);
    let mut p = match avant {
        Some(a) if a.ids == ids && a.cible == cible => a,
        Some(a) => Passage {
            dessous: dessous(&ids, &cible, &a.montres),
            de: a.montres.clone(),
            de_chat: a.chat,
            ids,
            cible,
            depuis: t,
            ..a
        },
        None => Passage {
            zone,
            de: ids
                .iter()
                .copied()
                .zip(cible.lives.iter().copied())
                .collect(),
            de_chat: cible.chat,
            ids,
            cible,
            depuis: t - f64::from(DUREE),
            dessous: Vec::new(),
            montres: Vec::new(),
            chat: None,
            passe,
        },
    };
    let k = ((t - p.depuis) as f32 / DUREE).clamp(0.0, 1.0);
    if k < 1.0 {
        ctx.request_repaint();
    }
    let m = p.a(style::courbe(k));
    p.montres.clone_from(&m.lives);
    p.chat = m.chat;
    p.passe = passe;
    ctx.data_mut(|d| d.insert_temp(cle(), p));
    m
}

/// Le live porté est lâché en `r` : il part de là vers sa place.
pub(super) fn lacher(ctx: &egui::Context, id: u64, r: Rect) {
    let t = ctx.input(|i| i.time);
    let p: Option<Passage> = ctx.data(|d| d.get_temp(cle()));
    if let Some(mut p) = p {
        for (_, place) in p.montres.iter_mut().filter(|(i, _)| *i == id) {
            *place = r;
        }
        p.de.clone_from(&p.montres);
        p.de_chat = p.chat;
        p.dessous.clear();
        p.depuis = t;
        ctx.data_mut(|d| d.insert_temp(cle(), p));
    }
}

#[cfg(test)]
mod tests {
    use super::super::places::Demande;
    use super::*;
    use eframe::egui::pos2;

    /// Ajouter ou retirer un live, ouvrir ou fermer le chat, changer de disposition, mettre un autre live en grand : à aucun moment deux
    /// lives qui glissent, ou un live et le chat, ne se recouvrent, et rien ne saute au départ ni à l'arrivée.
    #[test]
    fn rien_ne_se_recouvre_en_route() {
        for taille in [
            vec2(1007.0, 657.0),
            vec2(1360.0, 900.0),
            vec2(2327.0, 1265.0),
        ] {
            let zone = Rect::from_min_size(pos2(0.0, 0.0), taille);
            let etats: Vec<(Vec<u64>, Places)> = [false, true]
                .into_iter()
                .flat_map(|chat| [false, true].map(|focus| (chat, focus)))
                .flat_map(|(chat, focus)| (2..=4).map(move |n| (chat, focus, n)))
                .flat_map(|(chat, focus, n)| {
                    let demande = Demande {
                        zone,
                        haut: 44.0,
                        bord_a_bord: false,
                        n,
                        focus,
                        chat: chat.then_some(340.0),
                    };
                    let ids: Vec<u64> = (0..n as u64).collect();
                    let mut autre = ids.clone();
                    autre.swap(0, n - 1);
                    // Le premier, ou un du milieu, a été retiré.
                    let sans_le_premier: Vec<u64> = (1..=n as u64).collect();
                    let mut troue = ids.clone();
                    troue[n - 1] = n as u64;
                    [ids, autre, sans_le_premier, troue].map(|ids| (ids, demande.places()))
                })
                .collect();
            for (ids_a, a) in &etats {
                for (ids_b, b) in &etats {
                    let de: Vec<(u64, Rect)> =
                        ids_a.iter().copied().zip(a.lives.iter().copied()).collect();
                    let p = Passage {
                        zone,
                        dessous: dessous(ids_b, b, &de),
                        ids: ids_b.clone(),
                        cible: b.clone(),
                        depuis: 0.0,
                        de: de.clone(),
                        de_chat: a.chat,
                        montres: Vec::new(),
                        chat: None,
                        passe: 0,
                    };
                    let arrivee: Vec<_> = ids_b.iter().copied().zip(b.lives.clone()).collect();
                    let egaux = |l: &[Rect]| l.iter().all(|r| meme_taille([*r, l[0]]));
                    let echange = egaux(&a.lives) && egaux(&b.lives);
                    for i in 0..=20 {
                        let m = p.a(i as f32 / 20.0);
                        let cas = format!("{taille:?} {ids_a:?} vers {ids_b:?}, {i} : {a:?} {b:?}");
                        let glissent = &m.lives[p.dessous.len()..];
                        for (j, (id, r)) in glissent.iter().enumerate() {
                            assert!(zone.expand(0.1).contains_rect(*r), "{cas}");
                            for (autre, s) in glissent[j + 1..].iter().filter(|_| !echange) {
                                let trajet = |id| [trouver(&p.de, id), trouver(&arrivee, id)];
                                let [a, b] = [*id, *autre].map(|id| trajet(id).map(Option::unwrap));
                                if echangent(a, b) {
                                    continue;
                                }
                                let x = r.intersect(*s);
                                assert!(x.width() < 6.0 || x.height() < 6.0, "{cas} {x:?}");
                            }
                            if let Some(c) = m.chat.filter(|_| a.chat != b.chat) {
                                assert!(!c.shrink(0.1).intersects(*r), "{cas} chat {c:?} {r:?}");
                            }
                        }
                        if i == 0 {
                            for (id, r) in glissent {
                                assert_eq!(trouver(&de, *id), Some(*r), "départ");
                            }
                        }
                    }
                    let fin = p.a(1.0);
                    for (id, r) in ids_b.iter().zip(&b.lives) {
                        assert_eq!(trouver(&fin.lives, *id), Some(*r), "arrivée");
                    }
                    assert_eq!(fin.chat, b.chat);
                }
            }
        }
    }
}
