//! What is wrong with code that is no Python, in the words of Python itself, because models know those. The parser says where it stopped, `Scan` finds what Python finds before it parses at all.
use std::cell::Cell;

use ruff_python_ast::{Expr, Mod, UnaryOp};
use ruff_python_parser::{InterpolatedStringErrorType as F, LexicalErrorType as L, ParseErrorType as P, Parsed};

/// Finds the line of a place in the text.
pub struct Lines(Vec<u32>);
impl Lines {
    pub fn new(code: &str) -> Self {
        let b = code.as_bytes();
        Self((0..b.len()).filter(|&i| b[i] == b'\n' || b[i] == b'\r' && b.get(i + 1) != Some(&b'\n')).map(|i| i as u32).collect())
    }
    pub fn at(&self, place: u32) -> u32 {
        self.0.partition_point(|&n| n < place) as u32 + 1
    }
}

#[derive(Clone, Copy, PartialEq)]
/// `Field` is the { in an f-string.
enum Kind { Name, Number, Text, Op, Field, Line, In, Out, End }
/// `level`: how many brackets are around it, a bracket itself counts as inside.
struct Token { kind: Kind, start: usize, end: usize, line: u32, level: usize }
/// Where the scan ended. `first`: Python tells this even if the parser stopped earlier.
struct Stop { words: String, line: u32, place: usize, first: bool }
/// An f-string that is not over yet. `fields`: how many brackets were open at each of its fields.
struct Format { quote: u8, size: usize, raw: bool, line: u32, fields: Vec<usize>, inside: bool }
struct Scan<'a> { code: &'a str, b: &'a [u8], i: usize, line: u32, tokens: Vec<Token>, open: Vec<(u8, u32)>, formats: Vec<Format>, begin: bool, row: usize, indents: Vec<(usize, usize)> }

const WORDS: &str = " False None True and as assert async await break class continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return try while with yield ";
fn keyword(word: &str) -> bool {
    WORDS.contains(&format!(" {word} "))
}
type Step = Result<(), Stop>;

