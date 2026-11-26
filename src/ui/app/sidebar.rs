//! Sidebar: brand, navigation, places, theme and about.

use std::path::{Path, PathBuf};

use egui::{Align, Align2, Color32, CornerRadius, Layout, Rect, Sense, ThemePreference, Ui, vec2};

use super::{Phase, ReliefApp, TITLEBAR_INSET, View};
use crate::places::Place;
use crate::ui::fonts::{Weight, font, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::palette;
use crate::ui::widgets::{self, icon_button, list_row};
use crate::update::Release;

const NAV_HEIGHT: f32 = 34.0;
const PLACE_HEIGHT: f32 = 30.0;
/// Theme choices of the segmented control, in display order.
const THEMES: [(ThemePreference, &str, &str); 3] = [
    (ThemePreference::System, ph::DESKTOP, "Suivre le système"),
    (ThemePreference::Light, ph::SUN, "Clair"),
    (ThemePreference::Dark, ph::MOON, "Sombre"),
];

/// Badge of the Suggestions item: "…" while analysing, the count otherwise.
pub(crate) fn suggestion_badge(analyzing: bool, count: usize) -> String {
    match (analyzing, count) {
        (true, _) => "…".into(),
        (false, 0) => String::new(),
        (false, n) => n.to_string(),
    }
}

/// One navigation entry, as drawn.
struct NavItem {
    view: View,
    badge: String,
    enabled: bool,
    active: bool,
    collapsed: bool,
}

impl ReliefApp {
    pub(super) fn sidebar(&mut self, ui: &mut Ui, collapsed: bool) {
        ui.add_space(TITLEBAR_INSET + 14.0);
        brand(ui, &self.logo_small, collapsed);
        ui.add_space(18.0);
        self.navigation(ui, collapsed);
        ui.add_space(20.0);
        let current = self.tree.as_ref().map(|t| t.root_path.clone());
        if let Some(path) = places(ui, &self.places, current.as_deref(), collapsed) {
            self.start_scan(path);
        }
        self.footer(ui, collapsed);
    }

    /// Is `view` the one shown? (Cleanup and Apps show even without a scan.)
    fn nav_active(&self, view: View) -> bool {
        self.view == view
            && (!view.needs_tree() || !matches!(self.phase, Phase::Scanning { .. } | Phase::Home))
    }

    fn navigation(&mut self, ui: &mut Ui, collapsed: bool) {
        let p = palette(ui.ctx());
        let count = self
            .suggestions
            .iter()
            .filter(|s| !s.items.is_empty())
            .count();
        // Selection pill, painted under the items and slid between them.
        let pill_slot = ui.painter().add(egui::Shape::Noop);
        let top = ui.cursor().top();
        let mut active_rect = None;
        let mut go = None;
        for view in View::ALL {
            let item = NavItem {
                view,
                badge: if view == View::Suggestions {
                    suggestion_badge(self.analyzing, count)
                } else {
                    String::new()
                },
                enabled: !view.needs_tree() || self.tree.is_some(),
                active: self.nav_active(view),
                collapsed,
            };
            let (rect, clicked) = nav_item(ui, &item);
            if item.active {
                active_rect = Some(rect);
            }
            if clicked {
                go = Some(view);
            }
            ui.add_space(-4.0);
        }
        if let Some(r) = active_rect {
            let y =
                ui.ctx()
                    .animate_value_with_time(egui::Id::unique("nav-pill"), r.top() - top, 0.2);
            let pill = Rect::from_min_size(egui::pos2(r.left(), top + y), r.size());
            let shape = egui::Shape::rect_filled(pill, CornerRadius::same(8), p.accent_soft);
            ui.painter().set(pill_slot, shape);
        }
        if let Some(view) = go {
            self.set_view(view);
        }
    }

    /// Theme switch, About, and the new version when there is one.
    fn footer(&mut self, ui: &mut Ui, collapsed: bool) {
        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            ui.add_space(14.0);
            if collapsed {
                if icon_button(ui, ph::INFO, "À propos de Relief").clicked() {
                    self.show_about = true;
                }
                if let Some(release) = &self.update {
                    let tip = update_label(release);
                    if icon_button(ui, ph::ARROW_CIRCLE_UP, &tip).clicked() {
                        open_release(release);
                    }
                }
                return;
            }
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                let current = THEMES
                    .iter()
                    .position(|(t, ..)| *t == self.theme_pref)
                    .unwrap_or(0);
                let options: Vec<(&str, &str)> =
                    THEMES.iter().map(|(_, g, tip)| (*g, *tip)).collect();
                if let Some(i) = widgets::segmented(ui, &options, current) {
                    self.theme_pref = THEMES[i].0;
                    ui.ctx().set_theme(self.theme_pref);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, ph::INFO, "À propos de Relief").clicked() {
                        self.show_about = true;
                    }
                });
            });
            if let Some(b) = &self.batch {
                ui.add_space(6.0);
                if batch_row(ui, b, collapsed).clicked() {
                    self.set_view(super::View::Suggestions);
                }
            }
            if let Some(release) = &self.update {
                ui.add_space(6.0);
                if update_row(ui, release).clicked() {
                    open_release(release);
                }
            }
        });
    }
}

/// Label of the new-version entry.
pub(crate) fn update_label(release: &Release) -> String {
    format!("Relief {} disponible", release.version)
}

/// Opens the release page in the browser.
pub(super) fn open_release(release: &Release) {
    if let Err(e) = open::that(release.url()) {
        eprintln!("page de la version impossible à ouvrir : {e}");
    }
}

