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

use super::MargeApp;
use super::app::{Phase, View};

/// Temporary folder inside the project (hence inside the user's home, where
/// Marge's safety rules allow deletion).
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

fn start(target: &Path, view: View) -> Harness<'static, MargeApp> {
    let target = target.to_path_buf();
    Harness::builder()
        .with_size([1360.0, 860.0])
        .build_eframe(move |cc| {
            // The labels looked for below are French.
            MargeApp::new(
                cc,
                Some(target),
                Some(view),
                Some(ThemePreference::Light),
                Some(marge::i18n::Lang::Fr),
            )
        })
}

/// Step until `done` holds, or fail after a few seconds.
fn wait_until(h: &mut Harness<'_, MargeApp>, what: &str, done: impl Fn(&MargeApp) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done(h.state()) {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        h.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    h.run_steps(3);
}

fn wait_for_analysis(h: &mut Harness<'_, MargeApp>) {
    wait_until(h, "scan and analysis", |app| {
        matches!(app.phase, Phase::Ready) && !app.analyzing
    });
}

#[test]
fn scans_then_navigates_with_the_sidebar() {
    let dir = sample_folder();
    let mut h = start(dir.path(), View::Summary);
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

    h.key_press_modifiers(Modifiers::COMMAND, Key::Num2);
    h.run_steps(3);
    assert_eq!(h.state().view, View::Summary);

    h.key_press_modifiers(Modifiers::COMMAND, Key::F);
    h.run_steps(3);
    assert_eq!(h.state().view, View::Files);

    // The Analysis section reopens on its last tab.
    h.key_press_modifiers(Modifiers::COMMAND, Key::Num4);
    h.run_steps(3);
    assert_eq!(h.state().view, View::Settings);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Num2);
    h.run_steps(3);
    assert_eq!(h.state().view, View::Files);

    h.key_press_modifiers(Modifiers::COMMAND, Key::B);
    h.run_steps(3);
    assert!(h.state().sidebar_collapsed);
}

#[test]
fn files_are_hidden_until_the_filter_is_widened() {
    let dir = sample_folder();
    let mut h = start(dir.path(), View::Files);
    wait_for_analysis(&mut h);

    // Small, fresh files: the careful default lists none of them.
    h.get_by_label("Aucun fichier ne correspond");
    assert!(h.query_by_label("film.mkv").is_none());

    h.get_by_label("Tout afficher").click();
    h.run_steps(3);
    h.get_by_label("film.mkv");
    h.get_by_label("4 fichiers");
}

#[test]
fn file_search_filters_the_table() {
    let dir = sample_folder();
    let mut h = start(dir.path(), View::Files);
    wait_for_analysis(&mut h);
    h.state_mut().filter = crate::ui::views::FileFilter::all();
    h.run_steps(3);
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
        .and_then(|t| t.find(&marge::util::canonical(&film).expect("path")));
    let id = id.expect("film in tree");
    h.state_mut().ask_trash(vec![id], "« film.mkv »");
    h.run_steps(3);
    h.get_by_label("Mettre à la corbeille ?");

    h.get_by_label("Annuler").click();
    h.run_steps(3);
    assert!(h.state().pending_trash.is_none());
    assert!(film.exists(), "cancel never deletes");
}

/// A file changed after the scan is never trashed, even once confirmed:
/// what the user saw (a duplicate, an old file) may no longer be true.
#[test]
fn a_file_modified_since_the_scan_stays_in_place() {
    let dir = sample_folder();
    let film = dir.path().join("film.mkv");
    let mut h = start(dir.path(), View::Files);
    wait_for_analysis(&mut h);
    let id = h
        .state()
        .tree
        .as_ref()
        .and_then(|t| t.find(&marge::util::canonical(&film).expect("path")))
        .expect("film in tree");

    // Modified after the scan (another time than the scanned one).
    let later = std::time::SystemTime::now() + Duration::from_secs(3600);
    std::fs::File::options()
        .write(true)
        .open(&film)
        .and_then(|f| f.set_times(std::fs::FileTimes::new().set_modified(later)))
        .expect("touch");

    h.state_mut().ask_trash(vec![id], "« film.mkv »");
    h.run_steps(3);
    h.get_by_label("Mettre à la corbeille").click();
    h.run_steps(3);
    assert!(film.exists(), "changed file left in place");
    let toast = h
        .state()
        .toast
        .as_ref()
        .map(|t| t.0.clone())
        .unwrap_or_default();
    assert!(toast.contains("modifié depuis l'analyse"), "{toast}");
}

