pub mod app;
pub mod fonts;
pub mod icons;
pub mod png;
pub mod theme;
pub mod views;
pub mod widgets;

pub use app::ReliefApp;

// Shortcut labels: macOS signs on a Mac; key names elsewhere, where the
// shortcuts use Ctrl and those signs are missing from most fonts.
const MAC: bool = cfg!(target_os = "macos");

/// The Backspace key.
pub const BACKSPACE: &str = if MAC { "⌫" } else { "Retour arrière" };
/// The up arrow, as part of a shortcut.
pub const ARROW_UP: &str = if MAC { "↑" } else { "Haut" };

/// A Command-key shortcut: `⌘O` on macOS, `Ctrl+O` elsewhere.
pub fn cmd_key(key: &str) -> String {
    if MAC {
        format!("⌘{key}")
    } else {
        format!("Ctrl+{key}")
    }
}

/// A Shift + Command shortcut: `⇧⌘T` on macOS, `Ctrl+Maj+T` elsewhere.
pub fn cmd_shift_key(key: &str) -> String {
    if MAC {
        format!("⇧⌘{key}")
    } else {
        format!("Ctrl+Maj+{key}")
    }
}

#[cfg(test)]
mod tests;

/// Example end-of-batch report for screenshots (`--demo-batch-report`).
pub fn demo_batch_report() -> app::videos::BatchReport {
    let root = crate::places::home().unwrap_or_default().join("NAS/Séries");
    app::videos::BatchReport::demo(root)
}
