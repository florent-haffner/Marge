//! Top bar: sidebar toggle, location picker, breadcrumb, rescan.

use egui::{Align, Align2, CornerRadius, Layout, Sense, Stroke, Ui, vec2};

use super::{Phase, StrataApp};
use crate::ui::fonts::{Weight, font, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::palette;
use crate::ui::widgets::{caption, icon_button};
use crate::util;

impl StrataApp {
    // -- shell: top bar ----------------------------------------------------------

    pub(super) fn location_picker(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        let (label, sub) = match (&self.phase, &self.tree) {
            (Phase::Scanning { target, .. }, _) => {
                (util::folder_name(target), "Analyse en cours…".to_owned())
            }
            (_, Some(t)) => (
                util::folder_name(&t.root_path),
                format!(
                    "{} · {} fichiers",
                    util::size(t.root().size),
                    util::count(t.root().files)
                ),
            ),
            _ => ("Choisir un dossier".to_owned(), String::new()),
        };
        let galley =
            ui.painter()
                .layout_no_wrap(label.clone(), font(13.0, Weight::Semibold), p.text);
        let sub_w = ui
            .painter()
            .layout_no_wrap(sub.clone(), font(11.0, Weight::Regular), p.muted)
            .size()
            .x;
        let width = (galley.size().x.max(sub_w) + 70.0).clamp(170.0, 340.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(width, 38.0), Sense::click());
        let hover = ui.ctx().animate_bool_responsive(resp.id, resp.hovered());
        ui.painter().rect(
            rect,
            CornerRadius::same(9),
            p.surface.lerp_to_gamma(p.surface_hover, hover),
            Stroke::new(1.0, p.border),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.left_center() + vec2(17.0, 0.0),
            Align2::CENTER_CENTER,
            ph::FOLDER_OPEN,
            font(17.0, Weight::Regular),
            p.accent,
        );
        let clip = ui.painter_at(rect.shrink2(vec2(28.0, 0.0)));
        let has_sub = !sub.is_empty();
        clip.text(
            rect.left_center() + vec2(34.0, if has_sub { -7.5 } else { 0.0 }),
            Align2::LEFT_CENTER,
            &label,
            font(13.0, Weight::Semibold),
            p.text,
        );
        if has_sub {
            clip.text(
                rect.left_center() + vec2(34.0, 8.0),
                Align2::LEFT_CENTER,
                &sub,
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

        let mut chosen = None;
        let mut browse = false;
        egui::Popup::menu(&resp).width(300.0).show(|ui| {
            ui.set_min_width(300.0);
            ui.add_space(2.0);
            ui.label(text("  EMPLACEMENTS", 10.5, Weight::Semibold).color(p.faint));
            for place in &self.places {
                let txt = format!("{}   {}", icons::place(place.kind), place.label);
                if ui
                    .add(
                        egui::Button::new(text(txt, 13.0, Weight::Regular))
                            .frame(false)
                            .min_size(vec2(290.0, 28.0)),
                    )
                    .on_hover_text(place.path.display().to_string())
                    .clicked()
                {
                    chosen = Some(place.path.clone());
                }
            }
            ui.separator();
            if ui
                .add(
                    egui::Button::new(text(
                        format!("{}   Choisir un dossier…", ph::FOLDER_PLUS),
                        13.0,
                        Weight::Medium,
                    ))
                    .frame(false)
                    .shortcut_text("⌘O")
                    .min_size(vec2(290.0, 28.0)),
                )
                .clicked()
            {
                browse = true;
            }
        });
        if let Some(path) = chosen {
            self.start_scan(path);
        }
        if browse {
            self.pick_folder();
        }
    }

    pub(super) fn topbar(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        // The empty part of the bar moves the window (transparent title bar on macOS).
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
        ui.horizontal_centered(|ui| {
            let tip = if self.sidebar_collapsed {
                "Afficher la barre latérale  ⌘B"
            } else {
                "Masquer la barre latérale  ⌘B"
            };
            if icon_button(ui, ph::SIDEBAR_SIMPLE, tip).clicked() {
                self.sidebar_collapsed = !self.sidebar_collapsed;
            }
            ui.add_space(4.0);
            self.location_picker(ui);

            // Breadcrumb within the scanned tree.
            if let (Some(tree), Phase::Ready, true) =
                (self.tree.clone(), &self.phase, self.view.needs_tree())
            {
                let chain = tree.ancestry(self.focus);
                if chain.len() > 1 {
                    ui.add_space(6.0);
                    let shown = if chain.len() > 4 {
                        ui.label(text("›   …", 13.0, Weight::Regular).color(p.faint));
                        &chain[chain.len() - 3..]
                    } else {
                        &chain[1..]
                    };
                    for (i, &id) in shown.iter().enumerate() {
                        ui.label(text("›", 13.0, Weight::Regular).color(p.faint));
                        let last = i + 1 == shown.len();
                        let t = text(
                            tree.node(id).name.to_string(),
                            13.0,
                            if last {
                                Weight::Semibold
                            } else {
                                Weight::Regular
                            },
                        )
                        .color(if last { p.text } else { p.muted });
                        if ui.add(egui::Button::new(t).frame(false)).clicked() {
                            self.set_focus(id);
                        }
                    }
                }
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(t) = self.tree.clone()
                    && matches!(self.phase, Phase::Ready)
                {
                    if icon_button(ui, ph::ARROWS_CLOCKWISE, "Réanalyser  ⌘R").clicked() {
                        self.start_scan(t.root_path.clone());
                    }
                    let info = format!(
                        "analysé en {:.1} s{}",
                        self.scan_elapsed.as_secs_f32(),
                        if t.errors > 0 {
                            format!(" · {} inaccessibles", util::count(t.errors))
                        } else {
                            String::new()
                        }
                    );
                    caption(ui, info).on_hover_text(
                        "Les éléments inaccessibles sont protégés par le système ou par leurs permissions.",
                    );
                }
            });
        });
    }
}
