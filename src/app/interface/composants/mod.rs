//! Composants de la nouvelle interface, un seul par rôle. Chacun porte ses états (survol, appui, focus, désactivé), son nom
//! pour le lecteur d'écran et ses mesures : l'écran ne donne que le contenu. Ce qui se clique prend aussi le glisser
//! (`Sense::click_and_drag`) : sinon ce qui est derrière le recevrait, avec son curseur et sa sélection de texte.
mod boutons;
mod carte;
mod chargement;
mod choix;
mod curseurs;
mod etats;
mod fenetre;
mod images;
mod listes;
mod navigation;
mod reglages;
mod texte;

pub use boutons::*;
pub use carte::*;
pub use chargement::*;
pub use choix::*;
pub use curseurs::*;
pub use etats::*;
pub use fenetre::*;
pub use images::*;
pub use listes::*;
pub use navigation::*;
pub use reglages::*;
pub use texte::*;
