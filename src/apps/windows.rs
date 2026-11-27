//! Windows: programs registered for "Add or remove programs".

use crate::i18n::tr;
use std::path::PathBuf;

use super::{App, Removal, Source};

pub(super) fn platform_discover() -> Vec<App> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY};

    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    let mut out = Vec::new();
    let hives = [
        (RegKey::predef(HKEY_CURRENT_USER), KEY_READ),
        (RegKey::predef(HKEY_LOCAL_MACHINE), KEY_READ),
        (
            RegKey::predef(HKEY_LOCAL_MACHINE),
            KEY_READ | KEY_WOW64_32KEY,
        ),
    ];
    for (hive, flags) in hives {
        let Ok(root) = hive.open_subkey_with_flags(UNINSTALL, flags) else {
            continue;
        };
        for key in root.enum_keys().flatten() {
            let Ok(k) = root.open_subkey_with_flags(&key, flags) else {
                continue;
            };
            let s = |n: &str| k.get_value::<String, _>(n).unwrap_or_default();
            let n = |n: &str| k.get_value::<u32, _>(n).unwrap_or(0);
            // Updates, components and entries without an uninstaller are not apps.
            if n("SystemComponent") == 1 || !s("ParentKeyName").is_empty() {
                continue;
            }
            let name = s("DisplayName");
            let uninstall = if !s("QuietUninstallString").is_empty() {
                s("QuietUninstallString")
            } else {
                s("UninstallString")
            };
            if name.is_empty() || uninstall.is_empty() {
                continue;
            }
            let location = Some(s("InstallLocation"))
                .filter(|l| !l.is_empty())
                .map(PathBuf::from);
            out.push(App {
                name,
                id: key,
                version: s("DisplayVersion"),
                publisher: s("Publisher"),
                aliases: Vec::new(),
                source: Source::Windows,
                location,
                size: u64::from(n("EstimatedSize")) * 1024,
                removal: Removal::Command {
                    program: "cmd".into(),
                    args: vec!["/C".into(), uninstall.clone()],
                    display: uninstall,
                },
            });
        }
    }
    out
}
