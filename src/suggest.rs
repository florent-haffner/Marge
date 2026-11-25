//! Optimisation suggestions: the "smart" part of Strata.
//!
//! Each detector looks at the scanned tree and proposes a set of items with
//! an estimated saving and an action (move to trash or run a script).
//! Detectors are cheap heuristics, except duplicate detection (sampled
//! hashing) and video probing (`ffprobe`, when available).

use std::collections::HashMap;
use std::fs::File;
use std::hash::{DefaultHasher, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;

use crate::model::{Category, NodeId, ROOT, Tree};
use crate::stats::{DAY, YEAR};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    CompressVideo,
    Duplicates,
    BuildArtifacts,
    Forgotten,
    Outliers,
    Installers,
    UncompressedMedia,
    LargeLogs,
    TempFiles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Items can be moved to the trash.
    Trash,
    /// Each item carries a shell command (conversion / compression).
    Script,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub node: NodeId,
    pub note: String,
    pub savings: u64,
    pub command: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Suggestion {
    pub kind: Kind,
    pub title: String,
    pub detail: String,
    pub action: Action,
    pub items: Vec<Item>,
    pub savings: u64,
    pub severity: Severity,
}

impl Suggestion {
    fn new(kind: Kind, title: &str, detail: String, action: Action, items: Vec<Item>) -> Self {
        let savings = items.iter().map(|i| i.savings).sum();
        let mut s = Suggestion {
            kind,
            title: title.into(),
            detail,
            action,
            items,
            savings,
            severity: Severity::Low,
        };
        s.refresh();
        s
    }

    /// Recompute totals after items were removed.
    pub fn refresh(&mut self) {
        self.savings = self.items.iter().map(|i| i.savings).sum();
        self.severity = if self.savings >= 10 << 30 {
            Severity::High
        } else if self.savings >= 1 << 30 {
            Severity::Medium
        } else {
            Severity::Low
        };
    }

    /// Shell script running every item command.
    pub fn script(&self) -> String {
        let mut out = String::new();
        if cfg!(windows) {
            out.push_str("# Script PowerShell généré par Strata\n");
        } else {
            out.push_str("#!/usr/bin/env bash\n# Script généré par Strata — les originaux sont conservés.\nset -u\n");
        }
        for item in &self.items {
            if let Some(cmd) = &item.command {
                out.push_str(cmd);
                out.push('\n');
            }
        }
        out
    }
}

pub struct Config {
    pub now: i64,
    pub probe_videos: bool,
    pub hash_duplicates: bool,
}

/// Quote a path for the shell of the current platform.
pub fn shell_quote(p: &Path) -> String {
    let s = p.display().to_string();
    if cfg!(windows) {
        format!("'{}'", s.replace('\'', "''"))
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

fn with_suffix(p: &Path, suffix: &str, ext: &str) -> std::path::PathBuf {
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    p.with_file_name(format!("{stem}{suffix}.{ext}"))
}

/// Smallest file a suggestion may propose. Small files are rarely worth the
/// risk: they are often markers, locks or caches that an application or the
/// system expects to find.
pub const MIN_ITEM_SIZE: u64 = 1 << 20;

/// Is `id` inside a hidden folder (name starting with a dot) below the scan
/// root? Hidden folders hold application state (`~/.ollama`, `~/.vagrant.d`,
/// `.git`…), never touched by suggestions. With `include_self`, the item's own
/// name counts too.
fn in_hidden_folder(tree: &Tree, id: NodeId, include_self: bool) -> bool {
    let chain = tree.ancestry(id);
    let end = if include_self {
        chain.len()
    } else {
        chain.len() - 1
    };
    chain[..end]
        .iter()
        .filter(|&&a| a != ROOT)
        .any(|&a| tree.node(a).name.starts_with('.'))
}

/// May this item be proposed at all?
fn proposable(tree: &Tree, kind: Kind, id: NodeId) -> bool {
    // Regenerable caches such as `.venv` or `.gradle` are hidden by name.
    let include_self = kind != Kind::BuildArtifacts;
    tree.node(id).size >= MIN_ITEM_SIZE
        && !in_hidden_folder(tree, id, include_self)
        && crate::safety::protected(&tree.path(id)).is_none()
}

/// Run every detector. `cancel` stops the expensive ones early.
pub fn analyze(tree: &Tree, cfg: &Config, cancel: &AtomicBool) -> Vec<Suggestion> {
    let mut out = Vec::new();
    let files = tree.files_under(ROOT);

    out.extend(compress_videos(tree, &files, cfg, cancel));
    if cfg.hash_duplicates {
        out.extend(duplicates(tree, &files, cancel));
    }
    out.extend(build_artifacts(tree, cfg));
    out.extend(forgotten(tree, &files, cfg));
    out.extend(outliers(tree, &files, cfg));
    out.extend(installers(tree, &files, cfg));
    out.extend(uncompressed_media(tree, &files));
    out.extend(large_logs(tree, &files, cfg));
    out.extend(temp_files(tree, &files, cfg));

    // Never propose small files, hidden application folders, or anything
    // inside system or application folders.
    for s in &mut out {
        let kind = s.kind;
        s.items.retain(|i| proposable(tree, kind, i.node));
        s.refresh();
    }
    out.retain(|s| !s.items.is_empty());
    out.sort_by_key(|s| std::cmp::Reverse(s.savings));
    out
}

// ---------------------------------------------------------------------------
// Video compression

#[derive(Debug, Default, Clone)]
pub struct Probe {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub bitrate: u64,
}

pub fn ffprobe_available() -> bool {
    Command::new("ffprobe")
        .arg("-version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn probe(path: &Path) -> Option<Probe> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name,width,height,avg_frame_rate:format=bit_rate",
            "-of",
            "default=noprint_wrappers=1",
        ])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let mut p = Probe::default();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k {
            "codec_name" => p.codec = v.to_string(),
            "width" => p.width = v.parse().unwrap_or(0),
            "height" => p.height = v.parse().unwrap_or(0),
            "avg_frame_rate" => {
                if let Some((n, d)) = v.split_once('/') {
                    let (n, d): (f64, f64) = (n.parse().unwrap_or(0.0), d.parse().unwrap_or(1.0));
                    if d > 0.0 {
                        p.fps = n / d;
                    }
                }
            }
            "bit_rate" => p.bitrate = v.parse().unwrap_or(0),
            _ => {}
        }
    }
    (!p.codec.is_empty()).then_some(p)
}

/// Fraction of the size expected to be saved by re-encoding to HEVC CRF 24.
fn expected_ratio(probe: Option<&Probe>, ext: &str) -> Option<(f64, String)> {
    match probe {
        Some(p) => {
            let modern = matches!(p.codec.as_str(), "hevc" | "av1" | "vp9");
            let pixels_per_sec = f64::from(p.width) * f64::from(p.height) * p.fps.max(1.0);
            // Bits per pixel: ~0.05 is plenty for HEVC; H.264 cameras often
            // record at 0.15–0.3, intermediate codecs (ProRes, DV) at > 1.
            let bpp = if pixels_per_sec > 0.0 {
                p.bitrate as f64 / pixels_per_sec
            } else {
                0.0
            };
            let note = format!(
                "{} {}×{} · {:.1} Mb/s · {:.2} bit/pixel",
                p.codec,
                p.width,
                p.height,
                p.bitrate as f64 / 1e6,
                bpp
            );
            if modern && bpp < 0.12 {
                return None;
            }
            let ratio = match p.codec.as_str() {
                "prores" | "dnxhd" | "rawvideo" | "mjpeg" | "dvvideo" | "huffyuv" | "ffv1" => 0.9,
                "mpeg2video" | "mpeg4" | "msmpeg4v3" | "wmv3" | "vc1" => 0.7,
                "h264" if bpp > 0.15 => 0.6,
                "h264" if bpp > 0.07 => 0.45,
                "h264" => 0.3,
                _ if modern => 0.35,
                _ => 0.4,
            };
            Some((ratio, note))
        }
        None => {
            let ratio = match ext {
                "avi" | "dv" | "mxf" | "mts" | "m2ts" | "mpg" | "mpeg" | "vob" | "wmv" => 0.6,
                "mov" => 0.5,
                "mp4" | "m4v" | "mkv" => 0.35,
                _ => return None,
            };
            Some((ratio, "estimation sans ffprobe".into()))
        }
    }
}

fn compress_videos(
    tree: &Tree,
    files: &[NodeId],
    cfg: &Config,
    cancel: &AtomicBool,
) -> Option<Suggestion> {
    const MIN: u64 = 300 << 20;
    let mut videos: Vec<NodeId> = files
        .iter()
        .copied()
        .filter(|&id| {
            let n = tree.node(id);
            n.category == Category::Video && n.size >= MIN
        })
        .collect();
    videos.sort_by_key(|&id| std::cmp::Reverse(tree.node(id).size));
    videos.truncate(200);

    let can_probe = cfg.probe_videos && ffprobe_available();
    let items: Vec<Item> = videos
        .par_iter()
        .filter_map(|&id| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let n = tree.node(id);
            let path = tree.path(id);
            let ext = n.extension().unwrap_or_default();
            let probed = if can_probe { probe(&path) } else { None };
            let (ratio, note) = expected_ratio(probed.as_ref(), &ext)?;
            let out = with_suffix(&path, ".hevc", "mp4");
            let command = format!(
                "ffmpeg -n -i {} -map 0:v:0 -map 0:a? -c:v libx265 -crf 24 -preset medium -tag:v hvc1 -c:a aac -b:a 160k -map_metadata 0 -movflags +faststart {}",
                shell_quote(&path),
                shell_quote(&out)
            );
            Some(Item {
                node: id,
                note,
                savings: (n.size as f64 * ratio) as u64,
                command: Some(command),
            })
        })
        .collect();

    Some(Suggestion::new(
        Kind::CompressVideo,
        "Vidéos à recompresser (H.265/HEVC)",
        format!(
            "Vidéos de plus de 300 Mo encodées avec un codec ancien ou un débit élevé. \
             Un réencodage HEVC (CRF 24) garde une qualité visuellement équivalente pour une fraction \
             de la taille. Le script ffmpeg écrit un fichier « .hevc.mp4 » à côté de l'original.{}",
            if can_probe {
                ""
            } else {
                " (ffprobe introuvable : estimation d'après l'extension.)"
            }
        ),
        Action::Script,
        items,
    ))
}

