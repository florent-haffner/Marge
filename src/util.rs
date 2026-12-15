//! Formatting of sizes, counts, ages and dates, and the current time.

use crate::analysis::stats::{DAY, YEAR};
use crate::i18n::{self, Lang, tr, trf};

/// Decimal size in the interface language: `88,8 Go`, `88.8 GB`, `88,8 GB`.
pub fn size(bytes: u64) -> String {
    let lang = i18n::current();
    let units: [&str; 6] = if lang == Lang::Fr {
        ["o", "Ko", "Mo", "Go", "To", "Po"]
    } else {
        ["B", "kB", "MB", "GB", "TB", "PB"]
    };
    if bytes < 1000 {
        return format!("{bytes} {}", units[0]);
    }
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1000.0 && u < units.len() - 1 {
        v /= 1000.0;
        u += 1;
    }
    let s = if v >= 100.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}").replace('.', &lang.decimal().to_string())
    };
    format!("{s}\u{a0}{}", units[u])
}

/// `1234567` → `1 234 567` (French), `1,234,567` (English), `1.234.567`
/// (Italian, German).
pub fn count(n: u64) -> String {
    let sep = match i18n::current() {
        Lang::Fr => '\u{202F}',
        Lang::En => ',',
        Lang::It | Lang::De => '.',
    };
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3 * 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

pub fn age(seconds: i64) -> String {
    let s = seconds.max(0);
    if s < DAY {
        tr("aujourd'hui").into()
    } else if s < 60 * DAY {
        trf("{} j", &[&(s / DAY)])
    } else if s < 2 * YEAR {
        trf("{} mois", &[&(s / (30 * DAY))])
    } else {
        let years = format!("{:.1}", s as f64 / YEAR as f64)
            .replace('.', &i18n::current().decimal().to_string());
        trf("{} ans", &[&years])
    }
}

pub fn date(ts: i64) -> String {
    use chrono::TimeZone;
    match chrono::Local.timestamp_opt(ts, 0).single() {
        Some(d) if ts > 0 => d
            .format(match i18n::current() {
                Lang::En => "%Y-%m-%d",
                Lang::De => "%d.%m.%Y",
                Lang::Fr | Lang::It => "%d/%m/%Y",
            })
            .to_string(),
        _ => "—".into(),
    }
}

/// Date and time for a file name: `2026-11-26 10h12` (local time).
pub fn stamp(ts: i64) -> String {
    use chrono::TimeZone;
    match chrono::Local.timestamp_opt(ts, 0).single() {
        Some(d) => d.format("%Y-%m-%d %Hh%M").to_string(),
        None => tr("date inconnue").into(),
    }
}

/// Last component of a path, or the whole path for a root such as `/`.
pub fn folder_name(p: &std::path::Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// The absolute, resolved form of `path`, without the `\\?\` prefix that
/// Windows adds: `C:\Users\…` rather than `\\?\C:\Users\…`, so that paths
/// compare, display and pass the safety rules like the ones users type.
pub fn canonical(path: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    let c = path.canonicalize()?;
    Ok(if cfg!(windows) { strip_verbatim(c) } else { c })
}

/// `\\?\C:\x` → `C:\x`, `\\?\UNC\server\share` → `\\server\share`.
pub(crate) fn strip_verbatim(p: std::path::PathBuf) -> std::path::PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}").into();
    }
    match s.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.into(),
        _ => p,
    }
}

/// Temporary directory for tests, inside the project when it lies in the
/// user's home (where Marge is allowed to delete), in the home otherwise
/// (a CI checkout on another drive).
#[cfg(test)]
pub fn test_dir() -> tempfile::TempDir {
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let base = match crate::system::places::home() {
        Some(h) if !project.starts_with(&h) => h.join("marge-test-tmp"),
        _ => project.join("target/test-tmp"),
    };
    std::fs::create_dir_all(&base).unwrap();
    tempfile::tempdir_in(base).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbatim_prefixes_are_dropped() {
        use std::path::PathBuf;
        let s = |p: &str| strip_verbatim(PathBuf::from(p));
        assert_eq!(s(r"\\?\C:\Users\a"), PathBuf::from(r"C:\Users\a"));
        assert_eq!(s(r"\\?\UNC\nas\films"), PathBuf::from(r"\\nas\films"));
        assert_eq!(s(r"\\?\Volume{x}\a"), PathBuf::from(r"\\?\Volume{x}\a"));
        assert_eq!(s("/home/a"), PathBuf::from("/home/a"));
    }

    #[test]
    fn formats() {
        assert_eq!(count(1234567), "1\u{202F}234\u{202F}567");
        assert_eq!(count(12), "12");
        assert_eq!(size(512), "512 o");
        assert_eq!(size(88_800_000_000), "88,8\u{a0}Go");
        assert_eq!(size(367_000_000), "367\u{a0}Mo");
        assert_eq!(age(3 * DAY), "3 j");
        assert_eq!(age(3 * YEAR), "3,0 ans");
        assert_eq!(folder_name(std::path::Path::new("/a/demo")), "demo");
        assert_eq!(folder_name(std::path::Path::new("/")), "/");
    }
}
