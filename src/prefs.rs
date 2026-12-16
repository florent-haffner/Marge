//! User preferences, kept between launches in a small JSON file:
//! `~/Library/Application Support/Marge/settings.json` on macOS,
//! `%APPDATA%\Marge\settings.json` on Windows and
//! `$XDG_CONFIG_HOME/marge/settings.json` (by default `~/.config/marge`) on Linux.
//!
//! A missing or unreadable file gives the defaults; an unknown key is ignored,
//! so older and newer versions of Marge can share the file.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    fn key(self) -> &'static str {
        match self {
            ThemeChoice::System => "system",
            ThemeChoice::Light => "light",
            ThemeChoice::Dark => "dark",
        }
    }

    pub fn parse(s: &str) -> Option<ThemeChoice> {
        match s {
            "system" => Some(ThemeChoice::System),
            "light" => Some(ThemeChoice::Light),
            "dark" => Some(ThemeChoice::Dark),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefs {
    pub theme: ThemeChoice,
    /// Look for a newer release on GitHub at launch.
    pub check_updates: bool,
    /// Scan options.
    pub skip_hidden: bool,
    pub same_filesystem: bool,
    /// Interface language: the system's, or one the user picked.
    pub language: crate::i18n::Choice,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            theme: ThemeChoice::System,
            check_updates: true,
            // Hidden files are mostly settings and application state: left
            // out by default, regenerable caches aside (see scan.rs).
            skip_hidden: true,
            same_filesystem: false,
            language: crate::i18n::Choice::System,
        }
    }
}

impl Prefs {
    /// How a scan honours these settings (hidden files, other file systems).
    pub fn scan_options(&self) -> crate::analysis::scan::ScanOptions {
        crate::analysis::scan::ScanOptions {
            skip_hidden: self.skip_hidden,
            same_filesystem: self.same_filesystem,
        }
    }

    fn decode(s: &str) -> Prefs {
        let mut p = Prefs::default();
        let Ok(v) = serde_json::from_str::<Value>(s) else {
            return p;
        };
        if let Some(t) = v
            .get("theme")
            .and_then(Value::as_str)
            .and_then(ThemeChoice::parse)
        {
            p.theme = t;
        }
        let flag = |key: &str, into: &mut bool| {
            if let Some(b) = v.get(key).and_then(Value::as_bool) {
                *into = b;
            }
        };
        if let Some(l) = v
            .get("language")
            .and_then(Value::as_str)
            .and_then(crate::i18n::Choice::parse)
        {
            p.language = l;
        }
        flag("check_updates", &mut p.check_updates);
        flag("skip_hidden", &mut p.skip_hidden);
        flag("same_filesystem", &mut p.same_filesystem);
        p
    }

    fn encode(&self) -> String {
        serde_json::to_string_pretty(&json!({
            "theme": self.theme.key(),
            "check_updates": self.check_updates,
            "skip_hidden": self.skip_hidden,
            "same_filesystem": self.same_filesystem,
            "language": self.language.key(),
        }))
        .unwrap_or_default()
    }

    pub fn load_from(file: &Path) -> Prefs {
        std::fs::read_to_string(file)
            .map(|s| Prefs::decode(&s))
            .unwrap_or_default()
    }

    pub fn save_to(&self, file: &Path) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(file, self.encode())
    }

    /// The user's preferences, or the defaults.
    pub fn load() -> Prefs {
        let Some(f) = file() else {
            return Prefs::default();
        };
        Prefs::load_or_adopt(&f, legacy_file().as_deref())
    }

    /// Reads `file`; when it does not exist yet, takes over the preferences
    /// saved under the former name (`legacy`) and writes them to `file`. The
    /// old file is left as it is.
    fn load_or_adopt(file: &Path, legacy: Option<&Path>) -> Prefs {
        if !file.exists()
            && let Some(old) = legacy.filter(|l| l.is_file())
        {
            let prefs = Prefs::load_from(old);
            let _ = prefs.save_to(file);
            return prefs;
        }
        Prefs::load_from(file)
    }

    /// Saves silently: a preference that cannot be written only lasts until
    /// the window closes.
    pub fn save(&self) {
        if let Some(f) = file() {
            let _ = self.save_to(&f);
        }
    }
}

/// Where the preferences live.
pub fn file() -> Option<PathBuf> {
    file_for("Marge", "marge")
}

/// Where Marge kept them under its former name, Relief.
fn legacy_file() -> Option<PathBuf> {
    file_for("Relief", "relief")
}

/// `settings.json` in the folder named `name` (`linux_name` on Linux).
fn file_for(name: &str, linux_name: &str) -> Option<PathBuf> {
    let h = crate::system::places::home()?;
    let dir = if cfg!(target_os = "macos") {
        h.join("Library/Application Support").join(name)
    } else if cfg!(windows) {
        std::env::var_os("APPDATA")
            .map_or_else(|| h.join("AppData/Roaming"), PathBuf::from)
            .join(name)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map_or_else(|| h.join(".config"), PathBuf::from)
            .join(linux_name)
    };
    Some(dir.join("settings.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_saved_under_the_former_name_are_taken_over() {
        let dir = crate::system::fs::test_dir();
        let old = dir.path().join("Relief/settings.json");
        let new = dir.path().join("Marge/settings.json");
        let prefs = Prefs {
            check_updates: !Prefs::default().check_updates,
            ..Prefs::default()
        };
        prefs.save_to(&old).unwrap();

        assert_eq!(Prefs::load_or_adopt(&new, Some(&old)), prefs);
        assert_eq!(Prefs::load_from(&new), prefs, "written under the new name");
        assert!(old.exists(), "the old file is left alone");

        // Once the new file exists, it wins.
        Prefs::default().save_to(&new).unwrap();
        assert_eq!(Prefs::load_or_adopt(&new, Some(&old)), Prefs::default());
    }

    #[test]
    fn round_trip_and_defaults() {
        let dir = crate::system::fs::test_dir();
        let f = dir.path().join("sub/settings.json");
        assert_eq!(Prefs::load_from(&f), Prefs::default());
        let p = Prefs {
            theme: ThemeChoice::Dark,
            check_updates: false,
            skip_hidden: false,
            same_filesystem: true,
            language: crate::i18n::Choice::Fixed(crate::i18n::Lang::De),
        };
        p.save_to(&f).unwrap();
        assert_eq!(Prefs::load_from(&f), p);
    }

    #[test]
    fn tolerates_junk_and_unknown_keys() {
        assert_eq!(Prefs::decode("pas du json"), Prefs::default());
        let p = Prefs::decode(r#"{"theme":"light","future":1,"check_updates":"oui"}"#);
        assert_eq!(p.theme, ThemeChoice::Light);
        assert!(p.check_updates);
    }
}
