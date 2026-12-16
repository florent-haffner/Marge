//! Video recompression: estimate the saving of a HEVC re-encode from what
//! `ffprobe` says, and write the `ffmpeg` command.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;

use super::{Action, Config, Item, Kind, Suggestion, shell_quote, with_suffix};
use crate::analysis::model::{Category, NodeId, Tree};
use crate::i18n::{tr, trf};
use crate::video::{Encoder, Probe, ffmpeg_args, ffprobe_available, output_ext, probe};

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
    use crate::video::probe::tests::{PRORES_51, probe_of};
    use std::process::Command;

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
        let dir = crate::system::fs::test_dir();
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
