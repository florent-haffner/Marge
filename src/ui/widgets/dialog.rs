//! Modal dialogs: a shared header and a confirm / cancel dialog.

use egui::{Align, Color32, Layout, Ui};

use super::{caption, danger_button, icon_badge, secondary_button};
use crate::ui::fonts::{Weight, text};

/// What the user did with a confirmation dialog this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Pending,
    Confirm,
    Cancel,
}

/// Header of a dialog: tinted icon, title and subtitle.
pub fn dialog_header(ui: &mut Ui, glyph: &str, color: Color32, title: &str, sub: &str) {
    ui.horizontal(|ui| {
        icon_badge(ui, glyph, color, 38.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(text(title, 17.0, Weight::Semibold));
            caption(ui, sub);
        });
    });
}

/// Description of a destructive confirmation dialog.
pub struct Confirm<'a> {
    pub id: &'a str,
    pub width: f32,
    pub glyph: &'a str,
    pub color: Color32,
    pub title: String,
    pub subtitle: String,
    /// Label of the (red) confirmation button.
    pub action: &'a str,
    /// The confirmation button is greyed out until this holds (e.g. "I
    /// checked the list" ticked in the body).
    pub enabled: bool,
}

/// Show a modal with a header, `body`, and Cancel / `action` buttons.
/// Escape or a click outside cancels.
pub fn confirm(ctx: &egui::Context, spec: &Confirm<'_>, body: impl FnOnce(&mut Ui)) -> Choice {
    let mut choice = Choice::Pending;
    let resp = egui::Modal::new(egui::Id::unique(spec.id)).show(ctx, |ui| {
        ui.set_width(spec.width);
        dialog_header(ui, spec.glyph, spec.color, &spec.title, &spec.subtitle);
        ui.add_space(10.0);
        body(ui);
        ui.add_space(14.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if danger_button(ui, spec.action, spec.enabled).clicked() && spec.enabled {
                choice = Choice::Confirm;
            }
            if secondary_button(ui, "", "Annuler").clicked() {
                choice = Choice::Cancel;
            }
        });
    });
    if choice == Choice::Pending && resp.should_close() {
        choice = Choice::Cancel;
    }
    choice
}
