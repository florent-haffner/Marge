//! Weekly automatic cleanup of the caches that rebuild themselves.
//!
//! The system scheduler runs `Marge --auto-clean` once a week, in the
//! background: a launchd agent on macOS (a missed run happens at wake-up), a
//! systemd user timer on Linux, a scheduled task on Windows. Only the
//! developer caches of [`cleanup`](crate::cleaning::cleanup) are emptied: never the
//! trash, never browsers (they must be closed first), never documents. Each
//! run writes its outcome to a small file that the interface reads back.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::cleaning::cleanup::{self, Group, Target};
#[cfg(not(windows))]
use crate::system::places::home;
use crate::{Error, Result, safety};

/// Argument the scheduler passes to run a cleanup without a window.
pub const ARGUMENT: &str = "--auto-clean";
/// Stable name of the scheduled job (launchd label, systemd unit stem, task).
pub const JOB: &str = "io.github.florent-haffner.marge.auto-clean";
/// Names of the job under the application's former names (Strata, then
/// Relief): removed (and replaced by [`JOB`]) when found.
pub const LEGACY_JOBS: [&str; 2] = [
    "io.github.florent-haffner.strata.auto-clean",
    "io.github.florent-haffner.relief.auto-clean",
];
/// When it runs, in words, for the interface.
pub fn when() -> &'static str {
    crate::i18n::tr("chaque dimanche à midi (ou au réveil de l'ordinateur s'il dormait)")
}

/// The targets an automatic run empties: developer caches only, plus old
/// temporary files on Windows, which unlike macOS and Linux keeps them forever.
pub fn targets(all: &[Target]) -> Vec<&Target> {
    all.iter()
        .filter(|t| t.group == Group::Developer || cfg!(windows) && t.group == Group::Temp)
        .collect()
}

/// Outcome of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    /// Unix seconds.
    pub at: i64,
    pub freed: u64,
    pub failed: usize,
}

impl Report {
    fn encode(&self) -> String {
        format!(
            "at={} freed={} failed={}\n",
            self.at, self.freed, self.failed
        )
    }

    fn decode(s: &str) -> Option<Self> {
        let mut r = Report {
            at: 0,
            freed: 0,
            failed: 0,
        };
        for kv in s.split_whitespace() {
            let (k, v) = kv.split_once('=')?;
            match k {
                "at" => r.at = v.parse().ok()?,
                "freed" => r.freed = v.parse().ok()?,
                "failed" => r.failed = v.parse().ok()?,
                _ => {}
            }
        }
        (r.at > 0).then_some(r)
    }
}

/// Whether the weekly run is scheduled, and how the last one went.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub enabled: bool,
    pub last: Option<Report>,
}

pub fn status() -> Status {
    Status {
        enabled: scheduler::installed(),
        last: last_report(),
    }
}

/// Empties every developer cache now, records the outcome and returns it.
/// This is what the scheduler runs.
pub fn run() -> Report {
    let all = cleanup::discover();
    let mut report = Report {
        at: crate::format::now(),
        freed: 0,
        failed: 0,
    };
    for t in targets(&all) {
        report.failed += cleanup::empty(t).len();
        report.freed += cleanup::freed(t);
    }
    if let Some(path) = report_path() {
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, report.encode()));
        if let Err(e) = written {
            eprintln!("{} : {e}", path.display());
        }
    }
    report
}

/// Schedules the weekly run of `exe` (replacing any previous schedule).
pub fn enable(exe: &Path) -> Result<()> {
    scheduler::install(exe)
}

/// Removes the schedule. Nothing else is touched.
pub fn disable() -> Result<()> {
    scheduler::uninstall()
}

/// When the weekly run is scheduled for another copy of Marge (moved,
/// updated, rebuilt elsewhere), points it at `exe` again.
pub fn repair(exe: &Path) -> Result<()> {
    if scheduler::remove_legacy()? {
        return scheduler::install(exe);
    }
    if scheduler::installed() && !scheduler::targets(exe) {
        scheduler::install(exe)?;
    }
    Ok(())
}

