//! Open tabs read from the session files browsers keep on disk, where no
//! scripting interface exists (Windows, Linux, and Firefox everywhere).
//!
//! Read-only: these files belong to the browser and are never modified.
//!
//! - Chromium browsers append their session to `<profile>/Sessions/Session_*`
//!   in the SNSS format: a list of commands (tab created in a window, page
//!   loaded, tab closed…) replayed here to rebuild the open tabs. The profiles
//!   open at the moment are named in `Local State`.
//! - Firefox writes `<profile>/sessionstore-backups/recovery.jsonlz4` every
//!   few seconds: JSON compressed with LZ4 behind a `mozLz40` header.
//!
//! Both lag a few seconds behind the browser: a tab opened just before may
//! be missing from the list.

use crate::i18n::{tr, trf};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::{Browser, Tab};
use crate::{Error, Result};

/// Folders holding a browser's profiles on this platform, most common first.
pub fn roots(b: Browser, home: &Path) -> Vec<PathBuf> {
    let env = |var: &str| std::env::var_os(var).map(PathBuf::from);
    let mut out = Vec::new();
    if cfg!(target_os = "windows") {
        let (local, roaming) = (env("LOCALAPPDATA"), env("APPDATA"));
        let at = |base: &Option<PathBuf>, rel: &str| base.as_ref().map(|d| d.join(rel));
        out.extend(match b {
            Browser::Chrome => at(&local, r"Google\Chrome\User Data"),
            Browser::Edge => at(&local, r"Microsoft\Edge\User Data"),
            Browser::Brave => at(&local, r"BraveSoftware\Brave-Browser\User Data"),
            Browser::Vivaldi => at(&local, r"Vivaldi\User Data"),
            Browser::Opera => at(&roaming, r"Opera Software\Opera Stable"),
            Browser::Chromium => at(&local, r"Chromium\User Data"),
            Browser::Firefox => at(&roaming, r"Mozilla\Firefox\Profiles"),
            Browser::Safari | Browser::Arc => None,
        });
    } else if cfg!(target_os = "macos") {
        let support = home.join("Library/Application Support");
        out.extend(
            match b {
                Browser::Chrome => Some("Google/Chrome"),
                Browser::Edge => Some("Microsoft Edge"),
                Browser::Brave => Some("BraveSoftware/Brave-Browser"),
                Browser::Vivaldi => Some("Vivaldi"),
                Browser::Opera => Some("com.operasoftware.Opera"),
                Browser::Chromium => Some("Chromium"),
                Browser::Arc => Some("Arc/User Data"),
                Browser::Firefox => Some("Firefox/Profiles"),
                Browser::Safari => None,
            }
            .map(|rel| support.join(rel)),
        );
    } else {
        // Native package, then Flatpak and Snap.
        let rels: &[&str] = match b {
            Browser::Chrome => &[
                ".config/google-chrome",
                ".var/app/com.google.Chrome/config/google-chrome",
            ],
            Browser::Edge => &[
                ".config/microsoft-edge",
                ".var/app/com.microsoft.Edge/config/microsoft-edge",
            ],
            Browser::Brave => &[
                ".config/BraveSoftware/Brave-Browser",
                ".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser",
            ],
            Browser::Vivaldi => &[
                ".config/vivaldi",
                ".var/app/com.vivaldi.Vivaldi/config/vivaldi",
            ],
            Browser::Opera => &[".config/opera", ".var/app/com.opera.Opera/config/opera"],
            Browser::Chromium => &[
                ".config/chromium",
                ".var/app/org.chromium.Chromium/config/chromium",
                "snap/chromium/common/chromium",
            ],
            Browser::Firefox => &[
                ".mozilla/firefox",
                ".var/app/org.mozilla.firefox/.mozilla/firefox",
                "snap/firefox/common/.mozilla/firefox",
            ],
            Browser::Safari | Browser::Arc => &[],
        };
        out.extend(rels.iter().map(|rel| home.join(rel)));
    }
    out
}

