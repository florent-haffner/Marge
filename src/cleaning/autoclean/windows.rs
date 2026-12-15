//! Windows: a scheduled task.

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
