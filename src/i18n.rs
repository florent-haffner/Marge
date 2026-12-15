//! Translation of the interface: French (the source), English, Italian and
//! German.
//!
//! Gettext-style: the French text written in the code *is* the key.
//! [`tr`] returns its translation in the current language, [`trf`] does the
//! same for a template whose `{}` (or `{0}`, `{1}`… when a translation needs
//! another order) are then replaced by the arguments. Translations live in
//! `locales/<lang>.json`, a flat `{"French": "translation"}` object embedded
//! in the binary. A text missing from a catalog falls back to French; the
//! `every_text_is_translated` test checks that none is missing.
//!
//! The language follows the system unless the user picked one in the
//! settings ([`Choice`], saved by [`crate::prefs`]). Unknown system
//! languages get English.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    Fr,
    En,
    It,
    De,
}

impl Lang {
    pub const ALL: [Lang; 4] = [Lang::Fr, Lang::En, Lang::It, Lang::De];

    pub fn code(self) -> &'static str {
        match self {
            Lang::Fr => "fr",
            Lang::En => "en",
            Lang::It => "it",
            Lang::De => "de",
        }
    }

    /// The language's own name, as shown in the settings.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Fr => "Français",
            Lang::En => "English",
            Lang::It => "Italiano",
            Lang::De => "Deutsch",
        }
    }

    pub fn parse(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code() == code)
    }

    /// From a locale such as `fr-CH`, `de_DE.UTF-8` or `it`.
    pub fn from_locale(locale: &str) -> Option<Lang> {
        let lang = locale
            .split(['-', '_', '.', '@'])
            .next()?
            .to_ascii_lowercase();
        Lang::parse(&lang)
    }

    /// Decimal separator of numbers.
    pub fn decimal(self) -> char {
        match self {
            Lang::En => '.',
            _ => ',',
        }
    }
}

/// What the user chose in the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Choice {
    #[default]
    System,
    Fixed(Lang),
}

impl Choice {
    pub fn key(self) -> &'static str {
        match self {
            Choice::System => "system",
            Choice::Fixed(l) => l.code(),
        }
    }

    pub fn parse(s: &str) -> Option<Choice> {
        if s == "system" {
            Some(Choice::System)
        } else {
            Lang::parse(s).map(Choice::Fixed)
        }
    }

    pub fn resolve(self) -> Lang {
        match self {
            Choice::System => system(),
            Choice::Fixed(l) => l,
        }
    }
}

/// The system's language, among the four; English otherwise.
pub fn system() -> Lang {
    sys_locale::get_locales()
        .find_map(|l| Lang::from_locale(&l))
        .unwrap_or(Lang::En)
}

/// French by default: tests and the core speak the source language until
/// the application picks one.
static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(lang: Lang) {
    let i = Lang::ALL.iter().position(|l| *l == lang).unwrap_or(0);
    CURRENT.store(i as u8, Ordering::Relaxed);
}

pub fn current() -> Lang {
    Lang::ALL[usize::from(CURRENT.load(Ordering::Relaxed)) % Lang::ALL.len()]
}

const EN: &str = include_str!("../locales/en.json");
const IT: &str = include_str!("../locales/it.json");
const DE: &str = include_str!("../locales/de.json");

type Catalog = HashMap<String, String>;

fn catalog(lang: Lang) -> Option<&'static Catalog> {
    static CATALOGS: OnceLock<[Catalog; 3]> = OnceLock::new();
    let all = CATALOGS
        .get_or_init(|| [EN, IT, DE].map(|src| serde_json::from_str(src).unwrap_or_default()));
    match lang {
        Lang::Fr => None,
        Lang::En => Some(&all[0]),
        Lang::It => Some(&all[1]),
        Lang::De => Some(&all[2]),
    }
}

