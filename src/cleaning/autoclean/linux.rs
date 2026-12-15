//! Linux: a systemd user timer and its service.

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
