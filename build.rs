fn main() {
    println!("cargo:rerun-if-changed=assets");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // The manifest matters: without its Windows 8+ and per-monitor DPI entries,
    // Windows refuses a transparent child window and scales the text blurrily.
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set_manifest_file("assets/app.manifest")
        .set("ProductName", "Speed Monitor Pro Max")
        .set("FileDescription", "Speed Monitor Pro Max")
        .compile()
        .expect("could not compile the Windows resources");
}
