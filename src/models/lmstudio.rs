//! LM Studio: `models/<publisher>/<repository>/<files>`, in `~/.lmstudio`
//! (current versions) or `~/.cache/lm-studio` (older ones), on every system.
//! Removing a model trashes its repository folder, as LM Studio's own
//! « Delete » does.

use std::path::{Path, PathBuf};

use super::{Format, Model, Removal, Tool, last_used, quant_in};
use crate::system::places::home;

/// LM Studio's model folders that exist.
pub fn model_dirs() -> Vec<PathBuf> {
    home().map_or_else(Vec::new, |h| model_dirs_in(&h))
}

pub(crate) fn model_dirs_in(home: &Path) -> Vec<PathBuf> {
    [
        home.join(".lmstudio").join("models"),
        home.join(".cache").join("lm-studio").join("models"),
    ]
    .into_iter()
    .filter(|p| p.is_dir())
    .collect()
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
                .map(|e| e.path())
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn discover(root: &Path) -> Vec<Model> {
    let mut out = Vec::new();
    for publisher in subdirs(root) {
        for repo in subdirs(&publisher) {
            let files: Vec<PathBuf> = std::fs::read_dir(&repo)
                .map(|rd| rd.flatten().map(|e| e.path()).collect())
                .unwrap_or_default();
            let weights: Vec<&PathBuf> = files
                .iter()
                .filter(|f| Format::of_file(f).is_some())
                .collect();
            if weights.is_empty() {
                continue;
            }
            let format = if weights
                .iter()
                .any(|f| Format::of_file(f) == Some(Format::Gguf))
            {
                Format::Gguf
            } else if weights
                .iter()
                .any(|f| Format::of_file(f) == Some(Format::Safetensors))
            {
                Format::Safetensors
            } else {
                Format::Other
            };
            let name = format!(
                "{}/{}",
                publisher.file_name().unwrap_or_default().to_string_lossy(),
                repo.file_name().unwrap_or_default().to_string_lossy()
            );
            let mut quants: Vec<String> = weights
                .iter()
                .filter_map(|f| quant_in(&f.file_name().unwrap_or_default().to_string_lossy()))
                .collect();
            quants.sort();
            quants.dedup();
            let quant = if quants.is_empty() {
                quant_in(&name)
            } else {
                Some(quants.join(", "))
            };
            out.push(Model {
                tool: Tool::LmStudio,
                size: crate::system::fs::dir_size(&repo).map_or(0, |(s, _)| s),
                last_used: weights.iter().filter_map(|f| last_used(f)).max(),
                format,
                quant,
                name,
                removal: Removal::Trash(vec![repo.clone()]),
                path: repo,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn one_model_per_repository_folder() {
        let dir = crate::system::fs::test_dir();
        let root = dir.path();
        let repo = root.join("lmstudio-community/Qwen3-8B-GGUF");
        fs::create_dir_all(&repo).unwrap();
        fs::write(repo.join("Qwen3-8B-Q4_K_M.gguf"), vec![0u8; 4096]).unwrap();
        fs::create_dir_all(root.join("empty/none")).unwrap();
        let models = discover(root);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].name, "lmstudio-community/Qwen3-8B-GGUF");
        assert_eq!(models[0].quant.as_deref(), Some("Q4_K_M"));
        assert_eq!(models[0].removal, Removal::Trash(vec![repo]));
    }
}
