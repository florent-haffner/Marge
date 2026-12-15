//! Cheap detectors based on names, sizes and dates: build caches, forgotten
//! files, statistical outliers, installers, uncompressed media, big logs and
//! temporary files.

use crate::i18n::{tr, trf};
use std::collections::HashMap;

use super::{Action, Config, Item, Kind, Suggestion, shell_quote, with_suffix};
use crate::analysis::model::{Category, NodeId, ROOT, Tree};
use crate::analysis::stats::{DAY, YEAR};
// ---------------------------------------------------------------------------
// Regenerable build artifacts and caches

pub(super) fn build_artifacts(tree: &Tree, cfg: &Config) -> Option<Suggestion> {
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
            "node_modules" => Some(tr("dépendances npm (npm install)")),
            "target" if sibling("Cargo.toml") => Some(tr("build Rust (cargo build)")),
            ".venv" | "venv" if n.size > 50 << 20 => Some(tr("environnement Python virtuel")),
            "__pycache__" | ".pytest_cache" | ".mypy_cache" | ".ruff_cache" | ".tox" => {
                Some(tr("cache Python"))
            }
            ".gradle" | ".next" | ".nuxt" | ".parcel-cache" | ".turbo" => {
                Some(tr("cache de build"))
            }
            "DerivedData" => Some(tr("cache Xcode")),
            "build" | "dist" if sibling("package.json") || sibling("pyproject.toml") => {
                Some(tr("sortie de build"))
            }
            _ => None,
        };
        match reason {
            Some(reason) if n.size >= 1 << 20 => {
                let idle = (cfg.now - n.mtime) / DAY;
                items.push(Item {
                    node: id,
                    note: trf("{} · inchangé depuis {} j", &[&reason, &idle]),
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
        tr("Caches et artefacts de build régénérables"),
        tr(
            "node_modules, target/, environnements virtuels, caches Python, DerivedData… \
         Tout se reconstruit avec la commande du projet.",
        )
        .into(),
        Action::Trash,
        items,
    ))
}

// ---------------------------------------------------------------------------
// Old, large files nobody touched for a long time

pub(super) fn forgotten(tree: &Tree, files: &[NodeId], cfg: &Config) -> Option<Suggestion> {
    let mut items: Vec<Item> = files
        .iter()
        .filter_map(|&id| {
            let n = tree.node(id);
            let idle = cfg.now - n.last_used();
            (n.size >= 100 << 20 && idle > 2 * YEAR).then(|| Item {
                node: id,
                note: trf(
                    "ni modifié ni ouvert depuis {} ans",
                    &[&format!("{:.1}", idle as f64 / YEAR as f64)],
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
        tr("Gros fichiers oubliés"),
        tr(
            "Fichiers de plus de 100 Mo ni modifiés ni ouverts depuis plus de 2 ans. \
         À archiver sur un disque externe ou à supprimer. (La date d'accès peut être \
         imprécise sur les volumes montés en noatime ou réseau.)",
        )
        .into(),
        Action::Trash,
        items,
    ))
}

// ---------------------------------------------------------------------------
// Statistical outliers: unusually big for their category, and idle

pub(super) fn outliers(tree: &Tree, files: &[NodeId], cfg: &Config) -> Option<Suggestion> {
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
                note: trf(
                    "{} σ au-dessus des {} · inutilisé depuis {} mois",
                    &[
                        &format!("{:.1}", z),
                        &n.category.label().to_lowercase(),
                        &(idle / (30 * DAY)),
                    ],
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
        tr("Valeurs aberrantes"),
        tr(
            "Fichiers anormalement gros pour leur catégorie (plus de 3 écarts-types en échelle \
         logarithmique) et inutilisés depuis plus de 6 mois.",
        )
        .into(),
        Action::Trash,
        items,
    ))
}

// ---------------------------------------------------------------------------
// Installers and disk images already used

pub(super) fn installers(tree: &Tree, files: &[NodeId], cfg: &Config) -> Option<Suggestion> {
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
                note: trf(
                    "installeur .{} téléchargé il y a {} j",
                    &[&ext, &(age / DAY)],
                ),
                savings: n.size,
                command: None,
            })
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.savings));
    Some(Suggestion::new(
        Kind::Installers,
        tr("Installeurs et images disque"),
        tr(".dmg, .pkg, .iso, .exe… de plus d'un mois : le logiciel est en général déjà installé.")
            .into(),
        Action::Trash,
        items,
    ))
}

// ---------------------------------------------------------------------------
// Uncompressed audio and images

pub(super) fn uncompressed_media(tree: &Tree, files: &[NodeId]) -> Option<Suggestion> {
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
                    tr("audio non compressé → FLAC sans perte"),
                ),
                "bmp" if n.size >= 5 << 20 => (0.6, "png", "", tr("BMP → PNG sans perte")),
                "tif" | "tiff" if n.size >= 50 << 20 => {
                    (0.4, "png", "", tr("TIFF volumineux → PNG sans perte"))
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
        tr("Audio et images non compressés"),
        tr(
            "WAV/AIFF et BMP/TIFF volumineux : une conversion sans perte (FLAC, PNG) réduit \
         nettement la taille.",
        )
        .into(),
        Action::Script,
        items,
    ))
}

// ---------------------------------------------------------------------------
// Big logs and text dumps

pub(super) fn large_logs(tree: &Tree, files: &[NodeId], cfg: &Config) -> Option<Suggestion> {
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
                    note: trf("texte .{} inchangé depuis {} j", &[&ext, &(idle / DAY)]),
                    savings: (n.size as f64 * 0.85) as u64,
                    command: Some(command),
                }
            })
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.savings));
    Some(Suggestion::new(
        Kind::LargeLogs,
        tr("Gros fichiers texte à compresser"),
        tr(
            "Journaux, CSV et dumps de plus de 100 Mo inchangés depuis un mois : le texte se \
         compresse souvent à 10–20 % de sa taille.",
        )
        .into(),
        Action::Script,
        items,
    ))
}

// ---------------------------------------------------------------------------
// Temporary and partial downloads

pub(super) fn temp_files(tree: &Tree, files: &[NodeId], cfg: &Config) -> Option<Suggestion> {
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
                note: tr("fichier temporaire ou téléchargement interrompu").into(),
                savings: n.size,
                command: None,
            })
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.savings));
    Some(Suggestion::new(
        Kind::TempFiles,
        tr("Fichiers temporaires"),
        tr(".tmp, .part, .crdownload, .bak de plus d'une semaine et d'au moins 1 Mo.").into(),
        Action::Trash,
        items,
    ))
}
