//! Video recompression: probe codec and bitrate with `ffprobe`, estimate the
//! saving of a HEVC re-encode and write the `ffmpeg` command.

use crate::i18n::{tr, trf};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;

use super::{Action, Config, Item, Kind, Suggestion, shell_quote, with_suffix};
use crate::analysis::model::{Category, NodeId, Tree};

/// What `ffprobe` tells about a video file.
#[derive(Debug, Default, Clone)]
pub struct Probe {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub bitrate: u64,
    /// Length in seconds.
    pub duration: f64,
    /// Pixel format of the picture (`yuv420p`, `yuv422p10le`…).
    pub pix_fmt: String,
    /// `progressive`, or `tt`/`bb`/`tb`/`bt` for interlaced video.
    pub field_order: String,
    pub color_primaries: String,
    pub color_transfer: String,
    pub color_space: String,
    pub dolby_vision: bool,
    /// Audio tracks, in order: codec and channel count.
    pub audio: Vec<(String, u32)>,
    /// Subtitle tracks, in order: codec.
    pub subtitles: Vec<String>,
}

impl Probe {
    fn ten_bit(&self) -> bool {
        self.pix_fmt.contains("10") || self.pix_fmt.contains("12")
    }

    /// HDR10 (PQ) or HLG.
    fn hdr(&self) -> bool {
        matches!(self.color_transfer.as_str(), "smpte2084" | "arib-std-b67")
    }

    fn interlaced(&self) -> bool {
        matches!(self.field_order.as_str(), "tt" | "bb" | "tb" | "bt")
    }
}

/// Where an ffmpeg tool (`ffmpeg`, `ffprobe`) is. An application opened from
/// the Finder does not get the Terminal's `PATH`, so the usual package manager
/// folders are looked at too (Homebrew on Apple Silicon and Intel, MacPorts,
/// Linuxbrew); otherwise the bare name, found through `PATH`.
pub fn tool(name: &str) -> std::path::PathBuf {
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    let in_path = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .unwrap_or_default();
    let known = [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/opt/local/bin",
        "/home/linuxbrew/.linuxbrew/bin",
    ]
    .into_iter()
    .map(std::path::PathBuf::from);
    in_path
        .into_iter()
        .chain(known)
        .map(|dir| dir.join(&exe))
        .find(|p| p.is_file())
        .unwrap_or_else(|| exe.into())
}

pub fn ffprobe_available() -> bool {
    Command::new(tool("ffprobe"))
        .arg("-version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn probe(path: &Path) -> Option<Probe> {
    let out = Command::new(tool("ffprobe"))
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,codec_name,width,height,avg_frame_rate,pix_fmt,field_order,\
             color_transfer,color_primaries,color_space,channels:stream_disposition=attached_pic:\
             stream_side_data=side_data_type:format=bit_rate,duration",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| parse_probe(&out.stdout))
        .flatten()
}

/// Reads the JSON output of `ffprobe -of json`: the first real video stream
/// (not a cover picture), every audio and subtitle track, the overall bitrate.
pub fn parse_probe(json: &[u8]) -> Option<Probe> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let streams = v.get("streams")?.as_array()?;
    let text =
        |s: &serde_json::Value, k: &str| s.get(k).and_then(|x| x.as_str()).unwrap_or("").to_owned();
    let num =
        |s: &serde_json::Value, k: &str| s.get(k).and_then(|x| x.as_u64()).unwrap_or(0) as u32;
    let mut p = Probe::default();
    let mut video = false;
    for s in streams {
        match s.get("codec_type").and_then(|t| t.as_str()) {
            Some("video") if !video => {
                let cover = s
                    .pointer("/disposition/attached_pic")
                    .and_then(|a| a.as_u64())
                    == Some(1);
                if cover {
                    continue;
                }
                video = true;
                p.codec = text(s, "codec_name");
                p.width = num(s, "width");
                p.height = num(s, "height");
                p.pix_fmt = text(s, "pix_fmt");
                p.field_order = text(s, "field_order");
                p.color_primaries = text(s, "color_primaries");
                p.color_transfer = text(s, "color_transfer");
                p.color_space = text(s, "color_space");
                if let Some((n, d)) = text(s, "avg_frame_rate").split_once('/') {
                    let (n, d): (f64, f64) = (n.parse().unwrap_or(0.0), d.parse().unwrap_or(1.0));
                    if d > 0.0 {
                        p.fps = n / d;
                    }
                }
                p.dolby_vision = s
                    .get("side_data_list")
                    .and_then(|l| l.as_array())
                    .is_some_and(|l| {
                        l.iter().any(|d| {
                            d.get("side_data_type")
                                .and_then(|t| t.as_str())
                                .is_some_and(|t| t.contains("DOVI"))
                        })
                    });
            }
            Some("audio") => p.audio.push((text(s, "codec_name"), num(s, "channels"))),
            Some("subtitle") => p.subtitles.push(text(s, "codec_name")),
            _ => {}
        }
    }
    p.duration = v
        .pointer("/format/duration")
        .and_then(|d| d.as_str())
        .and_then(|d| d.parse().ok())
        .unwrap_or(0.0);
    p.bitrate = v
        .pointer("/format/bit_rate")
        .and_then(|b| b.as_str())
        .and_then(|b| b.parse().ok())
        .unwrap_or(0);
    video.then_some(p)
}