/// Open tabs of `b`, read from its session files.
pub fn read(b: Browser, home: &Path) -> Result<Vec<Tab>> {
    let roots: Vec<PathBuf> = roots(b, home).into_iter().filter(|r| r.is_dir()).collect();
    if roots.is_empty() {
        return Err(Error::Browser(
            tr("dossier du profil introuvable : liste des onglets impossible à lire").into(),
        ));
    }
    if let Some(root) = roots.iter().find(|r| denied(std::fs::read_dir(r).err())) {
        return Err(Error::Browser(if cfg!(target_os = "macos") {
            trf(
                "macOS refuse l'accès au dossier de {} : Réglages Système › Confidentialité et \
                 sécurité › Accès complet au disque, puis cochez Marge",
                &[&b.label()],
            )
        } else {
            trf("accès refusé à {}", &[&root.display()])
        }));
    }
    if b == Browser::Firefox {
        return firefox(&roots);
    }
    let files: Vec<Vec<u8>> = roots
        .iter()
        .flat_map(|r| chromium_sessions(r))
        .filter_map(|f| std::fs::read(f).ok())
        .collect();
    let mut tabs = Vec::new();
    let mut unreadable = false;
    for data in &files {
        match snss_tabs(data) {
            Some(t) => tabs.extend(t),
            None => unreadable = true,
        }
    }
    if tabs.is_empty() && unreadable {
        // Version 5 of the format is encrypted with the system's keychain.
        return Err(Error::Browser(
            tr("session chiffrée par le navigateur : liste des onglets illisible").into(),
        ));
    }
    Ok(tabs)
}

fn denied(e: Option<std::io::Error>) -> bool {
    e.is_some_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The most recently written file among `paths`.
fn newest(paths: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    paths
        .into_iter()
        .filter_map(|p| Some((modified(&p)?, p)))
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p)
}

// Firefox

fn firefox(roots: &[PathBuf]) -> Result<Vec<Tab>> {
    // Several profiles may exist: the one in use writes its recovery file
    // every few seconds, so it is the newest.
    let files = roots
        .iter()
        .filter_map(|r| std::fs::read_dir(r).ok())
        .flatten()
        .flatten()
        .map(|e| e.path().join("sessionstore-backups/recovery.jsonlz4"));
    let Some(file) = newest(files) else {
        return Err(Error::Browser(
            tr("Firefox n'a pas encore enregistré sa session : réessayez dans quelques secondes")
                .into(),
        ));
    };
    let data = std::fs::read(&file).map_err(|e| Error::io(&file, e))?;
    let json =
        mozlz4(&data).ok_or_else(|| Error::Browser(tr("session Firefox illisible").into()))?;
    firefox_tabs(&json).ok_or_else(|| Error::Browser(tr("session Firefox illisible").into()))
}

/// Decompresses a Mozilla `mozLz40` file: magic, little-endian size, then a
/// single LZ4 block.
pub fn mozlz4(data: &[u8]) -> Option<Vec<u8>> {
    let rest = data.strip_prefix(b"mozLz40\0")?;
    let size = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?) as usize;
    let out = lz4_block(rest.get(4..)?, size)?;
    (out.len() == size).then_some(out)
}

/// Decodes one LZ4 block (no frame) of at most `limit` bytes.
fn lz4_block(src: &[u8], limit: usize) -> Option<Vec<u8>> {
    // Session files are a few megabytes; refuse anything absurd.
    let limit = limit.min(512 << 20);
    let mut out = Vec::with_capacity(limit);
    let mut i = 0usize;
    let length = |base: usize, i: &mut usize| -> Option<usize> {
        let mut n = base;
        if base == 15 {
            loop {
                let b = *src.get(*i)?;
                *i += 1;
                n = n.checked_add(b as usize)?;
                if b != 255 {
                    break;
                }
            }
        }
        Some(n)
    };
    loop {
        let token = *src.get(i)?;
        i += 1;
        let literals = length((token >> 4) as usize, &mut i)?;
        out.extend_from_slice(src.get(i..i.checked_add(literals)?)?);
        i += literals;
        if i == src.len() {
            return Some(out);
        }
        let offset = u16::from_le_bytes([*src.get(i)?, *src.get(i + 1)?]) as usize;
        i += 2;
        let len = length((token & 15) as usize, &mut i)?.checked_add(4)?;
        if offset == 0 || offset > out.len() || out.len() + len > limit {
            return None;
        }
        // The match may overlap what it copies: byte by byte.
        let start = out.len() - offset;
        for k in 0..len {
            let byte = out[start + k];
            out.push(byte);
        }
    }
}