impl<'a> Scan<'a> {
    /// The byte `n` places on, 0 after the end.
    fn at(&self, n: usize) -> u8 {
        self.b.get(self.i + n).copied().unwrap_or(0)
    }
    fn stop(&self, words: impl Into<String>, line: u32, first: bool) -> Step {
        Err(Stop { words: words.into(), line, place: self.i, first })
    }
    fn bad(&self, words: impl Into<String>) -> Step {
        self.stop(words, self.line, true)
    }
    fn put(&mut self, kind: Kind, start: usize) {
        self.tokens.push(Token { kind, start, end: self.i, line: self.line, level: self.open.len() });
    }
    fn run(&mut self) -> Step {
        while self.i < self.b.len() {
            if self.formats.last().is_some_and(|f| !f.inside) { self.text()? } else { self.token()? }
        }
        if !self.open.is_empty() {
            return self.stop("", 0, false);
        }
        self.line = self.ended();
        for _ in &self.indents.clone() { self.put(Kind::Out, self.i) }
        self.put(Kind::End, self.i);
        Ok(())
    }
    /// The backslash at the end of a line.
    fn joined(&mut self) -> Step {
        self.i += 1;
        if self.at(0) != b'\n' {
            return self.stop("unexpected character after line continuation character", self.line, false);
        }
        self.i += 1;
        if self.i >= self.b.len() {
            return self.stop("unexpected EOF while parsing", self.line, false);
        }
        self.line += 1;
        Ok(())
    }
    fn indent(&mut self) -> Step {
        let (mut wide, mut tabs, mut joined) = (0, 0, None);
        loop {
            match self.at(0) {
                b' ' => (wide, tabs) = (wide + 1, tabs + 1),
                b'\t' => (wide, tabs) = (wide / 8 * 8 + 8, tabs + 1),
                0x0c => (wide, tabs) = (0, 0),
                b'\\' => {
                    joined = joined.or(Some(wide).filter(|&w| w > 0));
                    self.joined()?;
                    continue;
                }
                _ => break,
            }
            self.i += 1;
        }
        self.begin = false;
        if matches!(self.at(0), b'#' | b'\n') || self.i >= self.b.len() || !self.open.is_empty() {
            return Ok(());
        }
        if let Some(w) = joined { (wide, tabs) = (w, w) }
        let last = |s: &Self| s.indents.last().copied().unwrap_or_default();
        let stop = |s: &Self, words: &str| Err(Stop { words: words.into(), line: s.line, place: s.row, first: false });
        let mixed = |s: &Self| stop(s, "inconsistent use of tabs and spaces in indentation");
        if wide > last(self).0 {
            if self.indents.len() >= 99 {
                return stop(self, "too many levels of indentation");
            }
            if tabs <= last(self).1 {
                return mixed(self);
            }
            self.indents.push((wide, tabs));
            self.put(Kind::In, self.i);
            return Ok(());
        }
        while wide < last(self).0 {
            self.indents.pop();
            self.put(Kind::Out, self.i);
        }
        if wide != last(self).0 {
            return stop(self, "unindent does not match any outer indentation level");
        }
        if tabs != last(self).1 { mixed(self) } else { Ok(()) }
    }
    fn token(&mut self) -> Step {
        if self.begin {
            self.row = self.i;
            self.indent()?;
        }
        let (start, c) = (self.i, self.at(0));
        match c {
            _ if self.i >= self.b.len() => return Ok(()),
            b' ' | b'\t' | 0x0c => self.i += 1,
            b'#' => while !matches!(self.at(0), b'\n' | 0) { self.i += 1 },
            b'\\' => self.joined()?,
            b'\n' => {
                self.i += 1;
                if self.open.is_empty() {
                    if self.tokens.last().is_some_and(|t| !matches!(t.kind, Kind::Line | Kind::In | Kind::Out)) { self.put(Kind::Line, start) }
                    self.begin = true;
                }
                self.line += 1;
            }
            b'0'..=b'9' => self.number()?,
            b'.' if self.at(1).is_ascii_digit() => self.number()?,
            b'\'' | b'"' => self.string(start, false, false)?,
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | 128.. => {
                let mut n = 0;
                while matches!(self.at(n), b'r' | b'R' | b'b' | b'B' | b'u' | b'U' | b'f' | b'F') && n < 2 { n += 1 }
                let before = self.code.get(start..start + n).unwrap_or("").to_lowercase();
                if matches!(self.at(n), b'\'' | b'"') && ["r", "b", "u", "f", "br", "rb", "fr", "rf"].contains(&before.as_str()) {
                    self.i += n;
                    return self.string(start, before.contains('f'), before.contains('r'));
                }
                while matches!(self.at(0), b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'0'..=b'9' | 128..) { self.i += 1 }
                let word = self.code.get(start..self.i).unwrap_or("");
                if let Some(c) = word.char_indices().find(|&(i, c)| !(c.is_alphanumeric() && (i > 0 || c.is_alphabetic()) || c == '_')).map(|(_, c)| c) {
                    let what = if dive_types::py::repr(&c.to_string()).contains('\\') { "non-printable character".into() } else { format!("character '{c}'") };
                    return self.bad(if what.starts_with('n') { format!("invalid {what} U+{:04X}", c as u32) } else { format!("invalid {what} (U+{:04X})", c as u32) });
                }
                self.put(Kind::Name, start);
            }
            _ => self.sign(c)?,
        }
        Ok(())
    }
    fn sign(&mut self, c: u8) -> Step {
        let start = self.i;
        let height = self.open.len();
        if c == b':' && self.formats.last().is_some_and(|f| f.fields.last() == Some(&height)) {
            self.i += 1;
            self.put(Kind::Op, start);
            if let Some(f) = self.formats.last_mut() { f.inside = false }
            return Ok(());
        }
        let long = ["**=", "//=", ">>=", "<<=", "...", "==", "!=", "<=", ">=", "<<", ">>", "**", "//", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "@=", "->", ":=", "<>"];
        if let Some(l) = long.iter().find(|l| self.b[self.i..].starts_with(l.as_bytes())) {
            self.i += l.len();
            self.put(Kind::Op, start);
            return Ok(());
        }
        let c = c as char;
        match c {
            '(' | '[' | '{' => {
                if height >= 200 {
                    return self.bad("too many nested parentheses");
                }
                self.open.push((c as u8, self.line));
            }
            ')' | ']' | '}' => {
                let Some((opened, line)) = self.open.pop() else { return self.bad(format!("unmatched '{c}'")) };
                if !matches!((opened, c), (b'(', ')') | (b'[', ']') | (b'{', '}')) {
                    if opened == b'{' && self.formats.last().is_some_and(|f| f.fields.last() == Some(&height)) {
                        return self.bad(format!("f-string: unmatched '{c}'"));
                    }
                    let on = if line == self.line { String::new() } else { format!(" on line {line}") };
                    return self.bad(format!("closing parenthesis '{c}' does not match opening parenthesis '{}'{on}", opened as char));
                }
                if let Some(f) = self.formats.last_mut() && f.fields.last() == Some(&height) {
                    f.fields.pop();
                    f.inside = false;
                }
            }
            _ if c.is_ascii_control() => return self.bad(format!("invalid non-printable character U+{:04X}", c as u32)),
            _ => (),
        }
        self.i += 1;
        let field = c == '{' && self.formats.last().is_some_and(|f| f.fields.last() == Some(&self.open.len()));
        self.put(if field { Kind::Field } else { Kind::Op }, start);
        if let Some(t) = self.tokens.last_mut() && matches!(c, ')' | ']' | '}') { t.level += 1 }
        Ok(())
    }
    fn digits(&mut self, ok: fn(&u8) -> bool, what: &str) -> Step {
        loop {
            while ok(&self.at(0)) { self.i += 1 }
            if self.at(0) != b'_' {
                return Ok(());
            }
            self.i += 1;
            if !ok(&self.at(0)) {
                return self.unlike(what);
            }
        }
    }
    fn unlike(&self, what: &str) -> Step {
        let c = self.at(0);
        self.bad(if c.is_ascii_digit() && what != "decimal" { format!("invalid digit '{}' in {what} literal", c as char) } else { format!("invalid {what} literal") })
    }
    fn number(&mut self) -> Step {
        let (start, mut what, digit) = (self.i, "decimal", (|c: &u8| c.is_ascii_digit()) as fn(&u8) -> bool);
        let based: Option<(&str, fn(&u8) -> bool)> = match (self.at(0), self.at(1)) {
            (b'0', b'x' | b'X') => Some(("hexadecimal", |c| c.is_ascii_hexdigit())),
            (b'0', b'o' | b'O') => Some(("octal", |c| matches!(c, b'0'..=b'7'))),
            (b'0', b'b' | b'B') => Some(("binary", |c| matches!(c, b'0' | b'1'))),
            _ => None,
        };
        if let Some((name, ok)) = based {
            what = name;
            self.i += 2;
            if self.at(0) == b'_' { self.i += 1 }
            if !ok(&self.at(0)) {
                return self.unlike(what);
            }
            self.digits(ok, what)?;
            if self.at(0).is_ascii_digit() {
                return self.unlike(what);
            }
        } else {
            self.digits(digit, what)?;
            let whole = &self.b[start..self.i];
            let zeros = whole.len() > 1 && whole[0] == b'0' && whole.iter().any(|c| matches!(c, b'1'..=b'9'));
            let mut plain = true;
            if self.at(0) == b'.' {
                plain = false;
                self.i += 1;
                if digit(&self.at(0)) { self.digits(digit, what)? }
            }
            if matches!(self.at(0), b'e' | b'E') {
                let sign = usize::from(matches!(self.at(1), b'+' | b'-'));
                if digit(&self.at(1 + sign)) {
                    plain = false;
                    self.i += 1 + sign;
                    self.digits(digit, what)?;
                } else if sign == 1 {
                    return self.unlike(what);
                }
            }
            if matches!(self.at(0), b'j' | b'J') {
                (plain, what) = (false, "imaginary");
                self.i += 1;
            }
            if plain && zeros {
                return self.bad("leading zeros in decimal integer literals are not permitted; use an 0o prefix for octal integers");
            }
        }
        let rest = &self.b[self.i..];
        if matches!(self.at(0), b'a'..=b'z' | b'A'..=b'Z' | b'_') && !["and", "else", "for", "if", "in", "is", "or", "not"].iter().any(|w| rest.starts_with(w.as_bytes())) {
            return self.bad(format!("invalid {what} literal"));
        }
        self.put(Kind::Number, start);
        Ok(())
    }
    /// The line where the text ends. Python always adds a last line break, which does not begin another line.
    fn ended(&self) -> u32 {
        self.line - u32::from(self.i >= self.b.len() && self.b.last() == Some(&b'\n'))
    }
    fn string(&mut self, start: usize, format: bool, raw: bool) -> Step {
        let (quote, line) = (self.at(0), self.line);
        let size = if self.at(1) == quote && self.at(2) == quote { 3 } else { 1 };
        self.i += size;
        if format {
            self.formats.push(Format { quote, size, raw, line, fields: vec![], inside: false });
            self.put(Kind::Text, start);
            return Ok(());
        }
        let first = self.tokens.len();
        while !(0..size).all(|n| self.at(n) == quote) {
            let c = self.at(0);
            if self.i >= self.b.len() || size == 1 && c == b'\n' {
                if self.formats.last().is_some_and(|f| f.quote == quote && f.size == size) {
                    return self.stop("f-string: expecting '}'", line, true);
                }
                return self.stop(format!("unterminated {}string literal (detected at line {})", if size == 3 { "triple-quoted " } else { "" }, self.ended()), line, true);
            }
            if c == b'\\' { self.i += 1; }
            if self.at(0) == b'\n' { self.line += 1 }
            self.i += 1;
        }
        self.i += size;
        self.put(Kind::Text, start);
        self.tokens[first].line = line;
        Ok(())
    }
    /// The part of an f-string between two fields.
    fn text(&mut self) -> Step {
        let Some(f) = self.formats.last_mut() else { return Ok(()) };
        let (quote, size, raw, line, spec) = (f.quote, f.size, f.raw, f.line, !f.fields.is_empty());
        let start = self.i;
        loop {
            let c = self.at(0);
            if (0..size).all(|n| self.at(n) == quote) && !spec {
                self.i += size;
                self.formats.pop();
                self.put(Kind::Text, start);
                return Ok(());
            }
            if self.i >= self.b.len() || size == 1 && (c == b'\n' || c == quote) {
                if spec && (c == b'\n' || c == quote) {
                    break;
                }
                return self.stop(format!("unterminated {}f-string literal (detected at line {})", if size == 3 { "triple-quoted " } else { "" }, self.ended()), line, true);
            }
            match c {
                b'{' if self.at(1) != b'{' || spec => {
                    let height = self.open.len() + 1;
                    if let Some(f) = self.formats.last_mut() {
                        f.fields.push(height);
                        if f.fields.len() > 3 {
                            return self.bad("f-string: expressions nested too deeply");
                        }
                    }
                    break;
                }
                b'}' if spec => break,
                b'}' if self.at(1) != b'}' => return self.bad("f-string: single '}' is not allowed"),
                b'{' | b'}' => self.i += 1,
                b'\\' if self.at(1) == b'N' && self.at(2) == b'{' && !raw => while !matches!(self.at(0), b'}' | b'\n' | 0) { self.i += 1 },
                b'\\' if !matches!(self.at(1), b'{' | b'}') => self.i += 1,
                _ => (),
            }
            if self.at(0) == b'\n' { self.line += 1 }
            self.i += 1;
        }
        if let Some(f) = self.formats.last_mut() { f.inside = true }
        if self.at(0) == quote && size == 1 {
            // Python sees the end of the f-string here, where a } should be
            self.put(Kind::Text, self.i);
            if let Some(f) = self.formats.pop() { self.open.truncate(f.fields[0] - 1) }
            self.i += 1;
        }
        Ok(())
    }
}

