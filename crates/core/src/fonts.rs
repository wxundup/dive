//! Fonts that somebody names and that are not installed. One may lie in the folder of an app or a project, most others are free at Google Fonts, and for
//! a good deal of those that cost money there is a free one that looks much the same. Nothing is installed: Dive keeps the file and writes with it.
use std::path::{Path, PathBuf};
use std::time::Duration;

use dive_desk::everything;
use dive_glass::notes::{add_font, has_font};
use dive_types::re;
use parking_lot::Mutex;

/// How a font came to be there.
#[derive(Clone, Debug, PartialEq)]
pub enum Came {
    There,
    /// this free one stands in for it
    Like(String),
    No,
}
/// Fonts that are sold, and what is closest among the free ones.
const LIKE: [(&str, &str); 38] = [
    ("futura", "Jost"), ("futurapt", "Jost"), ("helvetica", "Arimo"), ("helveticaneue", "Inter"), ("arial", "Arimo"), ("avenir", "Nunito Sans"), ("avenirnext", "Nunito Sans"), ("proximanova", "Montserrat"),
    ("gotham", "Montserrat"), ("gillsans", "Cabin"), ("circular", "DM Sans"), ("sfpro", "Inter"), ("sfprodisplay", "Inter"), ("sanfrancisco", "Inter"), ("garamond", "EB Garamond"), ("baskerville", "Libre Baskerville"),
    ("caslon", "Libre Caslon Text"), ("bodoni", "Bodoni Moda"), ("didot", "GFS Didot"), ("franklingothic", "Libre Franklin"), ("din", "Barlow"), ("timesnewroman", "Tinos"), ("times", "Tinos"), ("couriernew", "Cousine"),
    ("courier", "Courier Prime"), ("calibri", "Carlito"), ("cambria", "Caladea"), ("bebas", "Bebas Neue"), ("impact", "Anton"), ("rockwell", "Rokkitt"), ("comicsans", "Comic Neue"), ("comicsansms", "Comic Neue"),
    ("komikaaxis", "Bangers"), ("theboldfont", "Anton"), ("coolvetica", "Poppins"), ("centurygothic", "Questrial"), ("georgia", "Gelasio"), ("akzidenzgrotesk", "Inter"),
];
const WEIGHTS: [(&str, u32); 10] = [("thin", 100), ("extralight", 200), ("light", 300), ("regular", 400), ("medium", 500), ("semibold", 600), ("bold", 700), ("extrabold", 800), ("black", 900), ("heavy", 900)];