/// Tabs of Firefox's session JSON: each tab shows the entry at its 1-based
/// `index` in its history.
pub fn firefox_tabs(json: &[u8]) -> Option<Vec<Tab>> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let mut out = Vec::new();
    for w in v.get("windows")?.as_array()? {
        for t in w
            .get("tabs")
            .and_then(|t| t.as_array())
            .into_iter()
            .flatten()
        {
            let Some(entries) = t.get("entries").and_then(|e| e.as_array()) else {
                continue;
            };
            let index = t.get("index").and_then(|i| i.as_u64()).unwrap_or(1) as usize;
            let Some(entry) = entries.get(index.saturating_sub(1)).or(entries.last()) else {
                continue;
            };
            let url = entry.get("url").and_then(|u| u.as_str()).unwrap_or("");
            let title = entry.get("title").and_then(|u| u.as_str()).unwrap_or("");
            out.extend(super::tab(url, title));
        }
    }
    Some(out)
}

// Chromium

/// Session files of the profiles open in a Chromium user data folder:
/// `Local State` names them, and Opera keeps its single profile at the root.
fn chromium_sessions(root: &Path) -> Vec<PathBuf> {
    let mut profiles: Vec<PathBuf> = std::fs::read(root.join("Local State"))
        .ok()
        .and_then(|s| serde_json::from_slice::<serde_json::Value>(&s).ok())
        .and_then(|v| {
            let list = v.pointer("/profile/last_active_profiles")?.as_array()?;
            Some(
                list.iter()
                    .filter_map(|p| p.as_str())
                    .map(|p| root.join(p))
                    .collect(),
            )
        })
        .unwrap_or_default();
    if profiles.is_empty() {
        profiles.push(root.join("Default"));
    }
    profiles.push(root.to_path_buf());
    profiles.iter().filter_map(|p| session_file(p)).collect()
}

/// Current session file of a profile: the newest `Sessions/Session_*`, or
/// `Current Session` in older versions.
fn session_file(profile: &Path) -> Option<PathBuf> {
    let current = std::fs::read_dir(profile.join("Sessions"))
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("Session_"))
        });
    newest(current).or_else(|| {
        let old = profile.join("Current Session");
        old.is_file().then_some(old)
    })
}

// Command ids of Chromium's session service (session_service_commands.cc).
const SET_TAB_WINDOW: u8 = 0;
const SET_TAB_INDEX_IN_WINDOW: u8 = 2;
const UPDATE_TAB_NAVIGATION: u8 = 6;
const SET_SELECTED_NAVIGATION_INDEX: u8 = 7;
const TAB_CLOSED: u8 = 16;
const WINDOW_CLOSED: u8 = 17;

#[derive(Default)]
struct SessionTab {
    window: i32,
    position: i32,
    selected: Option<i32>,
    pages: HashMap<i32, (String, String)>,
}

/// Little-endian reader of Chromium's `Pickle` and plain payloads.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = (self.0.get(..n)?, self.0.get(n..)?);
        self.0 = rest;
        Some(head)
    }
    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.bytes(4)?.try_into().ok()?))
    }
    /// Pickled data is padded to 4 bytes.
    fn padded(&mut self, n: usize) -> Option<&'a [u8]> {
        let data = self.bytes(n)?;
        let pad = (4 - n % 4) % 4;
        self.bytes(pad.min(self.0.len()))?;
        Some(data)
    }
    fn string(&mut self) -> Option<String> {
        let n = usize::try_from(self.i32()?).ok()?;
        Some(String::from_utf8_lossy(self.padded(n)?).into_owned())
    }
    fn string16(&mut self) -> Option<String> {
        let n = usize::try_from(self.i32()?).ok()?;
        let units: Vec<u16> = self
            .padded(n.checked_mul(2)?)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        Some(String::from_utf16_lossy(&units))
    }
}

