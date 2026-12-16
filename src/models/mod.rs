//! Local AI models: what Ollama, Docker Model Runner, the Hugging Face cache
//! and LM Studio keep on disk, and large GGUF / safetensors files lying
//! elsewhere in the home folder.
//!
//! Each tool is read from its own files, without starting it: the size counts
//! what the model really takes (a blob shared by several Ollama or Docker
//! models is counted once, under the first of them). Removal goes through the
//! tool's own command when it has one (`ollama rm`, `docker model rm`), so
//! that its index stays right; otherwise the model's folder or files go to
//! the trash, under [`crate::safety::model_dir_allowed`] or
//! [`crate::safety::protected`].
//!
//! - `ollama`: `~/.ollama/models` (or `$OLLAMA_MODELS`), read through its manifests;
//! - `docker`: `~/.docker/models`, read through `models.json`;
//! - `huggingface`: the hub cache (`$HF_HUB_CACHE`, `$HF_HOME/hub` or `~/.cache/huggingface/hub`);
//! - `lmstudio`: `~/.lmstudio/models` and `~/.cache/lm-studio/models`;
//! - `loose`: GGUF and safetensors files of at least [`LOOSE_MIN`] elsewhere.

mod docker;
mod huggingface;
mod lmstudio;
mod loose;
mod ollama;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::Error;
use crate::i18n::tr;
use crate::system::places::home;

pub use huggingface::hub_dirs;
pub use lmstudio::model_dirs as lmstudio_dirs;

/// Smallest loose model file (or folder of shards) listed.
pub const LOOSE_MIN: u64 = 500 << 20;

/// Smallest model taken into account when looking for duplicates.
pub const DUPLICATE_MIN: u64 = 10 << 20;

/// The tool a model belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tool {
    Ollama,
    Docker,
    HuggingFace,
    LmStudio,
    /// A file found elsewhere in the home folder.
    Loose,
}

impl Tool {
    pub const ALL: [Tool; 5] = [
        Tool::Ollama,
        Tool::Docker,
        Tool::HuggingFace,
        Tool::LmStudio,
        Tool::Loose,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Ollama => "Ollama",
            Tool::Docker => "Docker Model Runner",
            Tool::HuggingFace => "Hugging Face",
            Tool::LmStudio => "LM Studio",
            Tool::Loose => tr("Fichiers isolés"),
        }
    }

    /// Stable identifier, for the MCP server.
    pub fn id(self) -> &'static str {
        match self {
            Tool::Ollama => "ollama",
            Tool::Docker => "docker",
            Tool::HuggingFace => "huggingface",
            Tool::LmStudio => "lmstudio",
            Tool::Loose => "loose",
        }
    }
}

/// How the weights are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    Gguf,
    Safetensors,
    /// Ollama's own store (GGUF blobs behind manifests).
    Ollama,
    /// PyTorch `.bin` / `.pt`, ONNX… anything else.
    Other,
}

impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Format::Gguf => "GGUF",
            Format::Safetensors => "MLX / safetensors",
            Format::Ollama => tr("format Ollama"),
            Format::Other => tr("autre"),
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Format::Gguf => "gguf",
            Format::Safetensors => "safetensors",
            Format::Ollama => "ollama",
            Format::Other => "other",
        }
    }

    /// Format of a weights file, from its extension.
    fn of_file(path: &Path) -> Option<Format> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "gguf" => Some(Format::Gguf),
            "safetensors" => Some(Format::Safetensors),
            "bin" | "pt" | "pth" | "onnx" | "ckpt" | "h5" | "msgpack" | "npz" | "mlmodel" => {
                Some(Format::Other)
            }
            _ => None,
        }
    }
}

/// How a model can be removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Removal {
    /// Through the tool itself: `program` and its arguments.
    Command { program: PathBuf, args: Vec<String> },
    /// These folders or files go to the trash.
    Trash(Vec<PathBuf>),
    /// The tool is not installed or not reachable: say what to do instead.
    Unavailable(&'static str),
}

