//! Marge — a fast, cross-platform disk usage analyzer with smart suggestions.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ui;

// The core lives in the `marge` library; these imports let the UI refer to
// its modules by their short name: `crate::model`, `crate::scan`, …
use marge::analysis::{model, scan, stats, suggest};
use marge::browsers::{firefox, privacy, tabs};
use marge::cleaning::{autoclean, cleanup};
use marge::release::{selfupdate, update};
use marge::system::{self, fs, places, volume};
use marge::{apps, crash, format, i18n, models, notices, prefs, safety, video};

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
            format::size(r.freed),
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
    let Some(launch) = Launch::parse(std::env::args().skip(1)) else {
        return Ok(());
    };
    let options = eframe::NativeOptions {
        viewport: viewport(),
        ..Default::default()
    };
    eframe::run_native(
        "Marge",
        options,
        Box::new(move |cc| Ok(Box::new(launch.start(cc)))),
    )
}

/// What the command line asked for the window.
struct Launch {
    target: Option<PathBuf>,
    view: Option<View>,
    theme: Option<egui::ThemePreference>,
    screenshot: Option<PathBuf>,
    select_app: Option<String>,
    check_update: bool,
    ask_clean: bool,
    demo_report: bool,
    demo_clean: bool,
    demo_models: bool,
    lang: Option<i18n::Lang>,
}

impl Launch {
    /// Reads the arguments; `None` once an argument did its job without a
    /// window (help, version, icon export).
    fn parse(mut args: impl Iterator<Item = String>) -> Option<Launch> {
        let mut l = Launch {
            target: None,
            view: None,
            theme: None,
            screenshot: None,
            select_app: None,
            check_update: !update::disabled_by_env(),
            ask_clean: false,
            demo_report: false,
            demo_clean: false,
            demo_models: false,
            lang: None,
        };
        while let Some(a) = args.next() {
            match a.as_str() {
                "-h" | "--help" => {
                    println!("{USAGE}");
                    return None;
                }
                "-V" | "--version" => {
                    println!("Marge {}", update::build_label());
                    return None;
                }
                "--view" => l.view = args.next().as_deref().and_then(View::parse),
                "--screenshot" => l.screenshot = args.next().map(PathBuf::from),
                "--app" => l.select_app = args.next(),
                "--no-update-check" => l.check_update = false,
                "--ask-clean" => l.ask_clean = true,
                // Screenshots of the end of a video batch (docs).
                "--demo-batch-report" => l.demo_report = true,
                // Screenshots: the overview right after a cleanup (45 MB freed).
                "--demo-clean" => l.demo_clean = true,
                // Screenshots: the local AI models card, with example models.
                "--demo-models" => l.demo_models = true,
                // Checks the crash report end to end (docs/development.md).
                "--crash-test" => {
                    crash::note("--crash-test");
                    panic!("plantage d'essai demandé par --crash-test");
                }
                "--export-iconset" | "--export-iconset-dark" => {
                    export_iconset(&a, args.next());
                    return None;
                }
                "--lang" => l.lang = args.next().as_deref().and_then(i18n::Lang::parse),
                "--theme" => {
                    l.theme = Some(match args.next().as_deref() {
                        Some("light") => egui::ThemePreference::Light,
                        Some("dark") => egui::ThemePreference::Dark,
                        _ => egui::ThemePreference::System,
                    })
                }
                _ => l.target = Some(PathBuf::from(a)),
            }
        }
        Some(l)
    }

    /// Builds the application, with the start-up chores a screenshot skips.
    fn start(self, cc: &eframe::CreationContext<'_>) -> ui::MargeApp {
        let mut app = ui::MargeApp::new(cc, self.target, self.view, self.theme, self.lang);
        // Screenshots must not depend on what GitHub answers.
        if self.check_update && app.prefs.check_updates && self.screenshot.is_none() {
            app.check_for_update();
        }
        if self.screenshot.is_none() {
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
        app.ask_clean_on_start = self.ask_clean;
        if self.demo_clean {
            app.smart_done = Some((45 << 20, 0));
        }
        if self.demo_models {
            app.models = Some(ui::demo_models());
            app.models_demo = true;
        }
        if self.demo_report {
            app.batch_report = Some(ui::demo_batch_report());
        }
        app.screenshot = self.screenshot;
        app.preselect_app = self.select_app;
        app
    }
}

/// Writes the icon set (`flag` says light or dark) to `dir`. Used by `make
/// app-macos` to build Marge.icns with iconutil.
fn export_iconset(flag: &str, dir: Option<String>) {
    let style = if flag == "--export-iconset-dark" {
        ui::icons::IconStyle::Dark
    } else {
        ui::icons::IconStyle::Light
    };
    let dir = PathBuf::from(dir.unwrap_or_else(|| "Marge.iconset".into()));
    if let Err(e) = ui::icons::export_iconset(&dir, style) {
        eprintln!("icônes impossibles à écrire : {e}");
        std::process::exit(1);
    }
}

/// The main window: transparent title bar on macOS, like native Mac apps.
fn viewport() -> egui::ViewportBuilder {
    let viewport = egui::ViewportBuilder::default()
        .with_title("Marge")
        .with_app_id("marge")
        .with_icon(ui::icons::window_icon(ui::icons::IconStyle::Light))
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([860.0, 600.0]);
    if cfg!(target_os = "macos") {
        // Content runs under a transparent title bar, like native Mac apps.
        viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
    } else {
        viewport
    }
}