// ---------------------------------------------------------------------------
// Duplicates

/// Hash the size and three 64 KiB samples (start, middle, end).
fn sample_hash(path: &Path, size: u64) -> Option<u64> {
    const CHUNK: u64 = 64 * 1024;
    let mut f = File::open(path).ok()?;
    let mut h = DefaultHasher::new();
    h.write_u64(size);
    let mut buf = vec![0u8; CHUNK as usize];
    let offsets = if size <= 3 * CHUNK {
        vec![0]
    } else {
        vec![0, size / 2 - CHUNK / 2, size - CHUNK]
    };
    for off in offsets {
        f.seek(SeekFrom::Start(off)).ok()?;
        let mut read = 0;
        loop {
            let n = f.read(&mut buf[read..]).ok()?;
            if n == 0 {
                break;
            }
            read += n;
            if read == buf.len() {
                break;
            }
        }
        h.write(&buf[..read]);
    }
    Some(h.finish())
}

fn duplicates(tree: &Tree, files: &[NodeId], cancel: &AtomicBool) -> Option<Suggestion> {
    const MIN: u64 = 1 << 20;
    let mut by_size: HashMap<u64, Vec<NodeId>> = HashMap::new();
    for &id in files {
        let n = tree.node(id);
        if n.size >= MIN {
            by_size.entry(n.size).or_default().push(id);
        }
    }
    let candidates: Vec<Vec<NodeId>> = by_size.into_values().filter(|v| v.len() > 1).collect();

    let groups: Vec<Vec<NodeId>> = candidates
        .par_iter()
        .flat_map_iter(|ids| {
            let mut by_hash: HashMap<u64, Vec<NodeId>> = HashMap::new();
            if !cancel.load(Ordering::Relaxed) {
                for &id in ids {
                    if let Some(h) = sample_hash(&tree.path(id), tree.node(id).size) {
                        by_hash.entry(h).or_default().push(id);
                    }
                }
            }
            by_hash.into_values().filter(|g| g.len() > 1)
        })
        .collect();

    let mut items = Vec::new();
    for mut group in groups {
        // Keep the oldest copy (most likely the original), propose the rest.
        group.sort_by_key(|&id| (tree.node(id).mtime, tree.display_path(id).len()));
        let keep = tree.display_path(group[0]);
        for &id in &group[1..] {
            items.push(Item {
                node: id,
                note: format!("copie de {keep}"),
                savings: tree.node(id).size,
                command: None,
            });
        }
    }
    items.sort_by_key(|i| std::cmp::Reverse(i.savings));

    Some(Suggestion::new(
        Kind::Duplicates,
        "Fichiers en double",
        "Fichiers de plus de 1 Mo ayant la même taille et la même empreinte (début, milieu, fin). \
         La copie la plus ancienne est conservée ; les autres sont proposées."
            .into(),
        Action::Trash,
        items,
    ))
}

