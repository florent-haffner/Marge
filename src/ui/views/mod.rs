//! The five main views, one module each, as `impl StrataApp` blocks.

mod apps;
mod cleanup;
mod explorer;
mod files;
mod overview;
mod suggestions;

pub use files::FileFilter;

/// Shorten a label to `max` characters with an ellipsis.
pub(crate) fn ellipsize(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        let cut: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}
