//! Chromium browsers: the SNSS session files of the open profiles, replayed.

use super::Tab;
use super::newest;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Session files of the profiles open in a Chromium user data folder:
/// `Local State` names them, and Opera keeps its single profile at the root.
pub(super) fn chromium_sessions(root: &Path) -> Vec<PathBuf> {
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
            Some((window, t.position, super::super::tab(&page.0, &page.1)?))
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
    fn profiles_are_read_from_local_state() {
        let dir = crate::system::fs::test_dir();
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
}
