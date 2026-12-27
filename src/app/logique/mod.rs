//! Logique de l'application : lecture, statuts, compte, multi-stream, recherche des réglages, tâches de chaque image.
//! Aucun dessin ici (pas de `egui::Ui`) : l'interface (`super::interface`) appelle cette logique, jamais l'inverse.
pub(in crate::app) mod accueil;
pub(in crate::app) mod annuler;
pub(in crate::app) mod avance;
pub(in crate::app) mod boucle;
pub(in crate::app) mod captures;
pub(in crate::app) mod compte;
pub(in crate::app) mod epingle;
pub(in crate::app) mod fenetre;
pub(in crate::app) mod groupes;
pub(in crate::app) mod lecteur;
pub(in crate::app) mod maj;
pub(in crate::app) mod messages;
pub(in crate::app) mod multi;
pub(in crate::app) mod nav;
pub(in crate::app) mod outils;
pub(in crate::app) mod parcourir;
pub(in crate::app) mod pip;
pub(in crate::app) mod planning;
pub(in crate::app) mod recherche;
pub(in crate::app) mod reglages;
pub(in crate::app) mod rejeu;
pub(in crate::app) mod reserve;
pub(in crate::app) mod son;
pub(in crate::app) mod soutien;
pub(in crate::app) mod statuts;
pub(in crate::app) mod streamlink;
pub(in crate::app) mod suivi;
pub(in crate::app) mod vod;

#[cfg(test)]
mod tests {
    /// La logique ne dessine rien : aucune vue ne doit être nécessaire pour la garder.
    #[test]
    fn logique_sans_dessin() {
        let fichiers = [
            ("accueil", include_str!("accueil.rs")),
            ("boucle", include_str!("boucle.rs")),
            ("compte", include_str!("compte.rs")),
            ("epingle", include_str!("epingle.rs")),
            ("fenetre", include_str!("fenetre.rs")),
            ("lecteur", include_str!("lecteur.rs")),
            ("captures", include_str!("captures.rs")),
            ("son", include_str!("son.rs")),
            ("pip", include_str!("pip.rs")),
            ("suivi", include_str!("suivi.rs")),
            ("maj", include_str!("maj.rs")),
            ("messages", include_str!("messages.rs")),
            ("multi", include_str!("multi.rs")),
            ("nav", include_str!("nav.rs")),
            ("outils", include_str!("outils.rs")),
            ("recherche", include_str!("recherche.rs")),
            ("rejeu", include_str!("rejeu.rs")),
            ("reserve", include_str!("reserve.rs")),
            ("soutien", include_str!("soutien.rs")),
            ("statuts", include_str!("statuts.rs")),
            ("streamlink", include_str!("streamlink.rs")),
            ("groupes", include_str!("groupes.rs")),
            ("parcourir", include_str!("parcourir.rs")),
            ("planning", include_str!("planning.rs")),
            ("reglages", include_str!("reglages.rs")),
            ("vod", include_str!("vod.rs")),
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