fn plain(name: &str) -> String { name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }
/// "Montserrat Extra Bold" is Montserrat with a weight of 800.
fn parts(name: &str) -> (String, Option<u32>) {
    let words: Vec<&str> = name.split([' ', '-', '_']).filter(|w| !w.is_empty()).collect();
    for n in [2, 1] {
        if words.len() <= n { continue }
        let end = plain(&words[words.len() - n..].concat());
        if let Some(w) = WEIGHTS.iter().find(|w| w.0 == end) { return (words[..words.len() - n].join(" "), Some(w.1)) }
    }
    (words.join(" "), None)
}
/// Whether a file of that name holds the plain letters of this font, or of this weight.
fn holds(file: &str, family: &str, weight: Option<u32>) -> bool {
    let (file, family) = (plain(file), plain(family));
    let Some(rest) = file.strip_prefix(&family) else { return false };
    match WEIGHTS.iter().find(|w| w.0 == rest) {
        Some(w) => w.1 == weight.unwrap_or(400) || weight.is_none() && w.1 == 500,
        None => weight.is_none() && ["", "roman", "book", "variable", "vf", "variablefontwght", "400"].contains(&rest),
    }
}
/// A file of it anywhere on this PC, such as in the folder of a program that brings its own.
fn on_disk(family: &str, weight: Option<u32>) -> Option<PathBuf> {
    let first = family.split(' ').next().filter(|w| plain(w).len() > 1)?;
    let all = everything::search(&format!("ext:ttf;otf;woff;woff2 \"{}\"", first.replace('"', "")), false, 400)?;
    all.into_iter().filter(|f| !f.folder).map(|f| f.path).find(|p| p.file_stem().is_some_and(|n| holds(&n.to_string_lossy(), family, weight)))
}
fn get(address: &str, most: u64) -> Option<Vec<u8>> {
    let safe = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let agent: ureq::Agent = ureq::Agent::config_builder().tls_config(safe).timeout_global(Some(Duration::from_secs(4))).build().into();
    // to a browser this old it gives plain font files
    agent.get(address).header("user-agent", "Mozilla/4.0").call().ok()?.body_mut().with_config().limit(most).read_to_vec().ok()
}
/// From Google Fonts, where a name counts with its capitals.
fn from_google(family: &str, weight: Option<u32>) -> Option<Vec<u8>> {
    if !re!(r"^[\p{L}\d &'+-]{2,40}$").is_match(family).unwrap_or(false) { return None }
    let capitals = |all: bool| family.split(' ').map(|w| { let mut c = w.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + &if all { c.as_str().to_lowercase() } else { c.as_str().to_string() }) }).collect::<Vec<_>>().join("+");
    let mut names = vec![capitals(false), capitals(true), family.to_uppercase().replace(' ', "+")];
    names.dedup();
    let css = names.iter().find_map(|n| get(&format!("https://fonts.googleapis.com/css2?family={}{}", n.replace(['&', '\''], ""), weight.map_or(String::new(), |w| format!(":wght@{w}"))), 100_000))?;
    let css = String::from_utf8_lossy(&css).into_owned();
    let file = css.split("url(").nth(1)?.split(')').next()?.trim_matches(['"', '\'']).to_string();
    if !file.starts_with("https://fonts.gstatic.com/") { return None }
    get(&file, 30 << 20)
}
/// Gets one, unless it is there. Files from the net are kept in `folder`.
fn one(name: &str, folder: &Path) -> Came {
    if has_font(name) { return Came::There }
    let (family, weight) = parts(name);
    let kept = |n: &str| folder.join(format!("{}.ttf", plain(n)));
    let from_net = |ask: &str, weight: Option<u32>, add: &str| {
        let path = kept(&format!("{ask}{}", weight.map_or(String::new(), |w| w.to_string())));
        if let Ok(b) = std::fs::read(&path) && add_font(add, b) { return true }
        let Some(b) = from_google(ask, weight) else { return false };
        let _ = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&path, &b));
        add_font(add, b)
    };
    if on_disk(&family, weight).and_then(|p| std::fs::read(p).ok()).is_some_and(|b| add_font(name, b)) || from_net(&family, weight, name) { return Came::There }
    match LIKE.iter().find(|l| l.0 == plain(&family)) {
        Some(l) if from_net(l.1, weight, name) || from_net(l.1, None, name) => Came::Like(l.1.into()),
        _ => Came::No,
    }
}
/// Gets all of these at the same time. Takes a second or so at most when the net is there, and nothing when they are.
pub fn there(names: &[&str], folder: &Path) -> Vec<Came> {
    /// what was found out before, because a stand-in counts as there from then on
    static KNOWN: Mutex<Vec<(String, Came)>> = Mutex::new(vec![]);
    let known = |n: &str| KNOWN.lock().iter().find(|k| k.0 == plain(n)).map(|k| k.1.clone());
    std::thread::scope(|s| {
        let all: Vec<_> = names.iter().map(|n| s.spawn(move || known(n).unwrap_or_else(|| {
            let came = one(n, folder);
            if matches!(came, Came::Like(_)) { KNOWN.lock().push((plain(n), came.clone())) }
            came
        }))).collect();
        all.into_iter().map(|t| t.join().unwrap_or(Came::No)).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_files() {
        assert_eq!(parts("Montserrat Extra Bold"), ("Montserrat".into(), Some(800)));
        assert_eq!(parts("Open Sans"), ("Open Sans".into(), None));
        assert_eq!(parts("Black"), ("Black".into(), None));
        for (file, weight, fits) in [("Ubuntu-Regular", None, true), ("Ubuntu", None, true), ("UbuntuMono-Regular", None, false), ("Ubuntu-BoldItalic", None, false), ("Ubuntu-Bold", None, false), ("Ubuntu-Bold", Some(700), true), ("ubuntu-medium", None, true)] {
            assert_eq!(holds(file, "Ubuntu", weight), fits, "{file}");
        }
    }
    /// Needs the net.
    #[test]
    #[ignore]
    fn real_ones() {
        let folder = std::env::temp_dir().join(format!("dive-fonts-{}", std::process::id()));
        let names = ["Ubuntu", "futura", "montserrat black", "Poppins", "lobster", "Consolas", "Wobbly Bobbly"];
        let t = std::time::Instant::now();
        let came = there(&names, &folder);
        println!("{:?} {came:?}", t.elapsed());
        assert_eq!(came[0], Came::There);
        assert!(matches!(came[1], Came::There | Came::Like(_)));
        assert_eq!(came[2..], [Came::There, Came::There, Came::There, Came::There, Came::No]);
        assert_eq!(there(&names, &folder), came, "the same the second time");
        let _ = std::fs::remove_dir_all(folder);
    }
}
