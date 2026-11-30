//! Logique de l'application : lecture, statuts, compte, multi-stream, recherche des réglages, tâches de chaque image.
//! Aucun dessin ici (pas de `egui::Ui`) : les vues (`super::vues`) appellent cette logique, jamais l'inverse.
pub(in crate::app) mod accueil;
pub(in crate::app) mod boucle;
pub(in crate::app) mod compte;
pub(in crate::app) mod fenetre;
pub(in crate::app) mod lecteur;
pub(in crate::app) mod maj;
pub(in crate::app) mod messages;
pub(in crate::app) mod multi;
pub(in crate::app) mod nav;
pub(in crate::app) mod outils;
pub(in crate::app) mod recherche;
pub(in crate::app) mod soutien;
pub(in crate::app) mod statuts;

#[cfg(test)]
mod tests {
    /// La logique ne dessine rien : aucune vue ne doit être nécessaire pour la garder.
    #[test]
    fn logique_sans_dessin() {
        let fichiers = [
            ("accueil", include_str!("accueil.rs")),
            ("boucle", include_str!("boucle.rs")),
            ("compte", include_str!("compte.rs")),
            ("fenetre", include_str!("fenetre.rs")),
            ("lecteur", include_str!("lecteur.rs")),
            ("maj", include_str!("maj.rs")),
            ("messages", include_str!("messages.rs")),
            ("multi", include_str!("multi.rs")),
            ("nav", include_str!("nav.rs")),
            ("outils", include_str!("outils.rs")),
            ("recherche", include_str!("recherche.rs")),
            ("soutien", include_str!("soutien.rs")),
            ("statuts", include_str!("statuts.rs")),
        ];
        for (nom, src) in fichiers {
            for interdit in [
                "egui::Ui",
                "painter(",
                "egui::Frame",
                "egui::Panel",
                "egui::Area",
            ] {
                assert!(!src.contains(interdit), "{nom}.rs contient « {interdit} »");
            }
        }
    }
}
