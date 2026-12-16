//! Marge — a fast, cross-platform disk usage analyzer with smart suggestions.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ui;

// The core lives in the `marge` library; these imports let the UI refer to
// its modules by their short name: `crate::model`, `crate::scan`, …
use marge::analysis::{model, scan, stats, suggest};
use marge::browsers::{firefox, privacy, tabs};
use marge::cleaning::{autoclean, cleanup};
use marge::release::{selfupdate, update};
use marge::system::{fs, places, volume};
use marge::{apps, crash, i18n, models, notices, prefs, safety, util, video};

use std::path::PathBuf;

use ui::app::View;

const USAGE: &str = "Usage : Marge [DOSSIER] [--view overview|summary|explorer|files|suggestions|apps|settings] [--app NOM] [--theme system|light|dark] [--lang fr|en|it|de] [--no-update-check]\n       Marge --mcp   (serveur MCP sur l'entrée et la sortie standard, lecture seule)";

fn main() -> eframe::Result {
    crash::install();
    // Started by the system scheduler: clean, report, and exit without a window.
    if std::env::args().any(|a| a == autoclean::ARGUMENT) {
        let r = autoclean::run();
        println!(
            "Marge : {} libérés, {} échec(s)",
            util::size(r.freed),
            r.failed
        );
        std::process::exit(i32::from(r.failed > 0));
    }
    // Started by an AI assistant: serve MCP on stdin / stdout, no window.
    if std::env::args().any(|a| a == "--mcp") {
        if let Err(e) = marge::mcp::run() {
            eprintln!("serveur MCP arrêté : {e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let mut target = None;
    let mut view = None;
    let mut theme = None;
    let mut screenshot = None;
    let mut select_app = None;
    let mut check_update = !update::disabled_by_env();
    let mut ask_clean = false;
    let mut demo_report = false;
    let mut demo_clean = false;
    let mut demo_models = false;
    let mut lang = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("Marge {}", update::build_label());
                return Ok(());
            }
            "--view" => view = args.next().as_deref().and_then(View::parse),
            "--screenshot" => screenshot = args.next().map(PathBuf::from),
            "--app" => select_app = args.next(),
            "--no-update-check" => check_update = false,
            "--ask-clean" => ask_clean = true,
            // Screenshots of the end of a video batch (docs).
            "--demo-batch-report" => demo_report = true,
            // Screenshots: the overview right after a cleanup (45 MB freed).
            "--demo-clean" => demo_clean = true,
            // Screenshots: the local AI models card, with example models.
            "--demo-models" => demo_models = true,
            // Checks the crash report end to end (docs/development.md).
            "--crash-test" => {
                crash::note("--crash-test");
                panic!("plantage d'essai demandé par --crash-test");
            }
            "--export-iconset" | "--export-iconset-dark" => {
                // Used by `make app-macos` to build Marge.icns with iconutil.
                let style = if a == "--export-iconset-dark" {
                    ui::icons::IconStyle::Dark
                } else {
                    ui::icons::IconStyle::Light
                };
                let dir = PathBuf::from(args.next().unwrap_or_else(|| "Marge.iconset".into()));
                if let Err(e) = ui::icons::export_iconset(&dir, style) {
                    eprintln!("icônes impossibles à écrire : {e}");
                    std::process::exit(1);
                }
                return Ok(());
            }
            "--lang" => lang = args.next().as_deref().and_then(i18n::Lang::parse),
            "--theme" => {
                theme = Some(match args.next().as_deref() {
                    Some("light") => egui::ThemePreference::Light,
                    Some("dark") => egui::ThemePreference::Dark,
                    _ => egui::ThemePreference::System,
                })
            }
            _ => target = Some(PathBuf::from(a)),
        }
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Marge")
        .with_app_id("marge")
        .with_icon(ui::icons::window_icon(ui::icons::IconStyle::Light))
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
        "Marge",
        options,
        Box::new(move |cc| {
            let mut app = ui::MargeApp::new(cc, target, view, theme, lang);
            // Screenshots must not depend on what GitHub answers.
            if check_update && app.prefs.check_updates && screenshot.is_none() {
                app.check_for_update();
            }
            if screenshot.is_none() {
                // What the last update left behind (old Windows executable, download).
                selfupdate::clean_previous();
                firefox::purge_backups();
                app.repair_autoclean();
                app.crash = crash::pending();
                // An interrupted batch is offered again; its leftovers go.
                video::clean_temp();
                app.resume_batch = video::queue_file().and_then(|f| video::saved_queue(&f));
                app.refresh_quarantines();
            }
            app.ask_clean_on_start = ask_clean;
            if demo_clean {
                app.smart_done = Some((45 << 20, 0));
            }
            if demo_models {
                app.models = Some(ui::demo_models());
                app.models_demo = true;
            }
            if demo_report {
                app.batch_report = Some(ui::demo_batch_report());
            }
            app.screenshot = screenshot;
            app.preselect_app = select_app;
            Ok(Box::new(app))
        }),
    )
}
