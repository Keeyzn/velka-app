//! Messages brefs de l'appli, et de quoi annuler ce qui vient d'être retiré.
use crate::app::*;
use crate::config::GroupeMulti;
use crate::i18n::tr;

/// Un message bref reste ce temps ; avec « Annuler », le temps de se raviser.
const MESSAGE: Duration = Duration::from_millis(2500);
const AVEC_ANNULER: Duration = Duration::from_secs(7);

/// Ce qui vient d'être retiré.
#[derive(Clone)]
pub(in crate::app) enum Quoi {
    Favori { login: String, muet: bool },
    Groupe(GroupeMulti),
}

/// Et la place qu'il avait dans sa liste.
#[derive(Clone)]
pub(in crate::app) struct Retire {
    pub(in crate::app) quoi: Quoi,
    pub(in crate::app) rang: usize,
}

/// Message bref, montré sur toutes les pages.
#[derive(Clone)]
pub(in crate::app) struct Bref {
    pub(in crate::app) texte: String,
    pub(in crate::app) depuis: Instant,
    pub(in crate::app) retire: Option<Retire>,
}

impl Bref {
    pub(in crate::app) fn duree(&self) -> Duration {
        if self.retire.is_some() {
            AVEC_ANNULER
        } else {
            MESSAGE
        }
    }
}

impl VelkaApp {
    /// Un message remplace le précédent, sauf ceux qui proposent d'annuler : ils restent leur temps.
    pub(in crate::app) fn dire(&mut self, texte: &str) {
        self.brefs.retain(|b| b.retire.is_some());
        self.ajouter_un_bref(texte, None);
    }

    pub(in crate::app) fn dire_retire(&mut self, texte: &str, quoi: Quoi, rang: usize) {
        self.ajouter_un_bref(texte, Some(Retire { quoi, rang }));
    }

    fn ajouter_un_bref(&mut self, texte: &str, retire: Option<Retire>) {
        self.brefs.push(Bref {
            texte: texte.to_owned(),
            depuis: Instant::now(),
            retire,
        });
    }

    /// Remise en favori autrement que par « Annuler » : son message n'a plus d'objet.
    pub(in crate::app) fn oublier_le_retrait(&mut self, login: &str) {
        self.brefs.retain(|b| {
            !matches!(&b.retire, Some(Retire { quoi: Quoi::Favori { login: l, .. }, .. }) if l == login)
        });
    }

    /// « Annuler » du message `i` : ce qui a été retiré revient à sa place.
    pub(in crate::app) fn annuler_le_retrait(&mut self, ctx: &egui::Context, i: usize) {
        if i >= self.brefs.len() {
            return;
        }
        let Some(r) = self.brefs.remove(i).retire else {
            return;
        };
        let favori = matches!(r.quoi, Quoi::Favori { .. });
        // Retirés après lui de la même liste : leurs rangs se comptaient sans lui.
        let apres = self.brefs[i..]
            .iter_mut()
            .filter_map(|b| b.retire.as_mut())
            .filter(|x| matches!(x.quoi, Quoi::Favori { .. }) == favori)
            .map(|x| &mut x.rang);
        let rang = rang_actuel(r.rang, apres);
        match r.quoi {
            Quoi::Favori { login, muet } => {
                remettre(&mut self.settings.favorites, login.clone(), rang);
                self.settings.notify_autres.retain(|l| *l != login);
                if muet && !self.settings.notify_muets.contains(&login) {
                    self.settings.notify_muets.push(login.clone());
                }
                self.refresh_after_follow(ctx, &login);
                self.dire(tr("Ajouté aux favoris"));
            }
            Quoi::Groupe(g) => remettre(&mut self.settings.multi_groupes, g, rang),
        }
    }
}

/// Où remettre ce qui était à `rang`, alors que d'autres (`apres`) ont été retirés depuis ; leurs rangs suivent.
fn rang_actuel<'a>(mut rang: usize, apres: impl Iterator<Item = &'a mut usize>) -> usize {
    for x in apres {
        if *x < rang {
            rang -= 1;
        } else {
            *x += 1;
        }
    }
    rang
}

/// Remet `x` à son rang, ou à la fin si la liste a raccourci ; rien s'il y est déjà.
fn remettre<T: PartialEq>(liste: &mut Vec<T>, x: T, rang: usize) {
    if !liste.contains(&x) {
        liste.insert(rang.min(liste.len()), x);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remis_a_sa_place() {
        let mut v = vec!["a", "c"];
        remettre(&mut v, "b", 1);
        assert_eq!(v, ["a", "b", "c"]);
        remettre(&mut v, "b", 0);
        assert_eq!(v, ["a", "b", "c"], "déjà là");
        remettre(&mut v, "d", 9);
        assert_eq!(v, ["a", "b", "c", "d"], "liste raccourcie");
    }

    /// Trois retraits, annulés dans tous les ordres : la liste revient comme avant.
    #[test]
    fn annules_dans_n_importe_quel_ordre() {
        let depart = ["a", "b", "c", "d", "e"];
        for retires in [["b", "d", "a"], ["e", "a", "c"], ["c", "b", "d"]] {
            for ordre in [
                [0, 0, 0],
                [2, 1, 0],
                [1, 0, 0],
                [0, 1, 0],
                [1, 1, 0],
                [2, 0, 0],
            ] {
                let mut v = depart.to_vec();
                let mut pile: Vec<(&str, usize)> = Vec::new();
                for x in retires {
                    let i = v.iter().position(|y| *y == x).unwrap();
                    v.remove(i);
                    pile.push((x, i));
                }
                for i in ordre {
                    let (x, rang) = pile.remove(i);
                    let rang = rang_actuel(rang, pile[i..].iter_mut().map(|(_, r)| r));
                    remettre(&mut v, x, rang);
                }
                assert_eq!(v, depart, "{retires:?} {ordre:?}");
            }
        }
    }
}