// ---------------------------------------------------------------------------
// Regenerable build artifacts and caches

fn build_artifacts(tree: &Tree, cfg: &Config) -> Option<Suggestion> {
    let mut items = Vec::new();
    let mut stack = vec![ROOT];
    while let Some(id) = stack.pop() {
        let n = tree.node(id);
        if !n.alive || !n.is_dir {
            continue;
        }
        let sibling = |name: &str| {
            n.parent.is_some_and(|p| {
                tree.node(p)
                    .children
                    .iter()
                    .any(|&c| &*tree.node(c).name == name)
            })
        };
        let reason = match &*n.name {
            "node_modules" => Some("dépendances npm (npm install)"),
            "target" if sibling("Cargo.toml") => Some("build Rust (cargo build)"),
            ".venv" | "venv" if n.size > 50 << 20 => Some("environnement Python virtuel"),
            "__pycache__" | ".pytest_cache" | ".mypy_cache" | ".ruff_cache" => Some("cache Python"),
            ".gradle" | ".next" | ".nuxt" | ".parcel-cache" | ".turbo" => Some("cache de build"),
            "DerivedData" => Some("cache Xcode"),
            "build" | "dist" if sibling("package.json") || sibling("pyproject.toml") => {
                Some("sortie de build")
            }
            _ => None,
        };
        match reason {
            Some(reason) if n.size >= 1 << 20 => {
                let idle = (cfg.now - n.mtime) / DAY;
                items.push(Item {
                    node: id,
                    note: format!("{reason} · inchangé depuis {idle} j"),
                    savings: n.size,
                    command: None,
                });
            }
            Some(_) => {}
            None => stack.extend(n.children.iter().copied()),
        }
    }
    items.sort_by_key(|i| std::cmp::Reverse(i.savings));
    Some(Suggestion::new(
        Kind::BuildArtifacts,
        "Caches et artefacts de build régénérables",
        "node_modules, target/, environnements virtuels, caches Python, DerivedData… \
         Tout se reconstruit avec la commande du projet."
            .into(),
        Action::Trash,
        items,
    ))
}

