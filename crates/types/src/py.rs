//! Python's ways of writing numbers and text, where a model or a test depends on them.

/// round(x): to the nearest whole number, halves to the even one.
pub fn round(x: f64) -> i64 {
    x.round_ties_even() as i64
}
/// f"{x:.0f}"
pub fn fixed0(x: f64) -> String {
    format!("{x:.0}")
}
/// str(x) of a float: 3.0, 0.5, 1e+16
pub fn float(x: f64) -> String {
    if x == x.trunc() && x.abs() < 1e16 { format!("{x:.1}") } else { format!("{x}") }
}
/// repr(s) of a string.
pub fn repr(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(q);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == q => { out.push('\\'); out.push(c) }
            c if (c as u32) < 0x20 || (0x7f..0xa1).contains(&(c as u32)) || c as u32 == 0xad => out.push_str(&format!("\\x{:02x}", c as u32)),
            '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e000}'..='\u{f8ff}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push(q);
    out
}
/// s[:n] by characters.
pub fn head(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}
/// s[-n:] by characters.
pub fn tail(s: &str, n: usize) -> &str {
    let len = s.chars().count();
    if len <= n { s } else { s.char_indices().nth(len - n).map_or("", |(i, _)| &s[i..]) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn as_python() {
        assert_eq!((round(0.5), round(1.5), round(2.5), round(-0.5)), (0, 2, 2, 0));
        assert_eq!(repr("it's"), "\"it's\"");
        assert_eq!(repr("a'b\"c\n"), "'a\\'b\"c\\n'");
        assert_eq!((head("äbc", 2), tail("äbc", 2)), ("äb", "bc"));
        assert_eq!((float(3.0), float(0.25)), ("3.0".into(), "0.25".into()));
        assert_eq!((fixed0(0.5), fixed0(1.5)), ("0".into(), "2".into()));
    }
}
