//! Ollama: models are manifests (`manifests/<host>/<namespace>/<name>/<tag>`)
//! pointing to content-addressed blobs (`blobs/sha256-<hex>`). Several models
//! share blobs (the same weights under two tags, a common licence): each blob
//! is counted once, under the first model, by name, that uses it.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::{Format, Model, Removal, Tool, find_program, last_used};
use crate::i18n::tr;

/// Folders where Ollama keeps its models: `$OLLAMA_MODELS`, the user's
/// `~/.ollama/models` and, on Linux, the system service's.
pub(super) fn models_dirs(home: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::env::var_os("OLLAMA_MODELS")
        .map(PathBuf::from)
        .into_iter()
        .collect();
    out.push(home.join(".ollama").join("models"));
    if cfg!(target_os = "linux") {
        out.push(PathBuf::from("/usr/share/ollama/.ollama/models"));
    }
    out.dedup();
    out
}

/// One manifest, as read.
struct Manifest {
    name: String,
    path: PathBuf,
    /// Digests (`sha256:<hex>`) of the config and every layer.
    blobs: Vec<String>,
    /// Digest of the weights layer.
    weights: Option<String>,
    config: Option<String>,
}

fn blob_path(root: &Path, digest: &str) -> PathBuf {
    root.join("blobs").join(digest.replace(':', "-"))
}

/// Name as `ollama list` shows it: `qwen3:8b` for the official library,
/// `user/model:tag` for other namespaces, the full path for other hosts.
pub(super) fn display_name(parts: &[String]) -> Option<String> {
    let [host, ns, repo, tag] = parts else {
        return None;
    };
    Some(match (host.as_str(), ns.as_str()) {
        ("registry.ollama.ai" | "ollama.com", "library") => format!("{repo}:{tag}"),
        ("registry.ollama.ai" | "ollama.com", _) => format!("{ns}/{repo}:{tag}"),
        _ => format!("{host}/{ns}/{repo}:{tag}"),
    })
}

fn read_manifest(path: &Path, parts: &[String]) -> Option<Manifest> {
    let name = display_name(parts)?;
    let text = std::fs::read_to_string(path).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let digest = |v: &serde_json::Value| v.get("digest")?.as_str().map(str::to_owned);
    let config = json.get("config").and_then(digest);
    let layers = json.get("layers")?.as_array()?;
    let weights = layers
        .iter()
        .find(|l| {
            l.get("mediaType")
                .and_then(|m| m.as_str())
                .is_some_and(|m| m.ends_with(".model"))
        })
        .and_then(digest);
    let mut blobs: Vec<String> = layers.iter().filter_map(digest).collect();
    blobs.extend(config.clone());
    Some(Manifest {
        name,
        path: path.to_path_buf(),
        blobs,
        weights,
        config,
    })
}

/// Every manifest file below `manifests` (and `manifests-v2`), with its four
/// path parts (host, namespace, name, tag).
fn manifests(root: &Path) -> Vec<(PathBuf, Vec<String>)> {
    let mut out = Vec::new();
    for top in ["manifests", "manifests-v2"] {
        let base = root.join(top);
        let mut stack = vec![(base.clone(), 0usize)];
        while let Some((dir, depth)) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in rd.flatten() {
                let p = e.path();
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_dir() && depth < 4 {
                    stack.push((p, depth + 1));
                } else if ft.is_file() && depth == 3 {
                    let parts: Vec<String> = p
                        .strip_prefix(&base)
                        .map(|r| {
                            r.components()
                                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                                .collect()
                        })
                        .unwrap_or_default();
                    out.push((p, parts));
                }
            }
        }
    }
    out
}

/// Quantization recorded in the model's config blob (`"file_type": "Q4_K_M"`).
fn quant(root: &Path, config: Option<&str>) -> Option<String> {
    let text = std::fs::read_to_string(blob_path(root, config?)).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let ft = json.get("file_type")?.as_str()?.trim();
    (!ft.is_empty()).then(|| ft.to_owned())
}