/// The executable the scheduler should start: the AppImage itself rather than
/// its temporary mount point, the running binary otherwise.
pub fn current_exe() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
}

fn last_report() -> Option<Report> {
    Report::decode(&std::fs::read_to_string(report_path()?).ok()?)
}

/// Where each run records its outcome: Marge's own folder, per platform.
fn report_path() -> Option<PathBuf> {
    Some(crate::system::places::log_dir()?.join("auto-clean.txt"))
}

/// Runs a scheduler command; a non-zero exit is an error.
#[cfg_attr(windows, allow(dead_code))]
fn command(program: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(program)
        .args(args)
        .status()
        .map_err(|source| Error::Scheduler {
            program: program.into(),
            detail: source.to_string(),
        })?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::Scheduler {
            program: program.into(),
            detail: format!("code {:?}", status.code()),
        })
    }
}

/// Writes one of Marge's own schedule files.
#[cfg_attr(windows, allow(dead_code))]
fn write_own(path: &Path, content: &str) -> Result<()> {
    if !safety::own_schedule_file(path) {
        return Err(Error::Protected {
            path: path.to_path_buf(),
        });
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    std::fs::write(path, content).map_err(|e| Error::io(path, e))
}

/// Deletes one of Marge's own schedule files, and nothing else.
#[cfg_attr(windows, allow(dead_code))]
fn remove_own(path: &Path) -> Result<()> {
    if !safety::own_schedule_file(path) {
        return Err(Error::Protected {
            path: path.to_path_buf(),
        });
    }
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::io(path, e)),
        _ => Ok(()),
    }
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as scheduler;

#[cfg(all(unix, not(target_os = "macos")))]
mod linux;
#[cfg(all(unix, not(target_os = "macos")))]
use linux as scheduler;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as scheduler;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_round_trip() {
        let r = Report {
            at: 1_764_000_000,
            freed: 3 << 30,
            failed: 2,
        };
        assert_eq!(Report::decode(&r.encode()), Some(r));
        assert_eq!(Report::decode("garbage"), None);
        assert_eq!(Report::decode("at=0 freed=1"), None);
    }

    #[test]
    fn only_developer_caches_are_automatic() {
        let t = |group| Target {
            group,
            label: String::new(),
            id: "x",
            paths: Vec::new(),
            size: 0,
            files: 0,
            blocked: false,
            note: "",
        };
        let all = [
            t(Group::Trash),
            t(Group::Browser),
            t(Group::Developer),
            t(Group::Temp),
        ];
        let picked = targets(&all);
        assert_eq!(picked.len(), if cfg!(windows) { 2 } else { 1 });
        assert_eq!(picked[0].group, Group::Developer);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn launchd_agent_runs_this_executable_weekly() {
        let p = scheduler::plist(Path::new(
            "/Applications/Marge & co.app/Contents/MacOS/Marge",
        ));
        assert!(
            p.contains("<string>/Applications/Marge &amp; co.app/Contents/MacOS/Marge</string>")
        );
        assert!(p.contains(&format!("<string>{ARGUMENT}</string>")));
        assert!(p.contains(&format!("<string>{JOB}</string>")));
        assert!(p.contains("<key>Weekday</key>"));

        // The system's own validator accepts it.
        let dir = tempfile::tempdir().expect("temporary folder");
        let file = dir.path().join("agent.plist");
        std::fs::write(&file, &p).expect("write");
        let lint = Command::new("plutil").arg("-lint").arg(&file).status();
        assert!(lint.expect("plutil").success(), "{p}");
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn systemd_service_quotes_the_executable() {
        let s = scheduler::service(Path::new("/opt/my apps/Marge.AppImage"));
        assert!(s.contains(&format!(
            "ExecStart=\"/opt/my apps/Marge.AppImage\" {ARGUMENT}"
        )));
    }
}
