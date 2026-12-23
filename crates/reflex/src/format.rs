//! Numbers as text and text as numbers, the way Python does it: str(x), f"{x:>8.2f}", int("12"), round(x, 1).
use num_bigint::{BigInt, Sign};

use crate::ops::{self, Num, chars, num, type_name, whole};
use crate::value::{Kind, Result, Value, raise, wrong};

/// The digits of a number and where its point goes: 0.00123 is ("123", -2). `n`: how many digits, or as many as it takes
fn digits(x: f64, n: Option<usize>) -> (String, i32) {
    let s = match n {
        Some(n) => format!("{:.*e}", n.max(1) - 1, x.abs()),
        None => format!("{:e}", x.abs()),
    };
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    (m.replace('.', ""), e.parse::<i32>().unwrap_or(0) + 1)
}
fn plain(d: &str, point: i32) -> String {
    if point <= 0 {
        format!("0.{}{d}", "0".repeat(-point as usize))
    } else if d.len() as i32 <= point {
        format!("{d}{}", "0".repeat(point as usize - d.len()))
    } else {
        format!("{}.{}", &d[..point as usize], &d[point as usize..])
    }
}
fn power(d: &str, point: i32) -> String {
    let e = point - 1;
    format!("{}{}{}e{}{:02}", &d[..1], if d.len() > 1 { "." } else { "" }, &d[1..], if e < 0 { '-' } else { '+' }, e.abs())
}
fn odd(x: f64) -> Option<&'static str> {
    if x.is_nan() { Some("nan") } else if x.is_infinite() { Some("inf") } else { None }
}
/// str(x)
pub fn float(x: f64) -> String {
    let sign = if x.is_sign_negative() && !x.is_nan() { "-" } else { "" };
    if let Some(s) = odd(x) {
        return format!("{sign}{s}");
    }
    if x == 0.0 {
        return format!("{sign}0.0");
    }
    let (d, point) = digits(x, None);
    // when two are as short and as near, Python takes the even one
    let near = digits(x, Some(d.len()));
    let (d, point) = if format!("0.{}e{}", near.0, near.1).parse() == Ok(x.abs()) { near } else { (d, point) };
    let s = if (-3..=16).contains(&point) { plain(&d, point) } else { power(&d, point) };
    if s.contains(['.', 'e']) { format!("{sign}{s}") } else { format!("{sign}{s}.0") }
}

