//! Hugging Face hub cache: one folder per repository (`models--<org>--<name>`),
//! holding the real files in `blobs/` and links to them in `snapshots/`. The
//! folder's size counts the blobs once (links are not followed). Removing a
//! model trashes its whole folder, which is what `hf cache delete` does.

use std::path::{Path, PathBuf};

use super::{Format, Model, Removal, Tool, last_used, quant_in};
use crate::system::places::home;

/// Hub cache folders, in the order `huggingface_hub` looks for them:
/// `$HF_HUB_CACHE`, `$HF_HOME/hub`, `$XDG_CACHE_HOME/huggingface/hub`, then
/// `~/.cache/huggingface/hub` (also on Windows). Only existing ones.
pub fn hub_dirs() -> Vec<PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let mut out: Vec<PathBuf> = Vec::new();
    out.extend(env("HF_HUB_CACHE"));
    out.extend(env("HF_HOME").map(|h| h.join("hub")));
    out.extend(env("XDG_CACHE_HOME").map(|c| c.join("huggingface").join("hub")));
    out.extend(home().map(|h| h.join(".cache").join("huggingface").join("hub")));
    let mut seen = Vec::new();
    out.retain(|p| {
        let keep = p.is_dir() && !seen.contains(p);
        seen.push(p.clone());
        keep
    });
    out
}

/// `models--Qwen--Qwen3-8B` → `Qwen/Qwen3-8B`.
pub(super) fn repo_name(folder: &str) -> Option<String> {
    let rest = folder.strip_prefix("models--")?;
    (!rest.is_empty()).then(|| rest.replace("--", "/"))
}

/// Names of the files of every snapshot (links included).
fn snapshot_files(repo: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![repo.join("snapshots")];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(p);
            } else {
                out.push(e.file_name().to_string_lossy().into_owned());
            }
        }
    }
    out
}

/// Most recent use of any blob.
fn newest_use(repo: &Path) -> Option<i64> {
    std::fs::read_dir(repo.join("blobs"))
        .ok()?
        .flatten()
        .filter_map(|e| last_used(&e.path()))
        .max()
}

pub(super) fn discover(hub: &Path) -> Vec<Model> {
    let Ok(rd) = std::fs::read_dir(hub) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let folder = e.file_name().to_string_lossy().into_owned();
        let Some(name) = repo_name(&folder) else {
            continue;
        };
        let path = e.path();
        if !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let size = crate::system::fs::dir_size(&path).map_or(0, |(s, _)| s);
        let files = snapshot_files(&path);
        let has = |ext: &str| files.iter().any(|f| f.to_ascii_lowercase().ends_with(ext));
        let format = if has(".gguf") {
            Format::Gguf
        } else if has(".safetensors") {
            Format::Safetensors
        } else {
            Format::Other
        };
        // One GGUF quantization downloaded: name it; several: leave it open.
        let mut quants: Vec<String> = files
            .iter()
            .filter(|f| f.to_ascii_lowercase().ends_with(".gguf"))
            .filter_map(|f| quant_in(f))
            .collect();
        quants.sort();
        quants.dedup();
        let quant = match quants.len() {
            1 => quants.pop(),
            0 => quant_in(&name),
            _ => Some(quants.join(", ")),
        };
        out.push(Model {
            tool: Tool::HuggingFace,
            name,
            format,
            quant,
            size,
            last_used: newest_use(&path),
            removal: Removal::Trash(vec![path.clone()]),
            path,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn repo_folders_become_names() {
        assert_eq!(
            repo_name("models--Qwen--Qwen3-8B").as_deref(),
            Some("Qwen/Qwen3-8B")
        );
        assert_eq!(repo_name("models--gpt2").as_deref(), Some("gpt2"));
        assert_eq!(repo_name("datasets--x--y"), None);
        assert_eq!(repo_name("models--"), None);
        assert_eq!(repo_name(".locks"), None);
    }

    #[test]
    fn measures_each_repository() {
        let dir = crate::system::fs::test_dir();
        let hub = dir.path();
        let repo = hub.join("models--unsloth--Qwen3-8B-GGUF");
        fs::create_dir_all(repo.join("blobs")).unwrap();
        fs::create_dir_all(repo.join("snapshots/abc")).unwrap();
        fs::write(repo.join("blobs/123"), vec![0u8; 8192]).unwrap();
        fs::write(repo.join("snapshots/abc/Qwen3-8B-Q4_K_M.gguf"), b"").unwrap();
        fs::create_dir_all(hub.join(".locks")).unwrap();
        let models = discover(hub);
        assert_eq!(models.len(), 1);
        let m = &models[0];
        assert_eq!(m.name, "unsloth/Qwen3-8B-GGUF");
        assert_eq!(m.format, Format::Gguf);
        assert_eq!(m.quant.as_deref(), Some("Q4_K_M"));
        assert!(m.size >= 8192);
        assert_eq!(m.removal, Removal::Trash(vec![repo.clone()]));
        assert!(repo.exists());
    }
}
