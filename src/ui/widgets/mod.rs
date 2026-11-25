//! Reusable widgets, by family. Everything is re-exported here, so callers
//! simply `use crate::ui::widgets::…`.

mod brand;
mod buttons;
mod charts;
mod dialog;
mod feedback;
mod layout;
mod treemap;

pub use brand::*;
pub use buttons::*;
pub use charts::*;
pub use dialog::*;
pub use feedback::*;
pub use layout::*;
pub use treemap::*;
