//! Icon mapping (Phosphor) and the procedurally drawn application icon.

use super::fonts::icon as ph;
use crate::model::Category;
use crate::places::PlaceKind;
use crate::suggest::Kind;

pub fn category(c: Category) -> &'static str {
    match c {
        Category::Video => ph::FILM_STRIP,
        Category::Image => ph::IMAGE,
        Category::Audio => ph::MUSIC_NOTES,
        Category::Document => ph::FILE_TEXT,
        Category::Archive => ph::FILE_ZIP,
        Category::Code => ph::CODE,
        Category::Application => ph::APP_WINDOW,
        Category::System => ph::GEAR_SIX,
        Category::Other => ph::FILE,
    }
}

pub fn suggestion(k: Kind) -> &'static str {
    match k {
        Kind::CompressVideo => ph::MONITOR_PLAY,
        Kind::Duplicates => ph::COPY,
        Kind::BuildArtifacts => ph::CUBE,
        Kind::Forgotten => ph::CLOCK,
        Kind::Outliers => ph::CHART_LINE_UP,
        Kind::Installers => ph::DISC,
        Kind::UncompressedMedia => ph::MUSIC_NOTES,
        Kind::LargeLogs => ph::FILE_TEXT,
        Kind::TempFiles => ph::BROOM,
    }
}

pub fn place(k: PlaceKind) -> &'static str {
    match k {
        PlaceKind::Home => ph::HOUSE,
        PlaceKind::Downloads => ph::DOWNLOAD_SIMPLE,
        PlaceKind::Documents => ph::FILE_TEXT,
        PlaceKind::Desktop => ph::MONITOR,
        PlaceKind::Movies => ph::FILM_STRIP,
        PlaceKind::Pictures => ph::IMAGES,
        PlaceKind::Disk => ph::HARD_DRIVE,
        PlaceKind::Network => ph::GLOBE_HEMISPHERE_WEST,
    }
}

pub fn cleanup(id: &str) -> &'static str {
    match id {
        "trash" => ph::TRASH,
        "safari" => ph::COMPASS,
        "firefox" => ph::FLAME,
        "brave" => ph::SHIELD_CHECK,
        "arc" => ph::RAINBOW,
        "browser" => ph::GLOBE,
        "homebrew" => ph::BEER_STEIN,
        "python" => ph::FILE_PY,
        "xcode" => ph::HAMMER,
        "temp" => ph::BROOM,
        "thumbnails" => ph::IMAGES,
        "npm" | "cargo" => ph::PACKAGE,
        _ => ph::FOLDER,
    }
}