/// Quality tier by picture size. On a large screen a small picture is
/// upscaled and shows its defects: the smaller it is, the higher the quality
/// asked (lower CRF). The bitrate ceiling keeps every file within what phones,
/// TVs and streaming (Plex) decode without trouble.
struct Tier {
    crf: u8,
    preset: &'static str,
    /// Peak bitrate and buffer, in kb/s.
    vbv: (u32, u32),
}

fn tier(width: u32, height: u32) -> Tier {
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 {
        // Unknown size: the 1080p settings.
        Tier {
            crf: 23,
            preset: "slow",
            vbv: (12_000, 24_000),
        }
    } else if pixels <= 1_000_000 {
        // 720p and below (DVD, 576p…).
        Tier {
            crf: 22,
            preset: "slow",
            vbv: (6_000, 12_000),
        }
    } else if pixels <= 2_500_000 {
        Tier {
            crf: 23,
            preset: "slow",
            vbv: (12_000, 24_000),
        }
    } else {
        // 1440p, 4K and above: "slow" would take many hours per film.
        Tier {
            crf: 24,
            preset: "medium",
            vbv: (30_000, 60_000),
        }
    }
}

/// Image subtitles (Blu-ray, DVD, DVB) do not fit in MP4.
fn image_subtitle(codec: &str) -> bool {
    matches!(
        codec,
        "hdmv_pgs_subtitle" | "dvd_subtitle" | "dvb_subtitle" | "xsub"
    )
}

/// Quotes an argument for the shell when it holds anything beyond plain
/// characters (`?`, `*`, parentheses…): zsh fails on an unquoted `0:a?`.
fn arg(s: &str) -> String {
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_:=.,/+".contains(c))
    {
        s.to_owned()
    } else {
        format!("'{s}'")
    }
}

/// Which HEVC encoder does the work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoder {
    /// x265: the smallest files, slow.
    Software,
    /// The graphics chip (`hevc_videotoolbox`, `hevc_nvenc`, `hevc_qsv`):
    /// 10 to 20 times faster, files 20 to 40 % larger at equal quality.
    Hardware(&'static str),
}

/// Extension of the re-encoded file: MP4, unless image subtitles (or an
/// unknown file) need Matroska.
pub fn output_ext(probe: Option<&Probe>) -> &'static str {
    match probe {
        Some(p) if !p.subtitles.iter().any(|c| image_subtitle(c)) => "mp4",
        _ => "mkv",
    }
}

