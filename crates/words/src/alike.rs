//! Names on the screen that sound like what was heard. A speech model that does not know a name writes the everyday words nearest to it: "put a note on turn"
//! with a boat called Tern in the list, "add test Larry" for Tess Lowry, "send that a happy birthday" for Dad. Side by side it is easy to see which was said.
use dive_types::re;

/// The sounds of a word, one letter for each, as an English reader would say it. Vowels are only told apart roughly, because rooms and accents change them most.
fn sounds(word: &str) -> Vec<char> {
    let w: Vec<char> = word.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
    let at = |i: usize| w.get(i).copied().unwrap_or(' ');
    let vowel = |c: char| "aeiouy".contains(c);
    let mut out: Vec<char> = vec![];
    let mut i = 0;
    while i < w.len() {
        let (c, n) = (w[i], at(i + 1));
        let (sound, used) = match (c, n) {
            ('t', 'c') if at(i + 2) == 'h' => ("C", 3),
            ('d', 'g') if at(i + 2) == 'e' => ("j", 2),
            ('p', 'h') => ("f", 2),
            ('c', 'k') => ("k", 2),
            ('s', 'h') => ("S", 2),
            ('c', 'h') => ("C", 2),
            // the voiced one of "that" is close to a d
            ('t', 'h') => (if i == 0 && vowel(at(2)) && w.len() < 6 { "D" } else { "T" }, 2),
            ('w', 'h') => ("w", 2),
            ('g', 'h') => (if i == 0 { "g" } else { "" }, 2),
            ('k', 'n') if i == 0 => ("n", 2),
            ('w', 'r') if i == 0 => ("r", 2),
            ('q', 'u') => ("kw", 2),
            ('x', _) => ("ks", 1),
            ('c', 'e' | 'i' | 'y') => ("s", 1),
            ('c', _) => ("k", 1),
            ('q', _) => ("k", 1),
            ('y', _) if i == 0 && vowel(n) => ("y", 1),
            // silent at the end: "time", "wales"
            ('e', _) if i > 1 && (i + 1 == w.len() || n == 's' && i + 2 == w.len()) && w[..i].iter().any(|c| vowel(*c)) => ("", 1),
            ('e' | 'i' | 'y', _) => ("i", 1),
            ('o' | 'u', _) => ("o", 1),
            _ => ("", 0),
        };
        if used == 0 { if out.last() != Some(&c) { out.push(c) } } else {
            for s in sound.chars() { if out.last() != Some(&s) { out.push(s) } }
        }
        i += used.max(1);
    }
    // vowels in a row are one sound, that of the first
    let mut last = false;
    out.retain(|c| { let v = "aio".contains(*c); std::mem::replace(&mut last, v) & v ^ true });
    out
}

/// What it costs to take one sound for the other, 0 to 1.
fn mixed(a: char, b: char) -> f64 {
    if a == b { return 0.0 }
    let both = |all: &str| all.contains(a) && all.contains(b);
    if both("aio") || both("pb") || both("td") || both("kg") || both("sz") || both("fv") || both("mn") || both("CjS") || both("dD") || both("TD") { 0.3 }
    else if both("tdTD") || both("fTv") || both("sST") || both("lr") || both("wo") || both("yi") { 0.5 } else { 1.0 }
}
/// What it costs to miss one, or to hear one too many.
fn lost(c: char) -> f64 { match c { 'h' | 'r' => 0.5, 'a' | 'i' | 'o' | 't' | 'd' | 's' | 'z' => 0.6, _ => 1.0 } }

/// 1 for the same sounds, 0 for nothing in common.
pub fn alike(a: &str, b: &str) -> f64 { near(&sounds(a), &sounds(b)) }
fn near(a: &[char], b: &[char]) -> f64 {
    if a.is_empty() || b.is_empty() { return 0.0 }
    let mut row: Vec<f64> = std::iter::once(0.0).chain(b.iter().scan(0.0, |all, c| { *all += lost(*c); Some(*all) })).collect();
    for x in a {
        let mut before = row[0];
        row[0] += lost(*x);
        for (j, y) in b.iter().enumerate() {
            let new = (before + mixed(*x, *y)).min(row[j] + lost(*y)).min(row[j + 1] + lost(*x));
            before = std::mem::replace(&mut row[j + 1], new);
        }
    }
    (1.0 - row[b.len()] / a.len().max(b.len()) as f64).max(0.0)
}