// ---------------------------------------------------------------------------
// Old, large files nobody touched for a long time

fn forgotten(tree: &Tree, files: &[NodeId], cfg: &Config) -> Option<Suggestion> {
    let mut items: Vec<Item> = files
        .iter()
        .filter_map(|&id| {
            let n = tree.node(id);
            let idle = cfg.now - n.last_used();
            (n.size >= 100 << 20 && idle > 2 * YEAR).then(|| Item {
                node: id,
                note: format!(
                    "ni modifié ni ouvert depuis {:.1} ans",
                    idle as f64 / YEAR as f64
                ),
                savings: n.size,
                command: None,
            })
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.savings));
    items.truncate(500);
    Some(Suggestion::new(
        Kind::Forgotten,
        "Gros fichiers oubliés",
        "Fichiers de plus de 100 Mo ni modifiés ni ouverts depuis plus de 2 ans. \
         À archiver sur un disque externe ou à supprimer. (La date d'accès peut être \
         imprécise sur les volumes montés en noatime ou réseau.)"
            .into(),
        Action::Trash,
        items,
    ))
}

// ---------------------------------------------------------------------------
// Statistical outliers: unusually big for their category, and idle

fn outliers(tree: &Tree, files: &[NodeId], cfg: &Config) -> Option<Suggestion> {
    // Log-size mean and std-dev per category.
    let mut acc: HashMap<Category, (f64, f64, u64)> = HashMap::new();
    for &id in files {
        let n = tree.node(id);
        if n.size == 0 {
            continue;
        }
        let l = (n.size as f64).ln();
        let e = acc.entry(n.category).or_default();
        e.0 += l;
        e.1 += l * l;
        e.2 += 1;
    }
    let params: HashMap<Category, (f64, f64)> = acc
        .into_iter()
        .filter(|(_, (_, _, c))| *c >= 30)
        .map(|(cat, (s, s2, c))| {
            let mean = s / c as f64;
            let var = (s2 / c as f64 - mean * mean).max(1e-9);
            (cat, (mean, var.sqrt()))
        })
        .collect();

    let mut items: Vec<Item> = files
        .iter()
        .filter_map(|&id| {
            let n = tree.node(id);
            let (mean, sd) = params.get(&n.category)?;
            let z = ((n.size.max(1) as f64).ln() - mean) / sd;
            let idle = cfg.now - n.last_used();
            // The forgotten detector already covers > 2 years.
            (z > 3.0 && n.size >= 50 << 20 && idle > 180 * DAY && idle <= 2 * YEAR).then(|| Item {
                node: id,
                note: format!(
                    "{:.1} σ au-dessus des {} · inutilisé depuis {} mois",
                    z,
                    n.category.label().to_lowercase(),
                    idle / (30 * DAY)
                ),
                savings: n.size,
                command: None,
            })
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.savings));
    items.truncate(200);
    Some(Suggestion::new(
        Kind::Outliers,
        "Valeurs aberrantes",
        "Fichiers anormalement gros pour leur catégorie (plus de 3 écarts-types en échelle \
         logarithmique) et inutilisés depuis plus de 6 mois."
            .into(),
        Action::Trash,
        items,
    ))
}

