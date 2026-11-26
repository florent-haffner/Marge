//! Embeds the application icon and version information in the Windows
//! executable. Nothing to do on other targets.

fn main() {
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