/// What Python calls a part of the code.
fn called(e: &Expr) -> &'static str {
    match e {
        Expr::Attribute(_) => "attribute",
        Expr::Subscript(_) => "subscript",
        Expr::Starred(_) => "starred",
        Expr::Name(_) => "name",
        Expr::List(_) => "list",
        Expr::Tuple(_) => "tuple",
        Expr::Lambda(_) => "lambda",
        Expr::Call(_) => "function call",
        Expr::BoolOp(_) | Expr::BinOp(_) | Expr::UnaryOp(_) => "expression",
        Expr::Generator(_) => "generator expression",
        Expr::Yield(_) | Expr::YieldFrom(_) => "yield expression",
        Expr::Await(_) => "await expression",
        Expr::ListComp(_) => "list comprehension",
        Expr::SetComp(_) => "set comprehension",
        Expr::DictComp(_) => "dict comprehension",
        Expr::Dict(_) => "dict literal",
        Expr::Set(_) => "set display",
        Expr::FString(_) | Expr::TString(_) => "f-string expression",
        Expr::NoneLiteral(_) => "None",
        Expr::BooleanLiteral(b) => if b.value { "True" } else { "False" },
        Expr::EllipsisLiteral(_) => "ellipsis",
        Expr::Compare(_) => "comparison",
        Expr::If(_) => "conditional expression",
        Expr::Named(_) => "named expression",
        _ => "literal",
    }
}
/// The part that nothing can be assigned to.
fn wrong(e: &Expr, del: bool) -> Option<&Expr> {
    match e {
        Expr::List(l) => l.elts.iter().find_map(|e| wrong(e, del)),
        Expr::Tuple(t) => t.elts.iter().find_map(|e| wrong(e, del)),
        Expr::Starred(s) if !del => wrong(&s.value, del),
        Expr::Name(_) | Expr::Subscript(_) | Expr::Attribute(_) => None,
        _ => Some(e),
    }
}
/// Python looks for `a = b` only after something without comparisons, `and` and the like.
fn simple(e: &Expr) -> bool {
    !matches!(e, Expr::Compare(_) | Expr::BoolOp(_) | Expr::If(_) | Expr::Lambda(_) | Expr::Named(_) | Expr::Starred(_) | Expr::Yield(_) | Expr::YieldFrom(_)) && !matches!(e, Expr::UnaryOp(u) if u.op == UnaryOp::Not)
}