// ---------------------------------------------------------------------------
// Installers and disk images already used

fn installers(tree: &Tree, files: &[NodeId], cfg: &Config) -> Option<Suggestion> {
    let mut items: Vec<Item> = files
        .iter()
        .filter_map(|&id| {
            let n = tree.node(id);
            let ext = n.extension()?;
            let age = cfg.now - n.mtime;
            let is_installer = matches!(
                ext.as_str(),
                "dmg" | "pkg" | "iso" | "msi" | "exe" | "deb" | "rpm" | "appimage"
            );
            (is_installer && n.size >= 10 << 20 && age > 30 * DAY).then(|| Item {
                node: id,
                note: format!("installeur .{ext} téléchargé il y a {} j", age / DAY),
                savings: n.size,
                command: None,
            })
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.savings));
    Some(Suggestion::new(
        Kind::Installers,
        "Installeurs et images disque",
        ".dmg, .pkg, .iso, .exe… de plus d'un mois : le logiciel est en général déjà installé."
            .into(),
        Action::Trash,
        items,
    ))
}

// ---------------------------------------------------------------------------
// Uncompressed audio and images

fn uncompressed_media(tree: &Tree, files: &[NodeId]) -> Option<Suggestion> {
    let mut items: Vec<Item> = files
        .iter()
        .filter_map(|&id| {
            let n = tree.node(id);
            let ext = n.extension()?;
            let path = tree.path(id);
            let (ratio, out_ext, extra, note) = match ext.as_str() {
                "wav" | "aiff" | "aif" if n.size >= 20 << 20 => (
                    0.45,
                    "flac",
                    "-c:a flac",
                    "audio non compressé → FLAC sans perte",
                ),
                "bmp" if n.size >= 5 << 20 => (0.6, "png", "", "BMP → PNG sans perte"),
                "tif" | "tiff" if n.size >= 50 << 20 => {
                    (0.4, "png", "", "TIFF volumineux → PNG sans perte")
                }
                _ => return None,
            };
            let out = with_suffix(&path, "", out_ext);
            let command = format!(
                "ffmpeg -n -i {} {extra} {}",
                shell_quote(&path),
                shell_quote(&out)
            );
            Some(Item {
                node: id,
                note: note.into(),
                savings: (n.size as f64 * ratio) as u64,
                command: Some(command.replace("  ", " ")),
            })
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.savings));
    Some(Suggestion::new(
        Kind::UncompressedMedia,
        "Audio et images non compressés",
        "WAV/AIFF et BMP/TIFF volumineux : une conversion sans perte (FLAC, PNG) réduit \
         nettement la taille."
            .into(),
        Action::Script,
        items,
    ))
}

