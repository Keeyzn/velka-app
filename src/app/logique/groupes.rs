//! Groupes du multistream : les lives affichés gardés sous un nom, relancés en un clic avec leur disposition.
use crate::app::logique::annuler::Quoi;
use crate::app::*;
use crate::config::{GroupeMulti, GROUPES_MAX, NOM_GROUPE_MAX};
use crate::i18n::tr;

/// Le groupe contient exactement ces chaînes, dans n'importe quel ordre (casse ignorée).
fn meme_chaines(g: &GroupeMulti, affichees: &[&str]) -> bool {
    !affichees.is_empty()
        && g.chaines.len() == affichees.len()
        && g.chaines
            .iter()
            .all(|l| affichees.iter().any(|a| a.eq_ignore_ascii_case(l)))
}

/// Nom donné : coupé à `NOM_GROUPE_MAX` caractères ; vide, « Groupe N » (premier numéro libre).
fn nom_du_groupe(saisi: &str, existants: &[GroupeMulti]) -> String {
    let nom: String = saisi.trim().chars().take(NOM_GROUPE_MAX).collect();
    if !nom.is_empty() {
        return nom;
    }
    (1..)
        .map(|n| tr("Groupe {n}").replace("{n}", &n.to_string()))
        .find(|n| !existants.iter().any(|g| &g.nom == n))
        .unwrap_or_default()
}

impl VelkaApp {
    /// Le groupe `g` est exactement ce qui est affiché.
    pub(in crate::app) fn groupe_affiche(&self, g: &GroupeMulti) -> bool {
        let refs: Vec<&str> = self.multi.iter().map(|s| s.login.as_str()).collect();
        meme_chaines(g, &refs)
    }

    /// « Enregistrer ce groupe » a un sens : des lives affichés, pas déjà enregistrés, et de la place.
    pub(in crate::app) fn groupe_enregistrable(&self) -> bool {
        let groupes = &self.settings.multi_groupes;
        !self.multi.is_empty()
            && groupes.len() < GROUPES_MAX
            && !groupes.iter().any(|g| self.groupe_affiche(g))
    }

    /// Garde les lives affichés et leur disposition sous `nom` (vide : « Groupe N »).
    pub(in crate::app) fn enregistrer_groupe(&mut self, nom: &str) {
        if !self.groupe_enregistrable() {
            return;
        }
        let nom = nom_du_groupe(nom, &self.settings.multi_groupes);
        self.settings.multi_groupes.push(GroupeMulti {
            nom,
            chaines: self.multi.iter().map(|s| s.login.clone()).collect(),
            focus: self.settings.multi_focus,
        });
    }

    pub(in crate::app) fn retirer_groupe(&mut self, i: usize) {
        if i < self.settings.multi_groupes.len() {
            let groupe = self.settings.multi_groupes.remove(i);
            let t = tr("{nom} retiré").replace("{nom}", &groupe.nom);
            self.dire_retire(&t, Quoi::Groupe(groupe), i);
        }
    }

    /// Relance un groupe. Déjà affiché : rien (un clic n'arrête pas des lives qui jouent).
    pub(in crate::app) fn lancer_groupe(&mut self, ctx: &egui::Context, i: usize) {
        let Some(g) = self.settings.multi_groupes.get(i).cloned() else {
            return;
        };
        if self.groupe_affiche(&g) {
            self.multi_choix = false;
            return;
        }
        self.multi_stop_all();
        // Le live du lecteur ne s'ajoute pas au groupe : il s'arrête, et on le dit.
        if let Some(login) = self.watching_login().map(str::to_owned) {
            self.stop_watch(ctx);
            if !g.chaines.contains(&login) {
                self.dire_arrete(&login);
            }
        }
        self.settings.multi_focus = g.focus;
        self.multi_ajouter_tous(g.chaines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn groupe(nom: &str, chaines: &[&str]) -> GroupeMulti {
        GroupeMulti {
            nom: nom.into(),
            chaines: chaines.iter().map(|s| s.to_string()).collect(),
            focus: false,
        }
    }

    #[test]
    fn groupe_reconnu_dans_n_importe_quel_ordre() {
        let g = groupe("Les potes", &["gotaga", "squeezie"]);
        assert!(meme_chaines(&g, &["squeezie", "GOTAGA"]));
        assert!(!meme_chaines(&g, &["squeezie"]));
        assert!(!meme_chaines(&g, &["squeezie", "gotaga", "caedrel"]));
        assert!(!meme_chaines(&groupe("Vide", &[]), &[]));
    }

    #[test]
    fn nom_par_defaut_libre() {
        let existants = [groupe(&tr("Groupe {n}").replace("{n}", "1"), &["a"])];
        assert_eq!(nom_du_groupe("  Esport  ", &existants), "Esport");
        assert_eq!(
            nom_du_groupe("", &existants),
            tr("Groupe {n}").replace("{n}", "2")
        );
        assert_eq!(
            nom_du_groupe(&"x".repeat(60), &[]).chars().count(),
            NOM_GROUPE_MAX
        );
    }
}