/// `line`: where Python says the mistake is, if not where it stopped. `far`: the last token it looked at.
struct Place<'a> { code: &'a str, t: &'a [Token], at: usize, line: Cell<Option<u32>>, far: Cell<usize> }
impl Place<'_> {
    fn word(&self, i: usize) -> &str {
        self.t.get(i).map_or("", |t| &self.code[t.start..t.end])
    }
    fn level(&self, i: usize) -> usize {
        self.t.get(i).map_or(0, |t| t.level)
    }
    fn kind(&self, i: usize) -> Kind {
        self.t.get(i).map_or(Kind::End, |t| t.kind)
    }
    /// Whether an expression can begin with this token.
    fn begins(&self, i: usize) -> bool {
        self.t.get(i).is_some_and(|t| match t.kind {
            Kind::Name => { let w = self.word(i); !keyword(w) || matches!(w, "not" | "lambda" | "None" | "True" | "False" | "await") }
            Kind::Number | Kind::Text => true,
            Kind::Op => matches!(self.word(i), "{" | "(" | "[" | "~" | "..."),
            _ => false,
        })
    }
    fn parsed(&self, from: usize, to: usize) -> Option<Expr> {
        let (a, b) = (self.t.get(from)?.start, self.t.get(to)?.start);
        ruff_python_parser::parse_expression(&format!("({}\n)", self.code.get(a..b)?)).ok().map(|p| p.into_expr())
    }
    /// The expression that ends before token `i`: from the last comma, bracket or keyword on the same level.
    fn before(&self, i: usize) -> Option<(usize, Expr)> {
        let level = self.t.get(i)?.level;
        let mut from = i;
        while from > 0 {
            let t = &self.t[from - 1];
            if self.word(from - 1) == ":" && t.level == level && (0..from).rev().take_while(|&n| self.t[n].level >= level && self.word(n) != ",").any(|n| self.word(n) == "lambda") {
                return None;
            }
            if t.level < level || matches!(t.kind, Kind::Line | Kind::In | Kind::Out) || t.level == level && (matches!(self.word(from - 1), "," | ":" | "=" | ";" | "if" | "elif" | "while" | "return" | "in" | "else" | "assert") || matches!(self.word(from - 1), "(" | "[" | "{")) { break }
            from -= 1;
        }
        if from == i { None } else { Some((from, self.parsed(from, i)?)) }
    }
    /// The line of the statement whose block is missing.
    fn head(&self, word: &str) -> u32 {
        (0..self.at).rev().find(|&i| self.word(i) == word && (i == 0 || self.word(i - 1) == "async" || !matches!(self.t[i - 1].kind, Kind::Name | Kind::Number | Kind::Text))).map_or(0, |i| self.t[i].line)
    }
    /// `=` where `==` was meant.
    fn meant(&self, i: usize) -> Option<String> {
        if self.word(i) != "=" {
            return None;
        }
        let (from, e) = self.before(i)?;
        if !(simple(&e) || self.word(from) == "(" && self.word(i - 1) == ")") || !(self.begins(i + 1) && self.word(i + 1) != "not" && self.word(i + 1) != "lambda" || matches!(self.word(i + 1), "-" | "+")) {
            return None;
        }
        let level = self.t[i].level;
        let next = (i + 1..self.t.len()).find(|&n| self.t[n].level <= level && (matches!(self.word(n), "=" | ":=" | "," | ")" | "]" | "}" | ":" | "and" | "or" | "==" | "if") || self.t[n].kind == Kind::Line || self.pair(n)));
        if next.is_some_and(|n| matches!(self.word(n), "=" | ":=")) || self.called(i) {
            return None;
        }
        let told = |words| {
            self.line.set(Some(self.t[from].line));
            self.far.set(next.unwrap_or(self.t.len()));
            Some(words)
        };
        match e {
            Expr::Name(_) => told("invalid syntax. Maybe you meant '==' or ':=' instead of '='?".into()),
            Expr::List(_) | Expr::Tuple(_) | Expr::Generator(_) | Expr::NoneLiteral(_) | Expr::BooleanLiteral(_) => None,
            e => told(format!("cannot assign to {} here. Maybe you meant '==' instead of '='?", called(&e))),
        }
    }
    /// Where the statement around token `i` begins, or what stands after its colon.
    fn begin(&self, i: usize) -> usize {
        let from = (0..i.min(self.t.len())).rev().find(|&i| matches!(self.t[i].kind, Kind::Line | Kind::In | Kind::Out) || self.t[i].level == 0 && matches!(self.word(i), ";" | ":")).map_or(0, |i| i + 1);
        if self.word(from) == "async" { from + 1 } else { from }
    }
    /// The bracket around token `i`.
    fn around(&self, i: usize) -> Option<usize> {
        let level = self.t.get(i)?.level;
        (0..i).rev().find(|&n| self.t[n].level == level && matches!(self.word(n), "(" | "[" | "{") || self.t[n].level < level).filter(|&n| self.t[n].level == level)
    }
    /// Whether token `i` is an argument of a call.
    fn called(&self, i: usize) -> bool {
        self.word(self.begin(i)) != "def" && self.around(i).is_some_and(|n| n > 0 && self.word(n) == "(" && (self.t[n - 1].kind == Kind::Name && !keyword(self.word(n - 1)) || matches!(self.word(n - 1), ")" | "]")))
    }
    /// Whether two values stand side by side before and at token `i`.
    fn pair(&self, i: usize) -> bool {
        i > 0 && self.begins(i) && (self.begins(i - 1) && !matches!(self.word(i - 1), "not" | "lambda" | "await" | "(" | "[" | "{" | "~") || matches!(self.word(i - 1), ")" | "]" | "}"))
    }
    fn side(&self, i: usize) -> Option<String> {
        if !self.pair(i) || self.t[self.begin(i)..i].iter().any(|t| self.code[t.start..t.end] == *"def") {
            return None;
        }
        // the second one has to be whole, and the list of a comprehension is no such place
        let level = self.t[i].level;
        if matches!(self.word(i), "(" | "[" | "{") && (i + 1..self.t.len()).find(|&n| self.t[n].level == level && matches!(self.word(n), ")" | "]" | "}")).and_then(|n| self.parsed(i, n + 1)).is_none() {
            return None;
        }
        let old = self.word(i - 1);
        if matches!(old, "print" | "exec") && self.word(i) != "(" {
            return Some(format!("Missing parentheses in call to '{old}'. Did you mean {old}(...)?"));
        }
        if let Some((from, _)) = self.before(i) {
            if from > 1 && self.word(from - 1) == "in" && (0..from).rev().take_while(|&n| self.t[n].level >= self.t[from].level).any(|n| self.word(n) == "for") {
                return None;
            }
            self.line.set(Some(self.t[from].line));
        }
        (self.t[i].level > usize::from(matches!(self.word(i), "(" | "[" | "{")) && !matches!(old, "match" | "case" | "type" | "_") && !(self.t[i].kind == Kind::Text && self.t[i - 1].kind == Kind::Name && !keyword(old))).then(|| "invalid syntax. Perhaps you forgot a comma?".into())
    }
}

