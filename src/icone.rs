//! Icône de l'application (fenêtre, barre des tâches, lanceur Linux).
use eframe::egui;

pub const ICON_PNG: &[u8] = include_bytes!("../assets/logo/app-icon-256.png");

/// Icône de la fenêtre et de la barre des tâches.
pub fn window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}