/// One model on disk.
#[derive(Debug, Clone)]
pub struct Model {
    pub tool: Tool,
    /// Name as the tool shows it (`qwen3:8b`, `Qwen/Qwen3-8B`…).
    pub name: String,
    pub format: Format,
    /// Quantization, when known (`Q4_K_M`, `Q8_0`, `4bit`…).
    pub quant: Option<String>,
    /// Bytes this model alone adds to the disk.
    pub size: u64,
    /// Where it lives (folder or file).
    pub path: PathBuf,
    /// Last use, unix seconds, when the system records it; else last change.
    pub last_used: Option<i64>,
    pub removal: Removal,
}

impl Model {
    /// Key under which probable copies of the same model meet: the base name,
    /// without publisher, format and quantization.
    pub fn family(&self) -> String {
        family(&self.name)
    }
}

/// Models sharing one [`Model::family`], found more than once.
#[derive(Debug, Clone)]
pub struct Duplicate {
    pub family: String,
    /// Indexes into the model list.
    pub models: Vec<usize>,
    /// Bytes freed by keeping only the largest copy.
    pub extra: u64,
}

/// Everything found.
#[derive(Debug, Clone, Default)]
pub struct Inventory {
    pub models: Vec<Model>,
    pub duplicates: Vec<Duplicate>,
}

impl Inventory {
    pub fn total(&self) -> u64 {
        self.models.iter().map(|m| m.size).sum()
    }

    /// Size per tool, tools without models left out.
    pub fn by_tool(&self) -> Vec<(Tool, u64, usize)> {
        Tool::ALL
            .into_iter()
            .map(|t| {
                let of: Vec<&Model> = self.models.iter().filter(|m| m.tool == t).collect();
                (t, of.iter().map(|m| m.size).sum(), of.len())
            })
            .filter(|(_, _, n)| *n > 0)
            .collect()
    }

    /// Is the model at this index part of a duplicate group?
    pub fn duplicated(&self, index: usize) -> bool {
        self.duplicates.iter().any(|d| d.models.contains(&index))
    }
}

/// Finds every local model of the current user, largest first.
pub fn discover() -> Inventory {
    let Some(home) = home() else {
        return Inventory::default();
    };
    let mut models = Vec::new();
    models.extend(ollama::discover(&ollama::models_dirs(&home)));
    models.extend(docker::discover(&home.join(".docker").join("models")));
    for hub in hub_dirs() {
        models.extend(huggingface::discover(&hub));
    }
    for dir in lmstudio_dirs() {
        models.extend(lmstudio::discover(&dir));
    }
    models.extend(loose::discover(&home));
    inventory(models)
}

/// Sorts the models and groups the probable duplicates.
pub fn inventory(mut models: Vec<Model>) -> Inventory {
    models.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, m) in models.iter().enumerate() {
        let f = m.family();
        // Leftovers of a few files (configs, tokenizers) are no copy of a model.
        if !f.is_empty() && m.size >= DUPLICATE_MIN {
            groups.entry(f).or_default().push(i);
        }
    }
    let mut duplicates: Vec<Duplicate> = groups
        .into_iter()
        .filter(|(_, v)| v.len() > 1)
        .map(|(family, models_of)| {
            let sizes: Vec<u64> = models_of.iter().map(|&i| models[i].size).collect();
            let extra = sizes.iter().sum::<u64>() - sizes.iter().max().copied().unwrap_or(0);
            Duplicate {
                family,
                models: models_of,
                extra,
            }
        })
        .collect();
    duplicates.sort_by_key(|d| std::cmp::Reverse(d.extra));
    Inventory { models, duplicates }
}

/// Quantization tokens and format words left out of a family name.
const NOISE: &[&str] = &[
    "gguf",
    "mlx",
    "ggml",
    "safetensors",
    "latest",
    "awq",
    "gptq",
    "exl2",
    "ud",
];

/// Precisions written as words rather than `q…`.
const PRECISIONS: &[&str] = &["bf16", "fp16", "f16", "fp32", "f32", "fp8", "int4", "int8"];

