//! Open browser tabs: count them, save the list, then close them, on demand.
//!
//! Hundreds of forgotten tabs slow a machine down. Closing them must never
//! lose anything: the list is first written to a bookmarks file that every
//! browser can import (Netscape HTML), and only then are the windows closed.
//!
//! - macOS: Safari and the Chromium browsers through AppleScript
//!   ([`applescript`]); Firefox from its session file, then asked to quit.
//! - Windows and Linux: no browser exposes its tabs, so they are read from the
//!   session files the browsers keep on disk ([`session`]), and the windows
//!   are asked to close as the close button would ([`system`]).

mod applescript;
pub mod session;
mod system;

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{Error, Result};

/// A browser whose tabs Relief can read and close.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Browser {
    Safari,
    Chrome,
    Firefox,
    Edge,
    Brave,
    Arc,
    Vivaldi,
    Opera,
    Chromium,
}

impl Browser {
    pub const ALL: [Browser; 9] = [
        Browser::Safari,
        Browser::Chrome,
        Browser::Firefox,
        Browser::Edge,
        Browser::Brave,
        Browser::Arc,
        Browser::Vivaldi,
        Browser::Opera,
        Browser::Chromium,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Browser::Safari => "Safari",
            Browser::Chrome => "Google Chrome",
            Browser::Firefox => "Firefox",
            Browser::Edge => "Microsoft Edge",
            Browser::Brave => "Brave",
            Browser::Arc => "Arc",
            Browser::Vivaldi => "Vivaldi",
            Browser::Opera => "Opera",
            Browser::Chromium => "Chromium",
        }
    }

    /// Icon id shared with the cleanup targets.
    pub fn icon_id(self) -> &'static str {
        match self {
            Browser::Safari => "safari",
            Browser::Firefox => "firefox",
            Browser::Brave => "brave",
            Browser::Arc => "arc",
            _ => "browser",
        }
    }

    /// Whether Relief handles this browser on the current system.
    pub fn on_this_system(self) -> bool {
        match self {
            Browser::Safari | Browser::Arc => cfg!(target_os = "macos"),
            // Under Windows, Chromium runs as chrome.exe, like Chrome.
            Browser::Chromium => !cfg!(target_os = "windows"),
            _ => true,
        }
    }

    /// Whether the tabs come from the session file the browser writes every
    /// few seconds (rather than from the browser itself): the most recent
    /// ones may be missing.
    pub fn reads_session(self) -> bool {
        !cfg!(target_os = "macos") || self == Browser::Firefox
    }

    /// Whether closing quits the browser, which may then reopen the same tabs
    /// at next launch if it is set to restore the previous session. On macOS,
    /// only the windows close and the browser keeps running (Firefox aside).
    pub fn quits(self) -> bool {
        self.reads_session()
    }

    /// Bundle identifier: AppleScript addresses the application by it, so
    /// that a localized or renamed application is still found.
    fn bundle_id(self) -> &'static str {
        match self {
            Browser::Safari => "com.apple.Safari",
            Browser::Chrome => "com.google.Chrome",
            Browser::Firefox => "org.mozilla.firefox",
            Browser::Edge => "com.microsoft.edgemac",
            Browser::Brave => "com.brave.Browser",
            Browser::Arc => "company.thebrowser.Browser",
            Browser::Vivaldi => "com.vivaldi.Vivaldi",
            Browser::Opera => "com.operasoftware.Opera",
            Browser::Chromium => "org.chromium.Chromium",
        }
    }

    /// Name of a tab's title in the browser's scripting dictionary.
    fn title_property(self) -> &'static str {
        match self {
            Browser::Safari => "name",
            _ => "title",
        }
    }
}

/// One open tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    pub url: String,
    pub title: String,
}

/// A tab, unless its URL is empty; untitled, it is named by its URL.
pub(crate) fn tab(url: &str, title: &str) -> Option<Tab> {
    let url = url.trim();
    (!url.is_empty()).then(|| Tab {
        url: url.to_owned(),
        title: if title.trim().is_empty() {
            url.to_owned()
        } else {
            title.to_owned()
        },
    })
}

/// A command whose console window stays hidden under Windows.
fn command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Bookmarks file (Netscape format, imported by every browser) holding the
/// tabs of each browser in a folder of its own.
pub fn bookmarks_html(saved: &[(Browser, Vec<Tab>)], title: &str) -> String {
    let mut html = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n\
         <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n",
    );
    html.push_str(&format!(
        "<TITLE>{0}</TITLE>\n<H1>{0}</H1>\n<DL><p>\n",
        escape(title)
    ));
    for (browser, tabs) in saved {
        html.push_str(&format!(
            "  <DT><H3>{}</H3>\n  <DL><p>\n",
            escape(browser.label())
        ));
        for t in tabs {
            html.push_str(&format!(
                "    <DT><A HREF=\"{}\">{}</A>\n",
                escape(&t.url),
                escape(&t.title)
            ));
        }
        html.push_str("  </DL><p>\n");
    }
    html.push_str("</DL><p>\n");
    html
}

