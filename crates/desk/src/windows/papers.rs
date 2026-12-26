//! What Windows knows of documents that were opened lately, and which files are programs.
use crate::win;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Opening one of these would run it. Windows has a list of its own, without some of them.
const RUNS: [&str; 36] = ["application", "diagcab", "jnlp", "xll", "exe", "com", "bat", "cmd", "ps1", "psm1", "msi", "msix", "appx", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "scr", "reg", "lnk", "pif", "cpl", "jar", "py", "pyw", "msc", "url", "iso", "img", "vhd", "vhdx", "appref-ms", "settingcontent-ms"];
/// Whether opening it would run something. Windows ignores dots and spaces at the end of a name, and a link or a short name can stand for another file.
pub fn runs(path: &Path) -> bool {
    let would = |p: &Path| {
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        let name = name.trim_end_matches(['.', ' ']);
        name.contains(':') || Path::new(name).extension().is_none_or(|e| RUNS.contains(&&*e.to_string_lossy()) || win::is_dangerous(&e.to_string_lossy()))
    };
    would(path) || path.canonicalize().is_ok_and(|p| would(&p))
}
/// The file or folder this names with its whole path, if it is there. One on another computer is left out here too.
pub fn at(name: &str) -> Option<&Path> {
    let path = Path::new(name);
    (path.is_absolute() && !name.replace('/', r"\").starts_with(r"\\") && path.exists()).then_some(path)
}

/// The links Windows keeps to what was opened lately, newest first.
pub fn links(folder: &Path) -> Vec<(String, PathBuf)> {
    let mut all: Vec<(SystemTime, String, PathBuf)> = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|e| {
        let path = e.path();
        if !path.extension()?.eq_ignore_ascii_case("lnk") { return None }
        Some((e.metadata().ok()?.modified().ok()?, path.file_stem()?.to_string_lossy().into_owned(), path))
    }).collect();
    all.sort_by_key(|a| std::cmp::Reverse(a.0));
    all.into_iter().map(|a| (a.1, a.2)).collect()
}
/// The file such a link leads to.
pub fn target(link: &Path) -> Option<PathBuf> { win::link_target(link).map(PathBuf::from) }
/// Whether it lies on another computer.
pub fn far(path: &Path) -> bool { path.starts_with(r"\\") }
/// Where Windows keeps them.
pub fn recent() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Recent")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::papers::find;

    #[test]
    fn a_document_is_found_and_a_program_is_not_run() {
        let folder = std::env::temp_dir().join(format!("dive_papers_{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for f in ["garden plan.txt", "clean up.bat", "gone.txt"] {
            std::fs::write(folder.join(f), "x").unwrap();
            win::make_link(&folder.join(format!("{f}.lnk")), &folder.join(f)).unwrap();
        }
        std::fs::remove_file(folder.join("gone.txt")).unwrap();
        let far = folder.join("harbor map.pdf");
        std::fs::write(&far, "x").unwrap();
        let said = |name| find(name, &folder, |_| vec![folder.join("harbor map.exe"), far.clone()]);
        assert_eq!(said("harbor map").unwrap(), far);
        assert_eq!(said("Garden plan").unwrap().file_name().unwrap(), "garden plan.txt");
        assert!(format!("{:?}", said("clean up")).contains("would run it"));
        assert!(format!("{:?}", said("gone")).contains("no document called gone"));
        assert!(format!("{:?}", said("garden plam")).contains("garden plan.txt"));
        std::fs::remove_dir_all(&folder).unwrap();
    }
    #[test]
    fn a_program_is_known_however_its_name_is_written() {
        let folder = std::env::temp_dir().join(format!("dive_runs_{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let tool = folder.join("tool.exe");
        std::fs::write(&tool, "x").unwrap();
        let tool = tool.to_string_lossy().into_owned();
        for name in [&tool, &tool.to_uppercase(), &format!("{tool}."), &format!("{tool}. . "), &format!("{tool}::$DATA"), &format!(r"{tool}\."), &tool.replace('\\', "/")] {
            assert!(at(name).is_none_or(runs), "{name}");
        }
        assert!(at(&format!("{tool}.")).is_some(), "Windows finds the program under this name too");
        for kind in ["chm", "scf", "application", "bat ", "cmd..", "ws"] { assert!(runs(Path::new(&format!("a.{kind}"))), "{kind}") }
        for kind in ["txt", "md", "docx", "xlsx", "pptx", "pdf", "html", "csv", "json", "png", "jpg", "mp3", "mp4", "zip", "psd", "rs"] { assert!(!runs(Path::new(&format!("a.{kind}"))), "{kind}") }
        assert!(at("tool.exe").is_none() && at("//far/share/a.txt").is_none() && at(r"\\far\share\a.txt").is_none());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
