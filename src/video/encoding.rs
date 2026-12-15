//! `ffmpeg` settings of a HEVC re-encode: quality by picture size, tracks kept,
//! encoder in software or in the graphics chip.

use std::process::Command;

use super::probe::{Probe, tool};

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
/// decode, subtitles kept. Unquoted: the suggestion quotes them for a shell.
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
