//! macOS: a launchd agent in `~/Library/LaunchAgents` (a missed run happens
//! at wake-up).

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
