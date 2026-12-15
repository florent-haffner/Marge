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
        at: crate::util::now(),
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
mod scheduler {
    use super::*;

    fn plist_path() -> Option<PathBuf> {
        plist_of(JOB)
    }

    fn plist_of(job: &str) -> Option<PathBuf> {
        Some(home()?.join(format!("Library/LaunchAgents/{job}.plist")))
    }

    /// Unloads the agent `job` and deletes its file.
    fn remove(job: &str) -> Result<()> {
        let path = plist_of(job).ok_or(Error::NoHome)?;
        let _ = command("launchctl", &["bootout", &format!("{}/{job}", domain()?)]);
        remove_own(&path)
    }

    fn escape(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }

    pub(super) fn plist(exe: &Path) -> String {
        let exe = escape(&exe.to_string_lossy());
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{JOB}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{exe}</string>
		<string>{ARGUMENT}</string>
	</array>
	<key>StartCalendarInterval</key>
	<dict>
		<key>Weekday</key>
		<integer>0</integer>
		<key>Hour</key>
		<integer>12</integer>
		<key>Minute</key>
		<integer>0</integer>
	</dict>
	<key>ProcessType</key>
	<string>Background</string>
	<key>LowPriorityIO</key>
	<true/>
	<key>Nice</key>
	<integer>10</integer>
</dict>
</plist>
"#
        )
    }

    fn domain() -> Result<String> {
        let out = Command::new("id")
            .arg("-u")
            .output()
            .map_err(|e| Error::Scheduler {
                program: "id".into(),
                detail: e.to_string(),
            })?;
        Ok(format!(
            "gui/{}",
            String::from_utf8_lossy(&out.stdout).trim()
        ))
    }

    pub(super) fn installed() -> bool {
        plist_path().is_some_and(|p| p.exists())
    }

    pub(super) fn targets(exe: &Path) -> bool {
        plist_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .is_some_and(|s| s == plist(exe))
    }

    pub(super) fn install(exe: &Path) -> Result<()> {
        let path = plist_path().ok_or(Error::NoHome)?;
        let domain = domain()?;
        // A previous version may be loaded: unload it first (may fail if not).
        let _ = command("launchctl", &["bootout", &format!("{domain}/{JOB}")]);
        write_own(&path, &plist(exe))?;
        command(
            "launchctl",
            &["bootstrap", &domain, &path.to_string_lossy()],
        )
    }

    pub(super) fn uninstall() -> Result<()> {
        remove(JOB)
    }

    /// Removes the agents installed under the former names, if any.
    pub(super) fn remove_legacy() -> Result<bool> {
        let mut found = false;
        for job in LEGACY_JOBS {
            if plist_of(job).is_some_and(|p| p.exists()) {
                remove(job)?;
                found = true;
            }
        }
        Ok(found)
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod scheduler {
    use super::*;

    fn unit_dir() -> Option<PathBuf> {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(home()?.join(".config")))?;
        Some(config.join("systemd/user"))
    }

    fn unit(ext: &str) -> Option<PathBuf> {
        unit_of(JOB, ext)
    }

    fn unit_of(job: &str, ext: &str) -> Option<PathBuf> {
        Some(unit_dir()?.join(format!("{job}.{ext}")))
    }

    /// Stops the timer of `job` and deletes its two units.
    fn remove(job: &str) -> Result<()> {
        let _ = command(
            "systemctl",
            &["--user", "disable", "--now", &format!("{job}.timer")],
        );
        for ext in ["timer", "service"] {
            remove_own(&unit_of(job, ext).ok_or(Error::NoHome)?)?;
        }
        let _ = command("systemctl", &["--user", "daemon-reload"]);
        Ok(())
    }

    /// Removes the timers installed under the former names, if any.
    pub(super) fn remove_legacy() -> Result<bool> {
        let mut found = false;
        for job in LEGACY_JOBS {
            if unit_of(job, "timer").is_some_and(|p| p.exists()) {
                remove(job)?;
                found = true;
            }
        }
        Ok(found)
    }

    pub(super) fn service(exe: &Path) -> String {
        let exe = exe
            .to_string_lossy()
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        format!(
            "[Unit]\nDescription=Marge : nettoyage automatique des caches\n\n\
             [Service]\nType=oneshot\nExecStart=\"{exe}\" {ARGUMENT}\nNice=10\nIOSchedulingClass=idle\n"
        )
    }

    const TIMER: &str = "[Unit]\nDescription=Marge : nettoyage hebdomadaire des caches\n\n\
         [Timer]\nOnCalendar=Sun 12:00\nPersistent=true\nRandomizedDelaySec=15min\n\n\
         [Install]\nWantedBy=timers.target\n";

    pub(super) fn installed() -> bool {
        unit("timer").is_some_and(|p| p.exists())
    }

    pub(super) fn targets(exe: &Path) -> bool {
        unit("service")
            .and_then(|p| std::fs::read_to_string(p).ok())
            .is_some_and(|s| s == service(exe))
    }

    pub(super) fn install(exe: &Path) -> Result<()> {
        let (service_path, timer_path) = unit("service").zip(unit("timer")).ok_or(Error::NoHome)?;
        write_own(&service_path, &service(exe))?;
        write_own(&timer_path, TIMER)?;
        command("systemctl", &["--user", "daemon-reload"])?;
        command(
            "systemctl",
            &["--user", "enable", "--now", &format!("{JOB}.timer")],
        )
    }

    pub(super) fn uninstall() -> Result<()> {
        remove(JOB)
    }
}

#[cfg(windows)]
mod scheduler {
    use super::*;

    const TASK: &str = "Marge\\Nettoyage automatique";
    /// The task under the application's former names (Strata, then Relief).
    const LEGACY_TASKS: [&str; 2] = [
        "Strata\\Nettoyage automatique",
        "Relief\\Nettoyage automatique",
    ];

    /// Removes the tasks created under the former names, if any.
    pub(super) fn remove_legacy() -> Result<bool> {
        let mut found = false;
        for task in LEGACY_TASKS {
            if schtasks(&["/Query", "/TN", task]).is_ok() {
                remove(task)?;
                found = true;
            }
        }
        Ok(found)
    }

    fn remove(task: &str) -> Result<()> {
        schtasks(&["/Delete", "/F", "/TN", task]).map(drop)
    }

    fn schtasks(args: &[&str]) -> Result<String> {
        let out = Command::new("schtasks")
            .args(args)
            .output()
            .map_err(|e| Error::Scheduler {
                program: "schtasks".into(),
                detail: e.to_string(),
            })?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(Error::Scheduler {
                program: "schtasks".into(),
                detail: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            })
        }
    }

    fn action(exe: &Path) -> String {
        format!("\"{}\" {ARGUMENT}", exe.display())
    }

    pub(super) fn installed() -> bool {
        schtasks(&["/Query", "/TN", TASK]).is_ok()
    }

    pub(super) fn targets(exe: &Path) -> bool {
        schtasks(&["/Query", "/TN", TASK, "/V", "/FO", "LIST"])
            .is_ok_and(|s| s.contains(&exe.display().to_string()))
    }

    pub(super) fn install(exe: &Path) -> Result<()> {
        let tr = action(exe);
        schtasks(&[
            "/Create", "/F", "/SC", "WEEKLY", "/D", "SUN", "/ST", "12:00", "/TN", TASK, "/TR", &tr,
        ])
        .map(drop)
    }

    pub(super) fn uninstall() -> Result<()> {
        remove(TASK)
    }
}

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
