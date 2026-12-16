//! One frame of the window: sidebar, top bar, the current view, then the
//! dialogs over it.

use super::{MargeApp, Phase, SIDEBAR_NARROW, SIDEBAR_WIDE, Section, TITLEBAR_INSET, View};
use crate::ui::theme::{self, palette};
use egui::{Margin, Stroke, Ui};
use std::time::Duration;

impl eframe::App for MargeApp {
    /// A running encode would go on without the window: it is stopped, and
    /// the batch resumes at next launch.
    fn on_exit(&mut self) {
        if let Some(b) = &self.batch {
            b.control.stop_now();
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.poll();
        self.ask_clean_when_ready();
        let ctx = ui.ctx().clone();
        self.shortcuts(&ctx);
        self.sync_window_icon(&ctx);
        let p = palette(&ctx);
        if self.analyzing {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        // Ambient light behind everything: panels are transparent over it.
        let screen = ui.max_rect();
        ui.painter().rect_filled(screen, 0.0, p.bg);
        theme::backdrop(ui.painter(), screen, &p, ctx.theme() == egui::Theme::Dark);

        // The sidebar folds to icons on demand, and on narrow windows.
        let narrow = screen.width() < 1040.0;
        let target_w = if self.sidebar_collapsed || narrow {
            SIDEBAR_NARROW
        } else {
            SIDEBAR_WIDE
        };
        let w = ctx.animate_value_with_time(egui::Id::unique("sidebar-w"), target_w, 0.2);
        egui::Panel::left("sidebar")
            .exact_size(w)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(p.sidebar.gamma_multiply(0.72))
                    .inner_margin(Margin::symmetric(12, 0))
                    .stroke(Stroke::new(1.0, p.border.gamma_multiply(0.7))),
            )
            .show(ui, |ui| self.sidebar(ui, w < 150.0));

        egui::Panel::top("topbar")
            .exact_size(60.0 + TITLEBAR_INSET * 0.3)
            .frame(egui::Frame::new().inner_margin(Margin {
                left: 16,
                right: 24,
                top: (TITLEBAR_INSET * 0.3) as i8,
                bottom: 0,
            }))
            .show(ui, |ui| self.topbar(ui));

        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(Margin {
                left: 32,
                right: 32,
                top: 6,
                bottom: 20,
            }))
            .show(ui, |ui| {
                // Gentle fade when switching views.
                let t = (self.view_changed.elapsed().as_secs_f32() / 0.16).min(1.0);
                if t < 1.0 {
                    ui.set_opacity(0.3 + 0.7 * t);
                    ui.ctx().request_repaint();
                }
                match self.view.section() {
                    Section::Overview => self.overview(ui),
                    Section::Apps => self.apps_view(ui),
                    Section::Settings => self.settings_view(ui),
                    Section::Analysis => match self.phase {
                        Phase::Scanning { .. } => self.scanning(ui),
                        Phase::Home => self.home(ui),
                        Phase::Ready => match self.view {
                            View::Explorer => {
                                self.breadcrumb_row(ui);
                                self.explorer(ui);
                            }
                            View::Files => {
                                self.breadcrumb_row(ui);
                                self.files(ui);
                            }
                            View::Suggestions => self.suggestions_view(ui),
                            _ => self.summary(ui),
                        },
                    },
                }
            });

        self.auto_screenshot(&ctx);
        self.trash_modal(&ctx);
        self.clean_modal(&ctx);
        self.uninstall_modal(&ctx);
        self.smart_modal(&ctx);
        self.tabs_modal(&ctx);
        self.crash_modal(&ctx);
        self.batch_modal(&ctx);
        self.batch_report_modal(&ctx);
        self.purge_modal(&ctx);
        if self.batch.is_some() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        self.privacy_modal(&ctx);
        self.models_modal(&ctx);
        self.toast_ui(&ctx);
    }
}
