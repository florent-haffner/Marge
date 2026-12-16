//! Applications: list of installed apps and clean uninstall with their data.

use crate::i18n::{tr, trf};
use std::collections::HashSet;
use std::path::PathBuf;

use egui::{Align, Align2, CornerRadius, Layout, Margin, Sense, Ui, vec2};

use crate::apps::{App, Leftover, Removal, Source};
use crate::format;
use crate::fs;
use crate::ui::app::MargeApp;
use crate::ui::fonts::{Weight, font, icon as ph, text};
use crate::ui::theme::{Palette, palette, series_color};
use crate::ui::widgets::{
    caption, card, chip, danger_button, empty_state, icon_button, list_row, secondary_button,
    section_title, skeleton, title_bar,
};

const ROW_HEIGHT: f32 = 46.0;

/// Apps whose name contains `query` (case-insensitive).
pub(crate) fn filter_apps<'a>(apps: &'a [App], query: &str) -> Vec<&'a App> {
    let needle = query.to_lowercase();
    apps.iter()
        .filter(|a| needle.is_empty() || a.name.to_lowercase().contains(&needle))
        .collect()
}

/// First visible letter of a name, uppercased, for the avatar.
pub(crate) fn initial(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .unwrap_or('?')
        .to_uppercase()
        .collect()
}

/// Space freed by removing the app and the checked leftovers.
pub(crate) fn freed_size(app: &App, leftovers: &[Leftover], checked: &HashSet<PathBuf>) -> u64 {
    let data: u64 = leftovers
        .iter()
        .filter(|l| checked.contains(&l.path))
        .map(|l| l.size)
        .sum();
    app.size + data
}

/// Rounded square with the app's initial, colored from its identifier.
fn avatar(ui: &mut Ui, app: &App, side: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let hash = app
        .id
        .bytes()
        .fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
    ui.painter().rect_filled(
        r,
        CornerRadius::same((side * 0.26) as u8),
        series_color(hash),
    );
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        initial(&app.name),
        font(side * 0.46, Weight::Semibold),
        egui::Color32::WHITE,
    );
}

impl MargeApp {
    pub fn apps_view(&mut self, ui: &mut Ui) {
        if header(ui) {
            self.refresh_apps();
        }
        ui.add_space(10.0);
        let Some(apps) = self.apps.clone() else {
            loading(ui);
            return;
        };
        if apps.is_empty() {
            card(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                empty_state(
                    ui,
                    ph::APP_WINDOW,
                    tr("Aucune application trouvée"),
                    tr("Les applications du système ne sont pas listées."),
                );
            });
            return;
        }

        let mut picked = None;
        egui::Panel::left("apps-list")
            .resizable(true)
            .default_size(400.0)
            .size_range(300.0..=600.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(Margin {
                right: 14,
                ..Default::default()
            }))
            .show(ui, |ui| {
                picked = app_list(
                    ui,
                    &apps,
                    &mut self.apps_filter,
                    self.app_selected.as_deref(),
                );
            });
        if let Some(app) = picked {
            self.select_app(app);
        }

        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let selected = self.app_selected.as_ref().and_then(|id| apps.iter().find(|a| &a.id == id));
            match selected {
                Some(app) => self.app_detail(ui, app),
                None => {
                    card(ui).show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        ui.add_space(ui.available_height() * 0.25);
                        empty_state(ui, ph::CURSOR_CLICK, tr("Choisissez une application"), tr("Marge montre ce qu'elle occupe et les données qu'elle a laissées dans votre dossier personnel."));
                    });
                }
            }
        });
    }

    fn app_detail(&mut self, ui: &mut Ui, app: &App) {
        let p = palette(ui.ctx());
        let leftovers = self
            .app_leftovers
            .as_ref()
            .filter(|(id, _)| id == &app.id)
            .map(|(_, l)| l.clone());
        let busy = self.uninstalling.as_deref() == Some(app.id.as_str());
        let mut uninstall = false;
        card(ui).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            identity(ui, app, &p);
            ui.add_space(14.0);
            app_section(ui, app, &p);
            ui.add_space(14.0);
            section_title(ui, tr("Données associées"));
            let Some(leftovers) = &leftovers else {
                for w in [0.8, 0.6, 0.7] {
                    skeleton(ui, ui.available_width() * w, 12.0);
                    ui.add_space(4.0);
                }
                return;
            };
            leftovers_section(ui, leftovers, &mut self.leftover_checked, &p);
            let freed = freed_size(app, leftovers, &self.leftover_checked);
            uninstall = footer(ui, app, freed, busy, &p);
        });
        if uninstall {
            let selected = leftovers
                .unwrap_or_default()
                .into_iter()
                .filter(|l| self.leftover_checked.contains(&l.path))
                .map(|l| l.path)
                .collect();
            self.ask_uninstall(app.clone(), selected);
        }
    }
}