#[test]
fn unreadable_target_shows_the_error_on_the_location_chooser() {
    let dir = sample_folder();
    let missing = dir.path().join("n-existe-pas");
    let mut h = start(&missing, View::Summary);
    wait_until(&mut h, "scan failure", |app| app.error.is_some());

    assert!(matches!(h.state().phase, Phase::Home));
    h.get_by_label("Que voulez-vous analyser ?");
    h.get_by_label("Autre emplacement…");
    h.get_by_label_contains("Analyse impossible");
    assert!(h.state().error.as_ref().is_some_and(|e| e.path().is_some()));
}

#[test]
fn overview_settings_and_apps_open_without_a_scan() {
    let dir = sample_folder();
    let missing = dir.path().join("n-existe-pas");
    let mut h = start(&missing, View::Summary);
    wait_until(&mut h, "scan failure", |app| app.error.is_some());

    h.get_by_label("Vue d'ensemble").click();
    h.run_steps(3);
    assert_eq!(h.state().view, View::Overview);
    h.get_by_label("Pour un système en forme");
    h.get_by_label("Navigateurs");

    h.get_by_label("Réglages").click();
    h.run_steps(3);
    assert_eq!(h.state().view, View::Settings);
    h.get_by_label("Raccourcis clavier");

    // Analysis without a scan asks where to look.
    h.get_by_label("Analyse").click();
    h.run_steps(3);
    h.get_by_label("Que voulez-vous analyser ?");
}

#[test]
fn a_newer_release_shows_in_the_sidebar_and_settings() {
    use marge::release::update::{Release, Version};

    let dir = sample_folder();
    let mut h = start(dir.path(), View::Overview);
    wait_for_analysis(&mut h);
    assert!(
        h.query_by_label("Marge 9.0.0 disponible").is_none(),
        "no check in tests"
    );

    h.state_mut().update = Some(Release {
        version: Version(9, 0, 0),
    });
    h.run_steps(3);
    h.get_by_label("Marge 9.0.0 disponible");

    h.state_mut().set_view(View::Settings);
    h.run_steps(3);
    h.get_by_label("Marge 9.0.0 est disponible");
}

#[test]
fn trashing_several_files_needs_the_list_checked() {
    let dir = sample_folder();
    let film = dir.path().join("film.mkv");
    let notes = dir.path().join("notes.txt");
    let mut h = start(dir.path(), View::Files);
    wait_for_analysis(&mut h);

    let ids: Vec<_> = [&film, &notes]
        .iter()
        .filter_map(|p| {
            let p = marge::util::canonical(p).ok()?;
            h.state().tree.as_ref()?.find(&p)
        })
        .collect();
    assert_eq!(ids.len(), 2);
    h.state_mut().ask_trash(ids, "Fichiers filtrés");
    h.run_steps(3);

    // The red button does nothing until the box is ticked.
    h.get_by_label("Mettre à la corbeille").click();
    h.run_steps(3);
    assert!(h.state().pending_trash.is_some(), "not confirmed yet");
    assert!(film.exists() && notes.exists());

    h.get_by_label("J'ai vérifié la liste de ces 2 éléments")
        .click();
    h.run_steps(3);
    assert!(
        h.state()
            .pending_trash
            .as_ref()
            .is_some_and(|p| p.acknowledged)
    );
    h.get_by_label("Annuler").click();
    h.run_steps(3);
    assert!(film.exists() && notes.exists(), "cancel never deletes");
}

/// Fake caches, so that the cleanup card does not depend on this machine.
fn fake_caches() -> Vec<marge::cleaning::cleanup::Target> {
    use marge::cleaning::cleanup::{Group, Target};
    let t = |group, label: &str, size| Target {
        group,
        label: label.into(),
        id: "npm",
        paths: Vec::new(),
        size,
        files: 3,
        blocked: false,
        note: "",
    };
    vec![
        t(Group::Browser, "Firefox", 1_000_000_000),
        t(Group::Developer, "npm", 2_000_000_000),
    ]
}

