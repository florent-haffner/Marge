//! Files written or set aside by Marge itself, recognised by their name and
//! their folder.

use std::path::Path;

use super::paths::{normalize, protected};
use crate::system::places::home;

/// Is this one of the scheduler files Marge itself writes for its weekly
/// cleanup (launchd agent, systemd units)? Only those may be replaced or
/// removed when the user turns the automatic cleanup on or off.
pub fn own_schedule_file(path: &Path) -> bool {
    home().is_some_and(|h| own_schedule_file_in(path, &h))
}

fn own_schedule_file_in(path: &Path, home: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let ours = std::iter::once(crate::cleaning::autoclean::JOB)
        .chain(crate::cleaning::autoclean::LEGACY_JOBS)
        .flat_map(|job| ["plist", "service", "timer"].map(|ext| format!("{job}.{ext}")));
    let dir_ok = path.parent().is_some_and(|d| {
        d == home.join("Library/LaunchAgents") || d.ends_with("systemd/user") && d.starts_with(home)
    });
    ours.into_iter().any(|o| o == name) && dir_ok
}

/// Is this one of Marge's own state files (in its log folder)?
pub fn own_state_file(path: &Path) -> bool {
    crate::system::places::log_dir().is_some_and(|d| path.parent() == Some(d.as_path()))
}

/// Is this a video Marge is encoding in its temporary folder?
pub fn own_video_temp(path: &Path) -> bool {
    path.parent() == Some(crate::video::transcode::temp_dir().as_path())
}

/// Is this the hidden copy of an optimised video, before it takes the
/// original's name? `.relief-part` copies were left by Marge's former name.
pub fn own_video_part(path: &Path) -> bool {
    path.file_name()
        .map(|n| n.to_string_lossy())
        .is_some_and(|n| {
            n.starts_with('.') && (n.ends_with(".marge-part") || n.ends_with(".relief-part"))
        })
}

/// May the originals kept in this folder be deleted? Only a folder named as
/// Marge names them, outside protected places.
pub fn quarantine_purge_allowed(path: &Path) -> bool {
    path.file_name() == Some(std::ffi::OsStr::new(crate::video::transcode::QUARANTINE))
        && protected(path).is_none()
}

/// Is this one of the copies Marge makes before clearing Firefox's history?
pub fn own_firefox_backup(path: &Path) -> bool {
    let path = normalize(path);
    path.symlink_metadata().is_ok_and(|m| m.is_dir())
        && crate::browsers::firefox::backup_dir()
            .is_some_and(|d| path.parent() == Some(d.as_path()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_marge_schedule_files_are_its_own() {
        let h = Path::new("/Users/alice");
        let job = crate::cleaning::autoclean::JOB;
        let own = |s: String| own_schedule_file_in(Path::new(&s), h);
        assert!(own(format!(
            "/Users/alice/Library/LaunchAgents/{job}.plist"
        )));
        assert!(own(format!(
            "/Users/alice/.config/systemd/user/{job}.timer"
        )));
        assert!(!own(
            "/Users/alice/Library/LaunchAgents/com.other.plist".into()
        ));
        for legacy in crate::cleaning::autoclean::LEGACY_JOBS {
            assert!(own(format!(
                "/Users/alice/Library/LaunchAgents/{legacy}.plist"
            )));
        }
        assert!(!own(format!("/Library/LaunchAgents/{job}.plist")));
        assert!(!own(format!("/Users/alice/Documents/{job}.plist")));
    }

    #[test]
    fn only_marge_video_files_are_its_own() {
        let q = crate::video::transcode::QUARANTINE;
        assert!(quarantine_purge_allowed(
            &Path::new("/Volumes/NAS/Séries").join(q)
        ));
        assert!(!quarantine_purge_allowed(Path::new("/Volumes/NAS/Séries")));
        assert!(!quarantine_purge_allowed(
            &Path::new("/").join(q).join("..")
        ));
        assert!(own_video_part(Path::new("/v/.ep.mp4.marge-part")));
        assert!(own_video_part(Path::new("/v/.ep.mp4.relief-part")));
        assert!(!own_video_part(Path::new("/v/ep.mp4")));
        assert!(own_video_temp(
            &crate::video::transcode::temp_dir().join("1.ep.mp4")
        ));
        assert!(!own_video_temp(Path::new("/v/ep.mp4")));
        assert!(!own_state_file(Path::new("/v/videos-en-attente.json")));
    }
}