/// `fr` in the current language.
pub fn tr(fr: &'static str) -> &'static str {
    match catalog(current()).and_then(|c| c.get(fr)) {
        Some(t) => t.as_str(),
        None => fr,
    }
}

/// Fills `{}` placeholders in order, or `{0}`, `{1}`… by position.
pub fn fill(template: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut next = 0;
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start].replace("}}", "}"));
        let after = &rest[start + 1..];
        if let Some(stripped) = after.strip_prefix('{') {
            out.push('{');
            rest = stripped;
            continue;
        }
        let Some(end) = after.find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let inner = &after[..end];
        let index = if inner.is_empty() {
            next += 1;
            Some(next - 1)
        } else {
            inner.parse::<usize>().ok()
        };
        match index.and_then(|i| args.get(i)) {
            Some(a) => out.push_str(&a.to_string()),
            None => out.push_str(&rest[start..start + end + 2]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(&rest.replace("}}", "}"));
    out
}

/// `fr` translated, with its placeholders filled.
pub fn trf(fr: &'static str, args: &[&dyn std::fmt::Display]) -> String {
    fill(tr(fr), args)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `fr` in `lang` (French itself, or the text when no translation exists).
    fn tr_in(lang: Lang, fr: &str) -> &str {
        catalog(lang)
            .and_then(|c| c.get(fr))
            .map_or(fr, String::as_str)
    }

    #[test]
    fn locales_map_to_languages() {
        assert_eq!(Lang::from_locale("fr-CH"), Some(Lang::Fr));
        assert_eq!(Lang::from_locale("de_DE.UTF-8"), Some(Lang::De));
        assert_eq!(Lang::from_locale("it"), Some(Lang::It));
        assert_eq!(Lang::from_locale("en-US"), Some(Lang::En));
        assert_eq!(Lang::from_locale("es-ES"), None);
        assert_eq!(Choice::parse("system"), Some(Choice::System));
        assert_eq!(Choice::parse("de"), Some(Choice::Fixed(Lang::De)));
        assert_eq!(Choice::Fixed(Lang::It).key(), "it");
    }

    #[test]
    fn placeholders_fill_in_order_or_by_position() {
        assert_eq!(fill("{} sur {}", &[&1, &2]), "1 sur 2");
        assert_eq!(fill("{1} of {0}", &[&"a", &"b"]), "b of a");
        assert_eq!(fill("{{x}} {}", &[&5]), "{x} 5");
        assert_eq!(fill("sans", &[]), "sans");
        assert_eq!(fill("{} et {}", &[&1]), "1 et {}");
    }

    #[test]
    fn catalogs_parse_and_fall_back_to_french() {
        for l in [Lang::En, Lang::It, Lang::De] {
            let c = catalog(l).expect("catalog");
            assert!(!c.is_empty(), "{l:?} catalog empty or invalid JSON");
        }
        assert_eq!(
            tr_in(Lang::De, "texte absent du catalogue"),
            "texte absent du catalogue"
        );
        assert_eq!(tr_in(Lang::Fr, "Réglages"), "Réglages");
    }

    /// Every text passed to `tr`/`trf` in the sources has its translation in
    /// the three catalogs, with the same placeholders.
    #[test]
    fn every_text_is_translated() {
        let texts = source_texts();
        assert!(texts.len() > 100, "found only {} texts", texts.len());
        let mut missing = Vec::new();
        for l in [Lang::En, Lang::It, Lang::De] {
            let c = catalog(l).expect("catalog");
            for t in &texts {
                match c.get(t) {
                    None => missing.push(format!("{:?} manque : {t:?}", l)),
                    Some(tr) if placeholders(tr) != placeholders(t) => {
                        missing.push(format!("{:?} paramètres différents : {t:?} → {tr:?}", l))
                    }
                    Some(_) => {}
                }
            }
        }
        assert!(missing.is_empty(), "{}", missing.join("\n"));
    }

    /// Number of placeholders (order-free: `{}` and `{n}` count alike).
    fn placeholders(s: &str) -> usize {
        let s = s.replace("{{", "").replace("}}", "");
        s.matches('{').count()
    }

    /// The literals passed to `tr("…")` and `trf("…"` in `src/`.
    pub(crate) fn source_texts() -> std::collections::BTreeSet<String> {
        let mut out = std::collections::BTreeSet::new();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).expect("src").flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|e| e == "rs")
                    // This file's own `tr(` and `trf(` are not texts.
                    && p.file_name().is_some_and(|n| n != "i18n.rs")
                {
                    // A Windows checkout may have CRLF line ends; rustc reads them as LF.
                    let src = std::fs::read_to_string(&p)
                        .expect("read")
                        .replace("\r\n", "\n");
                    collect(&src, &mut out);
                }
            }
        }
        out
    }

    fn collect(src: &str, out: &mut std::collections::BTreeSet<String>) {
        for marker in ["tr(", "trf("] {
            let mut rest = src;
            while let Some(i) = rest.find(marker) {
                // Not part of a longer name (`attr(`, `ptr(`…).
                let before = rest[..i].chars().next_back();
                rest = &rest[i + marker.len()..];
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                // rustfmt may put the literal on the next line.
                if let Some(lit) = rest.trim_start().strip_prefix('"').and_then(literal) {
                    out.insert(lit);
                }
            }
        }
    }

    /// The Rust string literal at the start of `s` (opening quote consumed),
    /// with escapes and line continuations resolved.
    fn literal(s: &str) -> Option<String> {
        let mut out = String::new();
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    'u' => {
                        // \u{a0}
                        chars.next();
                        let hex: String = chars.by_ref().take_while(|c| *c != '}').collect();
                        out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                    }
                    '\n' => {
                        while chars.peek().is_some_and(|c| c.is_whitespace()) {
                            chars.next();
                        }
                    }
                    other => out.push(other),
                },
                c => out.push(c),
            }
        }
        None
    }
}
