//! Haut de la page : les boutons de la fenêtre dans le coin, et la zone qui la déplace.
use super::composants as c;
use super::style;
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{pos2, vec2, Color32, Rect, Sense, Ui};

/// En-tête du menu de gauche et du chat, et bande qui déplace la fenêtre.
pub(super) const HAUTEUR: f32 = 56.0;
const LARGEUR_BOUTON: f32 = 44.0;
/// Sur Mac, le système pose ses boutons ronds en haut à gauche : leur place.
pub(super) const BOUTONS_DU_MAC: egui::Vec2 = vec2(76.0, 30.0);
/// Bord droit du bouton vert, en points du système (mesuré le 25/12/2026, macOS 27) : le zoom de l'interface ne l'agrandit pas.
const FIN_DU_BOUTON_VERT: f32 = 69.0;

/// Où peut commencer, sur Mac, ce qui est à droite des boutons ronds, à cette taille de l'interface.
pub(super) fn apres_les_boutons_du_mac(ctx: &egui::Context) -> f32 {
    apres_les_boutons(ctx.zoom_factor())
}

fn apres_les_boutons(zoom: f32) -> f32 {
    BOUTONS_DU_MAC.x.max(FIN_DU_BOUTON_VERT / zoom + style::E4)
}

/// Zone qui déplace la fenêtre ; double-clic : agrandir ou restaurer. Pas d'arrêt au clavier.
/// Rend vrai si on y clique.
pub(super) fn zone_de_deplacement(ui: &Ui, ctx: &egui::Context, r: Rect, nom: &str) -> bool {
    if crate::cadre::CADRE_SYSTEME {
        return false;
    }
    let rep = ui.interact(
        r,
        egui::Id::unique(("deplacer", nom)),
        Sense::CLICK | Sense::DRAG,
    );
    if rep.double_clicked() {
        let agrandie = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!agrandie));
    } else if rep.drag_started_by(egui::PointerButton::Primary) {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    rep.clicked()
}

/// Place des boutons de la fenêtre, en haut à droite (0 quand le système dessine les siens).
pub(super) const fn largeur_des_boutons() -> f32 {
    if crate::cadre::CADRE_SYSTEME || crate::cadre::MACOS {
        0.0
    } else {
        3.0 * LARGEUR_BOUTON
    }
}

/// Réduire, Agrandir ou Restaurer, Fermer, dans le coin haut droit de `zone`. Rien quand le système dessine les siens.
pub(super) fn boutons_de_fenetre(ui: &Ui, ctx: &egui::Context, zone: Rect, encre: Color32) {
    if largeur_des_boutons() > 0.0 {
        boutons_dans(ui, ctx, place_des_boutons(zone), encre);
    }
}

fn place_des_boutons(zone: Rect) -> Rect {
    Rect::from_min_size(
        pos2(zone.right() - 3.0 * LARGEUR_BOUTON, zone.top()),
        vec2(3.0 * LARGEUR_BOUTON, style::H_PRINCIPAL),
    )
}

/// Ce qui est sous les boutons de la fenêtre.
#[derive(Clone, Copy)]
pub(super) struct Dessous {
    /// 0 quand c'est le haut de la page, 1 quand la page y a défilé.
    pub(super) k: f32,
    /// Une image y est : sans elle, un voile ferait une tache sur un fond uni.
    pub(super) image: bool,
}

/// Rien en haut de cette page : sa couleur.
pub(super) const PAGE: Dessous = Dessous {
    k: 1.0,
    image: false,
};

impl Dessous {
    /// Voile noir léger sur l'image, qui s'efface quand la page arrive.
    pub(super) fn voile(&self) -> f32 {
        if self.image {
            style::VOILE_BOUTONS * (1.0 - self.k)
        } else {
            0.0
        }
    }
}

/// Ceux d'une page, sur un voile sans bord. `k` : 0 sur une image (voile noir léger, traits blancs), 1 sur la page (sa couleur : on ne
/// le voit que si quelque chose défile dessous).
pub(super) fn boutons_de_la_page(ui: &Ui, ctx: &egui::Context, page: Rect, dessous: Dessous) {
    if largeur_des_boutons() == 0.0 {
        return;
    }
    let pal = style::palette();
    let k = dessous.k;
    let sur_l_image = if dessous.image {
        style::VOILE_BOUTONS
    } else {
        0.0
    };
    let voile = style::melange(style::voile(sur_l_image), pal.fond, k);
    c::voile_de_coin(ui.painter(), place_des_boutons(page), voile, false);
    let encre = style::melange(style::BLANC, pal.texte, k);
    boutons_de_fenetre(ui, ctx, page, encre);
}

fn boutons_dans(ui: &Ui, ctx: &egui::Context, place: Rect, encre: Color32) {
    if crate::cadre::CADRE_SYSTEME || crate::cadre::MACOS {
        return;
    }
    let agrandie = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    use c::BoutonFenetre::{Agrandir, Fermer, Reduire, Restaurer};
    let milieu = if agrandie {
        (Restaurer, tr("Restaurer"))
    } else {
        (Agrandir, tr("Agrandir"))
    };
    let boutons = [(Reduire, tr("Réduire")), milieu, (Fermer, tr("Fermer"))];
    let l = place.width() / 3.0;
    let mut r = Rect::from_min_size(place.min, vec2(l, place.height()));
    for (genre, nom) in boutons {
        if c::bouton_fenetre(ui, r, genre, nom, encre).clicked() {
            ctx.send_viewport_cmd(match genre {
                Reduire => egui::ViewportCommand::Minimized(true),
                Agrandir => egui::ViewportCommand::Maximized(true),
                Restaurer => egui::ViewportCommand::Maximized(false),
                Fermer => egui::ViewportCommand::Close,
            });
        }
        r = r.translate(vec2(l, 0.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// À toutes les tailles de l'interface, rien n'est sous les boutons ronds ; à la taille d'origine et au-dessus, rien ne bouge.
    #[test]
    fn a_droite_des_boutons_du_mac() {
        for dixiemes in 8..=15 {
            let zoom = dixiemes as f32 / 10.0;
            assert!(
                apres_les_boutons(zoom) * zoom > FIN_DU_BOUTON_VERT,
                "{zoom}"
            );
        }
        assert_eq!(
            apres_les_boutons(crate::config::DEFAULT_UI_ZOOM),
            BOUTONS_DU_MAC.x
        );
        assert_eq!(apres_les_boutons(1.5), BOUTONS_DU_MAC.x);
    }
}
