//! Cadre de la fenêtre : sans bordure du système, la barre du haut est dessinée par l'interface (`interface/titre.rs`).
use eframe::egui::{self, Pos2, Rect};

/// macOS garde toujours son cadre natif : repasser `Decorations(true)` après `Decorations(false)` y perd le contenu pleine
/// hauteur (winit refait le style de la fenêtre sans lui).
pub const MACOS: bool = cfg!(target_os = "macos");

/// `true` : barre de titre et bordure du système. `false` : fenêtre sans bordure, avec nos boutons.
pub const CADRE_SYSTEME: bool = false;

/// Cadre de la fenêtre principale. Sans cadre système : ni bordure ni barre sous Windows et Linux ; sur macOS, barre de
/// titre transparente et sans titre, contenu sur toute la hauteur (sous les boutons ronds).
pub fn fenetre(vb: egui::ViewportBuilder) -> egui::ViewportBuilder {
    if CADRE_SYSTEME {
        vb.with_decorations(true)
    } else if MACOS {
        vb.with_decorations(true)
            .with_fullsize_content_view(true)
            .with_title_shown(false)
            .with_titlebar_shown(false)
    } else {
        vb.with_decorations(false)
    }
}

/// Largeur du bord qui redimensionne la fenêtre.
const BORD: f32 = 5.0;

/// Direction de redimensionnement selon la position du pointeur près des bords.
pub fn resize_zone(
    rect: Rect,
    p: Pos2,
    edge: f32,
) -> Option<(egui::ResizeDirection, egui::CursorIcon)> {
    use egui::{CursorIcon, ResizeDirection};
    let (l, r) = (p.x - rect.left() < edge, rect.right() - p.x < edge);
    let (tp, b) = (p.y - rect.top() < edge, rect.bottom() - p.y < edge);
    match (l, r, tp, b) {
        (true, _, true, _) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNwSe)),
        (_, true, true, _) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNeSw)),
        (true, _, _, true) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeNeSw)),
        (_, true, _, true) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeNwSe)),
        (true, ..) => Some((ResizeDirection::West, CursorIcon::ResizeHorizontal)),
        (_, true, ..) => Some((ResizeDirection::East, CursorIcon::ResizeHorizontal)),
        (_, _, true, _) => Some((ResizeDirection::North, CursorIcon::ResizeVertical)),
        (_, _, _, true) => Some((ResizeDirection::South, CursorIcon::ResizeVertical)),
        _ => None,
    }
}

/// Fenêtre sans bordure : redimensionnement à la souris par ses bords (sauf agrandie). Rien avec un cadre système.
pub fn redimensionner_aux_bords(ctx: &egui::Context) {
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if maximized || CADRE_SYSTEME || MACOS {
        return;
    }
    let fenetre = ctx.content_rect();
    // Le bord est une bande posée au-dessus de tout : sans elle, l'appui atteignait aussi ce qui touche le bord (la barre
    // de défilement, qui faisait descendre la page pendant tout le redimensionnement).
    let dedans = fenetre.shrink(BORD);
    for (i, bande) in [
        Rect::everything_left_of(dedans.left()),
        Rect::everything_right_of(dedans.right()),
        Rect::everything_above(dedans.top()),
        Rect::everything_below(dedans.bottom()),
    ]
    .into_iter()
    .enumerate()
    {
        let bande = bande.intersect(fenetre);
        egui::Area::new(egui::Id::unique(("bord", i)))
            .order(egui::Order::Foreground)
            .fixed_pos(bande.min)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.allocate_exact_size(bande.size(), egui::Sense::DRAG)
            });
    }
    if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
        if let Some((dir, icon)) = resize_zone(fenetre, pos, BORD) {
            ctx.set_cursor_icon(icon);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
            }
        }
    }
}

/// Fenêtre agrandie : Windows la fait déborder de l'écran de l'épaisseur de son cadre (environ 8 px de chaque côté).
/// Sans bordure Windows, ce débordement couperait le contenu : on le compense par une marge égale.
pub fn maximized_inset(ctx: &egui::Context) -> f32 {
    ctx.input(|i| {
        let vp = i.viewport();
        match (vp.maximized, vp.outer_rect, vp.monitor_size) {
            (Some(true), Some(outer), Some(monitor)) => {
                ((outer.width() - monitor.x) / 2.0).clamp(0.0, 16.0)
            }
            _ => 0.0,
        }
    })
}

// Sur Mac, c'est le système qui redimensionne : `redimensionner_aux_bords` n'y fait rien.
#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    /// Une page plus haute que la fenêtre, avec les bords de la fenêtre, comme tous les écrans. Rend le défilement.
    fn image(ctx: &egui::Context, taille: egui::Vec2, events: Vec<egui::Event>) -> f32 {
        let entree = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, taille)),
            events,
            ..Default::default()
        };
        let mut y = 0.0;
        let mut sortie = ctx.run_ui(entree, |ui| {
            let s = egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| ui.allocate_space(vec2(100.0, 5000.0)));
            y = s.state.clamped_offset().y;
            redimensionner_aux_bords(ui.ctx());
        });
        sortie.textures_delta.clear();
        y
    }

    /// Tirer un bord de la fenêtre ne fait jamais défiler la page, même là où la barre de défilement touche ce bord.
    #[test]
    fn redimensionner_ne_fait_pas_defiler() {
        for depart in [
            pos2(798.0, 300.0),
            pos2(400.0, 598.0),
            pos2(798.0, 598.0),
            pos2(1.0, 300.0),
        ] {
            let ctx = egui::Context::default();
            ctx.all_styles_mut(|s| s.spacing.scroll = egui::style::ScrollStyle::floating());
            let mut taille = vec2(800.0, 600.0);
            for _ in 0..3 {
                image(&ctx, taille, vec![egui::Event::PointerMoved(depart)]);
            }
            let appui = egui::Event::PointerButton {
                pos: depart,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            };
            image(&ctx, taille, vec![appui]);
            for i in 1..20 {
                taille += vec2(5.0, 5.0);
                let p = depart + vec2(5.0, 5.0) * i as f32;
                let y = image(&ctx, taille, vec![egui::Event::PointerMoved(p)]);
                assert_eq!(y, 0.0, "bord {depart:?}, image {i}");
            }
        }
    }
}