#[derive(Default)]
struct Spec {
    fill: Option<char>,
    align: Option<char>,
    sign: Option<char>,
    no_minus_zero: bool,
    alt: bool,
    zero: bool,
    width: usize,
    comma: Option<char>,
    precision: Option<usize>,
    kind: Option<char>,
}
fn spec(text: &str, of: &str) -> Result<Spec> {
    let bad = || raise(Kind::ValueError, format!("Invalid format specifier '{text}' for object of type '{of}'"));
    let c: Vec<char> = text.chars().collect();
    let (mut s, mut i) = (Spec::default(), 0);
    let is_align = |c: Option<&char>| matches!(c, Some('<' | '>' | '=' | '^'));
    if is_align(c.get(1)) {
        (s.fill, s.align, i) = (Some(c[0]), Some(c[1]), 2);
    } else if is_align(c.first()) {
        (s.align, i) = (Some(c[0]), 1);
    }
    if let Some(x @ ('+' | '-' | ' ')) = c.get(i) {
        s.sign = Some(*x);
        i += 1;
    }
    if c.get(i) == Some(&'z') {
        s.no_minus_zero = true;
        i += 1;
    }
    if c.get(i) == Some(&'#') {
        s.alt = true;
        i += 1;
    }
    if s.fill.is_none() && c.get(i) == Some(&'0') {
        s.zero = true;
        s.fill = Some('0');
        s.align = s.align.or(if of == "str" { None } else { Some('=') });
        i += 1;
    }
    let number = |i: &mut usize| -> Option<usize> {
        let from = *i;
        while c.get(*i).is_some_and(char::is_ascii_digit) {
            *i += 1;
        }
        (*i > from).then(|| c[from..*i].iter().collect::<String>().parse().unwrap_or(usize::MAX))
    };
    s.width = number(&mut i).unwrap_or(0);
    if let Some(x @ (',' | '_')) = c.get(i) {
        s.comma = Some(*x);
        i += 1;
        if let Some(y @ (',' | '_')) = c.get(i) {
            return raise(Kind::ValueError, if x == y { format!("Cannot specify '{x}' with '{x}'.") } else { "Cannot specify both ',' and '_'.".into() });
        }
    }
    if c.get(i) == Some(&'.') {
        i += 1;
        s.precision = number(&mut i);
        if s.precision.is_none() {
            return raise(Kind::ValueError, "Format specifier missing precision");
        }
    }
    if c.len() > i + 1 {
        return bad();
    }
    s.kind = c.get(i).copied();
    if s.width > 100_000 || s.precision.is_some_and(|p| p > 100_000) {
        return raise(Kind::ValueError, "Too many decimal digits in format string");
    }
    if let (Some(x), Some(k)) = (s.comma, s.kind)
        && !(matches!(k, 'd' | 'e' | 'f' | 'g' | 'E' | 'F' | 'G' | '%') || x == '_' && matches!(k, 'b' | 'o' | 'x' | 'X')) {
            return raise(Kind::ValueError, format!("Cannot specify '{x}' with '{k}'."));
        }
    Ok(s)
}
/// Fills up to the width. For numbers `head` is the sign and 0x, and the filling can go behind it.
fn pad(s: &Spec, head: &str, body: &str, or: char) -> String {
    let (fill, have) = (s.fill.unwrap_or(' '), chars(head) + chars(body));
    let left = s.width.saturating_sub(have);
    let f = |n: usize| fill.to_string().repeat(n);
    match s.align.unwrap_or(or) {
        '<' => format!("{head}{body}{}", f(left)),
        '^' => format!("{}{head}{body}{}", f(left / 2), f(left - left / 2)),
        '=' => format!("{head}{}{body}", f(left)),
        _ => format!("{}{head}{body}", f(left)),
    }
}
/// 1234567 as 1,234,567. When zeros fill it up, they get their commas too
fn grouped(s: &Spec, whole: &str, head: usize, tail: usize, by: usize) -> String {
    let Some(sep) = s.comma else { return whole.into() };
    let mut d: Vec<char> = whole.chars().rev().collect();
    let write = |d: &[char]| d.chunks(by).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(&sep.to_string()).chars().rev().collect::<String>();
    if s.fill == Some('0') && s.align == Some('=') {
        while head + tail + d.len() + (d.len() - 1) / by < s.width {
            d.push('0');
        }
    }
    write(&d)
}
fn sign(s: &Spec, minus: bool) -> &'static str {
    if minus { "-" } else { match s.sign { Some('+') => "+", Some(' ') => " ", _ => "" } }
}
/// format(v, text), what f"{v:text}" does
pub fn format(v: &Value, text: &str) -> Result<String> {
    if text.is_empty() {
        return ops::str(v);
    }
    match v {
        Value::Str(t) => {
            let s = spec(text, "str")?;
            if let Some(k) = s.kind.filter(|k| *k != 's') {
                return unknown(k, "str");
            }
            if let Some(x) = s.sign {
                return raise(Kind::ValueError, if x == ' ' { "Space not allowed in string format specifier" } else { "Sign not allowed in string format specifier" });
            }
            if s.no_minus_zero {
                return raise(Kind::ValueError, "Negative zero coercion (z) not allowed in string format specifier");
            }
            if s.alt {
                return raise(Kind::ValueError, "Alternate form (#) not allowed in string format specifier");
            }
            if let Some(x) = s.comma {
                return raise(Kind::ValueError, format!("Cannot specify '{x}' with 's'."));
            }
            if s.align == Some('=') {
                return raise(Kind::ValueError, "'=' alignment not allowed in string format specifier");
            }
            Ok(pad(&s, "", s.precision.map_or(t, |n| dive_types::py::head(t, n)), '<'))
        }
        Value::Bool(_) | Value::Int(_) | Value::Big(_) | Value::Float(_) => {
            let (s, of) = (spec(text, type_name(v))?, type_name(v));
            let n = num(v).unwrap_or(Num::I(0));
            match (s.kind, &n) {
                (Some('e' | 'E' | 'f' | 'F' | 'g' | 'G' | '%'), _) | (None | Some('n'), Num::F(_)) => real(&s, ops::as_float(&n)?),
                (None | Some('d' | 'n' | 'b' | 'o' | 'x' | 'X' | 'c'), Num::I(_) | Num::B(_)) => {
                    let n = match n { Num::I(n) => BigInt::from(n), Num::B(n) => (*n).clone(), Num::F(_) => BigInt::ZERO };
                    integer(&s, &n)
                }
                (Some(k), _) => unknown(k, of),
            }
        }
        v => wrong(format!("unsupported format string passed to {}.__format__", type_name(v))),
    }
}
fn unknown(k: char, of: &str) -> Result<String> {
    let k = if k > ' ' && k <= '~' { k.to_string() } else { format!("\\x{:x}", k as u32) };
    raise(Kind::ValueError, format!("Unknown format code '{k}' for object of type '{of}'"))
}
fn integer(s: &Spec, n: &BigInt) -> Result<String> {
    if s.precision.is_some() {
        return raise(Kind::ValueError, "Precision not allowed in integer format specifier");
    }
    if s.no_minus_zero {
        return raise(Kind::ValueError, "Negative zero coercion (z) not allowed in integer format specifier");
    }
    if s.kind == Some('c') {
        if s.sign.is_some() {
            return raise(Kind::ValueError, "Sign not allowed with integer format specifier 'c'");
        }
        if s.alt {
            return raise(Kind::ValueError, "Alternate form (#) not allowed with integer format specifier 'c'");
        }
        return match u32::try_from(n).ok().filter(|n| *n < 0x110000) {
            Some(c) => Ok(pad(s, "", &char::from_u32(c).unwrap_or('\u{fffd}').to_string(), '<')),
            None => raise(Kind::OverflowError, if i32::try_from(n).is_ok() { "%c arg not in range(0x110000)" } else { "Python int too large to convert to C long" }),
        };
    }
    let (radix, prefix) = match s.kind {
        Some('b') => (2, "0b"),
        Some('o') => (8, "0o"),
        Some('x') => (16, "0x"),
        Some('X') => (16, "0X"),
        _ => (10, ""),
    };
    let head = format!("{}{}", sign(s, n.sign() == Sign::Minus), if s.alt { prefix } else { "" });
    let mut d = n.magnitude().to_str_radix(radix);
    if s.kind == Some('X') {
        d = d.to_uppercase();
    }
    let d = grouped(s, &d, head.len(), 0, if radix == 10 { 3 } else { 4 });
    Ok(pad(s, &head, &d, '>'))
}
fn real(s: &Spec, x: f64) -> Result<String> {
    let kind = s.kind.unwrap_or('r');
    let (x, end) = if kind == '%' { (x * 100.0, "%") } else { (x, "") };
    let p = s.precision;
    let body = match (odd(x), kind.to_ascii_lowercase()) {
        (Some(o), _) => o.to_string(),
        (_, 'f' | '%') => format!("{:.*}", p.unwrap_or(6), x.abs()) + if s.alt && p == Some(0) { "." } else { "" },
        (_, 'e') => {
            let (d, point) = digits(x, Some(p.unwrap_or(6) + 1));
            let t = power(&d, if x == 0.0 { 1 } else { point });
            if s.alt && d.len() == 1 { t.replacen('e', ".e", 1) } else { t }
        }
        (_, 'r') if p.is_none() => float(x.abs()),
        (_, k) => {
            // as many digits as asked for, and no zeros at the end
            let p = p.unwrap_or(6).max(1);
            let (d, point) = if x == 0.0 { ("0".repeat(p), 1) } else { digits(x, Some(p)) };
            let least = if k == 'r' { 1 } else { 0 };
            let cut = if s.alt { d.as_str() } else { let t = d.trim_end_matches('0'); if t.is_empty() { "0" } else { t } };
            if point > p as i32 - least || point < -3 {
                power(cut, point)
            } else {
                let t = plain(cut, point);
                if (k == 'r' || s.alt) && !t.contains('.') { t + if k == 'r' { ".0" } else { "." } } else { t }
            }
        }
    };
    let body = if kind.is_ascii_uppercase() { body.to_uppercase() } else { body } + end;
    let zero = !body.contains(|c: char| ('1'..='9').contains(&c)) && odd(x).is_none();
    let head = sign(s, x.is_sign_negative() && !x.is_nan() && !(s.no_minus_zero && zero));
    let cut = body.find(|c: char| !c.is_ascii_digit()).unwrap_or(body.len());
    let body = if cut == 0 { body } else { grouped(s, &body[..cut], head.len(), chars(&body) - cut, 3) + &body[cut..] };
    Ok(pad(s, head, &body, '>'))
}

