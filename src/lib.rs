//! Marge's core: everything except the user interface.
//!
//! - [`analysis`]: [`analysis::scan`] walks a folder in parallel into a
//!   [`analysis::model::Tree`], [`analysis::stats`] summarizes a subtree,
//!   [`analysis::suggest`] proposes optimisations;
//! - [`cleaning`]: [`cleaning::cleanup`] empties caches and the trash,
//!   [`cleaning::temp`] picks the old temporary files it may delete,
//!   [`cleaning::autoclean`] schedules it weekly;
//! - [`browsers`]: [`browsers::privacy`] clears browser history, cookies and
//!   sessions on demand, [`browsers::firefox`] edits the database Firefox keeps
//!   its history in, [`browsers::tabs`] saves then closes browser tabs;
//! - [`apps`] uninstalls applications;
//! - [`models`] finds the local AI models (Ollama, Docker, Hugging Face,
//!   LM Studio, loose GGUF files) and removes one on demand;
//! - [`mcp`] serves the read-only part of the core to AI assistants (`Marge --mcp`);
//! - [`video`] optimises a batch of videos and keeps their originals aside;
//! - [`safety`] decides what may ever be deleted;
//! - [`system`]: [`system::fs`] is the only path to the trash,
//!   [`system::places`] lists quick locations, [`system::volume`] measures their
//!   capacity;
//! - [`release`]: [`release::update`] looks for a newer release on GitHub,
//!   [`release::selfupdate`] downloads, verifies and installs it in place;
//! - [`i18n`] translates the interface (French source, English, Italian, German),
//!   [`format`] formats sizes and dates;
//! - [`prefs`] keeps the user's preferences between launches, [`crash`] keeps
//!   crash reports for the user to send, [`notices`] carries the licence notices
//!   of the dependencies;
//! - [`error`] is the error type shared by all of them.
//!
//! The graphical interface lives in the `Marge` binary (`src/ui`).

#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod analysis;
pub mod apps;
pub mod browsers;
pub mod cleaning;
pub mod crash;
pub mod error;
pub mod format;
pub mod i18n;
pub mod mcp;
pub mod models;
pub mod notices;
pub mod prefs;
pub mod release;
pub mod safety;
pub mod system;
pub mod video;

pub use error::{Error, Result};
