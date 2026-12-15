//! Reading a video with `ffprobe`: codec, size, bitrate, tracks, colours.

use std::path::Path;
use std::process::Command;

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
    pub(super) fn ten_bit(&self) -> bool {
        self.pix_fmt.contains("10") || self.pix_fmt.contains("12")
    }

    /// HDR10 (PQ) or HLG.
    pub(super) fn hdr(&self) -> bool {
        matches!(self.color_transfer.as_str(), "smpte2084" | "arib-std-b67")
    }

    pub(super) fn interlaced(&self) -> bool {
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn probe_of(json: &str) -> Probe {
        parse_probe(json.as_bytes()).expect("valid probe")
    }

    pub(crate) const PRORES_51: &str = r#"{"streams":[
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
}