/// Is this name part a quantization (`q4_k_m`, `q8_0`, `iq3_xs`, `4bit`…)?
pub fn is_quant(part: &str) -> bool {
    let p = part.to_ascii_lowercase();
    let q = |rest: &str| {
        rest.chars().next().is_some_and(|c| c.is_ascii_digit())
            && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    p.strip_prefix("iq").is_some_and(q)
        || p.strip_prefix('q').is_some_and(q)
        || p.strip_suffix("bit")
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        || p.strip_prefix("ud-").is_some_and(is_quant)
        || PRECISIONS.contains(&p.as_str())
}

/// The base name of a model: last path segment, lower case, the Ollama tag
/// kept when it names a size (`qwen3:8b` → `qwen3-8b`), quantization and
/// format words dropped (`Qwen3-8B-GGUF:Q4_K_M` → `qwen3-8b`).
pub fn family(name: &str) -> String {
    let (base, tag) = name.split_once(':').unwrap_or((name, ""));
    let last = base
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(base);
    let mut text = last.to_ascii_lowercase();
    if !tag.is_empty() {
        text.push('-');
        text.push_str(&tag.to_ascii_lowercase());
    }
    let text = text.trim_end_matches(".gguf").replace(['_', ' '], "-");
    // Quantizations such as q4_k_m were split by the `_` → `-` replacement:
    // drop a `q4` and the short `k`, `m`, `s`, `l`, `0`… parts that follow it.
    let mut out: Vec<&str> = Vec::new();
    let mut in_quant = false;
    for part in text.split(['-', '.']).filter(|p| !p.is_empty()) {
        let lower = part.to_ascii_lowercase();
        if is_quant(&lower) || NOISE.contains(&lower.as_str()) {
            in_quant = is_quant(&lower);
            continue;
        }
        if in_quant && part.len() <= 2 && !part.ends_with('b') {
            continue;
        }
        in_quant = false;
        out.push(part);
    }
    // Keep version dots: rebuild from the original text around the kept parts.
    rebuild(&text, &out)
}

/// Joins the kept parts with the separator that preceded each in `text`
/// (`qwen3.6-27b` stays as is, `-gguf` and quantizations are gone).
fn rebuild(text: &str, kept: &[&str]) -> String {
    let mut out = String::new();
    let mut from = 0;
    for part in kept {
        let Some(at) = text[from..].find(part).map(|i| i + from) else {
            continue;
        };
        if !out.is_empty() {
            let sep = text[..at].chars().last().unwrap_or('-');
            out.push(if sep == '.' { '.' } else { '-' });
        }
        out.push_str(part);
        from = at + part.len();
    }
    out
}

/// A quantization found in a name, written as the tools do (`Q4_K_M`).
pub fn quant_in(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let parts: Vec<&str> = lower
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|p| !p.is_empty())
        .collect();
    parts.iter().rev().find_map(|p| {
        let q = p.strip_prefix("ud_").unwrap_or(p);
        (is_quant(q) && q != "safetensors").then(|| {
            if q.ends_with("bit") {
                q.to_owned()
            } else {
                q.to_ascii_uppercase()
            }
        })
    })
}

/// Last access (or, failing that, change) of a file, unix seconds. The access
/// time is only kept when the system updated it after the last change.
fn last_used(path: &Path) -> Option<i64> {
    let md = std::fs::metadata(path).ok()?;
    let m = crate::analysis::scan::unix_secs(md.modified());
    let a = crate::analysis::scan::unix_secs(md.accessed());
    let t = m.max(a);
    (t > 0).then_some(t)
}

/// An executable found in `PATH` or in the usual install folders, which a
/// graphical application does not have in its `PATH` on macOS.
pub(crate) fn find_program(name: &str, extra: &[&str]) -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.extend(
        ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"]
            .iter()
            .map(PathBuf::from),
    );
    dirs.extend(extra.iter().map(PathBuf::from));
    dirs.into_iter().map(|d| d.join(&exe)).find(|p| p.is_file())
}

/// Removes a model as [`Model::removal`] says. Never called without the
/// user's confirmation (the interface lists the models first).
pub fn remove(model: &Model) -> Vec<Error> {
    match &model.removal {
        Removal::Command { program, args } => run(program, args),
        Removal::Trash(paths) => {
            let rule: fn(&Path) -> bool = if model.tool == Tool::Loose {
                |p| crate::safety::protected(p).is_none()
            } else {
                crate::safety::model_dir_allowed
            };
            crate::system::fs::trash_all(paths.iter().map(PathBuf::as_path), rule).failed
        }
        Removal::Unavailable(why) => vec![Error::Model(format!("{} : {why}", model.name))],
    }
}

