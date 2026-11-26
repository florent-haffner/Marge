//! Formatting of sizes, counts, ages and dates, and the current time.

use crate::stats::{DAY, YEAR};

/// Decimal size with French units: `88,8 Go`.
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["o", "Ko", "Mo", "Go", "To", "Po"];
    if bytes < 1000 {
        return format!("{bytes} o");
    }
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1000.0 && u < UNITS.len() - 1 {
        v /= 1000.0;
        u += 1;
    }
    let s = if v >= 100.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}").replace('.', ",")
    };
    format!("{s}\u{a0}{}", UNITS[u])
}

/// `1234567` → `1 234 567` (narrow no-break spaces, French style).
pub fn count(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3 * 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('\u{202F}');
        }
        out.push(c);
    }
    out
}

pub fn age(seconds: i64) -> String {
    let s = seconds.max(0);
    if s < DAY {
        "aujourd'hui".into()
    } else if s < 60 * DAY {
        format!("{} j", s / DAY)
    } else if s < 2 * YEAR {
        format!("{} mois", s / (30 * DAY))
    } else {
        format!("{:.1} ans", s as f64 / YEAR as f64).replace('.', ",")
    }
}

pub fn date(ts: i64) -> String {
    use chrono::TimeZone;
    match chrono::Local.timestamp_opt(ts, 0).single() {
        Some(d) if ts > 0 => d.format("%d/%m/%Y").to_string(),
        _ => "—".into(),
    }
}

/// Date and time for a file name: `2026-11-26 10h12` (local time).
pub fn stamp(ts: i64) -> String {
    use chrono::TimeZone;
    match chrono::Local.timestamp_opt(ts, 0).single() {
        Some(d) => d.format("%Y-%m-%d %Hh%M").to_string(),
        None => "date inconnue".into(),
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

/// Temporary directory for tests, inside the project (hence inside the
/// user's home, where Strata is allowed to delete).
#[cfg(test)]
pub fn test_dir() -> tempfile::TempDir {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    tempfile::tempdir_in(base).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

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