/// `ffmpeg` arguments between the input and the output file, for the
/// smallest file that still plays everywhere: HEVC 4:2:0 (Main, or Main 10
/// for 10-bit and HDR sources), audio that TVs, phones, browsers and Plex
/// decode, subtitles kept. Unquoted: [`command`] quotes them for a shell.
pub fn ffmpeg_args(probe: Option<&Probe>, encoder: Encoder) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let push =
        |args: &mut Vec<String>, list: &[&str]| args.extend(list.iter().map(|a| (*a).to_owned()));
    let Some(p) = probe else {
        // Nothing known about the file: Matroska keeps every track as it is,
        // and Main 10 suits 8-bit and 10-bit sources alike.
        push(
            &mut args,
            &["-map", "0:v:0", "-map", "0:a?", "-map", "0:s?"],
        );
        args.extend(video_args(&tier(0, 0), true, None, encoder));
        push(
            &mut args,
            &["-c:a", "copy", "-c:s", "copy", "-map_metadata", "0"],
        );
        return args;
    };
    let mkv = output_ext(probe) == "mkv";
    push(
        &mut args,
        &["-map", "0:V:0", "-map", "0:a?", "-map", "0:s?"],
    );

    let mut filters = Vec::new();
    if p.interlaced() {
        // Old camcorders and TV recordings (1080i, 576i): one picture per
        // field, as TVs show them, without combing.
        filters.push("bwdif=mode=send_field");
    }
    if p.width % 2 == 1 || p.height % 2 == 1 {
        filters.push("crop=trunc(iw/2)*2:trunc(ih/2)*2");
    }
    if !filters.is_empty() {
        push(&mut args, &["-vf", &filters.join(",")]);
    }
    let ten_bit = p.ten_bit() || p.hdr();
    args.extend(video_args(
        &tier(p.width, p.height),
        ten_bit,
        p.hdr().then_some(p),
        encoder,
    ));
    if !mkv {
        push(&mut args, &["-tag:v", "hvc1"]);
    }

    for (i, (codec, channels)) in p.audio.iter().enumerate() {
        let stream = |opt: &str| format!("{opt}:{i}");
        match codec.as_str() {
            // Already read by every TV, phone and Plex: kept untouched.
            "aac" | "ac3" | "eac3" | "mp3" => args.extend([stream("-c:a"), "copy".into()]),
            _ if *channels <= 2 => {
                args.extend([stream("-c:a"), "aac".into(), stream("-b:a"), "192k".into()])
            }
            _ => {
                // Surround (DTS, TrueHD, PCM, FLAC…): AAC 5.1, which phones and
                // browsers decode too; 7.1 is folded into 5.1.
                args.extend([stream("-c:a"), "aac".into(), stream("-b:a"), "384k".into()]);
                if *channels > 6 {
                    args.extend([stream("-ac"), "6".into()]);
                }
            }
        }
    }
    if !p.subtitles.is_empty() {
        push(&mut args, &["-c:s", if mkv { "copy" } else { "mov_text" }]);
    }
    push(&mut args, &["-map_metadata", "0"]);
    if !mkv {
        push(&mut args, &["-movflags", "+faststart"]);
    }
    args
}

/// The shell command of the script: software encoding, output written next
/// to `input` as `<name>.hevc.mp4`. Returns the output path with it.
pub fn command(input: &Path, probe: Option<&Probe>) -> (std::path::PathBuf, String) {
    let out = with_suffix(input, ".hevc", output_ext(probe));
    let mut words = vec![
        "ffmpeg".to_owned(),
        "-n".into(),
        "-i".into(),
        shell_quote(input),
    ];
    words.extend(ffmpeg_args(probe, Encoder::Software).iter().map(|a| arg(a)));
    words.push(shell_quote(&out));
    (out, words.join(" "))
}

