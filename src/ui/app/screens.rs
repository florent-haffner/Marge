//! Full-page screens: welcome and scan progress.

use crate::i18n::{tr, trf};
use std::sync::atomic::Ordering;
use std::time::Duration;

use egui::{Margin, Sense, Ui, vec2};

use super::{MargeApp, Phase};
use crate::format;
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::palette;
use crate::ui::widgets::{self, caption, card, secondary_button};

impl MargeApp {
    // -- screens -------------------------------------------------------------

    /// Analysis without a scan: where to look.
    pub(super) fn home(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        let mut pick = None;
        let mut browse = false;
        egui::ScrollArea::vertical()
            .id_salt("home")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space((ui.available_height() * 0.06).max(12.0));
                ui.label(text(tr("Que voulez-vous analyser ?"), 30.0, Weight::Bold).color(p.text));
                ui.label(
                    text(
                        tr("Marge dresse la carte de l'emplacement choisi : ce qui prend de la place, les fichiers oubliés, et ce qui peut partir."),
                        14.0,
                        Weight::Regular,
                    )
                    .color(p.muted),
                );
                ui.add_space(20.0);
                if let Some(err) = &self.error {
                    ui.label(
                        text(trf("{}  Analyse impossible : {}", &[&ph::WARNING, &err]), 13.0, Weight::Medium)
                            .color(p.danger),
                    );
                    ui.add_space(10.0);
                }
                let places = self.places.clone();
                let n = places.len() + 1;
                widgets::grid(ui, n, 230.0, 4, |ui, i| {
                    if let Some(place) = places.get(i) {
                        let sub = if place.network {
                            tr("Partage réseau").to_owned()
                        } else {
                            place.path.display().to_string()
                        };
                        if place_tile(ui, icons::place(place.kind), &place.label, &sub, false) {
                            pick = Some(place.path.clone());
                        }
                    } else if place_tile(
                        ui,
                        ph::FOLDER_PLUS,
                        tr("Autre emplacement…"),
                        &trf("Un dossier, un disque externe  {}", &[&crate::ui::cmd_key("O")]),
                        true,
                    ) {
                        browse = true;
                    }
                });
            });
        if let Some(path) = pick {
            self.start_scan(path);
        }
        if browse {
            self.pick_folder();
        }
    }

    pub(super) fn scanning(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        let Phase::Scanning {
            target,
            progress,
            started,
        } = &self.phase
        else {
            return;
        };
        let (target, progress, started) = (target.clone(), progress.clone(), *started);
        let ld = |a: &std::sync::atomic::AtomicU64| a.load(Ordering::Relaxed);
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.18);
            ui.allocate_ui(vec2(ui.available_width().min(560.0), 0.0), |ui| {
                card(ui).inner_margin(Margin::same(28)).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        widgets::badge_heading(
                            ui,
                            ph::MAGNIFYING_GLASS,
                            p.accent,
                            40.0,
                            text(
                                trf("Analyse de {}", &[&crate::system::fs::folder_name(&target)]),
                                17.0,
                                Weight::Semibold,
                            ),
                            target.display().to_string(),
                        );
                    });
                    ui.add_space(18.0);
                    widgets::indeterminate_bar(ui, ui.available_width());
                    ui.add_space(18.0);
                    ui.columns(4, |cols| {
                        let items = [
                            (tr("Fichiers"), format::count(ld(&progress.files))),
                            (tr("Dossiers"), format::count(ld(&progress.dirs))),
                            (tr("Volume"), format::size(ld(&progress.bytes))),
                            (
                                tr("Durée"),
                                format!("{:.1} s", started.elapsed().as_secs_f32()),
                            ),
                        ];
                        for (col, (k, v)) in cols.iter_mut().zip(items) {
                            col.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.label(text(v, 18.0, Weight::Semibold).color(p.text));
                                caption(ui, k);
                            });
                        }
                    });
                    ui.add_space(14.0);
                    let current = progress
                        .current
                        .lock()
                        .map(|c| c.clone())
                        .unwrap_or_default();
                    ui.add(
                        egui::Label::new(text(current, 11.5, Weight::Regular).color(p.faint))
                            .truncate(),
                    );
                    ui.add_space(12.0);
                    if secondary_button(ui, ph::X, tr("Annuler")).clicked() {
                        progress.cancel();
                    }
                });
            });
        });
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }
}

/// A place to analyse, as a large glass tile. Returns `true` when clicked.
fn place_tile(ui: &mut Ui, glyph: &str, label: &str, sub: &str, dashed: bool) -> bool {
    let p = palette(ui.ctx());
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 112.0), Sense::click());
    let hover = ui.ctx().animate_bool_responsive(resp.id, resp.hovered());
    let fill = p.glass.lerp_to_gamma(p.accent_soft, hover * 0.7);
    let stroke = if dashed {
        p.border
    } else {
        p.border.lerp_to_gamma(p.accent.gamma_multiply(0.6), hover)
    };
    ui.painter().rect(
        rect.shrink(2.0),
        egui::CornerRadius::same(16),
        fill,
        egui::Stroke::new(1.0, stroke),
        egui::StrokeKind::Inside,
    );
    let painter = ui.painter_at(rect.shrink(16.0));
    let left = rect.left_top() + vec2(20.0, 20.0);
    painter.text(
        left,
        egui::Align2::LEFT_TOP,
        glyph,
        crate::ui::fonts::font(24.0, Weight::Regular),
        p.accent,
    );
    painter.text(
        left + vec2(0.0, 40.0),
        egui::Align2::LEFT_TOP,
        label,
        crate::ui::fonts::font(14.5, Weight::Semibold),
        p.text,
    );
    painter.text(
        left + vec2(0.0, 61.0),
        egui::Align2::LEFT_TOP,
        sub,
        crate::ui::fonts::font(11.5, Weight::Regular),
        p.muted,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