/// The first mistake and its line, or None.
pub fn error(code: &str, parsed: &Parsed<Mod>) -> Option<String> {
    if code.contains('\0') {
        return Some("source code string cannot contain null bytes, line None".into());
    }
    if code.starts_with('\u{feff}') {
        return Some("invalid non-printable character U+FEFF, line 1".into());
    }
    mistake(code, parsed).map(|(words, line)| format!("{words}, line {line}"))
}
fn mistake(code: &str, parsed: &Parsed<Mod>) -> Option<(String, u32)> {
    let (first, odd) = (parsed.errors().first(), parsed.unsupported_syntax_errors().first());
    let place = match (first, odd) {
        (Some(e), _) => e.location,
        (_, Some(e)) => e.range,
        _ => Default::default(),
    };
    let code = &(code.replace("\r\n", "\n").replace('\r', "\n") + "\n");
    let mut scan = Scan { code, b: code.as_bytes(), i: 0, line: 1, tokens: vec![], open: vec![], formats: vec![], begin: true, row: 0, indents: vec![] };
    let stop = scan.run().err();
    if first.is_none() && odd.is_none() {
        // the parser has no such limits
        return stop.filter(|s| s.words.starts_with("too many")).map(|s| (s.words, s.line));
    }
    let (from, to) = (usize::from(place.start()), usize::from(place.end()));
    let at = scan.tokens.iter().position(|t| t.start >= from || t.end > from).unwrap_or(scan.tokens.len());
    let indent = first.is_some_and(|e| e.error == P::UnexpectedIndentation);
    let mut reached = stop.as_ref().is_some_and(|s| at >= scan.tokens.len() || from >= s.place);
    let p = Place { code, t: &scan.tokens, at, line: Cell::default(), far: Cell::new(at) };
    let words = first.and_then(|e| told(&p, &e.error, from, to)).or_else(|| odd.filter(|_| first.is_none()).and_then(|_| unpacked(&p)));
    let line_of = |at: usize| scan.tokens.get(at).or(scan.tokens.last()).map_or(1, |t| t.line);
    let line = line_of(p.far.get().max(at));
    reached |= p.far.get() >= scan.tokens.len();
    if let Some(s) = stop.filter(|_| reached || !indent) {
        if s.first && (reached || scan.formats.is_empty()) {
            return Some((s.words, s.line));
        }
        if let Some(&(c, opened)) = scan.open.last() && (line > opened && scan.formats.is_empty() || reached && s.words.is_empty() || reached && s.words.contains("EOF")) {
            return Some((format!("'{}' was never closed", c as char), opened));
        }
        if reached {
            return Some((s.words, s.line));
        }
    }
    let line = p.line.get().filter(|_| words.is_some()).unwrap_or_else(|| line_of(p.far.get()));
    Some((words.unwrap_or_else(|| "invalid syntax".into()), line))
}
fn unpacked(p: &Place) -> Option<String> {
    match p.word(p.at) {
        "**" => Some("dict unpacking cannot be used in dict comprehension".into()),
        "*" => Some("iterable unpacking cannot be used in comprehension".into()),
        _ => (0..p.at.min(p.t.len())).rev().find(|&i| p.t[i].kind != Kind::Name && !matches!(p.word(i), "," | ".")).is_some_and(|i| p.word(i + 1) == "except").then(|| "multiple exception types must be parenthesized".into()),
    }
}
fn told(p: &Place, error: &P, from: usize, to: usize) -> Option<String> {
    let at = p.at;
    let own = || ruff_python_parser::parse_expression(&format!("({}\n)", p.code.get(from..to)?)).ok().map(|p| p.into_expr());
    Some(match error {
        P::Lexical(l) => return lexical(p, l),
        P::FStringError(f) => return format_error(p, f, from, to),
        P::UnexpectedIndentation => "unexpected indent".into(),
        P::OtherError(words) => {
            if let Some(block) = words.strip_prefix("Expected an indented block after ") {
                p.far.set((at..p.t.len()).find(|&i| p.t[i].kind != Kind::Line).unwrap_or(at));
                let name = block.trim_start_matches('`').split(['`', ' ']).next().unwrap_or("");
                return Some(match name {
                    "function" => format!("expected an indented block after function definition on line {}", p.head("def")),
                    "class" => format!("expected an indented block after class definition on line {}", p.head("class")),
                    _ => format!("expected an indented block after '{name}' statement on line {}", p.head(name)),
                });
            }
            match words.as_str() {
                "Expected `except` or `finally` after `try` block" => "expected 'except' or 'finally' block".into(),
                "Only one '*' parameter allowed" => "* argument may appear only once".into(),
                "Only one '/' separator allowed" => "/ may appear only once".into(),
                "Position-only parameter separator not allowed as first parameter" => "at least one argument must precede /".into(),
                "Trailing comma not allowed" => "trailing comma not allowed without surrounding parentheses".into(),
                "Only single target (not tuple) can be annotated" if p.t.iter().position(|t| t.start >= from && &p.code[t.start..t.end] == ":").is_some_and(|i| p.begins(i + 1)) => "only single target (not tuple) can be annotated".into(),
                "Expected a parameter name" => return assigned(p, p.t.iter().position(|t| t.start >= to)?),
                w if w.starts_with("bytes can only contain") => "bytes can only contain ASCII literal characters".into(),
                w if w.starts_with("Bytes literal cannot") => "cannot mix bytes and nonbytes literals".into(),
                _ => return p.side(at).or_else(|| p.meant(at)),
            }
        }
        P::SimpleStatementsOnSameLine => return p.side(at),
        P::InvalidAssignmentTarget => {
            let e = own()?;
            if let Some(w) = (0..p.t.len()).find(|&i| p.t[i].start >= to && p.t[i].kind == Kind::Op && p.word(i) != ")").and_then(|end| p.meant(end)) { return Some(w) }
            if matches!(e, Expr::Yield(_) | Expr::YieldFrom(_)) { return Some("assignment to yield expression not possible".into()) }
            format!("cannot assign to {}", called(wrong(&e, false)?))
        }
        P::InvalidAnnotatedAssignmentTarget => {
            let colon = p.t.iter().position(|t| t.start >= to)?;
            if !(p.begins(colon + 1) || matches!(p.word(colon + 1), "-" | "+")) {
                p.far.set(colon + 1);
                return None;
            }
            match own()? {
                e @ (Expr::List(_) | Expr::Tuple(_)) => format!("only single target (not {}) can be annotated", called(&e)),
                _ => "illegal target for annotation".into(),
            }
        }
        P::InvalidAugmentedAssignmentTarget => format!("'{}' is an illegal expression for augmented assignment", called(&own()?)),
        P::InvalidDeleteTarget => format!("cannot delete {}", called(wrong(&own()?, true)?)),
        P::InvalidNamedAssignmentTarget => format!("cannot use assignment expressions with {}", called(&own()?)),
        P::PositionalAfterKeywordArgument => "positional argument follows keyword argument".into(),
        P::PositionalAfterKeywordUnpacking => "positional argument follows keyword argument unpacking".into(),
        P::InvalidArgumentUnpackingOrder => "iterable argument unpacking follows keyword argument unpacking".into(),
        P::IterableUnpackingInComprehension => "iterable unpacking cannot be used in comprehension".into(),
        P::UnparenthesizedGeneratorExpression => "Generator expression must be parenthesized".into(),
        P::ParamAfterVarKeywordParam => "arguments cannot follow var-keyword argument".into(),
        P::NonDefaultParamAfterDefaultParam => "parameter without a default follows parameter with a default".into(),
        P::ExpectedKeywordParam => "named arguments must follow bare *".into(),
        P::VarParameterWithDefault => "var-positional argument cannot have default value".into(),
        P::InvalidStarredExpressionUsage if at > 0 && p.word(at - 1) == ":" => "cannot use a starred expression in a dictionary value".into(),
        P::ExpectedToken { expected, .. } => return expected_words(p, &expected.to_string()),
        P::ExpectedExpression => {
            let (last, next) = (if at > 0 { p.word(at - 1) } else { "" }, p.word(at));
            match (last, next) {
                (_, "=" | "!" | ":" | "}") if at > 0 && p.kind(at - 1) == Kind::Field => format!("f-string: valid expression required before '{next}'"),
                _ if p.level(at) == 0 && p.word(p.begin(at)) == "def" => "expected ':'".into(),
                ("*", _) if at > 1 && p.called(at - 1) && matches!(p.word(at - 2), "(" | ",") => "Invalid star expression".into(),
                (":", "}" | ",") if p.around(at).is_some_and(|i| p.word(i) == "{" && p.before(at - 1).is_some()) => "expression expected after dictionary key and ':'".into(),
                ("=", ")" | ",") if p.word(p.begin(at)) == "def" => "expected default value expression".into(),
                ("=", ")" | ",") if p.called(at) => "expected argument value expression".into(),
                _ => return p.meant(at),
            }
        }
        _ => return p.side(at).or_else(|| p.meant(at)),
    })
}
fn expected_words(p: &Place, expected: &str) -> Option<String> {
    let (at, next) = (p.at, p.word(p.at));
    let line = p.t.get(at).is_none_or(|t| t.kind == Kind::Line);
    let begin = p.begin(at);
    let def = p.word(begin) == "def";
    match expected {
        _ if def && at == begin + 2 => return Some("expected '('".into()),
        "`:`" if line || matches!(p.word(begin), "def" | "class" | "else" | "try" | "finally") => return Some("expected ':'".into()),
        "`else`" => return Some("expected 'else' after 'if' expression".into()),
        "`:`" if next != "=" && p.around(at).is_some_and(|i| p.word(i) == "{") => return Some("':' expected after dictionary key".into()),
        _ => (),
    }
    if next.len() > 1 && next.ends_with('=') && !matches!(next, "==" | "!=" | "<=" | ">=" | ":=") && let Some(e) = p.parsed(begin, at) && !matches!(e, Expr::Name(_)) {
        return Some(format!("'{}' is an illegal expression for augmented assignment", called(&e)));
    }
    if let Some(w) = p.meant(at).or_else(|| p.side(at)) {
        return Some(w);
    }
    if next == "for" && p.around(at).is_some_and(|f| p.word(f) != "(" && f + 1 < at && p.word(f + 1) != "," && (f..at).any(|i| p.word(i) == "," && p.t[i].level == p.t[f].level)) {
        return Some("did you forget parentheses around the comprehension target?".into());
    }
    if def && next == "(" && p.t.get(at + 1).is_some_and(|t| t.kind == Kind::Name) {
        return Some("Function parameters cannot be parenthesized".into());
    }
    assigned(p, at)
}
/// A `=` in a call after something that is no name.
fn assigned(p: &Place, at: usize) -> Option<String> {
    if p.word(at) != "=" || !p.called(at) {
        return None;
    }
    match p.before(at)? {
        (_, e @ (Expr::NoneLiteral(_) | Expr::BooleanLiteral(_))) => Some(format!("cannot assign to {}", called(&e))),
        (from, _) if p.word(from - 1) != "=" => Some("expression cannot contain assignment, perhaps you meant \"==\"?".into()),
        _ => None,
    }
}
fn lexical(p: &Place, l: &L) -> Option<String> {
    match l {
        L::InvalidByteLiteral => Some("bytes can only contain ASCII literal characters".into()),
        L::FStringError(f) => format_error(p, f, 0, 0),
        L::UnicodeError | L::StringError | L::MissingUnicodeLbrace | L::MissingUnicodeRbrace => (0..p.t.len()).find_map(|i| (p.t[i].kind == Kind::Text).then(|| escape(p.word(i))).flatten()),
        _ => None,
    }
}
/// A backslash in a text that Python cannot read. It counts other letters as the ten places of \U0001f600.
fn escape(text: &str) -> Option<String> {
    let begin = text.find(['\'', '"'])?;
    if text[..begin].to_lowercase().contains('r') {
        return None;
    }
    let size = if text[begin..].starts_with("'''") || text[begin..].starts_with("\"\"\"") { 3 } else { 1 };
    let inside: Vec<char> = text.get(begin + size..text.len() - size)?.chars().collect();
    let (mut i, mut place) = (0, 0);
    while i < inside.len() {
        if inside[i] != '\\' {
            place += if inside[i].is_ascii() { 1 } else { 10 };
            i += 1;
            continue;
        }
        let kind = inside.get(i + 1).copied().unwrap_or(' ');
        let (many, shape) = match kind { 'x' => (2, "\\xXX"), 'u' => (4, "\\uXXXX"), 'U' => (8, "\\UXXXXXXXX"), _ => (0, "") };
        let rest = &inside[i + 2..];
        let found = rest.iter().take(many).take_while(|c| c.is_ascii_hexdigit()).count();
        let (end, why) = if found < many {
            (found + 1, format!("truncated {shape} escape"))
        } else if kind == 'U' && u32::from_str_radix(&rest[..8].iter().collect::<String>(), 16).is_ok_and(|n| n > 0x10ffff) {
            (9, "illegal Unicode character".into())
        } else if kind == 'N' {
            match (rest.first(), rest.iter().position(|&c| c == '}')) {
                (Some('{'), Some(n)) if n > 1 => (n + 2, "unknown Unicode character name".into()),
                (Some('{'), None) => (rest.len() + 1, "malformed \\N character escape".into()),
                (Some('{'), _) => (3, "malformed \\N character escape".into()),
                _ => (1, "malformed \\N character escape".into()),
            }
        } else {
            place += 2 + many + if kind.is_ascii() { 0 } else { 13 };
            i += 2 + many;
            continue;
        };
        return Some(format!("(unicode error) 'unicodeescape' codec can't decode bytes in position {place}-{}: {why}", place + end));
    }
    None
}
fn format_error(p: &Place, f: &F, from: usize, to: usize) -> Option<String> {
    let at = p.at;
    Some(match f {
        F::InvalidConversionFlag => match p.word(at) {
            ":" | "}" | "!" => "f-string: missing conversion character".into(),
            _ => format!("f-string: invalid conversion character '{}': expected 's', 'r', or 'a'", p.code.get(from..to)?),
        },
        F::ConversionFlagNotImmediatelyAfterExclamation => "f-string: conversion type must come right after the exclamanation mark".into(),
        F::LambdaWithoutParentheses => "f-string: lambda expressions are not allowed without parentheses".into(),
        F::UnclosedLbrace | F::UnterminatedString if p.around(at).is_some_and(|f| (f..at).any(|i| p.word(i) == ":" && p.t[i].level == p.t[f].level)) => "f-string: expecting '}', or format specs".into(),
        F::UnclosedLbrace | F::UnterminatedString => return p.side(at).or_else(|| Some("f-string: expecting '=', or '!', or ':', or '}'".into())),
        _ => return None,
    })
}
