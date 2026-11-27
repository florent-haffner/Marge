//! Quick-access locations: home folders, disks and network mounts.

use crate::i18n::tr;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceKind {
    Home,
    Downloads,
    Documents,
    Desktop,
    Movies,
    Pictures,
    Disk,
    Network,
}

#[derive(Debug, Clone)]
pub struct Place {
    pub label: String,
    pub path: PathBuf,
    pub kind: PlaceKind,
    pub network: bool,
}

pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Relief's own log folder: `~/Library/Logs/Relief` on macOS,
/// `%LOCALAPPDATA%\Relief` on Windows, `$XDG_STATE_HOME/relief` (by default
/// `~/.local/state/relief`) on Linux.
pub fn log_dir() -> Option<PathBuf> {
    let h = home()?;
    Some(if cfg!(target_os = "macos") {
        h.join("Library/Logs/Relief")
    } else if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map_or_else(|| h.join("AppData/Local"), PathBuf::from)
            .join("Relief")
    } else {
        std::env::var_os("XDG_STATE_HOME")
            .map_or_else(|| h.join(".local/state"), PathBuf::from)
            .join("relief")
    })
}

/// Mount points served over the network (SMB, NFS, AFP, WebDAV, SSHFS…).
pub fn network_mounts() -> Vec<PathBuf> {
    const NET: &[&str] = &[
        "smbfs",
        "nfs",
        "nfs4",
        "afpfs",
        "cifs",
        "webdav",
        "fuse.sshfs",
        "sshfs",
        "smb3",
        "9p",
        "davfs",
    ];
    #[cfg_attr(windows, allow(unused_mut))]
    let mut out = Vec::new();
    #[cfg(target_os = "linux")]
    if let Ok(s) = std::fs::read_to_string("/proc/mounts") {
        for line in s.lines() {
            let mut it = line.split_whitespace();
            let (_, Some(mp), Some(fs)) = (it.next(), it.next(), it.next()) else {
                continue;
            };
            if NET.contains(&fs) {
                out.push(PathBuf::from(mp.replace("\\040", " ")));
            }
        }
    }
    #[cfg(target_os = "macos")]
    if let Ok(o) = std::process::Command::new("mount").output() {
        // "//user@host/share on /Volumes/share (smbfs, nodev, …)"
        for line in String::from_utf8_lossy(&o.stdout).lines() {
            let Some((_, rest)) = line.split_once(" on ") else {
                continue;
            };
            let Some((mp, opts)) = rest.rsplit_once(" (") else {
                continue;
            };
            let fs = opts.split([',', ')']).next().unwrap_or("");
            if NET.contains(&fs) {
                out.push(PathBuf::from(mp));
            }
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let _ = NET;
    out
}

#[cfg_attr(windows, allow(dead_code))]
fn push_children(out: &mut Vec<Place>, dir: &str, net: &[PathBuf]) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd
        .filter_map(Result::ok)
        .filter(|e| {
            // macOS system volumes mounted next to user disks.
            let name = e.file_name();
            if matches!(
                name.to_string_lossy().as_ref(),
                "Recovery" | "Preboot" | "VM" | "Update" | "xarts" | "iSCPreboot" | "Hardware"
            ) {
                return false;
            }
            e.file_type()
                .map(|t| t.is_dir() && !t.is_symlink())
                .unwrap_or(false)
                && !e.file_name().to_string_lossy().starts_with('.')
        })
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        let network = net.contains(&path);
        out.push(Place {
            label: e.file_name().to_string_lossy().into_owned(),
            path,
            kind: if network {
                PlaceKind::Network
            } else {
                PlaceKind::Disk
            },
            network,
        });
    }
}

pub fn discover() -> Vec<Place> {
    let net = network_mounts();
    let mut out = Vec::new();
    if let Some(h) = home() {
        out.push(Place {
            label: tr("Dossier personnel").into(),
            path: h.clone(),
            kind: PlaceKind::Home,
            network: false,
        });
        for (sub, label, kind) in [
            ("Downloads", tr("Téléchargements"), PlaceKind::Downloads),
            ("Documents", tr("Documents"), PlaceKind::Documents),
            ("Desktop", tr("Bureau"), PlaceKind::Desktop),
            ("Movies", tr("Vidéos"), PlaceKind::Movies),
            ("Videos", tr("Vidéos"), PlaceKind::Movies),
            ("Pictures", tr("Images"), PlaceKind::Pictures),
        ] {
            let p = h.join(sub);
            if p.is_dir() && !out.iter().any(|x: &Place| x.label == label) {
                out.push(Place {
                    label: label.into(),
                    path: p,
                    kind,
                    network: false,
                });
            }
        }
    }

    #[cfg(windows)]
    for letter in b'A'..=b'Z' {
        let p = PathBuf::from(format!("{}:\\", letter as char));
        if p.exists() {
            out.push(Place {
                label: crate::i18n::trf("Disque {}:", &[&char::from(letter)]),
                path: p,
                kind: PlaceKind::Disk,
                network: false,
            });
        }
    }
    #[cfg(not(windows))]
    {
        out.push(Place {
            label: tr("Disque système (/)").into(),
            path: PathBuf::from("/"),
            kind: PlaceKind::Disk,
            network: false,
        });
        push_children(&mut out, "/Volumes", &net);
        push_children(&mut out, "/mnt", &net);
        push_children(&mut out, "/media", &net);
        if let Ok(user) = std::env::var("USER") {
            push_children(&mut out, &format!("/media/{user}"), &net);
            push_children(&mut out, &format!("/run/media/{user}"), &net);
        }
    }
    // Network mounts outside the usual folders (e.g. ~/mnt/nas).
    for mp in net {
        if !out.iter().any(|p| p.path == mp) {
            out.push(Place {
                label: mp
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| mp.display().to_string()),
                path: mp,
                kind: PlaceKind::Network,
                network: true,
            });
        }
    }
    out
}
