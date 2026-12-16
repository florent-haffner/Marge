//! Safety rules: Marge never deletes or moves system files.
//!
//! Every destructive action (trash from the explorer, the file table or a
//! suggestion, cache cleanup) goes through [`protected`]. Only user data and
//! application caches are ever touched; the OS, installed software and
//! application state stay out of reach, whatever the user clicks.
//!
//! - `paths`: what is protected, whatever the action;
//! - `caches`: cache and temporary folders that may be emptied;
//! - `browsers`: browser files that may go, or be edited;
//! - `apps`: applications, their leftovers, and Marge's own update;
//! - `models`: the folders of local AI models that may go to the trash;
//! - `own`: the files Marge writes itself, and the originals it set aside.

mod apps;
mod browsers;
mod caches;
mod models;
mod own;
mod paths;

pub use apps::{app_bundle_allowed, uninstall_allowed, update_target_allowed};
pub use browsers::{browser_data_allowed, firefox_history_allowed};
pub use caches::{cache_root_allowed, temp_item_kept, temp_root_allowed};
pub use models::model_dir_allowed;
pub use own::{
    own_firefox_backup, own_schedule_file, own_state_file, own_video_part, own_video_temp,
    quarantine_purge_allowed,
};
pub use paths::protected;
