//! Video recompression: probe codec and bitrate with `ffprobe`, estimate the
//! saving of a HEVC re-encode and write the `ffmpeg` command.

use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;

use super::{Action, Config, Item, Kind, Suggestion, shell_quote, with_suffix};
use crate::model::{Category, NodeId, Tree};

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

pub(super) fn compress_videos(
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