fn run(program: &Path, args: &[String]) -> Vec<Error> {
    let label = program
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    match Command::new(program).args(args).output() {
        Ok(out) if out.status.success() => Vec::new(),
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr);
            let detail = err.lines().last().unwrap_or("").trim();
            vec![Error::Model(format!(
                "{label} {} : {detail}",
                args.join(" ")
            ))]
        }
        Err(e) => vec![Error::Model(format!("{label} : {e}"))],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(tool: Tool, name: &str, size: u64) -> Model {
        Model {
            tool,
            name: name.into(),
            format: Format::Gguf,
            quant: None,
            size,
            path: PathBuf::from("/x"),
            last_used: None,
            removal: Removal::Unavailable("test"),
        }
    }

    #[test]
    fn families_drop_publisher_format_and_quantization() {
        assert_eq!(family("qwen3:8b"), "qwen3-8b");
        assert_eq!(family("qwen3.6:27b"), "qwen3.6-27b");
        assert_eq!(family("gemma3:latest"), "gemma3");
        assert_eq!(family("Qwen/Qwen3-8B-GGUF"), "qwen3-8b");
        assert_eq!(
            family("huggingface.co/unsloth/qwen3.5-9b-gguf:Q8_0"),
            "qwen3.5-9b"
        );
        assert_eq!(family("hf.co/unsloth/Qwen3-8B-GGUF:Q4_K_M"), "qwen3-8b");
        assert_eq!(family("Qwen3-8B-Q4_K_M.gguf"), "qwen3-8b");
        assert_eq!(family("mlx-community/Qwen3-8B-4bit"), "qwen3-8b");
        assert_eq!(family("BAAI/bge-m3"), "bge-m3");
        assert_eq!(family("bge-m3:latest"), "bge-m3");
    }

    #[test]
    fn quantizations_are_recognised() {
        for q in ["q4_k_m", "Q8_0", "iq3_xs", "4bit", "q6_k", "ud-q4_k_xl"] {
            assert!(is_quant(q), "{q}");
        }
        for w in ["qwen3", "8b", "gemma", "q", "bit", "instruct"] {
            assert!(!is_quant(w), "{w}");
        }
        assert_eq!(quant_in("Qwen3-8B-Q4_K_M.gguf").as_deref(), Some("Q4_K_M"));
        assert_eq!(quant_in("hf.co/x/y:Q8_0").as_deref(), Some("Q8_0"));
        assert_eq!(
            quant_in("mlx-community/Qwen3-8B-4bit").as_deref(),
            Some("4bit")
        );
        assert_eq!(quant_in("BAAI/bge-m3"), None);
    }

    #[test]
    fn duplicates_group_the_same_model_across_tools() {
        let inv = inventory(vec![
            model(Tool::Ollama, "qwen3:8b", 5 << 30),
            model(Tool::HuggingFace, "Qwen/Qwen3-8B-GGUF", 9 << 30),
            model(Tool::Docker, "hf.co/unsloth/Qwen3-8B-GGUF:Q4_K_M", 5 << 30),
            model(Tool::Ollama, "bge-m3:latest", 1 << 30),
            model(Tool::HuggingFace, "BAAI/bge-m3", 20 << 10),
        ]);
        assert_eq!(inv.models[0].size, 9 << 30, "largest first");
        assert_eq!(inv.duplicates.len(), 1);
        let d = &inv.duplicates[0];
        assert_eq!(d.family, "qwen3-8b");
        assert_eq!(d.models.len(), 3);
        assert_eq!(d.extra, 10 << 30, "all but the largest copy");
        assert!(inv.duplicated(0));
        assert!(!inv.duplicated(3), "a leftover of a few files is no copy");
        assert_eq!(inv.total(), (20 << 30) + (20 << 10));
        assert_eq!(inv.by_tool().len(), 3);
    }

    #[test]
    fn unavailable_removal_touches_nothing() {
        let m = model(Tool::Ollama, "qwen3:8b", 1);
        let errs = remove(&m);
        assert_eq!(errs.len(), 1);
        assert!(errs[0].to_string().contains("qwen3:8b"));
    }
}
