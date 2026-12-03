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
// Application icon: three strata seen in isometric view, like the layers of
// a disk. The two lower ones are solid; the top one floats away, only
// outlined and lightly tinted: the space handed back. Drawn in code so no binary asset is needed, in the interface's
// palette: cream layers on a bordeaux squircle (light), rosé layers on a warm
// near-black one (dark).

/// The two looks of the icon, following the system appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconStyle {
    Light,
    Dark,
}

impl IconStyle {
    pub fn of(theme: egui::Theme) -> IconStyle {
        match theme {
            egui::Theme::Light => IconStyle::Light,
            egui::Theme::Dark => IconStyle::Dark,
        }
    }

    /// Squircle colours at the top-left and bottom-right corners, and ink.
    fn colours(self) -> ([f32; 3], [f32; 3], [f32; 3]) {
        match self {
            IconStyle::Light => (
                [156.0, 40.0, 74.0],
                [86.0, 18.0, 40.0],
                [250.0, 243.0, 236.0],
            ),
            IconStyle::Dark => (
                [40.0, 30.0, 34.0],
                [13.0, 10.0, 11.0],
                [226.0, 112.0, 142.0],
            ),
        }
    }
}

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

/// A layer seen in isometric view, in icon units (0‥1 across the squircle):
/// a diamond top face centred at (`cx`, `cy`) and, below it, its edge.
const HALF_WIDTH: f32 = 0.3;
const HALF_DEPTH: f32 = 0.15;
const THICKNESS: f32 = 0.06;
const CX: f32 = 0.5;
/// Centres of the bottom, middle and freed (top) layers. The freed one floats
/// a little higher, apart from the stack.
const LAYERS: [f32; 3] = [0.64, 0.5, 0.28];
/// Ink strength of the top face and of the edge of the bottom and middle
/// layers; the edge is darker, which gives the stack its volume.
const FACES: [f32; 2] = [1.0, 0.82];
const EDGES: [f32; 2] = [0.55, 0.45];
/// The freed layer: a light tint inside its outline.
const FREED_FILL: f32 = 0.16;
const FREED_LINE: f32 = 0.75;
/// Half the width of the freed layer's outline.
const LINE: f32 = 0.013;

/// Distance-like value to a layer's top face: negative inside, zero on its
/// outline (exact along the edges of the diamond).
fn face(u: f32, v: f32, cy: f32) -> f32 {
    let k = HALF_WIDTH * HALF_DEPTH / HALF_WIDTH.hypot(HALF_DEPTH);
    ((u - CX).abs() / HALF_WIDTH + (v - cy).abs() / HALF_DEPTH - 1.0) * k
}

/// Whether (u, v) is on the edge of a layer, just under its two front sides.
fn edge(u: f32, v: f32, cy: f32) -> bool {
    let du = (u - CX).abs();
    let front = cy + HALF_DEPTH * (1.0 - du / HALF_WIDTH);
    du <= HALF_WIDTH && v > front && v <= front + THICKNESS
}

/// How much the point (u, v) takes the ink colour: layers are painted from
/// the bottom up, each covering the one beneath.
fn strata_ink(u: f32, v: f32, line: f32) -> f32 {
    let mut ink: f32 = 0.0;
    for (k, &cy) in LAYERS[..2].iter().enumerate() {
        if face(u, v, cy) <= 0.0 {
            ink = FACES[k];
        } else if edge(u, v, cy) {
            ink = EDGES[k];
        }
    }
    let d = face(u, v, LAYERS[2]);
    if d.abs() <= line {
        ink = FREED_LINE;
    } else if d < 0.0 {
        ink = ink.max(FREED_FILL);
    }
    ink
}

/// RGBA pixels (unmultiplied) of the app icon at `size`×`size`.
pub fn app_icon_rgba(size: u32, style: IconStyle) -> Vec<u8> {
    let (top, bottom, ink_colour) = style.colours();
    const SS: u32 = 4; // supersampling
    let s = size as f32;
    // macOS icons keep a margin around the squircle (~10 %).
    let margin = s * 0.09;
    let half = (s - 2.0 * margin) / 2.0;
    let radius = half * 0.45;
    let c = s / 2.0;
    // The outline never gets thinner than 1.2 pixels, so it stays visible in
    // the menu bar and the Finder.
    let line = LINE.max(0.6 / (2.0 * half));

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
                    // Diagonal gradient, lighter at the top-left.
                    let t = ((u + v) / 2.0).clamp(0.0, 1.0);
                    let ink = strata_ink(u, v, line);
                    let col: [f32; 3] = std::array::from_fn(|k| {
                        lerp(lerp(top[k], bottom[k], t), ink_colour[k], ink)
                    });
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

pub fn window_icon(style: IconStyle) -> egui::IconData {
    let size = 256;
    egui::IconData {
        rgba: app_icon_rgba(size, style),
        width: size,
        height: size,
    }
}

/// Write the PNG files of a macOS `.iconset` folder (for `iconutil`).
pub fn export_iconset(dir: &std::path::Path, style: IconStyle) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for base in [16u32, 32, 128, 256, 512] {
        for scale in [1u32, 2] {
            let px = base * scale;
            let name = if scale == 1 {
                format!("icon_{base}x{base}.png")
            } else {
                format!("icon_{base}x{base}@2x.png")
            };
            super::png::write_rgba(&dir.join(name), px, px, &app_icon_rgba(px, style))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn icon_has_transparent_corners_and_opaque_center() {
        for style in [super::IconStyle::Light, super::IconStyle::Dark] {
            let px = super::app_icon_rgba(64, style);
            assert_eq!(px[3], 0, "corner is transparent");
            let c = ((32 * 64 + 32) * 4 + 3) as usize;
            assert_eq!(px[c], 255, "centre is opaque");
        }
    }
}
