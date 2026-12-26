//! Gives the program for Windows its icon, its version and what it tells Windows about itself.

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    println!("cargo::rerun-if-changed=../../packaging/windows");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return Ok(());
    }
    winresource::WindowsResource::new()
        .set_icon("../../packaging/windows/cleancraft.ico")
        .set_manifest_file("../../packaging/windows/cleancraft.manifest")
        .set("ProductName", "CleanCraft")
        .set("FileDescription", "CleanCraft")
        .set("LegalCopyright", "The CleanCraft contributors. MIT OR Apache-2.0")
        .compile()
}

#[cfg(not(windows))]
fn main() {
    println!("cargo::rerun-if-changed=build.rs");
}