const MOST: usize = 5;
/// little words a name is often taken for: Dad, Dan, Ken, Will, Mae
/// words so common that they were most likely said, however much a word in the middle of some label sounds like them: "left" and "Wren Lift out + wash"
const COMMON: &str = "about add after again all also always another any around ask away back bad been before begin best better big book both bring came change check close cold come copy cut day days did done down each early else end enough even ever every fast few find fine first five fix four full gave get gets getting give go goes going gone good got great half hard hear heard help high hold home hour hours keep kept kind know last late later leave left let light like line list little live long look looks lot low made make many mark mast maybe mean mine more morning most move much name need never new next nice night nine note now off old once one only open other our over own paid part pay people picking place play point pull push put ready real rest right room run said same save say second see seem send sent set seven short should show side since sit six size slow small some soon standing start stay still stop such sure take taken taking tell ten thing things think three time times told tonight took top touch try turn two under until use used very wait walk wall want wants was watch water way week weeks well went where which while white who whole why wide will won work works write wrong year years yet";
pub fn common(word: &str) -> bool { COMMON.split(' ').any(|c| word.eq_ignore_ascii_case(c)) }
const STANDS: [&str; 14] = ["that", "than", "then", "them", "this", "there", "when", "what", "will", "can", "may", "her", "him", "mean"];

