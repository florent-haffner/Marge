//! Buttons, segmented control, chips, badges and list rows.

use egui::{
    Align2, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

use crate::ui::fonts::{Weight, font, text};
use crate::ui::theme::palette;

// Buttons

/// Frameless icon button with a hover background.
pub fn icon_button(ui: &mut Ui, glyph: &str, tooltip: &str) -> Response {
    let p = palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let t = ui.ctx().animate_bool_responsive(resp.id, resp.hovered());
    if t > 0.0 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(8),
            p.surface_hover.gamma_multiply(t),
        );
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        font(17.0, Weight::Regular),
        if resp.hovered() { p.text } else { p.muted },
    );
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    }
}

pub fn primary_button(ui: &mut Ui, label: &str) -> Response {
    let p = palette(ui.ctx());
    ui.add(
        egui::Button::new(text(label, 13.5, Weight::Semibold).color(Color32::WHITE))
            .fill(p.accent)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8))
            .min_size(vec2(0.0, 32.0)),
    )
}

pub fn danger_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    let p = palette(ui.ctx());
    ui.add_enabled(
        enabled,
        egui::Button::new(text(label, 13.5, Weight::Semibold).color(Color32::WHITE))
            .fill(if enabled { p.danger } else { p.faint })
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8))
            .min_size(vec2(0.0, 32.0)),
    )
}

pub fn secondary_button(ui: &mut Ui, glyph: &str, label: &str) -> Response {
    let label = if glyph.is_empty() {
        label.to_owned()
    } else {
        format!("{glyph}  {label}")
    };
    ui.add(
        egui::Button::new(text(label, 13.5, Weight::Medium))
            .corner_radius(CornerRadius::same(8))
            .min_size(vec2(0.0, 32.0)),
    )
}

/// Segmented control. Returns the index clicked, if any.
pub fn segmented(ui: &mut Ui, options: &[(&str, &str)], selected: usize) -> Option<usize> {
    let p = palette(ui.ctx());
    let item = vec2(34.0, 26.0);
    let size = vec2(item.x * options.len() as f32 + 6.0, item.y + 6.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), p.border.gamma_multiply(0.6));
    // Animated selection pill.
    let x = ui
        .ctx()
        .animate_value_with_time(ui.scope_id().with("seg"), selected as f32, 0.18);
    let pill = Rect::from_min_size(rect.min + vec2(3.0 + x * item.x, 3.0), item);
    ui.painter().rect(
        pill,
        CornerRadius::same(7),
        p.surface,
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );
    let mut clicked = None;
    for (i, (glyph, tip)) in options.iter().enumerate() {
        let r = Rect::from_min_size(rect.min + vec2(3.0 + i as f32 * item.x, 3.0), item);
        let resp = ui
            .interact(r, ui.scope_id().with(("seg", i)), Sense::click())
            .on_hover_text(*tip);
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            *glyph,
            font(15.0, Weight::Regular),
            if i == selected { p.text } else { p.muted },
        );
        if resp.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

pub fn chip(ui: &mut Ui, label: &str, color: Color32) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(11.0, Weight::Semibold), color);
    let size = galley.size() + vec2(14.0, 6.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(255), color.gamma_multiply(0.14));
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, label));
    resp
}

/// A tinted icon badge followed by a title and a muted subtitle: the head of
/// cards, rows and dialogs. Call it inside a horizontal layout, before any
/// right-aligned buttons.
pub fn badge_heading(
    ui: &mut Ui,
    glyph: &str,
    color: Color32,
    side: f32,
    title: egui::RichText,
    sub: impl Into<String>,
) {
    icon_badge(ui, glyph, color, side);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.label(title);
        super::caption(ui, sub);
    });
}

/// Rounded square with a tinted background and an icon.
pub fn icon_badge(ui: &mut Ui, glyph: &str, color: Color32, side: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    ui.painter().rect_filled(
        r,
        CornerRadius::same((side * 0.28) as u8),
        color.gamma_multiply(0.14),
    );
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        glyph,
        font(side * 0.5, Weight::Regular),
        color,
    );
}

/// Clickable full-width row with a selection or (animated) hover background.
pub fn list_row(ui: &mut Ui, height: f32, selected: bool) -> (Rect, Response) {
    let p = palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_responsive(resp.id, resp.hovered() && !selected);
    if selected {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), p.accent_soft);
    } else if hover > 0.0 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(8),
            p.surface_hover.gamma_multiply(hover),
        );
    }
    (rect, resp)
}

/// Content of a [`value_row`].
pub struct ValueRow<'a> {
    /// Small colored square at the start of the row.
    pub swatch: Option<Color32>,
    pub glyph: &'a str,
    pub glyph_color: Color32,
    pub label: &'a str,
    pub value: String,
    pub value_color: Color32,
    pub value_weight: Weight,
}

/// Clickable row: optional swatch, icon, label on the left, value on the right.
pub fn value_row(ui: &mut Ui, height: f32, row: &ValueRow<'_>) -> Response {
    let p = palette(ui.ctx());
    let (rect, resp) = list_row(ui, height, false);
    let painter = ui.painter_at(rect);
    let mut x = rect.left() + 8.0;
    let y = rect.center().y;
    if let Some(color) = row.swatch {
        painter.rect_filled(
            Rect::from_center_size(pos2(x, y), vec2(8.0, 8.0)),
            CornerRadius::same(2),
            color,
        );
        x += 12.0;
    }
    painter.text(
        pos2(x, y),
        Align2::LEFT_CENTER,
        row.glyph,
        font(14.0, Weight::Regular),
        row.glyph_color,
    );
    painter.text(
        pos2(x + 20.0, y),
        Align2::LEFT_CENTER,
        row.label,
        font(13.0, Weight::Regular),
        p.text,
    );
    painter.text(
        rect.right_center() - vec2(6.0, 0.0),
        Align2::RIGHT_CENTER,
        &row.value,
        font(12.5, row.value_weight),
        row.value_color,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, row.label));
    resp
}
