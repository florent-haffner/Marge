//! Top bar: sidebar toggle, location picker, breadcrumb, rescan.

use crate::i18n::{tr, trf};
use std::path::{Path, PathBuf};
use std::time::Duration;

use egui::{Align, Align2, CornerRadius, Layout, Response, Sense, Stroke, Ui, vec2};

use super::{MargeApp, Phase, View};
use crate::format;
use crate::model::{NodeId, Tree};
use crate::places::Place;
use crate::ui::fonts::{Weight, font, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::palette;
use crate::ui::widgets::{self, caption, icon_button};

/// Breadcrumb entries shown before collapsing the start into "…".
const MAX_CRUMBS: usize = 3;

/// What the location picker asked for.
enum Pick {
    Scan(PathBuf),
    Browse,
}

/// Title and subtitle of the location picker.
pub(crate) fn picker_labels(scanning: Option<&Path>, tree: Option<&Tree>) -> (String, String) {
    match (scanning, tree) {
        (Some(target), _) => (
            crate::system::fs::folder_name(target),
            tr("Analyse en cours…").to_owned(),
        ),
        (None, Some(t)) => (
            crate::system::fs::folder_name(&t.root_path),
            trf(
                "{} · {} fichiers",
                &[&format::size(t.root().size), &format::count(t.root().files)],
            ),
        ),
        (None, None) => (tr("Choisir un dossier").to_owned(), String::new()),
    }
}

/// Breadcrumb of a focus chain (root first): the root is left out, and long
/// chains keep their last entries behind an ellipsis.
pub(crate) fn crumbs(chain: &[NodeId]) -> (bool, &[NodeId]) {
    let below_root = chain.get(1..).unwrap_or_default();
    if below_root.len() > MAX_CRUMBS {
        (true, &below_root[below_root.len() - MAX_CRUMBS..])
    } else {
        (false, below_root)
    }
}

impl MargeApp {
    pub(super) fn topbar(&mut self, ui: &mut Ui) {
        window_drag(ui);
        ui.horizontal_centered(|ui| {
            let action = if self.sidebar_collapsed {
                tr("Afficher")
            } else {
                tr("Masquer")
            };
            let tip = trf(
                "{} la barre latérale  {}",
                &[&action, &crate::ui::cmd_key("B")],
            );
            if icon_button(ui, ph::SIDEBAR_SIMPLE, &tip).clicked() {
                self.sidebar_collapsed = !self.sidebar_collapsed;
            }
            let choosing = matches!(self.phase, Phase::Home) && self.tree.is_none();
            if self.view.section() != super::Section::Analysis || choosing {
                ui.add_space(10.0);
                let p = palette(ui.ctx());
                ui.label(text(self.view.section().label(), 22.0, Weight::Bold).color(p.text));
                return;
            }
            ui.add_space(6.0);
            self.location_picker(ui);
            let ready = matches!(self.phase, Phase::Ready);
            if ready {
                ui.add_space(12.0);
                self.analysis_tabs(ui);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(t) = self.tree.clone().filter(|_| ready)
                    && scan_info(ui, &t, self.scan_elapsed)
                {
                    self.start_scan(t.root_path.clone());
                }
            });
        });
    }

    /// Aperçu · Explorateur · Fichiers · Suggestions, about the location.
    fn analysis_tabs(&mut self, ui: &mut Ui) {
        let count = self
            .suggestions
            .iter()
            .filter(|s| !s.items.is_empty())
            .count();
        let badge = super::sidebar::suggestion_badge(self.analyzing, count);
        let tabs: Vec<(&str, &str, String)> = View::ANALYSIS
            .iter()
            .map(|v| {
                let b = if *v == View::Suggestions {
                    badge.clone()
                } else {
                    String::new()
                };
                (v.icon(), v.label(), b)
            })
            .collect();
        let current = View::ANALYSIS
            .iter()
            .position(|v| *v == self.view)
            .unwrap_or(0);
        if let Some(i) = widgets::tabs(ui, &tabs, current) {
            self.set_view(View::ANALYSIS[i]);
        }
    }

    /// Path from the analysed folder to the focused one (Explorer, Files).
    pub(super) fn breadcrumb_row(&mut self, ui: &mut Ui) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        let chain = tree.ancestry(self.focus);
        if chain.len() < 2 {
            return;
        }
        let mut go = None;
        ui.horizontal(|ui| {
            let p = palette(ui.ctx());
            let root = text(
                crate::system::fs::folder_name(&tree.root_path),
                13.0,
                Weight::Regular,
            )
            .color(p.muted);
            if ui.add(egui::Button::new(root).frame(false)).clicked() {
                go = Some(crate::model::ROOT);
            }
            go = breadcrumb(ui, &tree, &chain).or(go);
        });
        if let Some(id) = go {
            self.set_focus(id);
        }
        ui.add_space(6.0);
    }

    fn location_picker(&mut self, ui: &mut Ui) {
        let scanning = match &self.phase {
            Phase::Scanning { target, .. } => Some(target.as_path()),
            _ => None,
        };
        let (label, sub) = picker_labels(scanning, self.tree.as_deref());
        let resp = picker_button(ui, &label, &sub);
        match picker_menu(&resp, &self.places) {
            Some(Pick::Scan(path)) => self.start_scan(path),
            Some(Pick::Browse) => self.pick_folder(),
            None => {}
        }
    }
}

/// The empty part of the bar moves the window (transparent title bar on
/// macOS); a double click maximizes it.
fn window_drag(ui: &mut Ui) {
    let drag = ui.interact(
        ui.max_rect(),
        egui::Id::unique("titlebar-drag"),
        Sense::click_and_drag(),
    );
    if drag.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
    }
}

