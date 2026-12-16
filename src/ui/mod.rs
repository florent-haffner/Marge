pub mod app;
pub mod file_filter;
pub mod fonts;
pub mod icons;
pub mod plans;
pub mod png;
pub mod theme;
pub mod views;
pub mod widgets;

pub use app::MargeApp;

// Shortcut labels: macOS signs on a Mac; key names elsewhere, where the
// shortcuts use Ctrl and those signs are missing from most fonts.
const MAC: bool = cfg!(target_os = "macos");

/// The Backspace key.
pub fn backspace() -> &'static str {
    if MAC {
        "⌫"
    } else {
        crate::i18n::tr("Retour arrière")
    }
}
/// The up arrow, as part of a shortcut.
pub fn arrow_up() -> &'static str {
    if MAC { "↑" } else { crate::i18n::tr("Haut") }
}

/// A Command-key shortcut: `⌘O` on macOS, `Ctrl+O` elsewhere.
pub fn cmd_key(key: &str) -> String {
    if MAC {
        format!("⌘{key}")
    } else {
        crate::i18n::trf("Ctrl+{}", &[&key])
    }
}

/// A Shift + Command shortcut: `⇧⌘T` on macOS, `Ctrl+Maj+T` elsewhere.
pub fn cmd_shift_key(key: &str) -> String {
    if MAC {
        format!("⇧⌘{key}")
    } else {
        crate::i18n::trf("Ctrl+Maj+{}", &[&key])
    }
}

#[cfg(test)]
mod tests;

/// Example local models for screenshots (`--demo-models`).
pub fn demo_models() -> crate::models::Inventory {
    views::demo_models()
}

/// Example end-of-batch report for screenshots (`--demo-batch-report`).
pub fn demo_batch_report() -> app::videos::BatchReport {
    let root = crate::places::home().unwrap_or_default().join("NAS/Séries");
    app::videos::BatchReport::demo(root)
}
