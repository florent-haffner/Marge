//! Sidebar: brand, navigation, places, theme and about.

use egui::{Align, Align2, Color32, CornerRadius, Layout, Rect, Sense, ThemePreference, Ui, vec2};

use super::{Phase, StrataApp, TITLEBAR_INSET, View};
use crate::ui::fonts::{Weight, font, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::palette;
use crate::ui::widgets::{self, icon_button, list_row};

impl StrataApp {
    // -- shell: sidebar ------------------------------------------------------

    pub(super) fn nav_item(
        &mut self,
        ui: &mut Ui,
        view: View,
        badge: &str,
        collapsed: bool,
        active_rect: &mut Option<Rect>,
    ) {
        let p = palette(ui.ctx());
        let enabled = !view.needs_tree() || self.tree.is_some();
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
        let active = self.view == view
            && !matches!(self.phase, Phase::Scanning { .. } | Phase::Home)
            || self.view == view && view == View::Cleanup;
        if active {
            *active_rect = Some(rect);
        }
        let hover = ui
            .ctx()
            .animate_bool_responsive(resp.id, resp.hovered() && enabled && !active);
        if hover > 0.0 {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(8),
                p.surface_hover.gamma_multiply(hover),
            );
        }
        let color = if !enabled {
            p.faint
        } else if active {
            p.accent
        } else {
            p.text
        };
        let icon_x = if collapsed {
            rect.center().x
        } else {
            rect.left() + 18.0
        };
        ui.painter().text(
            egui::pos2(icon_x, rect.center().y),
            Align2::CENTER_CENTER,
            view.icon(),
            font(17.0, Weight::Regular),
            color,
        );
        if !collapsed {
            ui.painter().text(
                rect.left_center() + vec2(36.0, 0.0),
                Align2::LEFT_CENTER,
                view.label(),
                font(
                    13.5,
                    if active {
                        Weight::Semibold
                    } else {
                        Weight::Medium
                    },
                ),
                color,
            );
        }
        if !badge.is_empty() {
            let (c, w) = if collapsed {
                (rect.center() + vec2(11.0, -9.0), 16.0)
            } else {
                (rect.right_center() - vec2(20.0, 0.0), 24.0)
            };
            ui.painter().rect_filled(
                Rect::from_center_size(c, vec2(w, 16.0)),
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
        let n = View::ALL.iter().position(|v| *v == view).unwrap_or(0) + 1;
        let tip = if enabled {
            format!("{}  ⌘{n}", view.label())
        } else {
            "Disponible une fois l'analyse terminée".to_owned()
        };
        if resp.on_hover_text(tip).clicked() && enabled {
            self.set_view(view);
        }
    }

    pub(super) fn sidebar(&mut self, ui: &mut Ui, collapsed: bool) {
        let p = palette(ui.ctx());
        ui.add_space(TITLEBAR_INSET + 14.0);

        // Brand.
        ui.horizontal(|ui| {
            ui.add_space(if collapsed { 9.0 } else { 6.0 });
            let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
            widgets::app_mark(ui.painter(), r, &self.logo);
            if !collapsed {
                ui.add_space(2.0);
                ui.label(text("Strata", 16.0, Weight::Bold).color(p.text));
            }
        });
        ui.add_space(18.0);

        let n_sugg = self
            .suggestions
            .iter()
            .filter(|s| !s.items.is_empty())
            .count();
        let mut active_rect = None;
        // Selection pill, painted under the items and slid between them.
        let pill_slot = ui.painter().add(egui::Shape::Noop);
        let nav_top = ui.cursor().top();
        for view in View::ALL {
            let badge = match view {
                View::Suggestions if self.analyzing => "…".to_owned(),
                View::Suggestions if n_sugg > 0 => n_sugg.to_string(),
                _ => String::new(),
            };
            self.nav_item(ui, view, &badge, collapsed, &mut active_rect);
            ui.add_space(-4.0);
        }
        if let Some(r) = active_rect {
            let y = ui.ctx().animate_value_with_time(
                egui::Id::unique("nav-pill"),
                r.top() - nav_top,
                0.2,
            );
            let pill = Rect::from_min_size(egui::pos2(r.left(), nav_top + y), r.size());
            ui.painter().set(
                pill_slot,
                egui::Shape::rect_filled(pill, CornerRadius::same(8), p.accent_soft),
            );
        }

        // Places.
        ui.add_space(20.0);
        if !collapsed {
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.label(text("EMPLACEMENTS", 10.5, Weight::Semibold).color(p.faint));
            });
        }
        let mut clicked = None;
        let current_root = self.tree.as_ref().map(|t| t.root_path.clone());
        egui::ScrollArea::vertical()
            .id_salt("places")
            .max_height((ui.available_height() - 70.0).max(60.0))
            .show(ui, |ui| {
                for place in &self.places {
                    let current = current_root.as_ref() == Some(&place.path);
                    let (rect, resp) = list_row(ui, 30.0, false);
                    let icon_x = if collapsed {
                        rect.center().x
                    } else {
                        rect.left() + 18.0
                    };
                    ui.painter().text(
                        egui::pos2(icon_x, rect.center().y),
                        Align2::CENTER_CENTER,
                        icons::place(place.kind),
                        font(16.0, Weight::Regular),
                        if current { p.accent } else { p.muted },
                    );
                    if !collapsed {
                        ui.painter_at(rect.shrink2(vec2(4.0, 0.0))).text(
                            rect.left_center() + vec2(36.0, 0.0),
                            Align2::LEFT_CENTER,
                            &place.label,
                            font(
                                13.0,
                                if current {
                                    Weight::Medium
                                } else {
                                    Weight::Regular
                                },
                            ),
                            if current { p.accent } else { p.text },
                        );
                    }
                    let tip = format!(
                        "{}{}",
                        place.path.display(),
                        if place.network {
                            "\nVolume réseau : l'analyse peut être plus lente"
                        } else {
                            ""
                        }
                    );
                    if resp.on_hover_text(tip).clicked() {
                        clicked = Some(place.path.clone());
                    }
                }
            });
        if let Some(path) = clicked {
            self.start_scan(path);
        }

        // Footer: theme and about.
        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            ui.add_space(14.0);
            if collapsed {
                if icon_button(ui, ph::INFO, "À propos de Strata").clicked() {
                    self.show_about = true;
                }
                return;
            }
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                let idx = match self.theme_pref {
                    ThemePreference::System => 0,
                    ThemePreference::Light => 1,
                    ThemePreference::Dark => 2,
                };
                if let Some(i) = widgets::segmented(
                    ui,
                    &[
                        (ph::DESKTOP, "Suivre le système"),
                        (ph::SUN, "Clair"),
                        (ph::MOON, "Sombre"),
                    ],
                    idx,
                ) {
                    self.theme_pref = [
                        ThemePreference::System,
                        ThemePreference::Light,
                        ThemePreference::Dark,
                    ][i];
                    ui.ctx().set_theme(self.theme_pref);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, ph::INFO, "À propos de Strata").clicked() {
                        self.show_about = true;
                    }
                });
            });
        });
    }
}