fn picker_button(ui: &mut Ui, label: &str, sub: &str) -> Response {
    let p = palette(ui.ctx());
    let measure = |s: &str, size, weight| {
        ui.painter()
            .layout_no_wrap(s.to_owned(), font(size, weight), p.text)
            .size()
            .x
    };
    let content = measure(label, 13.0, Weight::Semibold).max(measure(sub, 11.0, Weight::Regular));
    let width = (content + 70.0).clamp(170.0, 280.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 40.0), Sense::click());
    let hover = ui.ctx().animate_bool_responsive(resp.id, resp.hovered());
    ui.painter().rect(
        rect,
        CornerRadius::same(12),
        p.glass.lerp_to_gamma(p.surface_hover, hover),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );
    let left = rect.left_center();
    ui.painter().text(
        left + vec2(17.0, 0.0),
        Align2::CENTER_CENTER,
        ph::FOLDER_OPEN,
        font(17.0, Weight::Regular),
        p.accent,
    );
    let clip = ui.painter_at(rect.shrink2(vec2(28.0, 0.0)));
    let title_dy = if sub.is_empty() { 0.0 } else { -7.5 };
    clip.text(
        left + vec2(34.0, title_dy),
        Align2::LEFT_CENTER,
        label,
        font(13.0, Weight::Semibold),
        p.text,
    );
    if !sub.is_empty() {
        clip.text(
            left + vec2(34.0, 8.0),
            Align2::LEFT_CENTER,
            sub,
            font(11.0, Weight::Regular),
            p.muted,
        );
    }
    ui.painter().text(
        rect.right_center() - vec2(14.0, 0.0),
        Align2::CENTER_CENTER,
        ph::CARET_UP_DOWN,
        font(13.0, Weight::Regular),
        p.muted,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, label));
    resp
}

fn picker_menu(resp: &Response, places: &[Place]) -> Option<Pick> {
    let p = palette(&resp.ctx);
    let mut pick = None;
    let entry = |label: String, weight| {
        egui::Button::new(text(label, 13.0, weight))
            .frame(false)
            .min_size(vec2(290.0, 28.0))
    };
    egui::Popup::menu(resp).width(300.0).show(|ui| {
        ui.set_min_width(300.0);
        ui.add_space(2.0);
        ui.label(text(tr("  EMPLACEMENTS"), 10.5, Weight::Semibold).color(p.faint));
        for place in places {
            let label = format!("{}   {}", icons::place(place.kind), place.label);
            let clicked = ui
                .add(entry(label, Weight::Regular))
                .on_hover_text(place.path.display().to_string())
                .clicked();
            if clicked {
                pick = Some(Pick::Scan(place.path.clone()));
            }
        }
        ui.separator();
        let browse = entry(
            trf("{}   Choisir un dossier…", &[&ph::FOLDER_PLUS]),
            Weight::Medium,
        );
        if ui
            .add(browse.shortcut_text(crate::ui::cmd_key("O")))
            .clicked()
        {
            pick = Some(Pick::Browse);
        }
    });
    pick
}

/// Clickable path to the focused folder. Returns the folder clicked.
fn breadcrumb(ui: &mut Ui, tree: &Tree, chain: &[NodeId]) -> Option<NodeId> {
    let p = palette(ui.ctx());
    let (ellipsis, shown) = crumbs(chain);
    if shown.is_empty() {
        return None;
    }
    ui.add_space(6.0);
    if ellipsis {
        ui.label(text("›   …", 13.0, Weight::Regular).color(p.faint));
    }
    let mut clicked = None;
    for (i, &id) in shown.iter().enumerate() {
        ui.label(text("›", 13.0, Weight::Regular).color(p.faint));
        let last = i + 1 == shown.len();
        let (weight, color) = if last {
            (Weight::Semibold, p.text)
        } else {
            (Weight::Regular, p.muted)
        };
        let name = text(tree.node(id).name.to_string(), 13.0, weight).color(color);
        if ui.add(egui::Button::new(name).frame(false)).clicked() {
            clicked = Some(id);
        }
    }
    clicked
}

/// Scan duration and rescan button. Returns `true` on rescan.
fn scan_info(ui: &mut Ui, tree: &Tree, elapsed: Duration) -> bool {
    let rescan = icon_button(
        ui,
        ph::ARROWS_CLOCKWISE,
        &trf("Réanalyser  {}", &[&crate::ui::cmd_key("R")]),
    )
    .clicked();
    let errors = if tree.errors > 0 {
        trf(" · {} inaccessibles", &[&format::count(tree.errors)])
    } else {
        String::new()
    };
    let info = trf(
        "analysé en {} s{}",
        &[&format!("{:.1}", elapsed.as_secs_f32()), &errors],
    );
    caption(ui, info).on_hover_text(tr(
        "Les éléments inaccessibles sont protégés par le système ou par leurs permissions.",
    ));
    rescan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_breadcrumbs_keep_their_end() {
        assert_eq!(crumbs(&[0]), (false, &[][..]));
        assert_eq!(crumbs(&[0, 1, 2]), (false, &[1, 2][..]));
        assert_eq!(crumbs(&[0, 1, 2, 3, 4, 5]), (true, &[3, 4, 5][..]));
        assert_eq!(crumbs(&[]), (false, &[][..]));
    }

    #[test]
    fn picker_tells_what_is_shown() {
        let (title, sub) = picker_labels(Some(Path::new("/Users/alice/Films")), None);
        assert_eq!(
            (title.as_str(), sub.as_str()),
            ("Films", "Analyse en cours…")
        );
        let (title, sub) = picker_labels(None, None);
        assert_eq!((title.as_str(), sub.as_str()), ("Choisir un dossier", ""));
    }
}
