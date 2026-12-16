//! The tools of the MCP server. Each one calls the core and turns its result
//! into JSON; none deletes anything.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use serde_json::{Value, json};

use crate::analysis::model::{NodeId, ROOT, Tree};
use crate::analysis::scan::{Progress, ScanOptions, scan};
use crate::analysis::stats::Stats;
use crate::analysis::suggest;
use crate::cleaning::cleanup;
use crate::models::{self, Removal};
use crate::system::{places, volume};
use crate::util;

/// Most items any list returns.
const MAX_LIMIT: u64 = 100;

const READ_ONLY: &str = r#"{"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false}"#;

fn schema(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required })
}

fn path_property() -> Value {
    json!({
        "type": "string",
        "description": "Absolute path of the folder; `~` stands for the home folder. Defaults to the home folder."
    })
}

fn limit_property() -> Value {
    json!({
        "type": "integer",
        "minimum": 1,
        "maximum": MAX_LIMIT,
        "description": "How many items each list returns (default 10)."
    })
}

/// The tools, as `tools/list` describes them.
pub(super) fn list() -> Vec<Value> {
    let annotations: Value = serde_json::from_str(READ_ONLY).unwrap_or(Value::Null);
    let tool = |name: &str, title: &str, description: &str, input: Value| {
        json!({
            "name": name,
            "title": title,
            "description": description,
            "inputSchema": input,
            "annotations": annotations.clone(),
        })
    };
    vec![
        tool(
            "disk_overview",
            "Disk overview",
            "Capacity of the disk holding the home folder (total, used, free), what Marge can free without risk (trash, browser and developer caches, old temporary files) and the space taken by local AI models.",
            schema(json!({}), &[]),
        ),
        tool(
            "analyze_folder",
            "Analyze a folder",
            "Scans a folder: total size, file and folder counts, breakdown by type, largest folders and largest files. Large folders such as the home folder can take a minute.",
            schema(
                json!({ "path": path_property(), "limit": limit_property() }),
                &[],
            ),
        ),
        tool(
            "suggestions",
            "Suggestions",
            "Scans a folder and lists what Marge suggests to free space (duplicates, build folders, forgotten or oversized files, installers, uncompressed media, logs, temporary files), with what each item would save. Suggestions are never applied from here.",
            schema(
                json!({ "path": path_property(), "limit": limit_property() }),
                &[],
            ),
        ),
        tool(
            "cleanup_preview",
            "Cleanup preview",
            "What Marge's cleanup would empty (trash, browser caches, developer caches, old temporary files), measured now, with sizes. Only a preview: nothing is emptied.",
            schema(json!({}), &[]),
        ),
        tool(
            "local_models",
            "Local AI models",
            "Local AI models on this computer (Ollama, Docker Model Runner, Hugging Face cache, LM Studio, loose GGUF and safetensors files of 500 MB or more): tool, name, format, quantization, size, last use, how the tool removes it, and probable duplicates.",
            schema(json!({}), &[]),
        ),
    ]
}

/// Runs one tool: `None` when it does not exist, `Err` with a message the
/// assistant can read when it failed.
pub(super) fn call(name: &str, args: &Value) -> Option<Result<Value, String>> {
    Some(match name {
        "disk_overview" => Ok(disk_overview()),
        "analyze_folder" => folder(args).and_then(|(p, n)| analyze_folder(&p, n)),
        "suggestions" => folder(args).and_then(|(p, n)| suggestions(&p, n)),
        "cleanup_preview" => Ok(cleanup_preview()),
        "local_models" => Ok(local_models()),
        _ => return None,
    })
}

/// The `path` (with `~` expanded, home folder by default) and `limit` arguments.
fn folder(args: &Value) -> Result<(PathBuf, usize), String> {
    let home = places::home();
    let path = match args.get("path").and_then(Value::as_str) {
        None | Some("") => home.ok_or("home folder unknown: pass a path")?,
        Some("~") => home.ok_or("home folder unknown")?,
        Some(p) => match (p.strip_prefix("~/"), home) {
            (Some(rest), Some(h)) => h.join(rest),
            _ => PathBuf::from(p),
        },
    };
    if !path.is_absolute() {
        return Err(format!("{}: an absolute path is needed", path.display()));
    }
    if !path.is_dir() {
        return Err(format!("{}: not a folder", path.display()));
    }
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(10)
        .clamp(1, MAX_LIMIT) as usize;
    Ok((path, limit))
}

/// Size in bytes and as people read it.
fn size(bytes: u64) -> Value {
    json!({ "bytes": bytes, "human": util::size(bytes) })
}

fn day(ts: i64) -> Value {
    chrono::DateTime::from_timestamp(ts, 0)
        .filter(|_| ts > 0)
        .map_or(Value::Null, |d| json!(d.format("%Y-%m-%d").to_string()))
}

fn disk_overview() -> Value {
    let home = places::home();
    let space = home.as_deref().and_then(volume::space);
    let targets = cleanup::proposed(&cleanup::discover());
    let freeable: u64 = targets.iter().map(|t| t.size).sum();
    let groups: Vec<Value> = cleanup::Group::ALL
        .into_iter()
        .filter_map(|g| {
            let s: u64 = targets
                .iter()
                .filter(|t| t.group == g)
                .map(|t| t.size)
                .sum();
            (s > 0).then(|| json!({ "group": g.label(), "size": size(s) }))
        })
        .collect();
    let models = models::discover();
    json!({
        "volume": home.map(|h| h.display().to_string()),
        "total": space.map(|s| size(s.total)),
        "used": space.map(|s| size(s.used())),
        "free": space.map(|s| size(s.available)),
        "used_percent": space.map(|s| (s.used_ratio() * 1000.0).round() / 10.0),
        "freeable_without_risk": size(freeable),
        "freeable_by_group": groups,
        "local_ai_models": {
            "count": models.models.len(),
            "size": size(models.total()),
            "duplicates_extra": size(models.duplicates.iter().map(|d| d.extra).sum()),
        },
    })
}

