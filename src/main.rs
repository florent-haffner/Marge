//! Strata — a fast, cross-platform disk usage analyzer with smart suggestions.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ui;

// The core lives in the `strata` library; these imports let the UI refer to
// it as `crate::model`, `crate::scan`, …
use strata::{apps, cleanup, fs, model, places, safety, scan, stats, suggest, util, volume};

use std::path::PathBuf;

use ui::app::View;

const USAGE: &str = "Usage : Strata [DOSSIER] [--view overview|explorer|files|suggestions|cleanup|apps] [--app NOM] [--theme system|light|dark]";

fn main() -> eframe::Result {
    let mut target = None;
    let mut view = None;
    let mut theme = egui::ThemePreference::System;
    let mut screenshot = None;
    let mut select_app = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("Strata {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--view" => view = args.next().as_deref().and_then(View::parse),
            "--screenshot" => screenshot = args.next().map(PathBuf::from),
            "--app" => select_app = args.next(),
            "--export-iconset" => {
                // Used by `make app-macos` to build Strata.icns with iconutil.
                let dir = PathBuf::from(args.next().unwrap_or_else(|| "Strata.iconset".into()));
                if let Err(e) = ui::icons::export_iconset(&dir) {
                    eprintln!("icônes impossibles à écrire : {e}");
                    std::process::exit(1);
                }
                return Ok(());
            }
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

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Strata")
        .with_app_id("strata")
        .with_icon(ui::icons::window_icon())
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([860.0, 600.0]);
    if cfg!(target_os = "macos") {
        // Content runs under a transparent title bar, like native Mac apps.
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Strata",
        options,
        Box::new(move |cc| {
            let mut app = ui::StrataApp::new(cc, target, view, theme);
            app.screenshot = screenshot;
            app.preselect_app = select_app;
            Ok(Box::new(app))
        }),
    )
}
