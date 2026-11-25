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
        Kind::Empty => ph::FOLDER_DASHED,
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
// Application icon: a rounded square with an indigo → cyan gradient and three
// white "strata" bars. Drawn in code so no binary asset is needed.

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

/// RGBA pixels (unmultiplied) of the app icon at `size`×`size`.
pub fn app_icon_rgba(size: u32) -> Vec<u8> {
    const SS: u32 = 4; // supersampling
    let s = size as f32;
    // macOS icons keep a margin around the squircle (~10 %).
    let margin = s * 0.09;
    let half = (s - 2.0 * margin) / 2.0;
    let radius = half * 0.45;
    let c = s / 2.0;
    let bars = [(0.30, 0.30), (0.50, 0.42), (0.70, 0.55)];
    let bar_h = s * 0.085;
    let bar_x0 = c - half * 0.55;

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
                    // Diagonal gradient: indigo (top-left) → cyan (bottom-right).
                    let t = ((px + py) / (2.0 * s)).clamp(0.0, 1.0);
                    let mut col = [
                        lerp(98.0, 46.0, t),
                        lerp(84.0, 170.0, t),
                        lerp(240.0, 230.0, t),
                    ];
                    // Bars of increasing width: the layers of a disk.
                    for (i, (y0, w)) in bars.iter().enumerate() {
                        let by = margin + half * 2.0 * y0;
                        let bw = half * 2.0 * w;
                        let d = sd_round_rect(
                            px - (bar_x0 + bw / 2.0),
                            py - by,
                            bw / 2.0,
                            bar_h / 2.0,
                            bar_h / 2.0,
                        );
                        if d <= 0.0 {
                            let alpha = [0.72, 0.86, 1.0][i];
                            for ch in &mut col {
                                *ch = lerp(*ch, 255.0, alpha);
                            }
                        }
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
            let file = std::io::BufWriter::new(std::fs::File::create(dir.join(name))?);
            let mut enc = png::Encoder::new(file, px, px);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()
                .and_then(|mut w| w.write_image_data(&app_icon_rgba(px)))
                .map_err(std::io::Error::other)?;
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