// ---------------------------------------------------------------------------
// Big logs and text dumps

fn large_logs(tree: &Tree, files: &[NodeId], cfg: &Config) -> Option<Suggestion> {
    let mut items: Vec<Item> = files
        .iter()
        .filter_map(|&id| {
            let n = tree.node(id);
            let ext = n.extension()?;
            let textual = matches!(ext.as_str(), "log" | "csv" | "txt" | "json" | "xml" | "sql");
            let idle = cfg.now - n.mtime;
            (textual && n.size >= 100 << 20 && idle > 30 * DAY).then(|| {
                let path = tree.path(id);
                let command = if cfg!(windows) {
                    format!(
                        "Compress-Archive -Path {} -DestinationPath {}",
                        shell_quote(&path),
                        shell_quote(&with_suffix(&path, &format!(".{ext}"), "zip"))
                    )
                } else {
                    format!("gzip -9 -k {}", shell_quote(&path))
                };
                Item {
                    node: id,
                    note: format!("texte .{ext} inchangé depuis {} j", idle / DAY),
                    savings: (n.size as f64 * 0.85) as u64,
                    command: Some(command),
                }
            })
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.savings));
    Some(Suggestion::new(
        Kind::LargeLogs,
        "Gros fichiers texte à compresser",
        "Journaux, CSV et dumps de plus de 100 Mo inchangés depuis un mois : le texte se \
         compresse souvent à 10–20 % de sa taille."
            .into(),
        Action::Script,
        items,
    ))
}

// ---------------------------------------------------------------------------
// Temporary and partial downloads

