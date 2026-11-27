//! Says how this build was made, and embeds the application icon and
//! version information in the Windows executable.

/// `release` when built by the release workflow (`RELIEF_RELEASE=1`), `dev`
/// otherwise, with the commit it was built from: a local build is never
/// offered an update it would only downgrade or duplicate.
fn channel() {
    println!("cargo:rerun-if-env-changed=RELIEF_RELEASE");
    let release = std::env::var("RELIEF_RELEASE").is_ok_and(|v| !v.is_empty() && v != "0");
    println!(
        "cargo:rustc-env=RELIEF_CHANNEL={}",
        if release { "release" } else { "dev" }
    );
    // Rebuilt when the checked-out commit changes.
    println!("cargo:rerun-if-changed=.git/HEAD");
    if let Ok(head) = std::fs::read_to_string(".git/HEAD")
        && let Some(r) = head.trim().strip_prefix("ref: ")
    {
        println!("cargo:rerun-if-changed=.git/{r}");
    }
    let commit = std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    println!("cargo:rustc-env=RELIEF_COMMIT={commit}");
}

fn main() {
    channel();
    println!("cargo:rerun-if-changed=packaging/windows/Relief.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("packaging/windows/Relief.ico")
        .set("ProductName", "Relief")
        .set("FileDescription", "Relief");
    if let Err(e) = res.compile() {
        // Cross-checking from macOS or Linux has no resource compiler: the
        // executable then simply has no icon. On Windows it is a real error.
        if cfg!(windows) {
            panic!("Windows resources: {e}");
        }
        println!("cargo:warning=Windows icon not embedded: {e}");
    }
}
