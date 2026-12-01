//! Relief's core: everything except the user interface.
//!
//! - [`scan`] walks a folder in parallel into a [`model::Tree`];
//! - [`stats`] summarizes a subtree, [`suggest`] proposes optimisations;
//! - [`cleanup`] empties caches and the trash, [`temp`] picks the old temporary
//!   files it may delete, [`autoclean`] schedules it weekly,
//!   [`apps`] uninstalls applications;
//! - [`safety`] decides what may ever be deleted, [`fs`] is the only path to the trash;
//! - [`places`] lists quick locations, [`volume`] measures their capacity,
//!   [`util`] formats sizes and dates;
//! - [`privacy`] clears browser history, cookies and sessions on demand,
//!   [`firefox`] edits the database Firefox keeps its history in;
//! - [`i18n`] translates the interface (French source, English, Italian, German);
//! - [`prefs`] keeps the user's preferences between launches;
//! - [`selfupdate`] downloads, verifies and installs a newer release in place;
//! - [`update`] looks for a newer release on GitHub, [`tabs`] saves then closes
//!   browser tabs, [`crash`] keeps crash reports for the user to send;
//! - [`transcode`] optimises a batch of videos and keeps their originals aside;
//! - [`notices`] carries the licence notices of the dependencies;
//! - [`error`] is the error type shared by all of them.
//!
//! The graphical interface lives in the `Relief` binary (`src/ui`).

#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod apps;
pub mod autoclean;
pub mod cleanup;
pub mod crash;
pub mod error;
pub mod firefox;
pub mod fs;
pub mod i18n;
pub mod model;
pub mod notices;
pub mod places;
pub mod prefs;
pub mod privacy;
pub mod safety;
pub mod scan;
pub mod selfupdate;
pub mod stats;
pub mod suggest;
pub mod tabs;
pub mod temp;
pub mod transcode;
pub mod update;
pub mod util;
pub mod volume;

pub use error::{Error, Result};
