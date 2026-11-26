//! End-to-end tests of the interface, run headless with `egui_kittest`.
//!
//! Each test starts the real application on a small temporary folder, waits
//! for the scan and the analysis, then clicks and types like a user would,
//! finding widgets by their accessible label.

use std::path::Path;
use std::time::{Duration, Instant};

use egui::{Key, Modifiers, ThemePreference};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::StrataApp;
use super::app::{Phase, View};

/// Temporary folder inside the project (hence inside the user's home, where
/// Strata's safety rules allow deletion).
fn sample_folder() -> tempfile::TempDir {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-tmp");
    std::fs::create_dir_all(&base).expect("test directory");
    let dir = tempfile::tempdir_in(base).expect("temporary folder");
    let root = dir.path();
    std::fs::create_dir_all(root.join("projet/node_modules/lib")).expect("folders");
    std::fs::write(root.join("projet/package.json"), "{}").expect("file");
    std::fs::write(
        root.join("projet/node_modules/lib/x.js"),
        vec![7u8; 2 << 20],
    )
    .expect("file");
    std::fs::write(root.join("film.mkv"), vec![1u8; 3 << 20]).expect("file");
    std::fs::write(root.join("notes.txt"), b"bonjour").expect("file");
    dir
}

fn start(target: &Path, view: View) -> Harness<'static, StrataApp> {
    let target = target.to_path_buf();
    Harness::builder()
        .with_size([1360.0, 860.0])
        .build_eframe(move |cc| {
            StrataApp::new(cc, Some(target), Some(view), ThemePreference::Light)
        })
}

/// Step until `done` holds, or fail after a few seconds.
fn wait_until(h: &mut Harness<'_, StrataApp>, what: &str, done: impl Fn(&StrataApp) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done(h.state()) {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        h.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    h.run_steps(3);
}

fn wait_for_analysis(h: &mut Harness<'_, StrataApp>) {
    wait_until(h, "scan and analysis", |app| {
        matches!(app.phase, Phase::Ready) && !app.analyzing
    });
}

#[test]
fn scans_then_navigates_with_the_sidebar() {
    let dir = sample_folder();
    let mut h = start(dir.path(), View::Overview);
    wait_for_analysis(&mut h);

    let tree = h.state().tree.clone().expect("scanned tree");
    assert_eq!(tree.root().files, 4);
    h.get_by_label("Taille totale");
    h.get_by_label("Répartition par type");
    h.get_by_label("Espace disque");
    h.get_by_label("Ce dossier · 5,2\u{a0}Mo");

    h.get_by_label("Explorateur").click();
    h.run_steps(3);
    assert_eq!(h.state().view, View::Explorer);
    h.get_by_label("film.mkv");

    h.get_by_label("Suggestions").click();
    h.run_steps(3);
    assert_eq!(h.state().view, View::Suggestions);
    h.get_by_label("Caches et artefacts de build régénérables");
}

#[test]
fn keyboard_shortcuts_switch_views() {
    let dir = sample_folder();
    let mut h = start(dir.path(), View::Overview);
    wait_for_analysis(&mut h);

    h.key_press_modifiers(Modifiers::COMMAND, Key::Num3);
    h.run_steps(3);
    assert_eq!(h.state().view, View::Files);

    h.key_press_modifiers(Modifiers::COMMAND, Key::B);
    h.run_steps(3);
    assert!(h.state().sidebar_collapsed);
}

#[test]
fn file_search_filters_the_table() {
    let dir = sample_folder();
    let mut h = start(dir.path(), View::Files);
    wait_for_analysis(&mut h);
    h.get_by_label("film.mkv");

    h.state_mut().filter.text = "notes".into();
    h.run_steps(3);
    h.get_by_label("notes.txt");
    assert!(h.query_by_label("film.mkv").is_none(), "filtered out");
    h.get_by_label("1 fichiers");
}

#[test]
fn trash_asks_for_confirmation_and_cancel_keeps_the_file() {
    let dir = sample_folder();
    let film = dir.path().join("film.mkv");
    let mut h = start(dir.path(), View::Files);
    wait_for_analysis(&mut h);

    let id = h
        .state()
        .tree
        .as_ref()
        .and_then(|t| t.find(&film.canonicalize().expect("path")));
    let id = id.expect("film in tree");
    h.state_mut().ask_trash(vec![id], "« film.mkv »");
    h.run_steps(3);
    h.get_by_label("Mettre à la corbeille ?");

    h.get_by_label("Annuler").click();
    h.run_steps(3);
    assert!(h.state().pending_trash.is_none());
    assert!(film.exists(), "cancel never deletes");
}

#[test]
fn unreadable_target_shows_the_error_on_the_welcome_screen() {
    let dir = sample_folder();
    let missing = dir.path().join("n-existe-pas");
    let mut h = start(&missing, View::Overview);
    wait_until(&mut h, "scan failure", |app| app.error.is_some());

    assert!(matches!(h.state().phase, Phase::Home));
    h.get_by_label("Où passe ton espace disque ?");
    h.get_by_label("Espace disque");
    assert!(h.state().error.as_ref().is_some_and(|e| e.path().is_some()));
}

#[test]
fn cleanup_and_apps_open_without_a_scan() {
    let dir = sample_folder();
    let missing = dir.path().join("n-existe-pas");
    let mut h = start(&missing, View::Overview);
    wait_until(&mut h, "scan failure", |app| app.error.is_some());

    h.get_by_label("Nettoyage").click();
    h.run_steps(3);
    assert_eq!(h.state().view, View::Cleanup);
    h.get_by_label("Corbeille et caches qui se régénèrent seuls. Cookies, mots de passe et historiques ne sont jamais touchés.");
}