/// Where the saved lists go: `~/Documents/Relief`.
pub fn save_dir() -> Option<PathBuf> {
    Some(crate::places::home()?.join("Documents").join("Relief"))
}

/// Writes the bookmarks file in `dir`, never over an existing file.
pub fn save(saved: &[(Browser, Vec<Tab>)], dir: &Path, stamp: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    let title = format!("Onglets fermés par Relief le {stamp}");
    let html = bookmarks_html(saved, &title);
    for n in 1.. {
        let name = if n == 1 {
            format!("Onglets {stamp}.html")
        } else {
            format!("Onglets {stamp} ({n}).html")
        };
        let path = dir.join(name);
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path);
        match file {
            Ok(mut f) => {
                use std::io::Write;
                f.write_all(html.as_bytes())
                    .map_err(|e| Error::io(&path, e))?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(Error::io(&path, e)),
        }
    }
    unreachable!("an unused file name always exists")
}

/// Browsers open right now. Asking does not launch them, and needs no
/// permission.
pub fn running() -> Vec<Browser> {
    if cfg!(target_os = "macos") {
        applescript::running()
    } else if cfg!(target_os = "windows") {
        system::windows_running()
    } else {
        system::linux_running()
    }
}

/// Open tabs of `b` (macOS asks for permission the first time).
pub fn list(b: Browser) -> Result<Vec<Tab>> {
    if b.reads_session() {
        let home = crate::places::home().ok_or(Error::NoHome)?;
        session::read(b, &home)
    } else {
        Ok(applescript::parse_tabs(&applescript::osascript(
            &applescript::list_script(b),
        )?))
    }
}

/// Asks the browser to close its windows (never a forced kill).
fn close(b: Browser) -> Result<()> {
    if cfg!(target_os = "macos") {
        applescript::osascript(&applescript::close_script(b)).map(drop)
    } else if cfg!(target_os = "windows") {
        system::windows_close(b)
    } else {
        system::linux_close(b)
    }
}

/// Saves the tabs of `b`, then closes its windows. Nothing is closed if the
/// list could not be saved. Returns the file written.
pub fn save_and_close(b: Browser, tabs: Vec<Tab>, dir: &Path, stamp: &str) -> Result<PathBuf> {
    let path = save(&[(b, tabs)], dir, stamp)?;
    close(b).map_err(|e| {
        Error::Browser(format!(
            "{e} · la liste reste enregistrée dans {}",
            path.display()
        ))
    })?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmarks_file_is_escaped_and_grouped() {
        let tabs = vec![Tab {
            url: "https://x.example/?a=1&b=\"2\"".into(),
            title: "<script>".into(),
        }];
        let html = bookmarks_html(&[(Browser::Chrome, tabs)], "Onglets");
        assert!(html.starts_with("<!DOCTYPE NETSCAPE-Bookmark-file-1>"));
        assert!(html.contains("<H3>Google Chrome</H3>"));
        assert!(html.contains("HREF=\"https://x.example/?a=1&amp;b=&quot;2&quot;\""));
        assert!(html.contains("&lt;script&gt;"));
        assert!(!html.contains("<script>"));
    }

    #[test]
    fn saving_never_overwrites() {
        let dir = tempfile::tempdir().expect("temporary folder");
        let tabs = vec![(Browser::Safari, Vec::new())];
        let a = save(&tabs, dir.path(), "2026-11-26 10h00").expect("first");
        let b = save(&tabs, dir.path(), "2026-11-26 10h00").expect("second");
        assert_ne!(a, b);
        assert!(b.to_string_lossy().ends_with("(2).html"));
    }

    #[test]
    fn each_system_has_its_browsers() {
        let here: Vec<Browser> = Browser::ALL
            .into_iter()
            .filter(|b| b.on_this_system())
            .collect();
        assert!(here.contains(&Browser::Chrome) && here.contains(&Browser::Firefox));
        assert_eq!(here.contains(&Browser::Safari), cfg!(target_os = "macos"));
        assert!(Browser::Firefox.reads_session() && Browser::Firefox.quits());
        assert!(tab("  ", "x").is_none());
    }
}

/// Real browsers on this machine: lists, saves then closes the tabs of each
/// open one, printing only counts. `cargo test real_browsers -- --ignored
/// --nocapture`; it closes real windows.
#[cfg(test)]
#[test]
#[ignore = "closes this machine's browser windows"]
fn real_browsers() {
    let dir = std::env::var_os("RELIEF_TABS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let open = running();
    println!("ouverts : {open:?}");
    for b in open {
        match list(b) {
            Ok(tabs) => {
                println!("{}: {} onglet(s)", b.label(), tabs.len());
                if std::env::var_os("RELIEF_TABS_CLOSE").is_some() && !tabs.is_empty() {
                    let closed = save_and_close(b, tabs, &dir, "essai");
                    println!(
                        "  fermeture : {:?}",
                        closed.map(|p| p.display().to_string())
                    );
                }
            }
            Err(e) => println!("{}: {e}", b.label()),
        }
    }
}
