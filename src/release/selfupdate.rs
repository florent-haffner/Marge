//! Installs a newer release in place of the running one, on demand.
//!
//! Only after the user clicks « Installer »: [`crate::release::update`] found the
//! release, this module then
//!
//! 1. picks the file published for this system ([`asset`]): the universal
//!    `.dmg` on macOS, the AppImage or the `.tar.gz` on Linux (whichever is
//!    running), the `.zip` on Windows. Its URL is built from the parsed version
//!    only, never from the server's answer;
//! 2. downloads it with its `.sha256` next to it and refuses it unless the
//!    SHA-256 matches;
//! 3. replaces the installed copy where it is ([`target`]), so that there is
//!    still only one Marge, with the same place in the Dock or the launcher:
//!    - macOS: the content of the running `Marge.app` (`/Applications` when
//!      run outside a bundle) is replaced by the one of the disk image;
//!    - Linux: the AppImage or the binary is written next to the old one, then
//!      renamed over it (a running program keeps its old file until it quits);
//!    - Windows: the running `Marge.exe` is renamed `Marge.exe.old` (Windows
//!      allows that, not overwriting it), the new one takes its name, and the
//!      old one is deleted at the next launch ([`clean_previous`]);
//! 4. [`relaunch`] starts the new version once this one has quit.

use crate::i18n::{tr, trf};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::release::update::{REPOSITORY, Version};
use crate::{Error, Result};

/// The whole download must not hang forever on a dead connection.
const TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// How this copy of Marge is installed, hence which file replaces it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    MacBundle,
    AppImage,
    LinuxBinary,
    WindowsExe,
}

impl Kind {
    pub fn current() -> Kind {
        if cfg!(target_os = "macos") {
            Kind::MacBundle
        } else if cfg!(windows) {
            Kind::WindowsExe
        } else if std::env::var_os("APPIMAGE").is_some() {
            Kind::AppImage
        } else {
            Kind::LinuxBinary
        }
    }
}

/// Name of the file published for `kind` and this processor.
pub fn asset(version: Version, kind: Kind, arch: &str) -> String {
    match kind {
        Kind::MacBundle => format!("Marge-{version}-macos-universal.dmg"),
        Kind::AppImage => format!("Marge-{version}-linux-{arch}.AppImage"),
        Kind::LinuxBinary => format!("Marge-{version}-{arch}-unknown-linux-gnu.tar.gz"),
        Kind::WindowsExe => format!("Marge-{version}-windows-x86_64.zip"),
    }
}

pub fn asset_url(version: Version, name: &str) -> String {
    format!("{REPOSITORY}/releases/download/v{version}/{name}")
}

/// Whether the file for this system is already published for `version`
/// (its `.sha256` answers). A network failure counts as not yet.
pub fn published(version: Version) -> bool {
    let name = asset(version, Kind::current(), std::env::consts::ARCH);
    agent()
        .head(&format!("{}.sha256", asset_url(version, &name)))
        .call()
        .is_ok()
}

/// What gets replaced: the running bundle, AppImage or executable.
pub fn target(kind: Kind) -> Result<PathBuf> {
    let exe = std::env::current_exe().map_err(|e| Error::io(Path::new("Marge"), e))?;
    Ok(match kind {
        // …/Marge.app/Contents/MacOS/Marge → …/Marge.app
        Kind::MacBundle => exe
            .ancestors()
            .nth(3)
            .filter(|b| b.extension().is_some_and(|e| e == "app"))
            .map_or_else(
                || PathBuf::from("/Applications/Marge.app"),
                Path::to_path_buf,
            ),
        Kind::AppImage => std::env::var_os("APPIMAGE").map_or(exe, PathBuf::from),
        Kind::LinuxBinary | Kind::WindowsExe => exe,
    })
}

/// The hash in a `.sha256` file (`<hex>  <name>`), lower-cased.
pub fn parse_sha256(text: &str) -> Option<String> {
    let hex = text.split_whitespace().next()?.to_ascii_lowercase();
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hex)
}

