//! Sidebar: brand, the four sections, and what runs in the background.

use crate::i18n::{tr, trf};
use egui::{Align, Align2, Color32, CornerRadius, Layout, Rect, Sense, Ui, vec2};

use super::{ReliefApp, Section, TITLEBAR_INSET};
use crate::ui::fonts::{Weight, font, icon as ph, text};
use crate::ui::theme::palette;
use crate::ui::widgets::{self, list_row};
use crate::update::Release;

const NAV_HEIGHT: f32 = 38.0;
const ROW_HEIGHT: f32 = 32.0;

/// Badge of the Suggestions tab: "…" while analysing, the count otherwise.
pub(crate) fn suggestion_badge(analyzing: bool, count: usize) -> String {
    match (analyzing, count) {
        (true, _) => "…".into(),
        (false, 0) => String::new(),
        (false, n) => n.to_string(),
    }
}

/// One navigation entry, as drawn.
struct NavItem {
    section: Section,
    badge: String,
    active: bool,
    collapsed: bool,
}

impl ReliefApp {
    pub(super) fn sidebar(&mut self, ui: &mut Ui, collapsed: bool) {
        ui.add_space(TITLEBAR_INSET + 16.0);
        let logo = self.logo(ui.ctx(), true).clone();
        brand(ui, &logo, collapsed);
        ui.add_space(26.0);
        let pill_slot = ui.painter().add(egui::Shape::Noop);
        let top = ui.cursor().top();
        let mut active_rect = None;
        let mut go = None;
        for section in [Section::Overview, Section::Analysis, Section::Apps] {
            if let Some((rect, clicked)) = self.nav_entry(ui, section, collapsed) {
                if self.view.section() == section {
                    active_rect = Some(rect);
                }
                if clicked {
                    go = Some(section);
                }
            }
            ui.add_space(-2.0);
        }
        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            ui.add_space(16.0);
            if let Some((rect, clicked)) = self.nav_entry(ui, Section::Settings, collapsed) {
                if self.view.section() == Section::Settings {
                    active_rect = Some(rect);
                }
                if clicked {
                    go = Some(Section::Settings);
                }
            }
            ui.add_space(6.0);
            if let Some(release) = &self.update
                && update_row(ui, release, collapsed).clicked()
            {
                self.set_view(super::View::Settings);
            }
            if let Some(b) = &self.batch
                && batch_row(ui, b, collapsed).clicked()
            {
                self.set_view(super::View::Overview);
            }
        });
        if let Some(r) = active_rect {
            let y =
                ui.ctx()
                    .animate_value_with_time(egui::Id::unique("nav-pill"), r.top() - top, 0.22);
            let pill = Rect::from_min_size(egui::pos2(r.left(), top + y), r.size());
            let p = palette(ui.ctx());
            let shape = egui::Shape::rect_filled(pill, CornerRadius::same(12), p.accent_soft);
            ui.painter().set(pill_slot, shape);
        }
        if let Some(section) = go {
            self.open_section(section);
        }
    }

    /// Draws one section entry. Returns its rect and whether it was clicked.
    fn nav_entry(&self, ui: &mut Ui, section: Section, collapsed: bool) -> Option<(Rect, bool)> {
        let count = self
            .suggestions
            .iter()
            .filter(|s| !s.items.is_empty())
            .count();
        let item = NavItem {
            section,
            badge: if section == Section::Analysis && self.tree.is_some() {
                suggestion_badge(self.analyzing, count)
            } else {
                String::new()
            },
            active: self.view.section() == section,
            collapsed,
        };
        Some(nav_item(ui, &item))
    }
}

/// Label of the new-version entry.
pub(crate) fn update_label(release: &Release) -> String {
    trf("Relief {} disponible", &[&release.version])
}

/// Opens the release page in the browser.
pub(crate) fn open_release(release: &Release) {
    if let Err(e) = open::that(release.url()) {
        eprintln!("page de la version impossible à ouvrir : {e}");
    }
}

/// Discreet entry at the bottom: the new version, a click away.
fn update_row(ui: &mut Ui, release: &Release, collapsed: bool) -> egui::Response {
    let p = palette(ui.ctx());
    status_row(
        ui,
        ph::ARROW_CIRCLE_UP,
        &update_label(release),
        p.accent,
        collapsed,
    )
    .on_hover_text(update_label(release))
}

