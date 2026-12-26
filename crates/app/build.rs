//! The icon, the version and what Windows should know about dive.exe.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return }
    // the installer carries the licenses. package.ps1 has all of them, any other build only our own notes
    println!("cargo::rerun-if-env-changed=DIVE_LICENSES");
    let from = std::env::var("DIVE_LICENSES").unwrap_or_else(|_| "../../LICENSES.txt".into());
    println!("cargo::rerun-if-changed={from}");
    std::fs::copy(&from, std::path::Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("LICENSES.txt")).expect("the licenses");
    println!("cargo::rerun-if-changed=dive.ico");
    println!("cargo::rerun-if-changed=dive.manifest");
    let mut about = winresource::WindowsResource::new();
    about.set("ProductName", "Dive").set("FileDescription", "Dive").set("OriginalFilename", "dive.exe").set("LegalCopyright", "© 2026 wxundup. All rights reserved.").set_icon("dive.ico").set_manifest_file("dive.manifest");
    about.compile_for("dive").expect("the resources of dive.exe");
}
