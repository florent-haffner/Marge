//! Crash reports, kept on this machine and never sent on their own.
//!
//! [`install`] adds a panic hook that writes a short report (version, system,
//! message, place in the code, last task started, backtrace) to Strata's log
//! folder. At next launch the interface offers to report it: the user sees the
//! report, with their home folder and user name masked, and sends it
//! themselves through a prefilled GitHub issue, or copies it. There is no
//! server and no telemetry.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::update::REPOSITORY;
use crate::{Error, Result};

/// Last background task started, to give a report some context.
static LAST_TASK: Mutex<String> = Mutex::new(String::new());

/// Remembers the task being started (a scan, a cleanup, closing tabs…).
pub fn note(task: &str) {
    if let Ok(mut last) = LAST_TASK.lock() {
        task.clone_into(&mut last);
    }
}

/// Where reports go: `crashes` in Strata's log folder.
pub fn dir() -> Option<PathBuf> {
    Some(crate::places::log_dir()?.join("crashes"))
}

/// Writes a report on every panic, then lets the default hook print it.
pub fn install() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(message illisible)".into());
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("?").to_owned();
        let last = LAST_TASK.lock().map(|s| s.clone()).unwrap_or_default();
        let backtrace = readable(&std::backtrace::Backtrace::force_capture().to_string());
        let now = crate::util::now();
        let text = compose(&Crash {
            message: &message,
            location: &location,
            thread: &thread,
            last_task: &last,
            backtrace: &backtrace,
            at: &crate::util::stamp(now),
        });
        if let Some(dir) = dir() {
            let _ = write_in(&dir, &crate::util::stamp(now), &text);
        }
        previous(info);
    }));
}

/// The backtrace, unless it names nothing: release builds are stripped of
/// their symbols, and the place in the code is then the useful part.
fn readable(backtrace: &str) -> String {
    if backtrace.contains("strata::") {
        backtrace.to_owned()
    } else {
        "indisponible dans cette version (l'emplacement ci-dessus suffit le plus souvent)".into()
    }
}

/// What a report says.
pub struct Crash<'a> {
    pub message: &'a str,
    pub location: &'a str,
    pub thread: &'a str,
    pub last_task: &'a str,
    pub backtrace: &'a str,
    pub at: &'a str,
}

/// Version and system, the first lines of every report.
pub fn system() -> String {
    format!(
        "Strata {} · {} {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    )
}

pub fn compose(c: &Crash<'_>) -> String {
    format!(
        "{}\nDate : {}\nErreur : {}\nEmplacement : {}\nFil : {}\nDernière tâche : {}\n\nPile d'appels :\n{}\n",
        system(),
        c.at,
        c.message,
        c.location,
        c.thread,
        if c.last_task.is_empty() {
            "aucune"
        } else {
            c.last_task
        },
        c.backtrace.trim_end()
    )
}

/// Writes a report in `dir`, never over another one.
pub fn write_in(dir: &Path, stamp: &str, text: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    for n in 1..1000 {
        let path = dir.join(if n == 1 {
            format!("Plantage {stamp}.txt")
        } else {
            format!("Plantage {stamp} ({n}).txt")
        });
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                use std::io::Write;
                f.write_all(text.as_bytes())
                    .map_err(|e| Error::io(&path, e))?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(Error::io(&path, e)),
        }
    }
    Err(Error::io(
        dir,
        std::io::Error::other("trop de rapports de plantage"),
    ))
}

/// A report not shown to the user yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub path: PathBuf,
    /// The text as it may be sent: home folder and user name masked.
    pub text: String,
}

const SEEN: &str = ".vu.txt";

/// The newest report not answered yet, if any.
pub fn pending() -> Option<Report> {
    pending_in(&dir()?, &crate::places::home()?)
}

pub fn pending_in(dir: &Path, home: &Path) -> Option<Report> {
    let path = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
            name.is_some_and(|n| {
                n.starts_with("Plantage ") && n.ends_with(".txt") && !n.ends_with(SEEN)
            })
        })
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .max_by_key(|(t, _)| *t)?
        .1;
    let text = std::fs::read_to_string(&path).ok()?;
    Some(Report {
        text: anonymize(&text, home),
        path,
    })
}

/// Marks a report as answered (reported or ignored) so it is not offered
/// again; the file stays in the folder.
pub fn dismiss(report: &Report) {
    let Some(name) = report
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
    else {
        return;
    };
    let seen = report
        .path
        .with_file_name(format!("{}{SEEN}", name.trim_end_matches(".txt")));
    let _ = std::fs::rename(&report.path, seen);
}