pub fn sha256_of(file: &Path) -> Result<String> {
    let mut f = std::fs::File::open(file).map_err(|e| Error::io(file, e))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).map_err(|e| Error::io(file, e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .user_agent(format!("Marge/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn net(e: impl std::error::Error + Send + Sync + 'static) -> Error {
    Error::Network(Box::new(e))
}

/// Downloads `url` to `dest`, reporting the share done (0‥1) as it goes.
pub fn download(url: &str, dest: &Path, progress: &mut dyn FnMut(f32)) -> Result<()> {
    let mut response = agent().get(url).call().map_err(net)?;
    let total = response.body().content_length();
    let mut reader = response.body_mut().as_reader();
    let mut out = std::fs::File::create(dest).map_err(|e| Error::io(dest, e))?;
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(net)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| Error::io(dest, e))?;
        done += n as u64;
        if let Some(t) = total.filter(|t| *t > 0) {
            progress((done as f64 / t as f64) as f32);
        }
    }
    out.flush().map_err(|e| Error::io(dest, e))
}

fn fetch_text(url: &str) -> Result<String> {
    agent()
        .get(url)
        .call()
        .map_err(net)?
        .body_mut()
        .read_to_string()
        .map_err(net)
}

/// Where the download goes: Marge's own folder in the temporary directory.
pub fn work_dir(version: Version) -> PathBuf {
    std::env::temp_dir().join(format!("marge-update-{version}"))
}

/// Downloads the file for this system and checks its SHA-256. Returns it.
pub fn fetch(version: Version, kind: Kind, progress: &mut dyn FnMut(f32)) -> Result<PathBuf> {
    let name = asset(version, kind, std::env::consts::ARCH);
    let url = asset_url(version, &name);
    let expected = parse_sha256(&fetch_text(&format!("{url}.sha256"))?)
        .ok_or_else(|| Error::Update(tr("empreinte SHA-256 illisible").into()))?;
    let dir = work_dir(version);
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let file = dir.join(&name);
    download(&url, &file, progress)?;
    let got = sha256_of(&file)?;
    if got != expected {
        let _ = std::fs::remove_file(&file);
        return Err(Error::Update(trf(
            "le fichier téléchargé ne correspond pas à son empreinte ({})",
            &[&name],
        )));
    }
    Ok(file)
}

fn run(cmd: &mut Command) -> Result<()> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let out = cmd
        .output()
        .map_err(|e| Error::Update(format!("{program} : {e}")))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(Error::Update(format!(
            "{program} : {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )))
    }
}

/// Puts the downloaded `file` in place of `target`. Returns what to launch.
pub fn install(file: &Path, kind: Kind, target: &Path) -> Result<PathBuf> {
    if !crate::safety::update_target_allowed(target, kind) {
        return Err(Error::Protected {
            path: target.to_path_buf(),
        });
    }
    let dir = file.parent().unwrap_or(Path::new("."));
    match kind {
        Kind::MacBundle => {
            let mount = dir.join("mnt");
            let _ = std::fs::create_dir_all(&mount);
            run(Command::new("hdiutil")
                .args([
                    "attach",
                    "-nobrowse",
                    "-readonly",
                    "-noautoopen",
                    "-mountpoint",
                ])
                .arg(&mount)
                .arg(file))?;
            let copied = std::fs::create_dir_all(target)
                .map_err(|e| Error::io(target, e))
                .and_then(|()| {
                    // In place: the bundle folder stays, its content changes.
                    let mut src = mount.join("Marge.app").into_os_string();
                    src.push("/");
                    let mut dst = target.as_os_str().to_owned();
                    dst.push("/");
                    run(Command::new("rsync")
                        .args(["-a", "--delete"])
                        .arg(src)
                        .arg(dst))
                });
            let _ = run(Command::new("hdiutil")
                .arg("detach")
                .arg(&mount)
                .arg("-force"));
            copied?;
            // The Dock and Finder pick up the new icon and version.
            let _ = Command::new(
                "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister",
            )
            .arg("-f")
            .arg(target)
            .output();
            Ok(target.to_path_buf())
        }
        Kind::AppImage => {
            let next = target.with_extension("AppImage.new");
            std::fs::copy(file, &next).map_err(|e| Error::io(&next, e))?;
            make_executable(&next)?;
            std::fs::rename(&next, target).map_err(|e| Error::io(target, e))?;
            Ok(target.to_path_buf())
        }
        Kind::LinuxBinary | Kind::WindowsExe => {
            let unpacked = dir.join("unpacked");
            let _ = std::fs::remove_dir_all(&unpacked);
            std::fs::create_dir_all(&unpacked).map_err(|e| Error::io(&unpacked, e))?;
            // bsdtar ships with Windows 10 and later, and reads .zip too.
            run(Command::new("tar")
                .arg("-xf")
                .arg(file)
                .arg("-C")
                .arg(&unpacked))?;
            let exe = if kind == Kind::WindowsExe {
                "Marge.exe"
            } else {
                "Marge"
            };
            let new = find(&unpacked, exe).ok_or_else(|| {
                Error::Update(trf("{} introuvable dans l'archive téléchargée", &[&exe]))
            })?;
            if kind == Kind::WindowsExe {
                let old = previous(target);
                let _ = std::fs::remove_file(&old);
                std::fs::rename(target, &old).map_err(|e| Error::io(target, e))?;
                if let Err(e) = std::fs::copy(&new, target) {
                    // Put the running version back rather than leave nothing.
                    let _ = std::fs::rename(&old, target);
                    return Err(Error::io(target, e));
                }
            } else {
                let next = target.with_extension("new");
                std::fs::copy(&new, &next).map_err(|e| Error::io(&next, e))?;
                make_executable(&next)?;
                std::fs::rename(&next, target).map_err(|e| Error::io(target, e))?;
            }
            Ok(target.to_path_buf())
        }
    }
}

/// Windows: the version shown in "Installed apps" follows an update made by
/// Marge itself (the installer, `packaging/windows/marge.iss`, wrote it
/// once under its fixed AppId). Nothing happens without that entry (a copy
/// unzipped by hand).
pub fn record_installed_version(version: Version) {
    #[cfg(windows)]
    {
        use winreg::RegKey;
        use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
        const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{6F0D2C4B-8E3A-4B1F-9C57-2A8E4D1B7F30}_is1";
        if let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(KEY, KEY_SET_VALUE)
        {
            let _ = k.set_value("DisplayVersion", &version.to_string());
        }
    }
    #[cfg(not(windows))]
    let _ = version;
}

/// `name` somewhere under `dir` (archives hold a `Marge-<version>-…` folder).
fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(found) = find(&p, name) {
                return Some(found);
            }
        } else if p.file_name().is_some_and(|n| n == name) {
            return Some(p);
        }
    }
    None
}