/// round(x, n)
pub fn round_to(x: f64, n: i64) -> Result<f64> {
    if odd(x).is_some() || n > 323 {
        return Ok(x);
    }
    if n >= 0 {
        return Ok(format!("{x:.*}", n as usize).parse().unwrap_or(x));
    }
    if n < -308 {
        return Ok(0f64.copysign(x));
    }
    let r = round_whole(&whole(x), -n as u32, x.fract() != 0.0);
    let f = ops::big_float(&r)?;
    if f.is_infinite() { raise(Kind::OverflowError, "rounded value too large to represent") } else { Ok(f.abs().copysign(x)) }
}
/// To a multiple of 10**k, halves to the even one. `more`: something was cut off behind the point already
pub fn round_whole(n: &BigInt, k: u32, more: bool) -> BigInt {
    let ten = BigInt::from(10).pow(k);
    let (q, r) = (n / &ten, n % &ten);
    let twice = BigInt::from(r.magnitude().clone()) * 2;
    let up = twice > ten || twice == ten && (more || q.bit(0));
    let q = if up { if n.sign() == Sign::Minus { q - 1 } else { q + 1 } } else { q };
    q * ten
}
/// round(x)
pub fn round_even(x: f64) -> Result {
    if x.is_nan() {
        return raise(Kind::ValueError, "cannot convert float NaN to integer");
    }
    if x.is_infinite() {
        return raise(Kind::OverflowError, "cannot convert float infinity to integer");
    }
    Ok(whole_value(x.round_ties_even()))
}
pub fn whole_value(x: f64) -> Value {
    if x.abs() < 9e18 { Value::Int(x as i64) } else { whole(x).into() }
}
/// The digits without the _ between them, or None when one is in the wrong place
fn bare(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let ok = b.iter().enumerate().all(|(i, c)| *c != b'_' || i > 0 && b[i - 1].is_ascii_alphanumeric() && b.get(i + 1).is_some_and(u8::is_ascii_alphanumeric));
    ok.then(|| s.replace('_', ""))
}
/// Digits of other scripts as 0 to 9, as int() and float() read them
fn latin(s: &str) -> String {
    let one = |c: char| if c.is_ascii() { c } else { [0x660, 0x6f0, 0x966, 0x9e6, 0xff10].iter().find_map(|&z| (c as u32).checked_sub(z).filter(|d| *d < 10)).and_then(|d| char::from_digit(d, 10)).unwrap_or(c) };
    s.trim_matches(|c: char| c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)).chars().map(one).collect()
}
pub fn to_int(v: &Value, base: Option<i64>) -> Result {
    match v {
        Value::Str(s) => {
            let base = base.unwrap_or(10);
            if base != 0 && !(2..=36).contains(&base) {
                return raise(Kind::ValueError, "int() base must be >= 2 and <= 36, or 0");
            }
            let bad = || raise(Kind::ValueError, format!("invalid literal for int() with base {base}: {}", dive_types::py::repr(s)));
            let t = latin(s).to_lowercase();
            let (minus, t) = match t.strip_prefix(['-', '+']) { Some(r) => (t.starts_with('-'), r), None => (false, t.as_str()) };
            let mut radix = base as u32;
            let mut d = t;
            for (p, r) in [("0x", 16), ("0o", 8), ("0b", 2)] {
                if let (Some(rest), true) = (t.strip_prefix(p), base == 0 || base == r) {
                    (radix, d) = (r as u32, rest.strip_prefix('_').unwrap_or(rest));
                }
            }
            if radix == 0 {
                radix = 10;
                if t.starts_with('0') && t.contains(|c: char| c != '0' && c != '_') {
                    return bad();
                }
            }
            let Some(d) = bare(d).filter(|d| !d.is_empty() && !d.starts_with(['-', '+'])) else { return bad() };
            if d.len() > 4300 && !radix.is_power_of_two() {
                return raise(Kind::ValueError, format!("Exceeds the limit (4300 digits) for integer string conversion: value has {} digits; use sys.set_int_max_str_digits() to increase the limit", d.len()));
            }
            match BigInt::parse_bytes(d.as_bytes(), radix) {
                Some(n) => Ok((if minus { -n } else { n }).into()),
                None => bad(),
            }
        }
        _ if base.is_some() => wrong("int() can't convert non-string with explicit base"),
        Value::Float(x) if x.is_nan() => raise(Kind::ValueError, "cannot convert float NaN to integer"),
        Value::Float(x) if x.is_infinite() => raise(Kind::OverflowError, "cannot convert float infinity to integer"),
        Value::Float(x) => Ok(whole_value(x.trunc())),
        Value::Bool(b) => Ok(Value::Int(*b as i64)),
        Value::Int(_) | Value::Big(_) => Ok(v.clone()),
        v => wrong(format!("int() argument must be a string, a bytes-like object or a real number, not '{}'", type_name(v))),
    }
}
pub fn to_float(v: &Value) -> Result<f64> {
    match v {
        Value::Str(s) => {
            let t = latin(s).to_lowercase();
            let t = bare(&t).unwrap_or_else(|| "?".into());
            let word = t.strip_prefix(['-', '+']).unwrap_or(&t);
            let number = matches!(word, "inf" | "infinity" | "nan") || word.starts_with(|c: char| c.is_ascii_digit() || c == '.') && word.contains(|c: char| c.is_ascii_digit());
            match t.parse() {
                Ok(x) if number => Ok(x),
                _ => raise(Kind::ValueError, format!("could not convert string to float: {}", dive_types::py::repr(s))),
            }
        }
        v => match num(v) {
            Some(n) => ops::as_float(&n),
            None => wrong(format!("float() argument must be a string or a real number, not '{}'", type_name(v))),
        },
    }
}