/// Masks the home folder (`~`) and the user name in a report.
pub fn anonymize(text: &str, home: &Path) -> String {
    let home_str = home.to_string_lossy();
    let mut out = text.to_owned();
    if home_str.len() > 1 {
        out = out
            .replace(home_str.as_ref(), "~")
            .replace(&home_str.replace('\\', "/"), "~");
    }
    if let Some(user) = home.file_name().map(|n| n.to_string_lossy().into_owned())
        && user.len() >= 3
    {
        out = out.replace(&user, "<utilisateur>");
    }
    out
}

/// Percent-encoding for a URL query value.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Longest encoded body GitHub accepts comfortably in a link.
const MAX_BODY: usize = 6000;

/// Link opening a new GitHub issue with this title and body, filled in but
/// not sent: the user reads it, edits it and submits it themselves. A body
/// too long for a link is cut, with a note to paste the full copy.
pub fn issue_url(title: &str, body: &str) -> String {
    let mut body = body.to_owned();
    if encode(&body).len() > MAX_BODY {
        let note = "\n… (rapport coupé : colle ici la copie complète)\n```\n";
        let mut cut: String = String::new();
        for c in body.chars() {
            cut.push(c);
            if encode(&cut).len() + encode(note).len() > MAX_BODY {
                break;
            }
        }
        cut.pop();
        cut.push_str(note);
        body = cut;
    }
    format!(
        "{REPOSITORY}/issues/new?title={}&body={}",
        encode(title),
        encode(&body)
    )
}

/// Issue body for a crash report.
pub fn crash_issue(report: &Report) -> String {
    issue_url(
        "Plantage de Strata",
        &format!(
            "**Ce que je faisais :**\n\n\n**Rapport :**\n```\n{}\n```\n",
            report.text.trim_end()
        ),
    )
}

/// Issue body for a bug the user describes ("Report a bug…").
pub fn bug_issue() -> String {
    issue_url(
        "",
        &format!(
            "**Ce qui se passe :**\n\n\n**Ce qui devrait se passer :**\n\n\n**Pour le reproduire :**\n1. \n\n---\n{}\n",
            system()
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> String {
        compose(&Crash {
            message: "index out of bounds",
            location: "src/ui/views/files.rs:42",
            thread: "main",
            last_task: "",
            backtrace: "  0: strata::main\n     at /Users/alice/strata/src/main.rs:12\n",
            at: "2026-11-26 21h00",
        })
    }

    #[test]
    fn reports_name_the_error_and_the_place() {
        let text = sample();
        assert!(text.starts_with("Strata "));
        assert!(text.contains("Erreur : index out of bounds"));
        assert!(text.contains("Emplacement : src/ui/views/files.rs:42"));
        assert!(text.contains("Dernière tâche : aucune"));
    }

    #[test]
    fn stripped_backtraces_are_left_out() {
        assert!(readable("   0: __mh_execute_header\n").starts_with("indisponible"));
        assert!(readable("   0: strata::main\n").contains("strata::main"));
    }

    #[test]
    fn home_and_user_name_are_masked() {
        let text = "at /Users/alice/strata/src/main.rs\nalice a cliqué\nC:/Users/bob/x";
        let out = anonymize(text, Path::new("/Users/alice"));
        assert_eq!(
            out,
            "at ~/strata/src/main.rs\n<utilisateur> a cliqué\nC:/Users/bob/x"
        );
        let win = anonymize(
            r"C:\Users\bob\AppData and C:/Users/bob/x",
            Path::new(r"C:\Users\bob"),
        );
        assert!(!win.contains("bob"), "{win}");
    }

    #[test]
    fn a_report_is_offered_once() {
        let dir = crate::util::test_dir();
        let home = Path::new("/Users/alice");
        assert!(pending_in(dir.path(), home).is_none());
        write_in(dir.path(), "2026-11-26 21h00", &sample()).expect("write");
        let second = write_in(dir.path(), "2026-11-26 21h00", "autre").expect("write");
        assert!(
            second.to_string_lossy().ends_with("(2).txt"),
            "never overwrites"
        );
        let report = pending_in(dir.path(), home).expect("pending");
        assert!(!report.text.contains("alice"));
        dismiss(&report);
        let next = pending_in(dir.path(), home).expect("the other one");
        assert_ne!(next.path, report.path);
        dismiss(&next);
        assert!(pending_in(dir.path(), home).is_none());
        assert_eq!(
            std::fs::read_dir(dir.path()).expect("dir").count(),
            2,
            "kept, not deleted"
        );
    }

    #[test]
    fn issue_links_are_encoded_and_bounded() {
        let url = issue_url("Plantage & co", "a b\n");
        assert!(url.starts_with(&format!(
            "{REPOSITORY}/issues/new?title=Plantage%20%26%20co"
        )));
        assert!(url.ends_with("&body=a%20b%0A"));
        let long = issue_url("t", &"é".repeat(10_000));
        assert!(long.len() < MAX_BODY + 200);
        assert!(long.contains(&encode("rapport coupé")));
        assert!(bug_issue().contains(&encode(&system())));
    }
}