/// Encoder settings: codec, pixel format, quality and bitrate ceiling.
fn video_args(t: &Tier, ten_bit: bool, hdr: Option<&Probe>, encoder: Encoder) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |list: &[&str]| out.extend(list.iter().map(|a| (*a).to_owned()));
    match encoder {
        Encoder::Software => {
            let crf = t.crf.to_string();
            add(&[
                "-c:v",
                "libx265",
                "-pix_fmt",
                if ten_bit { "yuv420p10le" } else { "yuv420p" },
            ]);
            add(&["-crf", &crf, "-preset", t.preset]);
            let mut params = format!("vbv-maxrate={}:vbv-bufsize={}", t.vbv.0, t.vbv.1);
            if let Some(p) = hdr {
                // ffmpeg carries the mastering display and light levels over
                // by itself; the colour tags are restated for the encoder,
                // which ignores ffmpeg's own `-color_trc` options.
                for (key, value) in [
                    ("colorprim", &p.color_primaries),
                    ("transfer", &p.color_transfer),
                    ("colormatrix", &p.color_space),
                ] {
                    if !value.is_empty() && value != "unknown" {
                        params.push_str(&format!(":{key}={value}"));
                    }
                }
                // PQ (HDR10) benefits from x265's HDR tuning; HLG does not.
                if p.color_transfer == "smpte2084" {
                    params.push_str(":hdr10-opt=1");
                }
                params.push_str(":repeat-headers=1");
            }
            add(&["-x265-params", &params]);
        }
        Encoder::Hardware(name) => {
            add(&["-c:v", name]);
            let profile = if ten_bit { "main10" } else { "main" };
            let pix = match (name, ten_bit) {
                (_, true) => "p010le",
                ("hevc_videotoolbox", false) => "yuv420p",
                _ => "nv12",
            };
            add(&["-profile:v", profile, "-pix_fmt", pix]);
            // Quality scales differ: VideoToolbox's goes up (1–100), the
            // others' down like x265's CRF; a notch more is asked to make up
            // for their lower efficiency.
            let crf = (t.crf.saturating_sub(1)).to_string();
            let vt = (100 - u32::from(t.crf) * 5 / 3).to_string();
            match name {
                "hevc_videotoolbox" => add(&["-q:v", &vt]),
                "hevc_nvenc" => add(&["-preset", "p6", "-rc", "vbr", "-cq", &crf, "-b:v", "0"]),
                _ => add(&["-global_quality", &crf, "-preset", "slower"]),
            }
            let (max, buf) = (format!("{}k", t.vbv.0), format!("{}k", t.vbv.1));
            add(&["-maxrate", &max, "-bufsize", &buf]);
            if let Some(p) = hdr {
                for (opt, value) in [
                    ("-color_primaries", &p.color_primaries),
                    ("-color_trc", &p.color_transfer),
                    ("-colorspace", &p.color_space),
                ] {
                    if !value.is_empty() && value != "unknown" {
                        add(&[opt, value]);
                    }
                }
            }
        }
    }
    out
}

/// The hardware HEVC encoder usable on this machine, found by encoding one
/// black frame with each candidate (an encoder can be built into ffmpeg
/// without a chip to run it).
pub fn hardware_encoder() -> Option<&'static str> {
    let candidates: &[&'static str] = if cfg!(target_os = "macos") {
        &["hevc_videotoolbox"]
    } else {
        &["hevc_nvenc", "hevc_qsv"]
    };
    candidates.iter().copied().find(|name| {
        Command::new(tool("ffmpeg"))
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=black:size=256x256",
            ])
            .args(["-frames:v", "1", "-c:v", name, "-f", "null", "-"])
            .output()
            .is_ok_and(|o| o.status.success())
    })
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
            Some((ratio, tr("estimation sans ffprobe").into()))
        }
    }
}

