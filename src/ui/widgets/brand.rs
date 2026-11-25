//! The Strata mark, drawn from the same picture as the application icon.

use egui::{Color32, Rect};

/// The Strata mark, from the same drawing as the application icon.
pub fn app_mark(painter: &egui::Painter, r: Rect, logo: &egui::TextureHandle) {
    // The icon keeps a 9 % margin; enlarge so the squircle fills `r`.
    let r = r.expand(r.width() * 0.11);
    painter.image(
        logo.id(),
        r,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}
