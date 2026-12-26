//! What macOS knows of documents that were opened lately, and which files are programs.
use objc2_core_foundation::CFString;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Opening one of these would run it, install something, mount a disk or go to a place somebody else has chosen.
const RUNS: [&str; 45] = ["app", "command", "tool", "sh", "zsh", "bash", "csh", "ksh", "fish", "py", "pyw", "rb", "pl", "php", "jar", "jnlp", "pkg", "mpkg", "dmg", "iso", "img", "sparseimage", "sparsebundle", "scpt", "scptd", "applescript", "workflow", "wflow", "action", "shortcut", "terminal", "term", "webloc", "inetloc", "fileloc", "url", "prefpane", "mobileconfig", "provisionprofile", "kext", "bundle", "plugin", "saver", "exe", "osax"];
/// Whether opening it would run something. A link can stand for another file.
pub fn runs(path: &Path) -> bool {
    let would = |p: &Path| match p.extension() {
        Some(e) => RUNS.contains(&&*e.to_string_lossy().trim_end().to_lowercase()),
        // without an ending macOS opens a text as a text, and a program in the Terminal
        None => p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0),
    };
    would(path) || path.canonicalize().is_ok_and(|p| would(&p))
}
/// The file or folder this names with its whole path, if it is there. One on another computer is left out here too.
pub fn at(name: &str) -> Option<&Path> {
    let path = Path::new(name);
    (path.is_absolute() && !far(path) && path.exists()).then_some(path)
}

/// Stands for the list that Spotlight keeps.
const LATELY: &str = "opened lately";
/// Where the documents are listed that were opened last.
pub fn recent() -> PathBuf { PathBuf::from(LATELY) }
/// What was opened lately, newest first: its name and where it lies. Or what lies in a folder.
pub fn links(folder: &Path) -> Vec<(String, PathBuf)> {
    let named = |p: PathBuf| Some((p.file_name()?.to_string_lossy().into_owned(), p));
    if folder == Path::new(LATELY) {
        let of_the_user = |p: &PathBuf| { let s = p.to_string_lossy(); !s.contains("/.") && !s.contains(".app/") && (!s.contains("/Library/") || s.contains("/Library/Mobile Documents/") || s.contains("/Library/CloudStorage/")) };
        return crate::os::everything::sorted("kMDItemLastUsedDate >= $time.today(-60) && kMDItemContentTypeTree != \"public.folder\" && kMDItemContentTypeTree != \"com.apple.application\"", None, &CFString::from_static_str("kMDItemLastUsedDate"), 600)
            .unwrap_or_default().into_iter().filter(of_the_user).take(200).filter_map(named).collect();
    }
    let mut all: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    all.sort_by_key(|a| std::cmp::Reverse(a.0));
    all.into_iter().filter_map(|a| named(a.1)).collect()
}
/// The file itself, when this is a link to it.
pub fn target(link: &Path) -> Option<PathBuf> { if link.is_symlink() { link.canonicalize().ok() } else { Some(link.into()) } }
/// Whether it lies on another computer. macOS is asked for the list of disks, because to ask such a disk itself can take very long.
pub fn far(path: &Path) -> bool {
    // SAFETY: macOS fills in as many as there is room for, and says how many that were.
    let disks: Vec<(PathBuf, bool)> = unsafe {
        let mut all: Vec<libc::statfs> = Vec::with_capacity(256);
        let n = libc::getfsstat(all.as_mut_ptr(), (all.capacity() * size_of::<libc::statfs>()) as i32, libc::MNT_NOWAIT);
        all.set_len(n.max(0) as usize);
        all.iter().map(|d| (PathBuf::from(std::ffi::CStr::from_ptr(d.f_mntonname.as_ptr()).to_string_lossy().into_owned()), d.f_flags & libc::MNT_LOCAL as u32 != 0)).collect()
    };
    disks.iter().filter(|d| path.starts_with(&d.0)).max_by_key(|d| d.0.components().count()).is_some_and(|d| !d.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::papers::find;

    #[test]
    fn a_program_is_known_also_behind_a_link() {
        let folder = std::env::temp_dir().join(format!("dive_papers_{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for f in ["Garden plan.txt", "README", "build", "Setup.command"] { std::fs::write(folder.join(f), "x").unwrap() }
        std::fs::set_permissions(folder.join("build"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink(folder.join("Setup.command"), folder.join("notes.txt")).unwrap();
        for (name, is) in [("Garden plan.txt", false), ("README", false), ("build", true), ("Setup.command", true), ("notes.txt", true)] { assert_eq!(runs(&folder.join(name)), is, "{name}") }
        for (name, is) in [("Dive.app", true), ("a.TXT", false), ("page.webloc", true), ("a.Dmg", true)] { assert_eq!(runs(Path::new(name)), is, "{name}") }
        assert_eq!(find("garden plan", &folder, |_| vec![]).unwrap(), folder.join("Garden plan.txt"));
        assert!(find("setup", &folder, |_| vec![]).unwrap_err().to_string().contains("would run it"));
        assert!(find("plan of the year", &folder, |_| vec![folder.join("nothing.txt"), folder.join("Garden plan.txt")]).unwrap_err().to_string().contains("no document called"));
        assert!(at(&folder.join("README").to_string_lossy()).is_some() && at("README").is_none() && at("/no/such").is_none());
        assert!(!far(Path::new("/Users")) && !far(&folder));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
