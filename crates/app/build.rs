//! The icon, the version and what Windows should know about dive.exe.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return }
    println!("cargo::rerun-if-changed=dive.ico");
    println!("cargo::rerun-if-changed=dive.manifest");
    let mut about = winresource::WindowsResource::new();
    about.set("ProductName", "Dive").set("FileDescription", "Dive").set("OriginalFilename", "dive.exe").set("LegalCopyright", "© 2026 wxundup. All rights reserved.").set_icon("dive.ico").set_manifest_file("dive.manifest");
    about.compile_for("dive").expect("the resources of dive.exe");
}