/// The running video batch, with the time left once known.
fn batch_row(ui: &mut Ui, b: &super::videos::Batch, collapsed: bool) -> egui::Response {
    let p = palette(ui.ctx());
    let label = match b.eta() {
        Some(s) => trf(
            "Vidéos {}/{} · {}",
            &[&(b.index + 1), &b.total, &super::meter::duration(s)],
        ),
        None => trf(
            "Vidéos {}/{} · {} %",
            &[
                &(b.index + 1),
                &b.total,
                &format!("{:.0}", b.overall() * 100.0),
            ],
        ),
    };
    let resp = status_row(ui, ph::FILM_STRIP, &label, p.text, collapsed);
    // A thin progress line under the row.
    let r = resp.rect;
    let line = Rect::from_min_size(
        egui::pos2(r.left() + 10.0, r.bottom() - 3.0),
        vec2((r.width() - 20.0) * b.overall().clamp(0.0, 1.0), 2.0),
    );
    ui.painter()
        .rect_filled(line, CornerRadius::same(1), p.accent);
    resp.on_hover_text(label)
}

/// A clickable row at the bottom of the sidebar: an accent icon and a label
/// (hidden when the sidebar is collapsed).
fn status_row(
    ui: &mut Ui,
    icon: &str,
    label: &str,
    label_color: egui::Color32,
    collapsed: bool,
) -> egui::Response {
    let p = palette(ui.ctx());
    let (rect, resp) = list_row(ui, ROW_HEIGHT, false);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let painter = ui.painter();
    painter.text(
        rect.left_center() + vec2(10.0, 0.0),
        Align2::LEFT_CENTER,
        icon,
        font(16.0, Weight::Regular),
        p.accent,
    );
    if !collapsed {
        painter.text(
            rect.left_center() + vec2(34.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            font(13.0, Weight::Medium),
            label_color,
        );
    }
    resp
}

fn brand(ui: &mut Ui, logo: &egui::TextureHandle, collapsed: bool) {
    let p = palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.add_space(if collapsed { 9.0 } else { 6.0 });
        let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
        widgets::app_mark(ui.painter(), r, logo);
        if !collapsed {
            ui.add_space(2.0);
            ui.label(text(tr("Relief"), 16.0, Weight::Bold).color(p.text));
        }
    });
}

/// Draw a navigation entry. Returns its rect and whether it was clicked.
fn nav_item(ui: &mut Ui, item: &NavItem) -> (Rect, bool) {
    let p = palette(ui.ctx());
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), NAV_HEIGHT), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_responsive(resp.id, resp.hovered() && !item.active);
    if hover > 0.0 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(12),
            p.surface_hover.gamma_multiply(hover * 0.8),
        );
    }
    let color = if item.active { p.accent } else { p.muted };
    let icon_x = if item.collapsed {
        rect.center().x
    } else {
        rect.left() + 20.0
    };
    let label = item.section.label();
    ui.painter().text(
        egui::pos2(icon_x, rect.center().y),
        Align2::CENTER_CENTER,
        item.section.icon(),
        font(18.0, Weight::Regular),
        color,
    );
    if !item.collapsed {
        let (weight, text_color) = if item.active {
            (Weight::Semibold, p.text)
        } else {
            (Weight::Medium, p.muted)
        };
        ui.painter().text(
            rect.left_center() + vec2(40.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            font(13.5, weight),
            text_color,
        );
    }
    if !item.badge.is_empty() {
        badge(ui, rect, &item.badge, item.collapsed);
    }
    let tip = format!(
        "{label}  {}",
        crate::ui::cmd_key(&item.section.shortcut().to_string())
    );
    let resp = resp.on_hover_text(tip);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Tab, true, label));
    (rect, resp.clicked())
}

fn badge(ui: &mut Ui, rect: Rect, label: &str, collapsed: bool) {
    let p = palette(ui.ctx());
    let (center, width) = if collapsed {
        (rect.center() + vec2(11.0, -9.0), 16.0)
    } else {
        (rect.right_center() - vec2(20.0, 0.0), 24.0)
    };
    ui.painter().rect_filled(
        Rect::from_center_size(center, vec2(width, 16.0)),
        CornerRadius::same(8),
        p.accent,
    );
    ui.painter().text(
        center,
        Align2::CENTER_CENTER,
        label,
        font(10.5, Weight::Semibold),
        Color32::WHITE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestion_badge_reflects_progress() {
        assert_eq!(suggestion_badge(true, 3), "…");
        assert_eq!(suggestion_badge(false, 0), "");
        assert_eq!(suggestion_badge(false, 8), "8");
    }
}
