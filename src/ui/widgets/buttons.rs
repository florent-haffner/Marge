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
            .corner_radius(CornerRadius::same(255))
            .min_size(vec2(0.0, 34.0)),
    )
}

pub fn danger_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    let p = palette(ui.ctx());
    ui.add_enabled(
        enabled,
        egui::Button::new(text(label, 13.5, Weight::Semibold).color(Color32::WHITE))
            .fill(if enabled { p.danger } else { p.faint })
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(255))
            .min_size(vec2(0.0, 34.0)),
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
            .corner_radius(CornerRadius::same(255))
            .min_size(vec2(0.0, 34.0)),
    )
}

/// On/off switch named `label` for accessibility. Returns the response, `clicked` when it flipped `on`.
pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let p = palette(ui.ctx());
    let size = vec2(38.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let track = p.border.lerp_to_gamma(p.accent, t);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(255), track);
    let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), 8.0, Color32::WHITE);
    let state = *on;
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, state, label));
    resp
}

/// Tabs as a glass pill: icon and label per tab, an optional badge, and a
/// sliding selection. Returns the index clicked, if any.
pub fn tabs(ui: &mut Ui, tabs: &[(&str, &str, String)], selected: usize) -> Option<usize> {
    let p = palette(ui.ctx());
    let pad = 14.0;
    let h = 32.0;
    let widths: Vec<f32> = tabs
        .iter()
        .map(|(g, l, b)| {
            let label = ui
                .painter()
                .layout_no_wrap(format!("{g}  {l}"), font(13.0, Weight::Medium), p.text)
                .size()
                .x;
            label + 2.0 * pad + if b.is_empty() { 0.0 } else { 24.0 }
        })
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 8.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, h + 8.0), Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(255),
        p.glass,
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );
    let lefts: Vec<f32> = widths
        .iter()
        .scan(rect.left() + 4.0, |x, w| {
            let l = *x;
            *x += w;
            Some(l)
        })
        .collect();
    let id = ui.scope_id().with("tabs");
    let x = ui.ctx().animate_value_with_time(
        id.with("x"),
        lefts.get(selected).copied().unwrap_or(0.0),
        0.2,
    );
    let w = ui.ctx().animate_value_with_time(
        id.with("w"),
        widths.get(selected).copied().unwrap_or(0.0),
        0.2,
    );
    let pill = Rect::from_min_size(egui::pos2(x, rect.top() + 4.0), vec2(w, h));
    ui.painter()
        .rect_filled(pill, CornerRadius::same(255), p.accent_soft);
    let mut clicked = None;
    for (i, ((glyph, label, badge), (left, width))) in
        tabs.iter().zip(lefts.iter().zip(&widths)).enumerate()
    {
        let r = Rect::from_min_size(egui::pos2(*left, rect.top() + 4.0), vec2(*width, h));
        let resp = ui.interact(r, id.with(i), Sense::click());
        let active = i == selected;
        let color = if active {
            p.accent
        } else if resp.hovered() {
            p.text
        } else {
            p.muted
        };
        let weight = if active {
            Weight::Semibold
        } else {
            Weight::Medium
        };
        ui.painter().text(
            r.left_center() + vec2(pad, 0.0),
            Align2::LEFT_CENTER,
            format!("{glyph}  {label}"),
            font(13.0, weight),
            color,
        );
        if !badge.is_empty() {
            let c = r.right_center() - vec2(pad + 8.0, 0.0);
            ui.painter().rect_filled(
                Rect::from_center_size(c, vec2(20.0, 16.0)),
                CornerRadius::same(8),
                p.accent,
            );
            ui.painter().text(
                c,
                Align2::CENTER_CENTER,
                badge,
                font(10.5, Weight::Semibold),
                Color32::WHITE,
            );
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Tab, true, *label));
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
