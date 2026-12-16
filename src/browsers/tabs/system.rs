//! Finding and closing browsers on Windows and Linux, where they expose no
//! tabs: their processes are found by name, and their windows are asked to
//! close as if the user clicked their close button. Never a forced kill.

use crate::i18n::{tr, trf};
use std::collections::HashSet;
use std::path::Path;

use super::{Browser, command};
use crate::{Error, Result};

// Windows

/// Executable names of a browser under Windows.
pub fn windows_images(b: Browser) -> &'static [&'static str] {
    match b {
        Browser::Chrome => &["chrome.exe"],
        Browser::Edge => &["msedge.exe"],
        Browser::Brave => &["brave.exe"],
        Browser::Vivaldi => &["vivaldi.exe"],
        Browser::Opera => &["opera.exe"],
        Browser::Firefox => &["firefox.exe"],
        // Chromium runs as chrome.exe too: indistinguishable from Chrome.
        Browser::Chromium | Browser::Safari | Browser::Arc => &[],
    }
}

/// Image names (lowercase) in the CSV output of `tasklist /FO CSV /NH`.
pub fn parse_tasklist(out: &str) -> HashSet<String> {
    out.lines()
        .filter_map(|l| l.trim().strip_prefix('"')?.split('"').next())
        .map(str::to_lowercase)
        .collect()
}

pub fn windows_running() -> Vec<Browser> {
    let Ok(out) = command("tasklist").args(["/FO", "CSV", "/NH"]).output() else {
        return Vec::new();
    };
    let names = parse_tasklist(&String::from_utf8_lossy(&out.stdout));
    Browser::ALL
        .into_iter()
        .filter(|b| windows_images(*b).iter().any(|i| names.contains(*i)))
        .collect()
}

/// `taskkill` without `/F` posts `WM_CLOSE` to the browser's windows: it
/// closes them as the close button would, and the browser saves its state.
/// Its background processes, which have no window, refuse and report an
/// error that is expected here.
pub fn windows_close(b: Browser) -> Result<()> {
    for image in windows_images(b) {
        command("taskkill")
            .args(["/IM", image])
            .output()
            .map_err(|e| Error::Browser(format!("taskkill : {e}")))?;
    }
    Ok(())
}

// Linux

/// Process names (`/proc/<pid>/comm`, cut at 15 bytes) of a browser.
pub fn linux_names(b: Browser) -> &'static [&'static str] {
    match b {
        Browser::Chrome => &["chrome"],
        Browser::Edge => &["msedge"],
        Browser::Brave => &["brave"],
        Browser::Vivaldi => &["vivaldi-bin"],
        Browser::Opera => &["opera"],
        Browser::Chromium => &["chromium", "chromium-browse"],
        Browser::Firefox => &["firefox", "firefox-bin", "firefox-esr"],
        Browser::Safari | Browser::Arc => &[],
    }
}

/// Running processes as `(pid, name)`, read from `/proc`.
fn processes(proc: &Path) -> Vec<(u32, String)> {
    std::fs::read_dir(proc)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let pid = e.file_name().to_str()?.parse().ok()?;
            let comm = std::fs::read_to_string(e.path().join("comm")).ok()?;
            Some((pid, comm.trim().to_owned()))
        })
        .collect()
}

fn pids(b: Browser, all: &[(u32, String)]) -> Vec<u32> {
    let names = linux_names(b);
    all.iter()
        .filter(|(_, n)| names.contains(&n.as_str()))
        .map(|(pid, _)| *pid)
        .collect()
}

pub fn linux_running() -> Vec<Browser> {
    let all = processes(Path::new("/proc"));
    Browser::ALL
        .into_iter()
        .filter(|b| !pids(*b, &all).is_empty())
        .collect()
}

/// Windows listed by `wmctrl -l -p`, as `(window id, pid)`.
pub fn parse_wmctrl(out: &str) -> Vec<(String, u32)> {
    out.lines()
        .filter_map(|l| {
            let mut cols = l.split_whitespace();
            let id = cols.next()?;
            let _desktop = cols.next()?;
            let pid = cols.next()?.parse().ok()?;
            id.starts_with("0x").then(|| (id.to_owned(), pid))
        })
        .collect()
}

