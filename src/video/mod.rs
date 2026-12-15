//! Optimising videos with ffmpeg: what a file holds (`probe`), how it is
//! re-encoded (`encoding`), and the batch that replaces a list of videos
//! (`batch`), its `queue` and the originals it sets aside (`quarantine`).

mod batch;
mod encoding;
pub(crate) mod probe;
mod quarantine;
mod queue;

pub use batch::{
    Control, Event, Replaced, clean_temp, optimise, progress_of, run, temp_dir, verify,
};
pub use encoding::{Encoder, ffmpeg_args, hardware_encoder, output_ext};
pub use probe::{Probe, ffprobe_available, parse_probe, probe, tool};
pub use quarantine::{
    KEEP_DAYS, QUARANTINE, Quarantine, in_quarantine, purge, quarantine_path, quarantines,
};
pub use queue::{Queue, queue_file, save_queue, saved_queue};