/// (what was heard, the name there that sounds like it), the surest first. heard: every way the sentence was heard. What the screen has as it was heard is left out. there: each name,
/// and whether it is only the label of a button, which are everyday words that sound like many others.
pub fn names<'a>(heard: &[&str], there: impl Iterator<Item = (&'a str, bool)>) -> Vec<(String, String)> {
    let bare = |w: &str| { let w = w.trim_matches(|c: char| !c.is_alphanumeric()); w.strip_suffix("'s").or(w.strip_suffix("’s")).unwrap_or(w).to_string() };
    let split = |t: &str| t.split(|c: char| c.is_whitespace() || "_(),/|·".contains(c)).map(bare).filter(|w| !w.is_empty()).collect::<Vec<_>>();
    // names are short and written with a capital. A whole sentence on the screen is none
    let mut all: Vec<Vec<String>> = vec![];
    let mut labels = vec![];
    // the ones that are all of a label or of a cell
    let mut alone: std::collections::HashSet<String> = Default::default();
    // and the words a label or a cell begins with
    let mut first: std::collections::HashSet<String> = Default::default();
    for (name, label) in there {
        alone.extend(name.split('|').map(|c| split(c).join(" ").to_lowercase()));
        first.extend(name.split('|').filter_map(|c| split(c).first().map(|w| w.to_lowercase())));
        let mut w = split(name);
        if w.len() > 1 && w[0].eq_ignore_ascii_case("the") { w.remove(0); }
        if w.is_empty() || w.len() > 12 { continue }
        let own: Vec<String> = w.iter().filter(|w| w.starts_with(char::is_uppercase) && w.chars().count() > 2 && !w.chars().all(char::is_uppercase)).cloned().collect();
        let pairs = w.windows(2).filter(|p| p.iter().all(|w| w.starts_with(char::is_uppercase) && w.chars().any(char::is_lowercase)));
        for n in own.into_iter().map(|w| vec![w]).chain(pairs.map(<[_]>::to_vec)).chain((w.len() == 1 && w[0].len() > 3).then(|| w.clone())) {
            if !all.iter().any(|a| a.join(" ").eq_ignore_ascii_case(&n.join(" "))) {
                all.push(n);
                labels.push(label);
            }
        }
    }
    let shown: std::collections::HashSet<String> = all.iter().flatten().map(|w| w.to_lowercase()).collect();
    let said: Vec<Vec<String>> = heard.iter().map(|h| split(h)).collect();
    // "for Quillstone, express, for Friday": what they set apart is no "Quillstone Press"
    let apart: Vec<(String, String)> = heard.first().map(|h| { let w: Vec<&str> = h.split_whitespace().collect(); w.windows(2).filter(|p| p[0].ends_with([',', '.', ';', ':', '?', '!'])).map(|p| (bare(p[0]).to_lowercase(), bare(p[1]).to_lowercase())).collect() }).unwrap_or_default();
    let mut out: Vec<(f64, String, String)> = vec![];
    for (name, label) in all.iter().zip(labels).take(400) {
        let whole = name.join(" ");
        if said.iter().any(|s| s.windows(name.len()).any(|w| w.join(" ").eq_ignore_ascii_case(&whole))) { continue }
        let sound = sounds(&name.concat());
        // "lunch with Sammy, the designer Sam": the one who is there under that very name
        if name.len() == 1 && said.iter().flatten().any(|w| w.len() > 2 && shown.contains(&w.to_lowercase()) && !w.eq_ignore_ascii_case(&whole) && near(&sounds(w), &sound) >= 0.65) { continue }
        let mut best: Option<(f64, String)> = None;
        for s in &said {
            for n in 1..=name.len() + 1 {
                for w in s.windows(n) {
                    let words = w.join(" ");
                    if words.len() < 3 || words.starts_with(|c: char| c.is_ascii_digit()) { continue }
                    if w.windows(2).any(|p| apart.iter().any(|a| a.0.eq_ignore_ascii_case(&p[0]) && a.1.eq_ignore_ascii_case(&p[1]))) { continue }
                    // they said a word that is there, or one so common that only the very same sound counts
                    if w.iter().all(|w| shown.contains(&w.to_lowercase())) || n > name.len() && words.len() > whole.len() + 4 { continue }
                    let little = w.iter().any(|w| re!(r"(?i)^(?:the|a|an|and|or|of|to|too|in|on|at|it|is|was|i|i'm|you|your|my|me|we|they|he|she|this|that|these|those|for|from|with|have|has|had|be|been|are|can|could|will|would|do|does|not|no|yes|so|up|down|out|off|if|as|by|but|just|now|then|there|here|what|when|who|how|all|some|any|please|hey|okay|ok|oh|um|uh)$").is_match(w).unwrap_or(false));
                    let common = w.iter().all(|w| COMMON.split(' ').any(|c| w.eq_ignore_ascii_case(c))) && !alone.contains(&whole.to_lowercase());
                    if common && !first.contains(&whole.to_lowercase()) { continue }
                    let like = near(&sounds(&w.concat()), &sound);
                    if common && like < 0.9 { continue }
                    let enough = if label && name.len() == 1 { 0.92 } else if n > name.len() { 0.86 } else if little && !w.iter().all(|w| STANDS.contains(&w.to_lowercase().as_str())) { 0.93 } else if little || sound.len() < 6 { 0.8 } else { 0.74 };
                    if like >= enough && best.as_ref().is_none_or(|b| like > b.0) { best = Some((like, words)) }
                }
            }
        }
        if let Some((like, words)) = best { out.push((like, words, whole)) }
    }
    // "Tess Lowry" says more than "Tess"
    let worth = |o: &(f64, String, String)| o.0 + if o.2.contains(' ') { 0.1 } else { 0.0 };
    out.sort_by(|a, b| worth(b).total_cmp(&worth(a)));
    let mut kept: Vec<(String, String)> = vec![];
    for (_, words, name) in out {
        if kept.len() < MOST && !kept.iter().any(|k| k.1.contains(&name)) { kept.push((words, name)) }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_name_is_found_by_its_sound() {
        let there = ["Tern", "Puffin", "Kittiwake", "Second Wind", "Dad", "Tess Lowry", "Marco Silva", "Rooms", "Send", "Supplier call 14:00", "Save changes"];
        let find = |said: &str| names(&[said], there.iter().map(|n| (*n, *n == "Send")));
        assert_eq!(find("put a note on turn"), [("turn".to_string(), "Tern".to_string())]);
        assert_eq!(find("send that a happy birthday"), [("that".to_string(), "Dad".to_string())]);
        assert_eq!(find("add test Larry to it")[0], ("test Larry".to_string(), "Tess Lowry".to_string()));
        assert_eq!(find("the muffin is back in")[0].1, "Puffin");
    }
    #[test]
    fn a_word_inside_a_label_is_no_name_for_an_everyday_word() {
        let there = ["Wren Lift out + wash", "Kestrel II Lift out", "Second Wind | Mast up", "Tern Mast down"];
        let quill = |said: &str| names(&[said, "order cards for Quillstone Express for Friday"], [("Quillstone Press", false)].into_iter());
        assert!(quill("order cards for Quillstone, express, for Friday").is_empty() && !quill("order cards for Quillstone Express").is_empty());
        assert_eq!(names(&["put a note on turn"], there.iter().map(|n| (*n, false))), [("turn".to_string(), "Tern".to_string())]);
        let there = &there[..3];
        assert!(names(&["put lunch with Sammy in, the designer Sam"], ["Samira Haddad", "Sam Ortiz"].iter().map(|n| (*n, false))).iter().all(|n| n.1 != "Samira"));
        assert!(names(&["put a note on turn. The owner wants the mast left standing"], there.iter().map(|n| (*n, false))).is_empty());
    }
    #[test]
    fn what_was_heard_right_needs_no_other_name() {
        let there = ["Tern", "Puffin", "Dad", "Marco Silva", "Rooms", "Send", "Settings", "Save changes", "Friday"];
        for said in ["put a note on Tern", "send Dad a happy birthday", "open the settings", "move it to Friday and save it", "star the one from Marco"] {
            assert!(names(&[said], there.iter().map(|n| (*n, false))).is_empty(), "{said}: {:?}", names(&[said], there.iter().map(|n| (*n, false))));
        }
    }
}