#[test]
fn cleanup_says_what_the_weekly_run_empties_before_enabling() {
    let dir = sample_folder();
    let missing = dir.path().join("n-existe-pas");
    let mut h = start(&missing, View::Settings);
    wait_until(&mut h, "cleanup and schedule", |app| {
        app.cleanup.is_some() && app.autoclean.is_some() && !app.cleanup_busy
    });
    h.state_mut().cleanup = Some(fake_caches());
    h.state_mut().autoclean = Some(marge::cleaning::autoclean::Status::default());
    h.run_steps(3);

    h.get_by_label("Nettoyage automatique");
    h.get_by_label("Désactivé");
    h.get_by_label_contains("Marge videra en arrière-plan ces caches");
    h.get_by_label_contains("Go aujourd'hui");
    h.get_by_label_contains("Jamais touchés : la corbeille, les navigateurs");
    // Never clicked here: it would schedule a real job on this machine.
    h.get_by_label("Activer le nettoyage chaque semaine");

    h.state_mut().autoclean = Some(marge::cleaning::autoclean::Status {
        enabled: true,
        last: None,
    });
    h.run_steps(3);
    h.get_by_label("Activé");
    h.get_by_label("Premier passage dimanche prochain.");
    h.get_by_label_contains("Nettoyer maintenant");
    h.get_by_label("Désactiver");
}

#[test]
fn overview_advises_to_turn_the_weekly_cleanup_on() {
    let dir = sample_folder();
    let missing = dir.path().join("n-existe-pas");
    let mut h = start(&missing, View::Overview);
    wait_until(&mut h, "caches and schedule", |app| {
        app.cleanup.is_some() && !app.cleanup_busy && app.autoclean.is_some()
    });
    h.state_mut().cleanup = Some(fake_caches());
    h.state_mut().autoclean = Some(marge::cleaning::autoclean::Status::default());
    h.run_steps(3);

    h.get_by_label("Les caches reviennent toujours");
    // Never clicked here: it would schedule a real job on this machine.
    h.get_by_label("Activer");
}

#[test]
fn smart_cleanup_shows_the_total_then_asks_before_cleaning() {
    let dir = sample_folder();
    let mut h = start(dir.path(), View::Overview);
    wait_for_analysis(&mut h);
    wait_until(&mut h, "caches measured", |app| {
        app.cleanup.is_some() && !app.cleanup_busy && app.autoclean.is_some()
    });
    h.state_mut().cleanup = Some(fake_caches());
    h.state_mut().autoclean = Some(marge::cleaning::autoclean::Status::default());
    h.run_steps(3);

    // 1 GB of Firefox cache + 2 GB of npm cache.
    h.get_by_label("LIBÉRABLE SANS RISQUE");
    h.get_by_label_contains("Caches des navigateurs · 1,0\u{a0}Go");
    h.get_by_label_contains("Nettoyer 3,0\u{a0}Go…").click();
    h.run_steps(3);

    // Permission first: everything listed and ticked, the weekly option off.
    h.get_by_label("Nettoyer 3,0\u{a0}Go ?");
    // In the dialog, and on the browsers card behind it.
    assert!(h.query_all_by_label("Firefox").count() >= 2);
    h.get_by_label("npm");
    h.get_by_label_contains("Fermez les navigateurs cochés");
    let plan = h.state().pending_smart.as_ref().expect("dialog open");
    assert!(plan.items.iter().all(|(_, on)| *on) && !plan.weekly);

    // Never confirmed here: it would empty this machine's caches.
    h.get_by_label("Annuler").click();
    h.run_steps(3);
    assert!(h.state().pending_smart.is_none());
    assert!(!h.state().smart_cleaning, "cancel never cleans");
}