/// Scans with the user's settings (hidden files, other file systems).
fn scan_folder(path: &Path) -> Result<Tree, String> {
    let prefs = crate::prefs::Prefs::load();
    let opts = ScanOptions {
        skip_hidden: prefs.skip_hidden,
        same_filesystem: prefs.same_filesystem,
    };
    scan(path, &opts, Arc::new(Progress::default())).map_err(|e| e.to_string())
}

fn entry(tree: &Tree, id: NodeId) -> Value {
    let n = tree.node(id);
    json!({
        "path": tree.path(id).display().to_string(),
        "size": size(n.size),
        "files": n.files,
        "modified": day(n.mtime),
    })
}

fn analyze_folder(path: &Path, limit: usize) -> Result<Value, String> {
    let tree = scan_folder(path)?;
    let stats = Stats::compute(&tree, ROOT, util::now());
    let mut files = tree.files_under(ROOT);
    files.sort_by_key(|&id| std::cmp::Reverse(tree.node(id).size));
    files.truncate(limit);
    Ok(json!({
        "path": path.display().to_string(),
        "size": size(stats.total_size),
        "files": stats.files,
        "folders": stats.dirs,
        "unreadable_entries": tree.errors,
        "not_modified_for_a_year_percent": (stats.stale_ratio * 1000.0).round() / 10.0,
        "by_type": stats.by_category.iter().map(|(c, s, n)| json!({
            "type": c.label(), "size": size(*s), "files": n,
        })).collect::<Vec<_>>(),
        "largest_folders": stats.largest_dirs.iter().take(limit).map(|&id| entry(&tree, id)).collect::<Vec<_>>(),
        "largest_files": files.iter().map(|&id| entry(&tree, id)).collect::<Vec<_>>(),
    }))
}

fn suggestions(path: &Path, limit: usize) -> Result<Value, String> {
    let tree = scan_folder(path)?;
    let cfg = suggest::Config {
        now: util::now(),
        // Probing every video with ffprobe is slow: the extension is enough here.
        probe_videos: false,
        hash_duplicates: true,
    };
    let list = suggest::analyze(&tree, &cfg, &AtomicBool::new(false));
    let total: u64 = list.iter().map(|s| s.savings).sum();
    Ok(json!({
        "path": path.display().to_string(),
        "total_savings": size(total),
        "suggestions": list.iter().map(|s| json!({
            "title": s.title,
            "detail": s.detail,
            "savings": size(s.savings),
            "action": match s.action {
                suggest::Action::Trash => "move to trash (from Marge's window)",
                suggest::Action::Script => "convert with the generated command",
            },
            "items_count": s.items.len(),
            "items": s.items.iter().take(limit).map(|i| json!({
                "path": tree.path(i.node).display().to_string(),
                "savings": size(i.savings),
                "note": i.note,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    }))
}

fn cleanup_preview() -> Value {
    let targets = cleanup::discover();
    let proposed: u64 = cleanup::proposed(&targets).iter().map(|t| t.size).sum();
    json!({
        "total": size(proposed),
        "note": "Preview only. Emptying is permanent and happens in Marge's window, after the user reviews the list.",
        "targets": targets.iter().map(|t| json!({
            "group": t.group.label(),
            "label": t.label,
            "size": size(t.size),
            "files": t.files,
            "unreadable": t.blocked,
            "paths": t.paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
            "note": t.note,
        })).collect::<Vec<_>>(),
    })
}

fn local_models() -> Value {
    let inv = models::discover();
    json!({
        "total": size(inv.total()),
        "by_tool": inv.by_tool().iter().map(|(t, s, n)| json!({
            "tool": t.label(), "size": size(*s), "count": n,
        })).collect::<Vec<_>>(),
        "models": inv.models.iter().map(|m| json!({
            "tool": m.tool.id(),
            "name": m.name,
            "format": m.format.id(),
            "quantization": m.quant,
            "size": size(m.size),
            "path": m.path.display().to_string(),
            "last_used": m.last_used.map_or(Value::Null, day),
            "removal": removal(&m.removal),
            "family": m.family(),
        })).collect::<Vec<_>>(),
        "probable_duplicates": inv.duplicates.iter().map(|d| json!({
            "family": d.family,
            "models": d.models.iter().map(|&i| format!("{} ({})", inv.models[i].name, inv.models[i].tool.label())).collect::<Vec<_>>(),
            "freed_by_keeping_the_largest": size(d.extra),
        })).collect::<Vec<_>>(),
    })
}

/// How the model is removed, as a sentence for the assistant.
fn removal(r: &Removal) -> Value {
    match r {
        Removal::Command { program, args } => json!(format!(
            "{} {}",
            program
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
            args.join(" ")
        )),
        Removal::Trash(paths) => json!(format!(
            "move to trash from Marge's window: {}",
            paths
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )),
        Removal::Unavailable(why) => json!(why),
    }
}
