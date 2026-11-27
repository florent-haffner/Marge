//! Linux: Flatpak, Snap, desktop entries owned by the system package manager,
//! and AppImages.

use crate::i18n::{tr, trf};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{App, Removal, Source};
use crate::places::home;

pub(super) fn platform_discover() -> Vec<App> {
    let mut out = Vec::new();
    out.extend(flatpak_apps());
    out.extend(snap_apps());
    out.extend(desktop_apps());
    out.extend(appimages());
    out
}

fn run(program: &str, args: &[&str]) -> Option<String> {
    let o = Command::new(program).args(args).output().ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

fn flatpak_apps() -> Vec<App> {
    let Some(list) = run(
        "flatpak",
        &[
            "list",
            "--app",
            "--columns=application,name,version,installation,size",
        ],
    ) else {
        return Vec::new();
    };
    list.lines()
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            let (id, name) = (*c.first()?, *c.get(1)?);
            let scope = if c.get(3) == Some(&"user") {
                "--user"
            } else {
                "--system"
            };
            Some(App {
                name: name.into(),
                id: id.into(),
                version: c.get(2).unwrap_or(&"").to_string(),
                publisher: String::new(),
                aliases: Vec::new(),
                source: Source::Flatpak,
                location: None,
                size: 0,
                removal: Removal::Command {
                    program: "flatpak".into(),
                    args: vec!["uninstall".into(), "-y".into(), scope.into(), id.into()],
                    display: trf("flatpak uninstall {} {}", &[&scope, &id]),
                },
            })
        })
        .collect()
}

fn snap_apps() -> Vec<App> {
    let Some(list) = run("snap", &["list"]) else {
        return Vec::new();
    };
    list.lines()
        .skip(1)
        .filter_map(|l| {
            let c: Vec<&str> = l.split_whitespace().collect();
            let name = *c.first()?;
            // Base snaps, runtimes and the snap daemon itself are not apps.
            let notes = c.get(5).copied().unwrap_or("");
            if notes.contains("base") || notes.contains("snapd") || name.starts_with("core") {
                return None;
            }
            Some(App {
                name: name.into(),
                id: name.into(),
                version: c.get(1).unwrap_or(&"").to_string(),
                publisher: c.get(4).unwrap_or(&"").to_string(),
                aliases: Vec::new(),
                source: Source::Snap,
                location: Some(PathBuf::from("/snap").join(name)),
                size: 0,
                removal: Removal::Command {
                    program: "pkexec".into(),
                    args: vec!["snap".into(), "remove".into(), name.into()],
                    display: trf("snap remove {}", &[&name]),
                },
            })
        })
        .collect()
}

/// Desktop entries installed by the system package manager.
fn desktop_apps() -> Vec<App> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir("/usr/share/applications") else {
        return out;
    };
    let manager = ["apt-get", "dnf", "pacman", "zypper"]
        .into_iter()
        .find(|m| run("sh", &["-c", &format!("command -v {m}")]).is_some());
    for e in rd.flatten() {
        let path = e.path();
        if path.extension().is_none_or(|x| x != "desktop") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let field = |k: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(&format!("{k}=")))
                .unwrap_or("")
                .to_owned()
        };
        if field("NoDisplay") == "true" || field("Type") != "Application" {
            continue;
        }
        let Some(package) = owning_package(&path) else {
            continue;
        };
        let (program, args, display) = match manager {
            Some("apt-get") => ("pkexec", vec!["apt-get", "remove", "-y"], "apt remove"),
            Some("dnf") => ("pkexec", vec!["dnf", "remove", "-y"], "dnf remove"),
            Some("pacman") => ("pkexec", vec!["pacman", "-R", "--noconfirm"], "pacman -R"),
            Some("zypper") => (
                "pkexec",
                vec!["zypper", "--non-interactive", "remove"],
                "zypper remove",
            ),
            _ => continue,
        };
        let mut args: Vec<String> = args.into_iter().map(String::from).collect();
        args.push(package.clone());
        out.push(App {
            name: field("Name"),
            id: package.clone(),
            version: String::new(),
            publisher: String::new(),
            aliases: Vec::new(),
            source: Source::SystemPackage,
            location: None,
            size: 0,
            removal: Removal::Command {
                program: program.into(),
                args,
                display: format!("{display} {package}"),
            },
        });
    }
    out
}

fn owning_package(path: &Path) -> Option<String> {
    let p = path.to_str()?;
    // dpkg prints "package: /path", rpm and pacman print the name.
    if let Some(out) = run("dpkg", &["-S", p]) {
        return out.split(':').next().map(|s| s.trim().to_owned());
    }
    if let Some(out) = run("rpm", &["-qf", "--qf", "%{NAME}", p]) {
        return Some(out.trim().to_owned());
    }
    if let Some(out) = run("pacman", &["-Qqo", p]) {
        return Some(out.trim().to_owned());
    }
    None
}

fn appimages() -> Vec<App> {
    let Some(h) = home() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for dir in [
        h.join("Applications"),
        h.join(".local/bin"),
        h.join("Downloads"),
    ] {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let path = e.path();
            if path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("appimage"))
            {
                let name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                out.push(App {
                    id: name.clone(),
                    name,
                    version: String::new(),
                    publisher: String::new(),
                    aliases: Vec::new(),
                    source: Source::AppImage,
                    location: Some(path.clone()),
                    size,
                    removal: Removal::Trash(vec![path]),
                });
            }
        }
    }
    out
}