pub(super) fn discover(roots: &[PathBuf]) -> Vec<Model> {
    let program = find_program(
        "ollama",
        &[
            "/Applications/Ollama.app/Contents/Resources",
            "/usr/local/bin",
        ],
    );
    let mut out = Vec::new();
    for root in roots {
        let mut list: Vec<Manifest> = manifests(root)
            .iter()
            .filter_map(|(p, parts)| read_manifest(p, parts))
            .collect();
        list.sort_by(|a, b| a.name.cmp(&b.name));
        list.dedup_by(|a, b| a.name == b.name);
        let mut seen: HashSet<String> = HashSet::new();
        for m in list {
            let mut size = 0;
            for d in &m.blobs {
                if seen.insert(d.clone())
                    && let Ok(md) = std::fs::metadata(blob_path(root, d))
                {
                    size += crate::system::fs::disk_usage(&md);
                }
            }
            let weights = m.weights.as_deref().map(|d| blob_path(root, d));
            let removal = match &program {
                Some(p) => Removal::Command {
                    program: p.clone(),
                    args: vec!["rm".into(), m.name.clone()],
                },
                None => Removal::Unavailable(tr("Ollama introuvable : supprimez-le depuis Ollama")),
            };
            out.push(Model {
                tool: Tool::Ollama,
                quant: quant(root, m.config.as_deref()).or_else(|| super::quant_in(&m.name)),
                name: m.name,
                format: Format::Ollama,
                size,
                last_used: weights
                    .as_deref()
                    .and_then(last_used)
                    .or_else(|| last_used(&m.path)),
                path: m.path,
                removal,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn manifest(root: &Path, rel: &str, layers: &[(&str, &str)], config: &str) {
        let p = root.join("manifests").join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        let layers: Vec<String> = layers
            .iter()
            .map(|(t, d)| {
                format!(
                    r#"{{"mediaType":"application/vnd.ollama.image.{t}","digest":"{d}","size":1}}"#
                )
            })
            .collect();
        fs::write(
            p,
            format!(
                r#"{{"schemaVersion":2,"config":{{"digest":"{config}"}},"layers":[{}]}}"#,
                layers.join(",")
            ),
        )
        .unwrap();
    }

    fn blob(root: &Path, digest: &str, bytes: &[u8]) {
        fs::create_dir_all(root.join("blobs")).unwrap();
        fs::write(blob_path(root, digest), bytes).unwrap();
    }

    #[test]
    fn names_follow_ollama_list() {
        let n = |p: &[&str]| display_name(&p.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(
            n(&["registry.ollama.ai", "library", "qwen3", "8b"]).as_deref(),
            Some("qwen3:8b")
        );
        assert_eq!(
            n(&["registry.ollama.ai", "alice", "tiny", "latest"]).as_deref(),
            Some("alice/tiny:latest")
        );
        assert_eq!(
            n(&["hf.co", "unsloth", "Qwen3-8B-GGUF", "Q4_K_M"]).as_deref(),
            Some("hf.co/unsloth/Qwen3-8B-GGUF:Q4_K_M")
        );
        assert_eq!(n(&["a", "b"]), None);
    }

    #[test]
    fn shared_blobs_are_counted_once() {
        let dir = crate::system::fs::test_dir();
        let root = dir.path();
        blob(root, "sha256:aa", &[0u8; 4096]);
        blob(root, "sha256:bb", &[0u8; 8192]);
        blob(root, "sha256:cc", br#"{"file_type":"Q4_K_M"}"#);
        manifest(
            root,
            "registry.ollama.ai/library/qwen3/8b",
            &[("model", "sha256:aa"), ("license", "sha256:bb")],
            "sha256:cc",
        );
        manifest(
            root,
            "registry.ollama.ai/library/qwen3/latest",
            &[("model", "sha256:aa")],
            "sha256:cc",
        );
        let models = discover(&[root.to_path_buf()]);
        assert_eq!(models.len(), 2);
        let total: u64 = models.iter().map(|m| m.size).sum();
        let on_disk: u64 = ["sha256:aa", "sha256:bb", "sha256:cc"]
            .iter()
            .map(|d| crate::system::fs::disk_usage(&fs::metadata(blob_path(root, d)).unwrap()))
            .sum();
        assert_eq!(total, on_disk, "nothing counted twice");
        let m = models.iter().find(|m| m.name == "qwen3:8b").unwrap();
        assert_eq!(m.quant.as_deref(), Some("Q4_K_M"));
        assert_eq!(m.format, Format::Ollama);
        assert!(
            matches!(
                &m.removal,
                Removal::Command { args, .. } if args == &["rm".to_string(), "qwen3:8b".to_string()]
            ) || matches!(m.removal, Removal::Unavailable(_))
        );
        // Detection reads, it never deletes.
        assert!(blob_path(root, "sha256:aa").exists());
    }

    #[test]
    fn missing_folder_finds_nothing() {
        assert!(discover(&[PathBuf::from("/nonexistent/ollama")]).is_empty());
    }
}