#[test]
fn closing_tabs_shows_them_and_says_where_they_are_saved() {
    use marge::browsers::tabs::{Browser, Tab};

    let dir = sample_folder();
    let missing = dir.path().join("n-existe-pas");
    let mut h = start(&missing, View::Overview);
    wait_until(&mut h, "caches measured", |app| {
        app.cleanup.is_some() && !app.cleanup_busy && app.autoclean.is_some()
    });
    // Let the real "which browsers are open" check land before faking it.
    let settle = Instant::now() + Duration::from_secs(3);
    while Instant::now() < settle {
        h.step();
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut caches = fake_caches();
    caches[0].label = "Google Chrome".into();
    h.state_mut().cleanup = Some(caches);
    h.state_mut().privacy = Some(Vec::new());
    h.state_mut().browsers = vec![Browser::Chrome];
    h.run_steps(3);
    h.get_by_label("Google Chrome");
    h.get_by_label("ouvert");
    h.get_by_label_contains("Fermez d'abord : Google Chrome");
    // Never clicked here: it would read this machine's real tabs.
    h.get_by_label_contains("Ranger les onglets…");

    let tab = |t: &str| Tab {
        url: format!("https://{t}.example"),
        title: t.into(),
    };
    h.state_mut().pending_tabs = Some((Browser::Chrome, vec![tab("Recette"), tab("Billets")]));
    h.run_steps(3);
    h.get_by_label("Fermer 2 onglet(s) de Google Chrome ?");
    h.get_by_label("Recette");
    h.get_by_label_contains("Documents › Marge");
    // Never confirmed here: it would close this machine's Chrome windows.
    h.get_by_label("Annuler").click();
    h.run_steps(3);
    assert!(h.state().pending_tabs.is_none());
    assert!(h.state().tabs_busy.is_none(), "cancel closes nothing");

    // Firefox quits: the dialog says it may reopen the same tabs.
    h.state_mut().pending_tabs = Some((Browser::Firefox, vec![tab("Carte")]));
    h.run_steps(3);
    h.get_by_label("Fermer 1 onglet(s) de Firefox ?");
    h.get_by_label_contains("Firefox se ferme");
    h.get_by_label_contains("session que Firefox enregistre");
    h.get_by_label("Annuler").click();
    h.run_steps(3);
    assert!(h.state().pending_tabs.is_none());
}

#[test]
fn a_crash_report_is_shown_once_then_set_aside() {
    let dir = sample_folder();
    let reports = dir.path().join("crashes");
    let path = marge::crash::write_in(&reports, "2026-11-26 21h00", "Erreur : essai\n")
        .expect("report written");
    let mut h = start(dir.path(), View::Overview);
    h.state_mut().crash = marge::crash::pending_in(&reports, dir.path());
    h.run_steps(3);
    h.get_by_label("Marge s'est fermée de façon inattendue");
    h.get_by_label_contains("Erreur : essai");
    h.get_by_label("Signaler sur GitHub…");
    // Never clicked here: it would open a browser.
    h.get_by_label_contains("Ignorer").click();
    h.run_steps(3);
    assert!(h.state().crash.is_none());
    assert!(!path.exists(), "marked as seen");
    assert!(marge::crash::pending_in(&reports, dir.path()).is_none());
}

#[test]
fn video_batch_is_confirmed_then_followed() {
    use marge::analysis::suggest::{Action, Item, Kind, Suggestion};
    use marge::video::transcode::{Control, QUARANTINE, Quarantine, Queue};

    let dir = sample_folder();
    let mut h = start(dir.path(), View::Suggestions);
    wait_for_analysis(&mut h);
    let tree = h.state().tree.clone().expect("tree");
    let film = tree.find(&dir.path().join("film.mkv")).expect("film");
    h.state_mut().ffprobe = true;
    h.state_mut().suggestions = vec![Suggestion::new(
        Kind::CompressVideo,
        "Vidéos à recompresser (H.265/HEVC)",
        "Détail".into(),
        Action::Script,
        vec![Item {
            node: film,
            note: String::new(),
            savings: 2 << 20,
            command: Some("ffmpeg …".into()),
        }],
    )];
    h.state_mut().open_suggestion.insert(0);
    h.run_steps(5);

    // Never launched here: it would encode for real.
    h.get_by_label_contains("Optimiser automatiquement…")
        .click();
    h.run_steps(3);
    assert!(h.state().pending_batch.is_some());
    h.get_by_label("Optimiser 1 vidéo(s) ?");
    h.get_by_label_contains(QUARANTINE);
    h.get_by_label_contains("même nom en .mp4");
    h.get_by_label_contains("Logiciel (x265)");
    h.get_by_label("Annuler").click();
    h.run_steps(3);
    assert!(h.state().pending_batch.is_none());
    assert!(h.state().batch.is_none(), "cancel starts nothing");

    // A running batch: banner and sidebar.
    h.state_mut().batch = Some(super::app::videos::Batch {
        control: std::sync::Arc::new(Control::default()),
        total: 5,
        index: 1,
        name: "Show - S01E02.mkv".into(),
        fraction: 0.4,
        root: dir.path().to_path_buf(),
        done: vec![("Show - S01E01.mp4".into(), 700 << 20)],
        saved: 700 << 20,
        skipped: Vec::new(),
        stopping: false,
        sizes: vec![1 << 30; 5],
        started: Instant::now(),
        meter: Default::default(),
    });
    h.run_steps(3);
    h.get_by_label("Optimisation des vidéos · 2/5");
    h.get_by_label("Vidéos 2/5 · 28 %");
    h.get_by_label("Temps restant");
    h.get_by_label("estimation…");
    h.get_by_label_contains("Arrêter après celle-ci").click();
    h.run_steps(3);
    assert!(h.state().batch.as_ref().is_some_and(|b| b.stopping));

    // The end is announced in a window that stays until closed.
    h.state_mut()
        .on_batch(marge::video::transcode::Event::Done(Err((
            dir.path().join("Show - S01E02.mkv"),
            "gain trop faible".into(),
        ))));
    h.state_mut()
        .on_batch(marge::video::transcode::Event::Finished(Vec::new()));
    h.run_steps(3);
    assert!(h.state().batch.is_none());
    h.get_by_label("Optimisation terminée");
    h.get_by_label_contains("1 vidéo(s) optimisée(s)");
    h.get_by_label_contains("Show - S01E01.mp4");
    h.get_by_label_contains("Show - S01E02.mkv — gain trop faible");
    h.get_by_label_contains("Les originaux sont dans");
    h.get_by_label("Fermer").click();
    h.run_steps(3);
    assert!(h.state().batch_report.is_none());

    // An interrupted batch, and originals kept for more than 30 days.
    h.state_mut().resume_batch = Some(Queue {
        root: dir.path().to_path_buf(),
        encoder: marge::analysis::suggest::video::Encoder::Software,
        videos: vec![dir.path().join("film.mkv")],
    });
    h.state_mut().quarantines = vec![Quarantine {
        path: dir.path().join(QUARANTINE),
        since: marge::util::now() - 40 * 86_400,
        size: 3 << 30,
        files: 4,
    }];
    h.run_steps(3);
    h.get_by_label("Optimisation interrompue : 1 vidéo(s) restante(s)");
    h.get_by_label_contains("Les 30 jours sont passés");
    h.get_by_label_contains("Vider…").click();
    h.run_steps(3);
    h.get_by_label("Supprimer définitivement 4 original(aux) ?");
    // Never confirmed here.
    h.get_by_label("Annuler").click();
    h.run_steps(3);
    assert!(h.state().pending_purge.is_none());
    h.get_by_label("Abandonner").click();
    h.run_steps(3);
    assert!(h.state().resume_batch.is_none());
}

/// Launches a real batch from the interface on a generated clip:
/// `cargo test --bin Marge real_video_batch -- --ignored`.
#[test]
#[ignore = "needs ffmpeg; writes Marge's real queue and registry files"]
fn real_video_batch() {
    let dir = sample_folder();
    let clip = dir.path().join("Show - S01E01.mkv");
    let ok = std::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=1280x720:rate=25",
        ])
        .args(["-t", "3", "-c:v", "libx264", "-b:v", "20M"])
        .arg(&clip)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok);
    let mut h = start(dir.path(), View::Suggestions);
    wait_for_analysis(&mut h);
    let node = h
        .state()
        .tree
        .as_ref()
        .and_then(|t| t.find(&clip))
        .expect("clip");
    h.state_mut().ask_batch(vec![(node, 1)]);
    h.run_steps(3);
    h.get_by_label("Lancer l'optimisation").click();
    h.run_steps(3);
    assert!(h.state().batch.is_some());
    wait_until(&mut h, "batch done", |app| app.batch.is_none());
    let kept = dir.path().join(marge::video::transcode::QUARANTINE);
    assert!(dir.path().join("Show - S01E01.mp4").exists());
    assert!(kept.join("Show - S01E01.mkv").exists());
    assert!(
        h.state()
            .tree
            .as_ref()
            .is_some_and(|t| t.find(&clip).is_none()),
        "tree updated"
    );
    let report = h.state().batch_report.as_ref().expect("end announced");
    assert_eq!(report.done.len(), 1);
    assert_eq!(report.title(), "Optimisation terminée");
    wait_until(&mut h, "originals measured", |app| {
        app.quarantines.iter().any(|q| q.path == kept)
    });
    let q = h
        .state()
        .quarantines
        .iter()
        .find(|q| q.path == kept)
        .cloned()
        .expect("kept");
    assert!(marge::video::transcode::purge(&q).is_empty());
}
