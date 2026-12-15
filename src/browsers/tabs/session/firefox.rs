//! Firefox: the recovery file of the profile in use, LZ4-compressed JSON.

use super::Tab;
use super::newest;
use crate::i18n::tr;
use crate::{Error, Result};
use std::path::PathBuf;

pub(super) fn firefox(roots: &[PathBuf]) -> Result<Vec<Tab>> {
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
            out.extend(super::super::tab(url, title));
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
