//! Puts the icon and version details into the Windows program file.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/icon.ico").set("FileDescription", "Spark Media Flyout").set("ProductName", "Spark Media Flyout");
        if let Err(e) = r.compile() {
            // The program works without them.
            println!("cargo:warning=no icon or version details in the program file: {e}");
        }
    }
}
