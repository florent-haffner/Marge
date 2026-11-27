//! macOS: Safari and the Chromium browsers expose their tabs to AppleScript
//! (`osascript`). macOS asks the user once per browser to allow it
//! ("Automation"). Firefox exposes none: its tabs come from its session file,
//! and it is asked to quit.

use super::{Browser, Tab, command};
use crate::i18n::tr;
use crate::{Error, Result};

/// Script listing every tab as `URL<TAB>title` lines. The separators are set
/// outside the `tell` block: inside, `tab` would name the browser's class.
pub fn list_script(b: Browser) -> String {
    format!(
        "set sep to character id 9\n\
         set nl to character id 10\n\
         set out to \"\"\n\
         tell application id \"{id}\"\n\
         \trepeat with w in windows\n\
         \t\trepeat with t in tabs of w\n\
         \t\t\tset out to out & (URL of t as text) & sep & ({title} of t as text) & nl\n\
         \t\tend repeat\n\
         \tend repeat\n\
         end tell\n\
         return out\n",
        id = b.bundle_id(),
        title = b.title_property()
    )
}

/// Script closing every window of the browser (the browser keeps running).
/// Firefox does not script its windows: it quits, as with ⌘Q.
pub fn close_script(b: Browser) -> String {
    let verb = if b == Browser::Firefox {
        "quit"
    } else {
        "close every window"
    };
    format!("tell application id \"{}\" to {}\n", b.bundle_id(), verb)
}

/// Parses the output of [`list_script`].
pub fn parse_tabs(out: &str) -> Vec<Tab> {
    out.lines()
        .filter_map(|line| {
            let (url, title) = line.split_once('\t').unwrap_or((line, ""));
            let url = url.trim();
            if url == "missing value" {
                return None;
            }
            super::tab(url, if title == "missing value" { "" } else { title })
        })
        .collect()
}

/// Runs an AppleScript and returns its output.
pub fn osascript(script: &str) -> Result<String> {
    let out = command("osascript")
        .arg("-e")
        .arg(script)
        .output()
        .map_err(|e| Error::Browser(format!("osascript : {e}")))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    // -1743: the user has not allowed Relief to control this browser.
    // -1712: the permission request was left unanswered.
    if err.contains("-1712") {
        return Err(Error::Browser(
            tr("macOS attend votre réponse à sa demande « Relief souhaite contrôler… » : acceptez-la, \
             puis recommencez")
                .into(),
        ));
    }
    Err(Error::Browser(if err.contains("-1743") {
        tr("autorisation refusée : Réglages Système › Confidentialité et sécurité › Automatisation, \
         puis cochez ce navigateur sous Relief")
            .into()
    } else {
        err.trim().to_owned()
    }))
}

/// Browsers open right now. Asking does not launch them, and needs no
/// permission.
pub fn running() -> Vec<Browser> {
    Browser::ALL
        .into_iter()
        .filter(|b| b.on_this_system())
        .filter(|b| {
            osascript(&format!(
                "return application id \"{}\" is running",
                b.bundle_id()
            ))
            .is_ok_and(|s| s.trim() == "true")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_lines_parse_with_fallbacks() {
        let out = "https://a.example\tA\nhttps://b.example\t\nmissing value\tx\n\nhttps://c.example\tC\twith tab\n";
        let tabs = parse_tabs(out);
        assert_eq!(tabs.len(), 3);
        assert_eq!(tabs[0].title, "A");
        assert_eq!(tabs[1].title, "https://b.example", "untitled: the URL");
        assert_eq!(tabs[2].title, "C\twith tab");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn scripts_compile_for_installed_browsers() {
        // osacompile checks the script against the browser's dictionary
        // without running it: no tab is read or closed.
        let dir = tempfile::tempdir().expect("temporary folder");
        for b in Browser::ALL.into_iter().filter(|b| b.on_this_system()) {
            let installed = command("osascript")
                .arg("-e")
                .arg(format!("id of application id \"{}\"", b.bundle_id()))
                .output()
                .is_ok_and(|o| o.status.success());
            if !installed {
                continue;
            }
            let mut scripts = vec![close_script(b)];
            if !b.reads_session() {
                scripts.push(list_script(b));
            }
            for script in scripts {
                let src = dir.path().join("s.applescript");
                std::fs::write(&src, &script).expect("write");
                let ok = command("osacompile")
                    .arg("-o")
                    .arg(dir.path().join("s.scpt"))
                    .arg(&src)
                    .status()
                    .is_ok_and(|s| s.success());
                assert!(ok, "{b:?}:\n{script}");
            }
        }
    }
}