// ---------------------------------------------------------------------------
// Application icon: the contour lines of a hill, as on a relief map, on the
// indigo → cyan squircle of the brand. Relief maps a disk the way a survey
// maps the land. Drawn in code so no binary asset is needed.

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Signed distance to a rounded rectangle centred at the origin.
fn sd_round_rect(px: f32, py: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = px.abs() - hw + r;
    let qy = py.abs() - hh + r;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// Contour lines from the summit down, in icon units (0‥1 across the
/// squircle): centre and level of each ring. Each lower ring drifts down and
/// left, so the lines bunch up on the steep side, as on a real map.
const CONTOURS: [(f32, f32, f32); 4] = [
    (0.56, 0.44, 0.09),
    (0.535, 0.475, 0.19),
    (0.51, 0.505, 0.29),
    (0.49, 0.53, 0.39),
];
/// Half the width of a contour line, and radius of the summit dot.
const LINE: f32 = 0.016;
const SUMMIT: f32 = 0.032;

/// Signed distance-like value to contour `i`: zero on the line.
fn contour(u: f32, v: f32, i: usize) -> f32 {
    let (cx, cy, level) = CONTOURS[i];
    let (dx, dy) = (u - cx, v - cy);
    let a = dy.atan2(dx);
    let r = dx.hypot(dy / 0.86);
    r * (1.0 + 0.06 * (3.0 * a + 0.6).sin() + 0.03 * (5.0 * a + 1.9).sin()) - level
}

/// What is drawn at a given pixel size: small icons keep fewer, thicker lines
/// (at full strength) so they stay readable in the menu bar and the Finder.
struct Detail {
    rings: &'static [usize],
    line: f32,
    fade: f32,
}

fn detail(size: u32, body: f32) -> Detail {
    // A line never gets thinner than `min_px` pixels.
    let at_least = |min_px: f32| LINE.max(min_px / 2.0 / body);
    match size {
        0..=24 => Detail {
            rings: &[2],
            line: at_least(1.4),
            fade: 0.0,
        },
        25..=48 => Detail {
            rings: &[1, 3],
            line: at_least(1.5),
            fade: 0.0,
        },
        49..=96 => Detail {
            rings: &[0, 2, 3],
            line: at_least(1.5),
            fade: 0.08,
        },
        _ => Detail {
            rings: &[0, 1, 2, 3],
            line: at_least(1.2),
            fade: 0.16,
        },
    }
}

/// How much the point (u, v) is whitened: lines fade from the summit down.
fn contour_ink(u: f32, v: f32, d: &Detail) -> f32 {
    let (cx, cy, _) = CONTOURS[0];
    let summit = SUMMIT.max(d.line * 1.2);
    let mut ink: f32 = if (u - cx).hypot(v - cy) <= summit {
        1.0
    } else {
        0.0
    };
    for (k, &i) in d.rings.iter().enumerate() {
        if contour(u, v, i).abs() <= d.line {
            ink = ink.max(1.0 - k as f32 * d.fade);
        }
    }
    ink
}

/// RGBA pixels (unmultiplied) of the app icon at `size`×`size`.
pub fn app_icon_rgba(size: u32) -> Vec<u8> {
    const SS: u32 = 4; // supersampling
    let s = size as f32;
    // macOS icons keep a margin around the squircle (~10 %).
    let margin = s * 0.09;
    let half = (s - 2.0 * margin) / 2.0;
    let radius = half * 0.45;
    let c = s / 2.0;
    let detail = detail(size, 2.0 * half);

    let mut out = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let (mut r, mut g, mut b, mut a) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let px = x as f32 + (sx as f32 + 0.5) / SS as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / SS as f32;
                    if sd_round_rect(px - c, py - c, half, half, radius) > 0.0 {
                        continue;
                    }
                    // Position inside the squircle, 0‥1 on both axes.
                    let u = (px - margin) / (2.0 * half);
                    let v = (py - margin) / (2.0 * half);
                    // Diagonal gradient: indigo (top-left) → cyan (bottom-right).
                    let t = ((u + v) / 2.0).clamp(0.0, 1.0);
                    let mut col = [
                        lerp(98.0, 46.0, t),
                        lerp(84.0, 170.0, t),
                        lerp(240.0, 230.0, t),
                    ];
                    let ink = contour_ink(u, v, &detail);
                    for ch in &mut col {
                        *ch = lerp(*ch, 255.0, ink);
                    }
                    r += col[0];
                    g += col[1];
                    b += col[2];
                    a += 1.0;
                }
            }
            let n = (SS * SS) as f32;
            let i = ((y * size + x) * 4) as usize;
            if a > 0.0 {
                out[i] = (r / a) as u8;
                out[i + 1] = (g / a) as u8;
                out[i + 2] = (b / a) as u8;
                out[i + 3] = (a / n * 255.0).round() as u8;
            }
        }
    }
    out
}

pub fn window_icon() -> egui::IconData {
    let size = 256;
    egui::IconData {
        rgba: app_icon_rgba(size),
        width: size,
        height: size,
    }
}

/// Write the PNG files of a macOS `.iconset` folder (for `iconutil`).
pub fn export_iconset(dir: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for base in [16u32, 32, 128, 256, 512] {
        for scale in [1u32, 2] {
            let px = base * scale;
            let name = if scale == 1 {
                format!("icon_{base}x{base}.png")
            } else {
                format!("icon_{base}x{base}@2x.png")
            };
            super::png::write_rgba(&dir.join(name), px, px, &app_icon_rgba(px))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn icon_has_transparent_corners_and_opaque_center() {
        let px = super::app_icon_rgba(64);
        assert_eq!(px[3], 0, "corner is transparent");
        let c = ((32 * 64 + 32) * 4 + 3) as usize;
        assert_eq!(px[c], 255, "centre is opaque");
    }
}