/// Whether a Chromium command line belongs to the browser itself rather than
/// to one of its renderer or helper processes (`--type=…`).
pub fn is_main_process(cmdline: &[u8]) -> bool {
    !cmdline
        .split(|b| *b == 0)
        .any(|arg| arg.starts_with(b"--type="))
}

/// Closes the browser's windows with `wmctrl` (X11, and XWayland windows).
/// Without it, Chromium browsers are asked to quit with `SIGTERM`, which they
/// handle as a normal exit. Firefox may treat that signal as a crash and
/// reopen everything: it is left open with an explanation.
pub fn linux_close(b: Browser) -> Result<()> {
    let all = processes(Path::new("/proc"));
    let pids = pids(b, &all);
    if pids.is_empty() {
        return Ok(());
    }
    let windows = command("wmctrl")
        .args(["-l", "-p"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| parse_wmctrl(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default();
    let mine: Vec<&String> = windows
        .iter()
        .filter(|(_, pid)| pids.contains(pid))
        .map(|(id, _)| id)
        .collect();
    if !mine.is_empty() {
        for id in mine {
            let _ = command("wmctrl").args(["-i", "-c", id]).status();
        }
        return Ok(());
    }
    if b == Browser::Firefox {
        return Err(Error::Browser(
            tr("impossible de fermer Firefox d'ici (installez « wmctrl », ou fermez-le à la main)")
                .into(),
        ));
    }
    let main: Vec<String> = pids
        .iter()
        .filter(|pid| {
            std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|c| is_main_process(&c))
        })
        .map(u32::to_string)
        .collect();
    if main.is_empty() {
        return Ok(());
    }
    let ok = command("kill")
        .arg("-TERM")
        .args(&main)
        .status()
        .is_ok_and(|s| s.success());
    if ok {
        Ok(())
    } else {
        Err(Error::Browser(trf(
            "{} n'a pas pu être fermé",
            &[&b.label()],
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tasklist_names_are_read() {
        let out = "\"System Idle Process\",\"0\",\"Services\",\"0\",\"8 K\"\r\n\
                   \"chrome.exe\",\"4242\",\"Console\",\"1\",\"120 000 K\"\r\n\
                   \"Firefox.EXE\",\"77\",\"Console\",\"1\",\"9 K\"\r\n";
        let names = parse_tasklist(out);
        assert!(names.contains("chrome.exe"));
        assert!(names.contains("firefox.exe"));
        assert!(!names.contains("msedge.exe"));
    }

    #[test]
    fn wmctrl_windows_are_read() {
        let out = "0x03a00003  0 4321   host Nouvel onglet - Google Chrome\n\
                   0x04000007 -1 0      host Bureau\n\
                   garbage\n";
        assert_eq!(
            parse_wmctrl(out),
            [
                ("0x03a00003".to_owned(), 4321),
                ("0x04000007".to_owned(), 0)
            ]
        );
    }

    #[test]
    fn helpers_are_not_the_browser() {
        assert!(is_main_process(b"/opt/google/chrome/chrome\0--flag\0"));
        assert!(!is_main_process(
            b"/opt/google/chrome/chrome\0--type=renderer\0"
        ));
    }

    #[test]
    fn processes_are_matched_by_name() {
        let dir = crate::system::fs::test_dir();
        for (pid, comm) in [
            ("12", "chrome\n"),
            ("13", "firefox-bin\n"),
            ("x", "chrome\n"),
        ] {
            std::fs::create_dir_all(dir.path().join(pid)).expect("mkdir");
            std::fs::write(dir.path().join(pid).join("comm"), comm).expect("write");
        }
        let all = processes(dir.path());
        assert_eq!(pids(Browser::Chrome, &all), [12]);
        assert_eq!(pids(Browser::Firefox, &all), [13]);
        assert!(pids(Browser::Edge, &all).is_empty());
    }
}
