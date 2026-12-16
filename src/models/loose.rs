//! GGUF and safetensors files lying anywhere in the home folder (downloads,
//! llama.cpp or MLX projects…). Files of one folder and one format make one
//! model (shards of the same weights), listed when it reaches
//! [`super::LOOSE_MIN`]. Hidden folders (the tools' own stores, read
//! elsewhere), application data and dependency folders are not walked.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{Format, LOOSE_MIN, Model, Removal, Tool, last_used, quant_in};

/// Files of one model, with their size on disk.
type Files = Vec<(PathBuf, u64)>;

/// Folders never walked, whatever their depth.
const SKIPPED: &[&str] = &[
    "node_modules",
    "Library",
    "AppData",
    "site-packages",
    "target",
];

/// Deepest folder walked below the home folder.
const MAX_DEPTH: usize = 12;

pub(super) fn discover(home: &Path) -> Vec<Model> {
    discover_with(home, LOOSE_MIN)
}

/// Files that make one model: the safetensors of a folder (its shards), the
/// parts of a split GGUF (`name-00001-of-00003.gguf`); any other GGUF alone.
fn group_key(format: Format, name: &str) -> String {
    if format == Format::Safetensors {
        return "safetensors".into();
    }
    let lower = name.to_ascii_lowercase();
    let stem = lower.strip_suffix(".gguf").unwrap_or(&lower);
    // `-00001-of-00003`: 5 digits, `-of-`, 5 digits.
    let split = stem.len() > 15 && {
        let tail = &stem[stem.len() - 15..];
        tail.starts_with('-')
            && &tail[6..10] == "-of-"
            && tail[1..6]
                .chars()
                .chain(tail[10..].chars())
                .all(|c| c.is_ascii_digit())
    };
    if split {
        stem[..stem.len() - 15].to_owned()
    } else {
        lower
    }
}

pub(super) fn discover_with(root: &Path, min: u64) -> Vec<Model> {
    // (folder, model key) → files with their size.
    let mut groups: BTreeMap<(PathBuf, String), (Format, Files)> = BTreeMap::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if depth < MAX_DEPTH && !SKIPPED.contains(&name.as_str()) {
                    stack.push((e.path(), depth + 1));
                }
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            let p = e.path();
            let format = match Format::of_file(&p) {
                Some(f @ (Format::Gguf | Format::Safetensors)) => f,
                _ => continue,
            };
            let Ok(md) = e.metadata() else { continue };
            groups
                .entry((dir.clone(), group_key(format, &name)))
                .or_insert_with(|| (format, Vec::new()))
                .1
                .push((p, crate::system::fs::disk_usage(&md)));
        }
    }
    let mut out = Vec::new();
    for ((dir, _), (format, mut files)) in groups {
        let size: u64 = files.iter().map(|(_, s)| s).sum();
        if size < min {
            continue;
        }
        files.sort();
        let file_name = |p: &Path| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        let (name, path) = match files.as_slice() {
            [(only, _)] => (file_name(only), only.clone()),
            _ => (file_name(&dir), dir.clone()),
        };
        let quant = files
            .iter()
            .find_map(|(f, _)| quant_in(&file_name(f)))
            .or_else(|| quant_in(&name));
        out.push(Model {
            tool: Tool::Loose,
            format,
            quant,
            size,
            last_used: files.iter().filter_map(|(f, _)| last_used(f)).max(),
            removal: Removal::Trash(files.into_iter().map(|(f, _)| f).collect()),
            name,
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
    fn groups_shards_and_skips_small_and_hidden_files() {
        let dir = crate::system::fs::test_dir();
        let root = dir.path();
        fs::create_dir_all(root.join("Downloads")).unwrap();
        fs::write(root.join("Downloads/Qwen3-8B-Q4_K_M.gguf"), vec![1u8; 8192]).unwrap();
        fs::write(root.join("Downloads/tiny.gguf"), vec![1u8; 10]).unwrap();
        fs::create_dir_all(root.join("dev/mlx-qwen")).unwrap();
        for n in 1..=2 {
            fs::write(
                root.join(format!("dev/mlx-qwen/model-0000{n}.safetensors")),
                vec![1u8; 4096],
            )
            .unwrap();
        }
        fs::create_dir_all(root.join(".ollama")).unwrap();
        fs::write(root.join(".ollama/big.gguf"), vec![1u8; 8192]).unwrap();
        fs::create_dir_all(root.join("app/node_modules")).unwrap();
        fs::write(root.join("app/node_modules/x.gguf"), vec![1u8; 8192]).unwrap();

        let models = discover_with(root, 4096);
        let names: Vec<&str> = models.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(models.len(), 2, "{names:?}");
        let gguf = models.iter().find(|m| m.format == Format::Gguf).unwrap();
        assert_eq!(gguf.name, "Qwen3-8B-Q4_K_M.gguf");
        assert_eq!(gguf.quant.as_deref(), Some("Q4_K_M"));
        assert_eq!(
            gguf.removal,
            Removal::Trash(vec![root.join("Downloads/Qwen3-8B-Q4_K_M.gguf")])
        );
        let st = models
            .iter()
            .find(|m| m.format == Format::Safetensors)
            .unwrap();
        assert_eq!(st.name, "mlx-qwen");
        assert!(matches!(&st.removal, Removal::Trash(f) if f.len() == 2));
    }

    #[test]
    fn split_gguf_parts_make_one_model() {
        assert_eq!(
            group_key(Format::Gguf, "Big-Q4_K_M-00001-of-00003.gguf"),
            group_key(Format::Gguf, "Big-Q4_K_M-00003-of-00003.gguf")
        );
        assert_ne!(
            group_key(Format::Gguf, "a.gguf"),
            group_key(Format::Gguf, "b.gguf")
        );
        assert_eq!(
            group_key(Format::Safetensors, "model-00001-of-00002.safetensors"),
            "safetensors"
        );
    }
}
