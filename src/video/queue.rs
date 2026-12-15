//! Videos waiting to be optimised, saved so that an interrupted batch resumes.

use std::path::{Path, PathBuf};

use super::encoding::Encoder;

/// Videos waiting to be optimised, saved between launches.
#[derive(Debug, Clone, PartialEq)]
pub struct Queue {
    /// The folder the user chose: originals go into its [`QUARANTINE`].
    pub root: PathBuf,
    pub encoder: Encoder,
    pub videos: Vec<PathBuf>,
}

impl Queue {
    fn encode(&self) -> String {
        let encoder = match self.encoder {
            Encoder::Software => "logiciel",
            Encoder::Hardware(name) => name,
        };
        serde_json::json!({
            "root": self.root.to_string_lossy(),
            "encoder": encoder,
            "videos": self.videos.iter().map(|v| v.to_string_lossy().into_owned()).collect::<Vec<_>>(),
        })
        .to_string()
    }

    fn decode(s: &str) -> Option<Queue> {
        let v: serde_json::Value = serde_json::from_str(s).ok()?;
        let encoder = match v.get("encoder")?.as_str()? {
            "logiciel" => Encoder::Software,
            name => Encoder::Hardware(
                ["hevc_videotoolbox", "hevc_nvenc", "hevc_qsv"]
                    .into_iter()
                    .find(|n| *n == name)?,
            ),
        };
        Some(Queue {
            root: PathBuf::from(v.get("root")?.as_str()?),
            encoder,
            videos: v
                .get("videos")?
                .as_array()?
                .iter()
                .filter_map(|p| p.as_str().map(PathBuf::from))
                .collect(),
        })
    }
}

/// Where the interrupted batch is saved.
pub fn queue_file() -> Option<PathBuf> {
    Some(crate::system::places::log_dir()?.join("videos-en-attente.json"))
}

/// Saves the queue in `file`, or forgets it once empty.
pub fn save_queue(q: &Queue, file: &Path) {
    if q.videos.is_empty() {
        if crate::safety::own_state_file(file) || cfg!(test) {
            let _ = std::fs::remove_file(file);
        }
        return;
    }
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, q.encode());
}

/// The batch interrupted last time, if any.
pub fn saved_queue(file: &Path) -> Option<Queue> {
    Queue::decode(&std::fs::read_to_string(file).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queues_survive_a_restart() {
        let q = Queue {
            root: PathBuf::from("/Volumes/NAS/Séries"),
            encoder: Encoder::Hardware("hevc_videotoolbox"),
            videos: vec![PathBuf::from("/Volumes/NAS/Séries/a \"b\".mkv")],
        };
        assert_eq!(Queue::decode(&q.encode()), Some(q.clone()));
        let soft = Queue {
            encoder: Encoder::Software,
            ..q
        };
        assert_eq!(Queue::decode(&soft.encode()), Some(soft));
        assert!(Queue::decode(r#"{"root":"/","encoder":"rm -rf","videos":[]}"#).is_none());
    }
}