pub(super) fn compress_videos(
    tree: &Tree,
    files: &[NodeId],
    cfg: &Config,
    cancel: &AtomicBool,
) -> Option<Suggestion> {
    // A 720p episode of a series often weighs 200 to 400 MB.
    const MIN: u64 = 200 << 20;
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
            // Dolby Vision does not survive an x265 re-encode: left alone.
            if probed.as_ref().is_some_and(|p| p.dolby_vision) {
                return None;
            }
            let (ratio, note) = expected_ratio(probed.as_ref(), &ext)?;
            let (_, command) = command(&path, probed.as_ref());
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
        tr("Vidéos à recompresser (H.265/HEVC)"),
        trf(
            "Vidéos de plus de 200 Mo encodées avec un codec ancien ou un débit élevé. \
             Le réencodage HEVC garde une qualité visuellement équivalente pour une fraction de la \
             taille (qualité ajustée à la résolution : 720p, 1080p, 4K), et reste lisible partout : \
             télés, Plex, téléphones, ordinateurs. Le son et les sous-titres sont conservés, le HDR \
             aussi ; le Dolby Vision est laissé tel quel. Le script ffmpeg écrit un « .hevc.mp4 » \
             (« .hevc.mkv » s'il y a des sous-titres image) à côté de l'original, sans le toucher.{}",
            &[&if can_probe {
                ""
            } else {
                tr(" (ffprobe introuvable : estimation d'après l'extension.)")
            }],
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
            ..Probe::default()
        };
        assert!(expected_ratio(Some(&p), "mp4").is_none());
        let p = Probe {
            codec: "prores".into(),
            bitrate: 150_000_000,
            ..p
        };
        assert_eq!(expected_ratio(Some(&p), "mov").unwrap().0, 0.9);
    }

    fn probe_of(json: &str) -> Probe {
        parse_probe(json.as_bytes()).expect("valid probe")
    }

    const PRORES_51: &str = r#"{"streams":[
        {"codec_name":"prores","codec_type":"video","width":1920,"height":1080,"pix_fmt":"yuv422p10le",
         "field_order":"progressive","avg_frame_rate":"25/1","disposition":{"attached_pic":0}},
        {"codec_name":"pcm_s24le","codec_type":"audio","channels":6}],
        "format":{"bit_rate":"52985664"}}"#;

    #[test]
    fn tools_are_found_outside_the_path() {
        // Marge opened from the Finder: almost nothing in PATH.
        let found = tool("ffprobe");
        if found.is_absolute() {
            assert!(found.is_file());
        }
        if Path::new("/opt/homebrew/bin/ffprobe").is_file() {
            assert!(found.is_absolute(), "{found:?}");
        }
        assert_eq!(
            tool("pas-un-outil-marge"),
            Path::new(if cfg!(windows) {
                "pas-un-outil-marge.exe"
            } else {
                "pas-un-outil-marge"
            })
        );
    }

    #[test]
    fn ffprobe_json_is_read() {
        let p = probe_of(PRORES_51);
        assert_eq!(
            (p.codec.as_str(), p.width, p.height),
            ("prores", 1920, 1080)
        );
        assert_eq!(p.fps, 25.0);
        assert_eq!(p.bitrate, 52_985_664);
        assert_eq!(p.audio, [("pcm_s24le".to_owned(), 6)]);
        assert!(p.ten_bit() && !p.hdr() && !p.interlaced() && !p.dolby_vision);
        // A cover picture is not the video; Dolby Vision is noticed.
        let p = probe_of(
            r#"{"streams":[
            {"codec_type":"video","codec_name":"mjpeg","width":600,"height":600,"disposition":{"attached_pic":1}},
            {"codec_type":"video","codec_name":"hevc","width":3840,"height":2160,
             "side_data_list":[{"side_data_type":"DOVI configuration record"}]}]}"#,
        );
        assert_eq!(p.codec, "hevc");
        assert!(p.dolby_vision);
        assert!(parse_probe(br#"{"streams":[{"codec_type":"audio"}]}"#).is_none());
    }

    #[test]
    fn studio_sources_become_tv_friendly() {
        let (out, cmd) = command(Path::new("/v/clip.mov"), Some(&probe_of(PRORES_51)));
        assert!(out.ends_with("clip.hevc.mp4"));
        // 4:2:2 would give a "Rext" profile no TV decodes: 4:2:0 10-bit.
        assert!(cmd.contains("-pix_fmt yuv420p10le"), "{cmd}");
        assert!(cmd.contains("-crf 23 -preset slow"), "{cmd}");
        assert!(cmd.contains("-c:a:0 aac -b:a:0 384k"), "5.1 kept: {cmd}");
        assert!(cmd.contains("-tag:v hvc1") && cmd.contains("+faststart"));
        assert!(cmd.contains("'0:a?'"), "quoted for zsh: {cmd}");
        assert!(!cmd.contains("transfer="), "not HDR");
    }

    #[test]
    fn quality_follows_the_resolution() {
        let at = |w: u32, h: u32| {
            let p = Probe {
                codec: "h264".into(),
                width: w,
                height: h,
                pix_fmt: "yuv420p".into(),
                ..Probe::default()
            };
            command(Path::new("/v/a.mp4"), Some(&p)).1
        };
        assert!(at(1280, 720).contains("-crf 22 -preset slow"));
        assert!(
            at(1080, 1920).contains("-crf 23 -preset slow"),
            "portrait phone video"
        );
        assert!(at(3840, 2160).contains("-crf 24 -preset medium"));
        assert!(at(3840, 2160).contains("vbv-maxrate=30000"));
        assert!(
            at(1280, 720).contains("-pix_fmt yuv420p "),
            "8-bit stays Main"
        );
    }

    #[test]
    fn hdr_interlacing_audio_and_subtitles() {
        let hdr = Probe {
            codec: "h264".into(),
            width: 3840,
            height: 2160,
            pix_fmt: "yuv420p10le".into(),
            color_primaries: "bt2020".into(),
            color_transfer: "smpte2084".into(),
            color_space: "bt2020nc".into(),
            audio: vec![("eac3".into(), 6), ("dts".into(), 8), ("opus".into(), 2)],
            subtitles: vec!["subrip".into()],
            ..Probe::default()
        };
        let cmd = command(Path::new("/v/film.mkv"), Some(&hdr)).1;
        assert!(
            cmd.contains(":transfer=smpte2084") && cmd.contains("hdr10-opt=1"),
            "{cmd}"
        );
        assert!(cmd.contains("-c:a:0 copy"), "{cmd}");
        assert!(cmd.contains("-c:a:1 aac -b:a:1 384k -ac:1 6"), "{cmd}");
        assert!(cmd.contains("-c:a:2 aac -b:a:2 192k"), "{cmd}");
        assert!(cmd.contains("-c:s mov_text"), "{cmd}");

        let dvd = Probe {
            codec: "mpeg2video".into(),
            width: 720,
            height: 575,
            pix_fmt: "yuv420p".into(),
            field_order: "tt".into(),
            subtitles: vec!["dvd_subtitle".into()],
            ..Probe::default()
        };
        let (out, cmd) = command(Path::new("/v/dvd.vob"), Some(&dvd));
        assert!(
            out.ends_with("dvd.hevc.mkv"),
            "image subtitles need Matroska"
        );
        assert!(
            cmd.contains("-vf 'bwdif=mode=send_field,crop=trunc(iw/2)*2:trunc(ih/2)*2'"),
            "{cmd}"
        );
        assert!(cmd.contains("-c:s copy") && !cmd.contains("hvc1") && !cmd.contains("faststart"));

        let (out, cmd) = command(Path::new("/v/x.avi"), None);
        assert!(
            out.ends_with("x.hevc.mkv") && cmd.contains("-c:a copy"),
            "{cmd}"
        );
    }

    /// Encodes short generated clips with the real ffmpeg and checks what
    /// comes out: `cargo test real_ffmpeg -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs ffmpeg, takes a minute"]
    fn real_ffmpeg() {
        let dir = crate::util::test_dir();
        let d = dir.path();
        let ffmpeg = |args: &str| {
            let ok = Command::new("sh")
                .arg("-c")
                .arg(format!(
                    "cd '{}' && ffmpeg -hide_banner -loglevel error -y {args}",
                    d.display()
                ))
                .status()
                .is_ok_and(|s| s.success());
            assert!(ok, "ffmpeg {args}");
        };
        let src = "-f lavfi -i testsrc2=size=1920x1080:rate=25 -f lavfi -i sine=sample_rate=48000";
        // Studio file, 4:2:2 10-bit, PCM 5.1.
        ffmpeg(&format!(
            "{src} -filter_complex '[1:a]pan=5.1|c0=c0|c1=c0|c2=c0|c3=c0|c4=c0|c5=c0[a]' -map 0:v -map '[a]' -t 1 -c:v prores_ks -pix_fmt yuv422p10le -c:a pcm_s24le studio.mov"
        ));
        // Interlaced camcorder file (576i), and a file of odd size.
        ffmpeg(
            "-f lavfi -i testsrc2=size=720x576:rate=25 -t 1 -vf setfield=tff -c:v mpeg2video -flags +ilme+ildct -b:v 8M cam.mkv",
        );
        ffmpeg("-f lavfi -i testsrc2=size=719x575:rate=25 -t 1 -c:v ffv1 odd.mkv");
        // HDR10 4K.
        ffmpeg(
            "-f lavfi -i testsrc2=size=3840x2160:rate=24 -t 0.5 -pix_fmt yuv420p10le -c:v libx265 -x265-params 'log-level=error:hdr10=1:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:master-display=G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)L(10000000,50):max-cll=1000,400' -color_primaries bt2020 -color_trc smpte2084 -colorspace bt2020nc -b:v 40M hdr.mp4",
        );
        for (name, profile, extra) in [
            ("studio.mov", "Main 10", "aac"),
            ("cam.mkv", "Main", "50/1"),
            ("odd.mkv", "Main", "hevc"),
            ("hdr.mp4", "Main 10", "smpte2084"),
        ] {
            let input = d.join(name);
            let p = probe(&input).expect("probe");
            let (out, cmd) = command(&input, Some(&p));
            println!("{cmd}");
            let ok = Command::new("sh")
                .arg("-c")
                .arg(cmd.replace("ffmpeg -n", "ffmpeg -hide_banner -loglevel error -n"))
                .status()
                .is_ok_and(|s| s.success());
            assert!(ok, "{name}");
            let info = Command::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-show_entries",
                    "stream=profile,avg_frame_rate,codec_name,color_transfer,channels",
                    "-of",
                    "compact",
                ])
                .arg(&out)
                .output()
                .expect("ffprobe");
            let info = String::from_utf8_lossy(&info.stdout).into_owned();
            println!("{info}");
            assert!(
                info.contains(&format!("profile={profile}|")),
                "{name}: {info}"
            );
            assert!(info.contains(extra), "{name}: {info}");
            if name == "hdr.mp4" {
                // The brightness metadata TVs need for HDR10 came along.
                let frame = Command::new("ffprobe")
                    .args([
                        "-v",
                        "error",
                        "-read_intervals",
                        "%+#1",
                        "-show_frames",
                        "-of",
                        "compact",
                    ])
                    .arg(&out)
                    .output()
                    .expect("ffprobe");
                let frame = String::from_utf8_lossy(&frame.stdout).into_owned();
                assert!(frame.contains("Mastering display metadata"), "{frame}");
                assert!(frame.contains("Content light level metadata"), "{frame}");
            }
        }
    }
}
