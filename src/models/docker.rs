//! Docker Model Runner: `~/.docker/models/models.json` lists each model with
//! its tags and the digests of its files, stored in `blobs/sha256/<hex>`.
//! Read from disk, so Docker Desktop does not have to run; a blob shared by
//! two models is counted once.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use super::{Format, Model, Removal, Tool, find_program, last_used, quant_in};
use crate::i18n::tr;

fn blob_path(root: &Path, digest: &str) -> PathBuf {
    let hex = digest.strip_prefix("sha256:").unwrap_or(digest);
    root.join("blobs").join("sha256").join(hex)
}

/// GGUF files start with `GGUF`; safetensors with an 8-byte header length
/// followed by its JSON (`{`).
fn sniff(path: &Path) -> Format {
    let mut head = [0u8; 9];
    let read = std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head));
    match read {
        Ok(()) if &head[..4] == b"GGUF" => Format::Gguf,
        Ok(()) if head[8] == b'{' => Format::Safetensors,
        _ => Format::Other,
    }
}

pub(super) fn discover(root: &Path) -> Vec<Model> {
    let Ok(text) = std::fs::read_to_string(root.join("models.json")) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    let Some(list) = json.get("models").and_then(|m| m.as_array()) else {
        return Vec::new();
    };
    let program = find_program(
        "docker",
        &[
            "/Applications/Docker.app/Contents/Resources/bin",
            "C:\\Program Files\\Docker\\Docker\\resources\\bin",
        ],
    );
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for m in list {
        let id = m.get("id").and_then(|v| v.as_str()).unwrap_or_default();
        let tag = m
            .get("tags")
            .and_then(|t| t.as_array())
            .and_then(|t| t.first())
            .and_then(|t| t.as_str());
        let name = tag.map_or_else(
            || id.trim_start_matches("sha256:").chars().take(12).collect(),
            str::to_owned,
        );
        if name.is_empty() {
            continue;
        }
        let files: Vec<&str> = m
            .get("files")
            .and_then(|f| f.as_array())
            .map(|f| f.iter().filter_map(|d| d.as_str()).collect())
            .unwrap_or_default();
        let mut size = 0;
        let mut largest: Option<(u64, PathBuf)> = None;
        for d in &files {
            let p = blob_path(root, d);
            let Ok(md) = std::fs::metadata(&p) else {
                continue;
            };
            if largest.as_ref().is_none_or(|(s, _)| md.len() > *s) {
                largest = Some((md.len(), p.clone()));
            }
            if seen.insert((*d).to_owned()) {
                size += crate::system::fs::disk_usage(&md);
            }
        }
        let weights = largest.map(|(_, p)| p);
        let removal = match &program {
            Some(p) => Removal::Command {
                program: p.clone(),
                args: vec!["model".into(), "rm".into(), name.clone()],
            },
            None => Removal::Unavailable(tr(
                "Docker introuvable : supprimez-le depuis Docker Desktop",
            )),
        };
        out.push(Model {
            tool: Tool::Docker,
            format: weights.as_deref().map_or(Format::Other, sniff),
            quant: quant_in(&name),
            size,
            last_used: weights.as_deref().and_then(last_used),
            path: root.to_path_buf(),
            name,
            removal,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn reads_models_json_and_counts_shared_files_once() {
        let dir = crate::system::fs::test_dir();
        let root = dir.path();
        fs::create_dir_all(root.join("blobs/sha256")).unwrap();
        let mut gguf = b"GGUF".to_vec();
        gguf.resize(8192, 0);
        fs::write(blob_path(root, "sha256:aa"), &gguf).unwrap();
        fs::write(blob_path(root, "sha256:bb"), vec![1u8; 4096]).unwrap();
        fs::write(
            root.join("models.json"),
            r#"{"models":[
                {"id":"sha256:1","tags":["huggingface.co/unsloth/qwen3-8b-gguf:Q8_0"],"files":["sha256:aa","sha256:bb"]},
                {"id":"sha256:2","tags":["ai/smollm2:latest"],"files":["sha256:bb"]}
            ]}"#,
        )
        .unwrap();
        let models = discover(root);
        assert_eq!(models.len(), 2);
        let q = &models[0];
        assert_eq!(q.name, "huggingface.co/unsloth/qwen3-8b-gguf:Q8_0");
        assert_eq!(q.format, Format::Gguf);
        assert_eq!(q.quant.as_deref(), Some("Q8_0"));
        let total: u64 = models.iter().map(|m| m.size).sum();
        let on_disk: u64 = ["sha256:aa", "sha256:bb"]
            .iter()
            .map(|d| crate::system::fs::disk_usage(&fs::metadata(blob_path(root, d)).unwrap()))
            .sum();
        assert_eq!(total, on_disk);
        assert!(blob_path(root, "sha256:aa").exists());
    }

    #[test]
    fn no_store_no_models() {
        let dir = crate::system::fs::test_dir();
        assert!(discover(dir.path()).is_empty());
    }
}