/// Discreet entry above the theme switch: the new version, a click away.
fn update_row(ui: &mut Ui, release: &Release) -> egui::Response {
    let p = palette(ui.ctx());
    let label = update_label(release);
    let (rect, resp) = list_row(ui, PLACE_HEIGHT, false);
    let resp = resp.on_hover_text("Ouvrir la page de téléchargement");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    let painter = ui.painter();
    painter.text(
        rect.left_center() + vec2(10.0, 0.0),
        Align2::LEFT_CENTER,
        ph::ARROW_CIRCLE_UP,
        font(16.0, Weight::Regular),
        p.accent,
    );
    painter.text(
        rect.left_center() + vec2(34.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        font(13.0, Weight::Medium),
        p.accent,
    );
    resp
}

/// The running video batch, a click away from its banner.
fn batch_row(ui: &mut Ui, b: &super::videos::Batch, collapsed: bool) -> egui::Response {
    let p = palette(ui.ctx());
    let label = format!(
        "Vidéos {}/{} · {:.0} %",
        b.index + 1,
        b.total,
        b.fraction * 100.0
    );
    let (rect, resp) = list_row(ui, PLACE_HEIGHT, false);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    let painter = ui.painter();
    painter.text(
        rect.left_center() + vec2(10.0, 0.0),
        Align2::LEFT_CENTER,
        ph::FILM_STRIP,
        font(16.0, Weight::Regular),
        p.accent,
    );
    if !collapsed {
        painter.text(
            rect.left_center() + vec2(34.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            font(13.0, Weight::Medium),
            p.text,
        );
    }
    resp.on_hover_text("Voir l'optimisation des vidéos")
}

fn brand(ui: &mut Ui, logo: &egui::TextureHandle, collapsed: bool) {
    let p = palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.add_space(if collapsed { 9.0 } else { 6.0 });
        let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
        widgets::app_mark(ui.painter(), r, logo);
        if !collapsed {
            ui.add_space(2.0);
            ui.label(text("Relief", 16.0, Weight::Bold).color(p.text));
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
        .animate_bool_responsive(resp.id, resp.hovered() && item.enabled && !item.active);
    if hover > 0.0 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(8),
            p.surface_hover.gamma_multiply(hover),
        );
    }
    let color = match (item.enabled, item.active) {
        (false, _) => p.faint,
        (true, true) => p.accent,
        (true, false) => p.text,
    };
    let icon_x = if item.collapsed {
        rect.center().x
    } else {
        rect.left() + 18.0
    };
    let label = item.view.label();
    ui.painter().text(
        egui::pos2(icon_x, rect.center().y),
        Align2::CENTER_CENTER,
        item.view.icon(),
        font(17.0, Weight::Regular),
        color,
    );
    if !item.collapsed {
        let weight = if item.active {
            Weight::Semibold
        } else {
            Weight::Medium
        };
        ui.painter().text(
            rect.left_center() + vec2(36.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            font(13.5, weight),
            color,
        );
    }
    if !item.badge.is_empty() {
        badge(ui, rect, &item.badge, item.collapsed);
    }
    let tip = if item.enabled {
        format!(
            "{label}  {}",
            crate::ui::cmd_key(&item.view.shortcut().to_string())
        )
    } else {
        "Disponible une fois l'analyse terminée".to_owned()
    };
    let resp = resp.on_hover_text(tip);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Tab, item.enabled, label));
    (rect, resp.clicked() && item.enabled)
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

/// Quick locations. Returns the one clicked.
fn places(
    ui: &mut Ui,
    places: &[Place],
    current: Option<&Path>,
    collapsed: bool,
) -> Option<PathBuf> {
    let p = palette(ui.ctx());
    if !collapsed {
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.label(text("EMPLACEMENTS", 10.5, Weight::Semibold).color(p.faint));
        });
    }
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .id_salt("places")
        .max_height((ui.available_height() - 70.0).max(60.0))
        .show(ui, |ui| {
            for place in places {
                if place_row(ui, place, current == Some(place.path.as_path()), collapsed) {
                    clicked = Some(place.path.clone());
                }
            }
        });
    clicked
}

fn place_row(ui: &mut Ui, place: &Place, current: bool, collapsed: bool) -> bool {
    let p = palette(ui.ctx());
    let (rect, resp) = list_row(ui, PLACE_HEIGHT, false);
    let icon_x = if collapsed {
        rect.center().x
    } else {
        rect.left() + 18.0
    };
    let icon_color = if current { p.accent } else { p.muted };
    ui.painter().text(
        egui::pos2(icon_x, rect.center().y),
        Align2::CENTER_CENTER,
        icons::place(place.kind),
        font(16.0, Weight::Regular),
        icon_color,
    );
    if !collapsed {
        let (weight, color) = if current {
            (Weight::Medium, p.accent)
        } else {
            (Weight::Regular, p.text)
        };
        ui.painter_at(rect.shrink2(vec2(4.0, 0.0))).text(
            rect.left_center() + vec2(36.0, 0.0),
            Align2::LEFT_CENTER,
            &place.label,
            font(13.0, weight),
            color,
        );
    }
    let network = if place.network {
        "\nVolume réseau : l'analyse peut être plus lente"
    } else {
        ""
    };
    let resp = resp.on_hover_text(format!("{}{network}", place.path.display()));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, &place.label));
    resp.clicked()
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