#[cfg(unix)]
fn make_executable(p: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).map_err(|e| Error::io(p, e))
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> Result<()> {
    Ok(())
}

/// Where Windows' running executable is moved aside during an update.
fn previous(exe: &Path) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(".old");
    PathBuf::from(name)
}

/// At launch: forget what the last update left behind (the old Windows
/// executable, the download).
pub fn clean_previous() {
    if cfg!(windows)
        && let Ok(exe) = std::env::current_exe()
    {
        let _ = std::fs::remove_file(previous(&exe));
    }
    if let Ok(rd) = std::fs::read_dir(std::env::temp_dir()) {
        for e in rd.flatten() {
            // `relief-update-…`: left by Marge's former name.
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("marge-update-") || name.starts_with("relief-update-") {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
}

/// Starts `launch` once this process has quit (the caller then closes the
/// window): the new version never runs beside the old one.
pub fn relaunch(launch: &Path, kind: Kind) -> Result<()> {
    let pid = std::process::id().to_string();
    let spawned = if kind == Kind::WindowsExe {
        Command::new(launch).spawn()
    } else {
        let start = if kind == Kind::MacBundle {
            "open \"$1\""
        } else {
            "exec \"$1\""
        };
        Command::new("/bin/sh")
            .arg("-c")
            .arg(format!(
                "while kill -0 \"$0\" 2>/dev/null; do sleep 0.2; done; {start}"
            ))
            .arg(&pid)
            .arg(launch)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
    };
    spawned
        .map(|_| ())
        .map_err(|e| Error::Update(trf("relance impossible : {}", &[&e])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_names_match_the_release_workflow() {
        let v = Version(0, 3, 1);
        assert_eq!(
            asset(v, Kind::MacBundle, "aarch64"),
            "Marge-0.3.1-macos-universal.dmg"
        );
        assert_eq!(
            asset(v, Kind::AppImage, "x86_64"),
            "Marge-0.3.1-linux-x86_64.AppImage"
        );
        assert_eq!(
            asset(v, Kind::LinuxBinary, "aarch64"),
            "Marge-0.3.1-aarch64-unknown-linux-gnu.tar.gz"
        );
        assert_eq!(
            asset(v, Kind::WindowsExe, "x86_64"),
            "Marge-0.3.1-windows-x86_64.zip"
        );
        assert_eq!(
            asset_url(v, "x.dmg"),
            format!("{REPOSITORY}/releases/download/v0.3.1/x.dmg")
        );
    }

    #[test]
    fn sha256_files_and_hashes() {
        let h = "a".repeat(64);
        assert_eq!(parse_sha256(&format!("{h}  Marge.dmg\n")), Some(h.clone()));
        assert_eq!(parse_sha256(&h.to_uppercase()), Some(h));
        assert_eq!(parse_sha256("pas une empreinte"), None);
        assert_eq!(parse_sha256(""), None);

        let dir = crate::system::fs::test_dir();
        let f = dir.path().join("abc");
        std::fs::write(&f, b"abc").unwrap();
        assert_eq!(
            sha256_of(&f).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn archives_are_searched_for_the_executable() {
        let dir = crate::system::fs::test_dir();
        let inner = dir.path().join("Marge-0.3.1-x86_64-unknown-linux-gnu");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(inner.join("README.md"), b"").unwrap();
        std::fs::write(inner.join("Marge"), b"").unwrap();
        assert_eq!(find(dir.path(), "Marge"), Some(inner.join("Marge")));
        assert_eq!(find(dir.path(), "Marge.exe"), None);
    }

    /// Puts a locally built disk image in place of a bundle in a temporary
    /// folder: `MARGE_TEST_DMG=dist/Marge-….dmg cargo test -- --ignored
    /// selfupdate::tests::real_mac_install`.
    #[test]
    #[ignore = "needs a .dmg built by make dmg (macOS)"]
    fn real_mac_install() {
        let dmg = PathBuf::from(std::env::var_os("MARGE_TEST_DMG").expect("MARGE_TEST_DMG"));
        let dir = crate::system::fs::test_dir();
        let target = dir.path().join("Marge.app");
        std::fs::create_dir_all(target.join("Contents/MacOS")).unwrap();
        std::fs::write(target.join("Contents/MacOS/vieux"), b"ancienne version").unwrap();
        let work = dir.path().join("work");
        std::fs::create_dir_all(&work).unwrap();
        let file = work.join("Marge.dmg");
        std::fs::copy(&dmg, &file).unwrap();
        let launch = install(&file, Kind::MacBundle, &target).expect("installed");
        assert_eq!(launch, target);
        assert!(target.join("Contents/MacOS/Marge").is_file());
        assert!(target.join("Contents/Info.plist").is_file());
        assert!(
            !target.join("Contents/MacOS/vieux").exists(),
            "old content gone"
        );
        assert!(!work.join("mnt/Marge.app").exists(), "image detached");
    }

    /// Downloads and checks the real Linux archive of the latest release:
    /// `cargo test -- --ignored selfupdate::tests::real_download`.
    #[test]
    #[ignore = "needs the network; downloads a release archive"]
    fn real_download() {
        let v = Version::parse("0.2.0").unwrap();
        let file = fetch(v, Kind::LinuxBinary, &mut |_| {}).expect("downloaded and verified");
        assert!(file.metadata().unwrap().len() > 1 << 20);
        let _ = std::fs::remove_dir_all(work_dir(v));
    }
}
