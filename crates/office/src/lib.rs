//! Office files without Office: reads what is in them, makes spreadsheets whose formulas are worked out and Word documents, and changes those they have. Nothing here starts another program.
mod change;
mod document;
mod read;
mod sheet;

pub use change::{change_document, change_sheet};
pub use document::document;
pub use read::{read, reads};
pub use sheet::sheet;

/// "AB" for the 28th column. Counted from 0.
pub(crate) fn column(mut n: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 { return out }
        n = n / 26 - 1;
    }
}
/// "B12" as row and column, counted from 0.
pub(crate) fn cell(s: &str) -> Option<(u32, u16)> {
    let s = s.trim().replace('$', "");
    let at = s.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = s.split_at(at);
    if letters.is_empty() || letters.len() > 3 || !letters.chars().all(|c| c.is_ascii_alphabetic()) { return None }
    let col = letters.chars().fold(0u32, |n, c| n * 26 + u32::from(c.to_ascii_uppercase() as u8 - b'A') + 1) - 1;
    Some((digits.parse::<u32>().ok()?.checked_sub(1)?, u16::try_from(col).ok()?))
}
pub(crate) fn escaped(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"), '<' => out.push_str("&lt;"), '>' => out.push_str("&gt;"), '"' => out.push_str("&quot;"),
            c if (c as u32) < 32 && !matches!(c, '\t' | '\n') => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_of_cells() {
        assert_eq!((super::column(0), super::column(25), super::column(26), super::column(27), super::column(701), super::column(702)), ("A".into(), "Z".into(), "AA".into(), "AB".into(), "ZZ".into(), "AAA".into()));
        assert_eq!((super::cell("B12"), super::cell("$AB$1"), super::cell("12"), super::cell("A0")), (Some((11, 1)), Some((0, 27)), None, None));
    }
}
