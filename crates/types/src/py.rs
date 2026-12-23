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
    if x != 0.0 && x.is_finite() && !(1e-4..1e16).contains(&x.abs()) {
        let e = format!("{x:e}");
        let (digits, power) = e.split_once('e').unwrap_or((&e, "0"));
        let (sign, power) = power.strip_prefix('-').map_or(('+', power), |p| ('-', p));
        return format!("{digits}e{sign}{power:0>2}");
    }
    if x.is_nan() { "nan".into() } else if x == x.trunc() && x.is_finite() { format!("{x:.1}") } else { format!("{x}") }
}
/// repr(s) of a string.
pub fn repr(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(q);
    for c in s.chars() {
        match (c, c as u32) {
            ('\\', _) => out.push_str("\\\\"),
            ('\n', _) => out.push_str("\\n"),
            ('\r', _) => out.push_str("\\r"),
            ('\t', _) => out.push_str("\\t"),
            _ if c == q => { out.push('\\'); out.push(c) }
            (' '..='~', _) => out.push(c),
            (_, n) if n < 0x20 || crate::re!(r"[\p{C}\p{Z}]").is_match(c.encode_utf8(&mut [0; 4])).unwrap_or(false) => out += &if n < 0x100 { format!("\\x{n:02x}") } else if n < 0x10000 { format!("\\u{n:04x}") } else { format!("\\U{n:08x}") },
            _ => out.push(c),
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
        assert_eq!((float(1e-5), float(1e16), float(1.5e-7), float(f64::INFINITY)), ("1e-05".into(), "1e+16".into(), "1.5e-07".into(), "inf".into()));
        assert_eq!(repr("a\u{3000}b\u{2009}é"), "'a\\u3000b\\u2009é'");
        assert_eq!((fixed0(0.5), fixed0(1.5)), ("0".into(), "2".into()));
    }
}
