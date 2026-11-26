pub mod app;
pub mod fonts;
pub mod icons;
pub mod png;
pub mod theme;
pub mod views;
pub mod widgets;

pub use app::ReliefApp;

#[cfg(test)]
mod tests;

/// Example end-of-batch report for screenshots (`--demo-batch-report`).
pub fn demo_batch_report() -> app::videos::BatchReport {
    let root = crate::places::home().unwrap_or_default().join("NAS/Séries");
    app::videos::BatchReport::demo(root)
}