/// Replays an SNSS session file and returns the tabs still open, window by
/// window and in their order. A file cut short (the browser is writing it)
/// keeps what was read.
pub fn snss_tabs(data: &[u8]) -> Option<Vec<Tab>> {
    let mut r = Reader(data.strip_prefix(b"SNSS")?);
    let version = r.i32()?;
    if !matches!(version, 1 | 3) {
        // 2, 4 and 5 are encrypted.
        return None;
    }
    let mut tabs: HashMap<i32, SessionTab> = HashMap::new();
    let mut windows: Vec<i32> = Vec::new();
    while let Some(size) = r
        .bytes(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
    {
        let Some(command) = r.bytes(size) else { break };
        let Some((&id, payload)) = command.split_first() else {
            continue;
        };
        let mut p = Reader(payload);
        match id {
            SET_TAB_WINDOW => {
                if let (Some(window), Some(tab)) = (p.i32(), p.i32()) {
                    tabs.entry(tab).or_default().window = window;
                    if !windows.contains(&window) {
                        windows.push(window);
                    }
                }
            }
            SET_TAB_INDEX_IN_WINDOW => {
                if let (Some(tab), Some(index)) = (p.i32(), p.i32()) {
                    tabs.entry(tab).or_default().position = index;
                }
            }
            UPDATE_TAB_NAVIGATION => {
                // Pickle: payload size, then the fields.
                let page = (|| {
                    p.i32()?;
                    let (tab, index) = (p.i32()?, p.i32()?);
                    Some((tab, index, p.string()?, p.string16()?))
                })();
                if let Some((tab, index, url, title)) = page {
                    tabs.entry(tab)
                        .or_default()
                        .pages
                        .insert(index, (url, title));
                }
            }
            SET_SELECTED_NAVIGATION_INDEX => {
                if let (Some(tab), Some(index)) = (p.i32(), p.i32()) {
                    tabs.entry(tab).or_default().selected = Some(index);
                }
            }
            TAB_CLOSED => {
                if let Some(tab) = p.i32() {
                    tabs.remove(&tab);
                }
            }
            WINDOW_CLOSED => {
                if let Some(window) = p.i32() {
                    tabs.retain(|_, t| t.window != window);
                }
            }
            _ => {}
        }
    }
    let mut open: Vec<(usize, i32, Tab)> = tabs
        .into_values()
        .filter_map(|t| {
            let page = t
                .selected
                .and_then(|i| t.pages.get(&i))
                .or_else(|| t.pages.iter().max_by_key(|(i, _)| **i).map(|(_, p)| p))?;
            let window = windows
                .iter()
                .position(|w| *w == t.window)
                .unwrap_or(usize::MAX);
            Some((window, t.position, super::tab(&page.0, &page.1)?))
        })
        .collect();
    open.sort_by_key(|(w, pos, _)| (*w, *pos));
    Some(open.into_iter().map(|(_, _, t)| t).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds an SNSS file from `(id, payload)` commands.
    fn snss(commands: &[(u8, Vec<u8>)]) -> Vec<u8> {
        let mut out = b"SNSS".to_vec();
        out.extend(3i32.to_le_bytes());
        for (id, payload) in commands {
            out.extend(((payload.len() + 1) as u16).to_le_bytes());
            out.push(*id);
            out.extend(payload);
        }
        out
    }

    fn ints(v: &[i32]) -> Vec<u8> {
        v.iter().flat_map(|i| i.to_le_bytes()).collect()
    }

    fn pad(v: &mut Vec<u8>) {
        while !v.len().is_multiple_of(4) {
            v.push(0);
        }
    }

    fn navigation(tab: i32, index: i32, url: &str, title: &str) -> Vec<u8> {
        let mut body = ints(&[tab, index, url.len() as i32]);
        body.extend(url.as_bytes());
        pad(&mut body);
        let units: Vec<u16> = title.encode_utf16().collect();
        body.extend((units.len() as i32).to_le_bytes());
        body.extend(units.iter().flat_map(|u| u.to_le_bytes()));
        pad(&mut body);
        body.extend(ints(&[0, 0])); // further fields, ignored
        let mut out = (body.len() as u32).to_le_bytes().to_vec();
        out.extend(body);
        out
    }

    #[test]
    fn session_commands_are_replayed() {
        let closed = |id: i32| {
            let mut v = ints(&[id, 0]);
            v.extend(0i64.to_le_bytes());
            v
        };
        let data = snss(&[
            (SET_TAB_WINDOW, ints(&[1, 10])),
            (SET_TAB_WINDOW, ints(&[1, 11])),
            (SET_TAB_WINDOW, ints(&[2, 20])),
            (SET_TAB_WINDOW, ints(&[3, 30])),
            (SET_TAB_INDEX_IN_WINDOW, ints(&[10, 1])),
            (SET_TAB_INDEX_IN_WINDOW, ints(&[11, 0])),
            (
                UPDATE_TAB_NAVIGATION,
                navigation(10, 0, "https://a.example", "A"),
            ),
            (
                UPDATE_TAB_NAVIGATION,
                navigation(10, 1, "https://a2.example", "Ä ensuite"),
            ),
            (SET_SELECTED_NAVIGATION_INDEX, ints(&[10, 1])),
            (
                UPDATE_TAB_NAVIGATION,
                navigation(11, 0, "https://b.example", ""),
            ),
            (
                UPDATE_TAB_NAVIGATION,
                navigation(20, 0, "https://c.example", "C"),
            ),
            (
                UPDATE_TAB_NAVIGATION,
                navigation(30, 0, "https://gone.example", "W"),
            ),
            (
                UPDATE_TAB_NAVIGATION,
                navigation(12, 0, "https://closed.example", "X"),
            ),
            (TAB_CLOSED, closed(12)),
            (WINDOW_CLOSED, closed(3)),
            (42, vec![1, 2, 3]),
        ]);
        let tabs = snss_tabs(&data).expect("valid file");
        let urls: Vec<&str> = tabs.iter().map(|t| t.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://b.example",
                "https://a2.example",
                "https://c.example"
            ]
        );
        assert_eq!(tabs[0].title, "https://b.example", "untitled: the URL");
        assert_eq!(tabs[1].title, "Ä ensuite");

        // Cut in the middle of a command: what came before is kept.
        let cut = &data[..data.len() - 2];
        assert_eq!(snss_tabs(cut).expect("truncated").len(), 3);
        assert!(snss_tabs(b"NOPE").is_none());
    }

    #[test]
    fn lz4_blocks_decode_with_overlapping_matches() {
        // "abc", then 9 bytes copied from 3 back, then "!".
        let mut file = b"mozLz40\0".to_vec();
        file.extend(13u32.to_le_bytes());
        file.extend([0x35, b'a', b'b', b'c', 3, 0, 0x10, b'!']);
        assert_eq!(mozlz4(&file).expect("valid"), b"abcabcabcabc!");

        // Long literal run (length extension bytes).
        let text = vec![b'x'; 300];
        let mut block = vec![0xF0, (300 - 15 - 255) as u8];
        block.insert(1, 255);
        block.extend(&text);
        assert_eq!(lz4_block(&block, 300).expect("valid"), text);

        // A match pointing before the start is refused.
        assert!(lz4_block(&[0x10, b'a', 9, 0], 100).is_none());
        assert!(mozlz4(b"mozLz40\0\x05\0\0\0\x10a").is_none(), "wrong size");
    }

    #[test]
    fn firefox_tabs_follow_their_history_index() {
        let json = br#"{"windows":[{"tabs":[
            {"entries":[{"url":"https://old.example","title":"Old"},{"url":"https://new.example","title":"New"}],"index":2},
            {"entries":[{"url":"https://solo.example"}]},
            {"entries":[]}
        ]},{"tabs":[{"entries":[{"url":"about:blank","title":""}],"index":1}]}],
        "_closedWindows":[{"tabs":[{"entries":[{"url":"https://closed.example"}],"index":1}]}]}"#;
        let tabs = firefox_tabs(json).expect("valid");
        let urls: Vec<&str> = tabs.iter().map(|t| t.url.as_str()).collect();
        assert_eq!(
            urls,
            ["https://new.example", "https://solo.example", "about:blank"]
        );
        assert_eq!(tabs[0].title, "New");
    }

    #[test]
    fn profiles_are_read_from_local_state() {
        let dir = crate::util::test_dir();
        let root = dir.path();
        std::fs::write(
            root.join("Local State"),
            br#"{"profile":{"last_active_profiles":["Profile 2"]}}"#,
        )
        .expect("write");
        let write = |profile: &str, url: &str| {
            let sessions = root.join(profile).join("Sessions");
            std::fs::create_dir_all(&sessions).expect("mkdir");
            let data = snss(&[
                (SET_TAB_WINDOW, ints(&[1, 1])),
                (UPDATE_TAB_NAVIGATION, navigation(1, 0, url, "")),
            ]);
            std::fs::write(sessions.join("Session_13300000000000000"), data).expect("write");
        };
        write("Profile 2", "https://open.example");
        write("Default", "https://not-open.example");
        let files = chromium_sessions(root);
        assert_eq!(files.len(), 1);
        let tabs = snss_tabs(&std::fs::read(&files[0]).expect("read")).expect("valid");
        assert_eq!(tabs[0].url, "https://open.example");
    }

    /// Reads this machine's real sessions and prints only how many tabs were
    /// found (no address): `cargo test real_sessions -- --ignored --nocapture`.
    #[test]
    #[ignore = "reads this machine's browser sessions"]
    fn real_sessions() {
        let home = crate::system::places::home().expect("home");
        for b in [
            Browser::Chrome,
            Browser::Firefox,
            Browser::Edge,
            Browser::Brave,
        ] {
            match read(b, &home) {
                Ok(tabs) => println!("{}: {} onglet(s)", b.label(), tabs.len()),
                Err(e) => println!("{}: {e}", b.label()),
            }
        }
    }
}