/// Title and refresh button. Returns `true` on refresh.
fn header(ui: &mut Ui) -> bool {
    title_bar(
        ui,
        tr("Applications"),
        tr(
            "Désinstalle proprement une application et les données qu'elle a laissées. Les applications du système ne sont jamais proposées.",
        ),
        |ui| icon_button(ui, ph::ARROWS_CLOCKWISE, tr("Actualiser")).clicked(),
    )
}

fn loading(ui: &mut Ui) {
    card(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        caption(ui, tr("Recherche des applications installées…"));
        ui.add_space(6.0);
        for _ in 0..8 {
            ui.horizontal(|ui| {
                skeleton(ui, 34.0, 34.0);
                ui.vertical(|ui| {
                    skeleton(ui, 220.0, 12.0);
                    skeleton(ui, 120.0, 9.0);
                });
            });
            ui.add_space(6.0);
        }
    });
}

/// Searchable list. Returns the app clicked.
fn app_list<'a>(
    ui: &mut Ui,
    apps: &'a [App],
    query: &mut String,
    selected: Option<&str>,
) -> Option<&'a App> {
    let mut picked = None;
    card(ui).inner_margin(Margin::same(8)).show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        ui.add(
            egui::TextEdit::singleline(query)
                .hint_text(trf(
                    "{}  Rechercher une application",
                    &[&ph::MAGNIFYING_GLASS],
                ))
                .desired_width(f32::INFINITY)
                .margin(Margin::symmetric(8, 6)),
        );
        ui.add_space(4.0);
        let shown = filter_apps(apps, query);
        let total: u64 = shown.iter().map(|a| a.size).sum();
        caption(
            ui,
            trf(
                "{} applications · {}",
                &[&shown.len(), &format::size(total)],
            ),
        );
        ui.add_space(2.0);
        egui::ScrollArea::vertical()
            .id_salt("apps-scroll")
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT + 2.0, shown.len(), |ui, range| {
                for &app in &shown[range] {
                    if app_row(ui, app, selected == Some(app.id.as_str())) {
                        picked = Some(app);
                    }
                }
            });
    });
    picked
}

/// Avatar, name, source and version, size. Returns `true` when clicked.
fn app_row(ui: &mut Ui, app: &App, selected: bool) -> bool {
    let p = palette(ui.ctx());
    let (rect, resp) = list_row(ui, ROW_HEIGHT, selected);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(8.0, 6.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    avatar(&mut child, app, 32.0);
    child.add_space(4.0);
    child.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add(egui::Label::new(text(&app.name, 13.5, Weight::Medium)).truncate());
        let sub = if app.version.is_empty() {
            app.source.label().to_owned()
        } else {
            format!("{} · {}", app.source.label(), app.version)
        };
        ui.add(egui::Label::new(text(sub, 11.5, Weight::Regular).color(p.muted)).truncate());
    });
    let size = if app.size > 0 {
        format::size(app.size)
    } else {
        "—".into()
    };
    ui.painter().text(
        rect.right_center() - vec2(10.0, 0.0),
        Align2::RIGHT_CENTER,
        size,
        font(12.5, Weight::Medium),
        p.muted,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ListItem, true, &app.name));
    resp.clicked()
}

fn identity(ui: &mut Ui, app: &App, p: &Palette) {
    ui.horizontal(|ui| {
        avatar(ui, app, 56.0);
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(text(&app.name, 20.0, Weight::Bold));
            ui.horizontal(|ui| {
                chip(ui, app.source.label(), p.accent);
                if !app.version.is_empty() {
                    caption(ui, trf("version {}", &[&app.version]));
                }
                if !app.publisher.is_empty() {
                    caption(ui, format!("· {}", app.publisher));
                }
            });
            caption(ui, &app.id);
        });
    });
}

/// How the app itself goes away, where it is, how big it is.
fn app_section(ui: &mut Ui, app: &App, p: &Palette) {
    section_title(ui, tr("Application"));
    ui.horizontal(|ui| {
        let what = match &app.removal {
            Removal::Trash(_) => tr("Mise à la corbeille"),
            Removal::Command { .. } => tr("Désinstalleur officiel"),
        };
        ui.label(text(what, 13.0, Weight::Regular).color(p.muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let size = if app.size > 0 {
                format::size(app.size)
            } else {
                tr("taille inconnue").into()
            };
            ui.label(text(size, 13.0, Weight::Semibold));
        });
    });
    if let Some(loc) = &app.location {
        ui.horizontal(|ui| {
            let path = text(loc.display().to_string(), 12.0, Weight::Regular).color(p.faint);
            ui.add(egui::Label::new(path).truncate());
            if icon_button(ui, ph::ARROW_SQUARE_OUT, tr("Révéler")).clicked() {
                fs::reveal(loc);
            }
        });
    }
    if let Removal::Command { display, .. } = &app.removal {
        caption(ui, trf("Commande : {}", &[&display]));
    }
    if app.source == Source::MacAppStore {
        caption(
            ui,
            tr(
                "Installée depuis l'App Store : macOS peut demander le mot de passe administrateur.",
            ),
        );
    }
}

