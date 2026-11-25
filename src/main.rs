//! Strata — a fast, cross-platform disk usage analyzer with smart suggestions.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cleanup;
mod model;
mod places;
mod safety;
mod scan;
mod stats;
mod suggest;
mod ui;
mod util;

use std::path::PathBuf;

use ui::app::View;

const USAGE: &str = "Usage : strata [DOSSIER] [--view overview|explorer|files|suggestions|cleanup] [--theme system|light|dark]";

fn main() -> eframe::Result {
    let mut target = None;
    let mut view = None;
    let mut theme = egui::ThemePreference::System;
    let mut screenshot = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("strata {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--view" => view = args.next().as_deref().and_then(View::parse),
            "--screenshot" => screenshot = args.next().map(PathBuf::from),
            "--theme" => {
                theme = match args.next().as_deref() {
                    Some("light") => egui::ThemePreference::Light,
                    Some("dark") => egui::ThemePreference::Dark,
                    _ => egui::ThemePreference::System,
                }
            }
            _ => target = Some(PathBuf::from(a)),
        }
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Strata")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([980.0, 620.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Strata",
        options,
        Box::new(move |cc| {
            let mut app = ui::StrataApp::new(cc, target, view, theme);
            app.screenshot = screenshot;
            Ok(Box::new(app))
        }),
    )
}