fn temp_files(tree: &Tree, files: &[NodeId], cfg: &Config) -> Option<Suggestion> {
    let mut items: Vec<Item> = files
        .iter()
        .filter_map(|&id| {
            let n = tree.node(id);
            let ext = n.extension().unwrap_or_default();
            // Editor swap files (.swp) and Office owner files (~$…) are left
            // alone: they belong to documents that may still be open.
            let temp = matches!(
                ext.as_str(),
                "tmp" | "temp" | "part" | "crdownload" | "partial" | "download" | "bak"
            );
            (temp && cfg.now - n.mtime > 7 * DAY).then(|| Item {
                node: id,
                note: "fichier temporaire ou téléchargement interrompu".into(),
                savings: n.size,
                command: None,
            })
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.savings));
    Some(Suggestion::new(
        Kind::TempFiles,
        "Fichiers temporaires",
        ".tmp, .part, .crdownload, .bak de plus d'une semaine et d'au moins 1 Mo.".into(),
        Action::Trash,
        items,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::{ScanOptions, scan};
    use std::fs;
    use std::sync::Arc;
    use std::time::{Duration, SystemTime};

    fn age(path: &Path, days: u64) {
        let t = SystemTime::now() - Duration::from_secs(days * 86_400);
        let f = fs::File::options().write(true).open(path).unwrap();
        f.set_times(fs::FileTimes::new().set_modified(t).set_accessed(t))
            .unwrap();
    }

    #[test]
    fn detects_common_cases() {
        let dir = crate::util::test_dir();
        let r = dir.path();
        fs::create_dir_all(r.join("proj/node_modules/lib")).unwrap();
        fs::write(r.join("proj/package.json"), "{}").unwrap();
        fs::write(r.join("proj/node_modules/lib/x.js"), vec![7u8; 2 << 20]).unwrap();
        // Duplicates.
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        fs::write(r.join("a.bin"), &data).unwrap();
        fs::write(r.join("b.bin"), &data).unwrap();
        // Temp file, a week old.
        fs::write(r.join("dl.crdownload"), vec![1u8; 2 << 20]).unwrap();
        age(&r.join("dl.crdownload"), 10);

        let tree = scan(r, &ScanOptions::default(), Arc::default()).unwrap();
        let cfg = Config {
            now: crate::util::now(),
            probe_videos: false,
            hash_duplicates: true,
        };
        let s = analyze(&tree, &cfg, &AtomicBool::new(false));
        let kinds: Vec<Kind> = s.iter().map(|s| s.kind).collect();
        assert!(kinds.contains(&Kind::BuildArtifacts), "{kinds:?}");
        assert!(kinds.contains(&Kind::Duplicates), "{kinds:?}");
        assert!(kinds.contains(&Kind::TempFiles), "{kinds:?}");

        let dup = s.iter().find(|s| s.kind == Kind::Duplicates).unwrap();
        assert_eq!(dup.items.len(), 1);
        assert_eq!(dup.savings, 3_000_000);
    }

    #[test]
    fn small_files_and_hidden_folders_are_never_proposed() {
        let dir = crate::util::test_dir();
        let r = dir.path();
        // Old temporary files: one tiny, one inside a hidden app folder.
        fs::write(r.join("petit.tmp"), b"lock").unwrap();
        age(&r.join("petit.tmp"), 30);
        fs::create_dir_all(r.join(".appdata")).unwrap();
        fs::write(r.join(".appdata/gros.tmp"), vec![1u8; 2 << 20]).unwrap();
        age(&r.join(".appdata/gros.tmp"), 30);
        // Same content twice, but small: not a duplicate worth proposing.
        fs::write(r.join("a.cfg"), vec![3u8; 1000]).unwrap();
        fs::write(r.join("b.cfg"), vec![3u8; 1000]).unwrap();
        // A regenerable cache hidden by name is still proposed.
        fs::create_dir_all(r.join(".venv/lib")).unwrap();
        fs::write(r.join(".venv/lib/big.so"), vec![2u8; 60 << 20]).unwrap();

        let tree = scan(r, &ScanOptions::default(), Arc::default()).unwrap();
        let cfg = Config {
            now: crate::util::now(),
            probe_videos: false,
            hash_duplicates: true,
        };
        let s = analyze(&tree, &cfg, &AtomicBool::new(false));
        let kinds: Vec<Kind> = s.iter().map(|s| s.kind).collect();
        assert!(!kinds.contains(&Kind::TempFiles), "{kinds:?}");
        assert!(!kinds.contains(&Kind::Duplicates), "{kinds:?}");
        assert!(kinds.contains(&Kind::BuildArtifacts), "{kinds:?}");
        for sugg in &s {
            for item in &sugg.items {
                assert!(tree.node(item.node).size >= MIN_ITEM_SIZE);
            }
        }
    }

    #[test]
    fn video_ratio_skips_efficient_hevc() {
        let p = Probe {
            codec: "hevc".into(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            bitrate: 4_000_000,
        };
        assert!(expected_ratio(Some(&p), "mp4").is_none());
        let p = Probe {
            codec: "prores".into(),
            bitrate: 150_000_000,
            ..p
        };
        assert_eq!(expected_ratio(Some(&p), "mov").unwrap().0, 0.9);
    }

    #[test]
    fn quoting() {
        if !cfg!(windows) {
            assert_eq!(shell_quote(Path::new("/a/l'b")), r"'/a/l'\''b'");
        }
    }
}