fn leftovers_section(
    ui: &mut Ui,
    leftovers: &[Leftover],
    checked: &mut HashSet<PathBuf>,
    p: &Palette,
) {
    if leftovers.is_empty() {
        caption(
            ui,
            tr("Aucune donnée trouvée dans votre dossier personnel pour cette application."),
        );
        return;
    }
    caption(
        ui,
        tr(
            "Retrouvées par l'identifiant exact de l'application. Décochez ce que vous voulez garder.",
        ),
    );
    ui.add_space(4.0);
    egui::Frame::new()
        .fill(p.surface_hover.gamma_multiply(0.6))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("leftovers")
                .max_height(ui.available_height() - 90.0)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    for l in leftovers {
                        leftover_row(ui, l, checked, p);
                    }
                });
        });
}

fn leftover_row(ui: &mut Ui, l: &Leftover, checked: &mut HashSet<PathBuf>, p: &Palette) {
    ui.horizontal(|ui| {
        let mut on = checked.contains(&l.path);
        if ui.checkbox(&mut on, "").changed() {
            if on {
                checked.insert(l.path.clone());
            } else {
                checked.remove(&l.path);
            }
        }
        let path = l.path.display().to_string();
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(text(l.kind, 13.0, Weight::Medium));
            ui.add(egui::Label::new(text(&path, 11.5, Weight::Regular).color(p.faint)).truncate())
                .on_hover_text(&path);
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, ph::ARROW_SQUARE_OUT, tr("Révéler")).clicked() {
                fs::reveal(&l.path);
            }
            ui.label(text(format::size(l.size), 12.5, Weight::Semibold).color(p.muted));
        });
    });
}

/// Space freed and the uninstall button. Returns `true` on uninstall.
fn footer(ui: &mut Ui, app: &App, freed: u64, busy: bool, p: &Palette) -> bool {
    let mut uninstall = false;
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                caption(ui, tr("Espace libéré"));
                ui.label(text(format::size(freed), 22.0, Weight::Bold).color(p.good));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if busy {
                    ui.spinner();
                    caption(ui, tr("Désinstallation…"));
                } else {
                    let label = trf("{}  Désinstaller…", &[&ph::TRASH]);
                    uninstall = danger_button(ui, &label, true).clicked();
                }
                if let Some(loc) = &app.location
                    && secondary_button(ui, ph::ARROW_SQUARE_OUT, tr("Révéler")).clicked()
                {
                    fs::reveal(loc);
                }
            });
        });
        ui.separator();
    });
    uninstall
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, size: u64) -> App {
        App {
            name: name.into(),
            id: format!("id.{name}"),
            version: String::new(),
            publisher: String::new(),
            aliases: Vec::new(),
            source: Source::MacBundle,
            location: None,
            size,
            removal: Removal::Trash(Vec::new()),
        }
    }

    #[test]
    fn search_is_case_insensitive() {
        let apps = [
            app("Slack", 1),
            app("Visual Studio Code", 2),
            app("Signal", 3),
        ];
        let names = |q: &str| -> Vec<&str> {
            filter_apps(&apps, q)
                .iter()
                .map(|a| a.name.as_str())
                .collect()
        };
        assert_eq!(names(""), ["Slack", "Visual Studio Code", "Signal"]);
        assert_eq!(names("s"), ["Slack", "Visual Studio Code", "Signal"]);
        assert_eq!(names("STUDIO"), ["Visual Studio Code"]);
        assert!(names("zzz").is_empty());
    }

    #[test]
    fn avatar_initial_skips_invisible_characters() {
        assert_eq!(initial("\u{200e}whatsApp"), "W");
        assert_eq!(initial(""), "?");
    }

    #[test]
    fn freed_space_counts_only_checked_data() {
        let a = app("Slack", 100);
        let leftovers = [
            Leftover {
                path: "/a".into(),
                size: 10,
                kind: "Cache",
            },
            Leftover {
                path: "/b".into(),
                size: 20,
                kind: "Données",
            },
        ];
        let checked = HashSet::from([PathBuf::from("/b")]);
        assert_eq!(freed_size(&a, &leftovers, &checked), 120);
        assert_eq!(freed_size(&a, &leftovers, &HashSet::new()), 100);
    }
}
