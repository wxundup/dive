//! From the text the model wrote to a program that interp.rs can run: parse, check every part against a short list of what is allowed, and find out which name means which variable.
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use dive_types::{Fault, py, re};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{
    BoolOp, CmpOp, Comprehension, ElifElseClause, ExceptHandler, Expr, ExprContext, FStringPartRef, InterpolatedElement, InterpolatedStringElement, InterpolatedStringFormatSpec, Keyword, Number, Operator, Parameter, Parameters, PythonVersion, Stmt,
    UnaryOp,
};
use ruff_python_parser::{Mode, ParseOptions};
use ruff_text_size::Ranged;

use crate::format::to_int;
use crate::ops::{Cmp, Op, negative};
use crate::syntax;
use crate::value::{Method, Value};

const NODES: &str = " Module FunctionDef arguments arg Return Assign AugAssign AnnAssign For While If Expr Pass Break Continue BoolOp BinOp UnaryOp IfExp Dict Set ListComp SetComp DictComp GeneratorExp Compare Call Constant Attribute Subscript Starred Name List Tuple Slice \
Delete And Or Add Sub Mult Div Mod FloorDiv Not UAdd USub Eq NotEq Lt LtE Gt GtE Is IsNot In NotIn comprehension keyword Lambda NamedExpr JoinedStr FormattedValue Global Nonlocal BitOr BitAnd BitXor Try ExceptHandler ";

// --- the program ---------------------------------------------------------------
/// Where a variable lives.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    Slot(u32),
    /// in a box, because a function inside uses it too
    Cell(u32),
    /// a box of a function around this one
    Free(u32),
    Global(u32),
}
pub struct E {
    pub line: u32,
    pub k: K,
}
pub enum K {
    Const(Value),
    /// a set of constants, already in the order Python stores it
    /// Whether it stands somewhere else than behind for ... in
    Frozen(Vec<Value>, bool),
    Get(Place),
    Bin(Op, Box<E>, Box<E>),
    Not(Box<E>),
    Neg(Box<E>),
    Pos(Box<E>),
    And(Vec<E>),
    Or(Vec<E>),
    If(Box<E>, Box<E>, Box<E>),
    Compare(Box<E>, Vec<(C, E)>),
    Call(Box<E>, Args),
    Method(Box<E>, Method, Args),
    Attr(Box<E>, Method),
    Index(Box<E>, Box<E>),
    Slice(Box<[Option<E>; 3]>),
    List(Vec<E>),
    Tuple(Vec<E>),
    Set(Vec<E>),
    Dict(Vec<(Option<E>, E)>),
    Comp(Box<Comp>),
    /// its first source is worked out at once, the rest when somebody asks for the things
    Gen(Box<E>, Rc<Code>),
    Lambda(Rc<Def>),
    Star(Box<E>),
    Walrus(Place, Box<E>),
    Text(Vec<Piece>),
}
#[derive(Clone, Copy)]
pub enum C {
    Eq,
    Ne,
    Is,
    IsNot,
    In,
    NotIn,
    Order(Cmp),
}
pub struct Args {
    pub list: Vec<E>,
    pub named: Vec<(Option<Rc<str>>, E)>,
}
pub enum Piece {
    Text(String),
    Value(E, Option<char>, Vec<Piece>),
}
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    List,
    Set,
    Dict,
    Gen,
}
pub struct Comp {
    pub kind: Kind,
    pub line: u32,
    pub key: E,
    pub value: Option<E>,
    pub loops: Vec<Loop>,
    /// its own variables, which start empty each time
    pub own: Vec<Place>,
}
pub struct Loop {
    pub to: T,
    /// None for the first of a Gen
    pub from: Option<E>,
    pub ifs: Vec<E>,
}
pub struct T {
    pub line: u32,
    pub k: Target,
}
pub enum Target {
    Name(Place),
    Attr(E, Method),
    Index(E, E),
    /// the place of the one with the star
    Row(Vec<T>, Option<usize>),
}
pub struct S {
    pub line: u32,
    pub k: SK,
}
pub enum SK {
    Expr(E),
    Assign(Vec<T>, E),
    Return(Option<E>),
    If(E, Vec<S>, Vec<S>),
    While(E, Vec<S>, Vec<S>),
    For(T, E, Vec<S>, Vec<S>),
    Break,
    Continue,
    Pass,
    Def(Place, Rc<Def>),
    Delete(Vec<T>),
    Try { body: Vec<S>, handlers: Vec<(Option<E>, Vec<S>)>, orelse: Vec<S>, last: Vec<S> },
}
pub struct Def {
    pub code: Rc<Code>,
    /// of the last places
    pub defaults: Vec<E>,
    pub named_defaults: Vec<(usize, E)>,
    /// types written behind the arguments. Python works them out, so a mistake in them counts
    pub notes: Vec<E>,
}
pub enum Body {
    Steps(Vec<S>),
    Value(E),
    Gen(Comp),
}
#[derive(Default, Clone)]
pub struct Params {
    pub names: Vec<Rc<str>>,
    /// how many of them come only by place, and how many by place at all
    pub only: usize,
    pub places: usize,
    pub rest: bool,
    pub named_rest: bool,
}
pub struct Code {
    pub full: String,
    pub line: u32,
    pub params: Params,
    /// where the arguments go: the names, then *rest, then **rest
    pub into: Vec<Place>,
    pub slots: Vec<String>,
    pub cells: Vec<String>,
    /// name, and where the function around it has the box
    pub frees: Vec<(String, Place)>,
    pub body: Body,
}
pub struct Program {
    pub code: Rc<Code>,
    pub globals: Vec<String>,
    /// the place of step
    pub step: usize,
}

// --- checking ------------------------------------------------------------------
enum N<'a> {
    S(&'a Stmt),
    E(&'a Expr),
    Params(&'a Parameters),
    Param(&'a Parameter),
    Comp(&'a Comprehension),
    Handler(&'a ExceptHandler),
    Keyword(&'a Keyword),
    Value(&'a InterpolatedElement),
    Spec(&'a InterpolatedStringFormatSpec),
    /// the rest of an if, which counts as an if inside its else
    Elif(&'a [ElifElseClause]),
    Named(&'static str),
}
fn op(o: Operator) -> &'static str {
    match o {
        Operator::Add => "Add",
        Operator::Sub => "Sub",
        Operator::Mult => "Mult",
        Operator::MatMult => "MatMult",
        Operator::Div => "Div",
        Operator::Mod => "Mod",
        Operator::Pow => "Pow",
        Operator::LShift => "LShift",
        Operator::RShift => "RShift",
        Operator::BitOr => "BitOr",
        Operator::BitXor => "BitXor",
        Operator::BitAnd => "BitAnd",
        Operator::FloorDiv => "FloorDiv",
    }
}
/// The Python name of a part, the name it carries, and the parts in it in the order of Python's tree. So the first thing that is refused is the same one.
fn open<'a>(n: &N<'a>) -> (&'static str, Option<&'a str>, Vec<N<'a>>) {
    fn ss(b: &[Stmt]) -> impl Iterator<Item = N<'_>> {
        b.iter().map(N::S)
    }
    fn es(b: &[Expr]) -> impl Iterator<Item = N<'_>> {
        b.iter().map(N::E)
    }
    fn oe<'a>(e: &'a Option<Box<Expr>>) -> impl Iterator<Item = N<'a>> {
        e.iter().map(|e| N::E(e))
    }
    let mut v: Vec<N<'a>> = vec![];
    let mut own = None;
    let name = match n {
        N::Named(s) => s,
        N::S(s) => match s {
            Stmt::FunctionDef(f) => {
                v.push(N::Params(&f.parameters));
                v.extend(ss(&f.body));
                v.extend(f.decorator_list.iter().map(|d| N::E(&d.expression)));
                v.extend(oe(&f.returns));
                v.extend(f.type_params.iter().map(|_| N::Named("TypeVar")));
                own = Some(f.name.as_str());
                if f.is_async { "AsyncFunctionDef" } else { "FunctionDef" }
            }
            Stmt::ClassDef(_) => "ClassDef",
            Stmt::Return(r) => { v.extend(oe(&r.value)); "Return" }
            Stmt::Delete(d) => { v.extend(es(&d.targets)); "Delete" }
            Stmt::TypeAlias(_) => "TypeAlias",
            Stmt::Assign(a) => { v.extend(es(&a.targets)); v.push(N::E(&a.value)); "Assign" }
            Stmt::AugAssign(a) => { v.extend([N::E(&a.target), N::Named(op(a.op)), N::E(&a.value)]); "AugAssign" }
            Stmt::AnnAssign(a) => { v.extend([N::E(&a.target), N::E(&a.annotation)]); v.extend(oe(&a.value)); "AnnAssign" }
            Stmt::For(f) => { v.extend([N::E(&f.target), N::E(&f.iter)]); v.extend(ss(&f.body)); v.extend(ss(&f.orelse)); if f.is_async { "AsyncFor" } else { "For" } }
            Stmt::While(w) => { v.push(N::E(&w.test)); v.extend(ss(&w.body)); v.extend(ss(&w.orelse)); "While" }
            Stmt::If(i) => {
                v.push(N::E(&i.test));
                v.extend(ss(&i.body));
                match i.elif_else_clauses.first() { Some(c) if c.test.is_none() => v.extend(ss(&c.body)), Some(_) => v.push(N::Elif(&i.elif_else_clauses)), None => () }
                "If"
            }
            Stmt::With(w) => if w.is_async { "AsyncWith" } else { "With" },
            Stmt::Match(_) => "Match",
            Stmt::Raise(_) => "Raise",
            Stmt::Try(t) => { v.extend(ss(&t.body)); v.extend(t.handlers.iter().map(N::Handler)); v.extend(ss(&t.orelse)); v.extend(ss(&t.finalbody)); if t.is_star { "TryStar" } else { "Try" } }
            Stmt::Assert(_) => "Assert",
            Stmt::Import(_) => "Import",
            Stmt::ImportFrom(_) => "ImportFrom",
            Stmt::Global(_) => "Global",
            Stmt::Nonlocal(_) => "Nonlocal",
            Stmt::Expr(e) => { v.push(N::E(&e.value)); "Expr" }
            Stmt::Pass(_) => "Pass",
            Stmt::Break(_) => "Break",
            Stmt::Continue(_) => "Continue",
            Stmt::IpyEscapeCommand(_) => "Interactive",
        },
        N::Elif(c) => {
            if let Some((first, rest)) = c.split_first() {
                v.extend(first.test.iter().map(N::E));
                v.extend(ss(&first.body));
                match rest.first() { Some(c) if c.test.is_none() => v.extend(ss(&c.body)), Some(_) => v.push(N::Elif(rest)), None => () }
            }
            "If"
        }
        N::E(e) => match e {
            Expr::BoolOp(b) => { v.push(N::Named(if b.op == BoolOp::And { "And" } else { "Or" })); v.extend(es(&b.values)); "BoolOp" }
            Expr::Named(n) => { v.extend([N::E(&n.target), N::E(&n.value)]); "NamedExpr" }
            Expr::BinOp(b) => { v.extend([N::E(&b.left), N::Named(op(b.op)), N::E(&b.right)]); "BinOp" }
            Expr::UnaryOp(u) => { v.extend([N::Named(match u.op { UnaryOp::Invert => "Invert", UnaryOp::Not => "Not", UnaryOp::UAdd => "UAdd", UnaryOp::USub => "USub" }), N::E(&u.operand)]); "UnaryOp" }
            Expr::Lambda(l) => { v.extend(l.parameters.iter().map(|p| N::Params(p))); v.push(N::E(&l.body)); "Lambda" }
            Expr::If(i) => { v.extend([N::E(&i.test), N::E(&i.body), N::E(&i.orelse)]); "IfExp" }
            Expr::Dict(d) => { v.extend(d.items.iter().filter_map(|i| i.key.as_ref()).map(N::E)); v.extend(d.items.iter().map(|i| N::E(&i.value))); "Dict" }
            Expr::Set(s) => { v.extend(es(&s.elts)); "Set" }
            Expr::ListComp(c) => { v.push(N::E(&c.elt)); v.extend(c.generators.iter().map(N::Comp)); "ListComp" }
            Expr::SetComp(c) => { v.push(N::E(&c.elt)); v.extend(c.generators.iter().map(N::Comp)); "SetComp" }
            Expr::Generator(c) => { v.push(N::E(&c.elt)); v.extend(c.generators.iter().map(N::Comp)); "GeneratorExp" }
            Expr::DictComp(c) => { v.extend(oe(&c.key)); v.push(N::E(&c.value)); v.extend(c.generators.iter().map(N::Comp)); "DictComp" }
            Expr::Await(_) => "Await",
            Expr::Yield(_) => "Yield",
            Expr::YieldFrom(_) => "YieldFrom",
            Expr::Compare(c) => {
                v.extend(c.operands.first().map(N::E));
                v.extend(c.ops.iter().map(|o| N::Named(match o { CmpOp::Eq => "Eq", CmpOp::NotEq => "NotEq", CmpOp::Lt => "Lt", CmpOp::LtE => "LtE", CmpOp::Gt => "Gt", CmpOp::GtE => "GtE", CmpOp::Is => "Is", CmpOp::IsNot => "IsNot", CmpOp::In => "In", CmpOp::NotIn => "NotIn" })));
                v.extend(c.operands.iter().skip(1).map(N::E));
                "Compare"
            }
            Expr::Call(c) => { v.push(N::E(&c.func)); v.extend(es(&c.arguments.args)); v.extend(c.arguments.keywords.iter().map(N::Keyword)); "Call" }
            Expr::FString(f) => { v.extend(f.value.elements().filter_map(|e| if let InterpolatedStringElement::Interpolation(i) = e { Some(N::Value(i)) } else { None })); "JoinedStr" }
            Expr::TString(_) => "TemplateStr",
            Expr::StringLiteral(_) | Expr::BooleanLiteral(_) | Expr::NoneLiteral(_) | Expr::EllipsisLiteral(_) => "Constant",
            Expr::BytesLiteral(_) => "bytes",
            Expr::NumberLiteral(n) => if matches!(n.value, Number::Complex { .. }) { "complex numbers" } else { "Constant" },
            Expr::Attribute(a) => { v.push(N::E(&a.value)); "Attribute" }
            Expr::Subscript(s) => { v.extend([N::E(&s.value), N::E(&s.slice)]); "Subscript" }
            Expr::Starred(s) => { v.push(N::E(&s.value)); "Starred" }
            Expr::Name(n) => { own = Some(n.id.as_str()); "Name" }
            Expr::List(l) => { v.extend(es(&l.elts)); "List" }
            Expr::Tuple(t) => { v.extend(es(&t.elts)); "Tuple" }
            Expr::Slice(s) => { v.extend(oe(&s.lower)); v.extend(oe(&s.upper)); v.extend(oe(&s.step)); "Slice" }
            Expr::IpyEscapeCommand(_) => "Interactive",
        },
        N::Params(p) => {
            v.extend(p.posonlyargs.iter().chain(&p.args).map(|a| N::Param(&a.parameter)));
            v.extend(p.vararg.iter().map(|a| N::Param(a)));
            v.extend(p.kwonlyargs.iter().map(|a| N::Param(&a.parameter)));
            v.extend(p.kwonlyargs.iter().flat_map(|a| oe(&a.default)));
            v.extend(p.kwarg.iter().map(|a| N::Param(a)));
            v.extend(p.posonlyargs.iter().chain(&p.args).flat_map(|a| oe(&a.default)));
            "arguments"
        }
        N::Param(p) => { own = Some(p.name.as_str()); v.extend(oe(&p.annotation)); "arg" }
        N::Comp(c) => { v.extend([N::E(&c.target), N::E(&c.iter)]); v.extend(es(&c.ifs)); "comprehension" }
        N::Handler(ExceptHandler::ExceptHandler(h)) => { v.extend(oe(&h.type_)); own = h.name.as_ref().map(|n| n.as_str()); v.extend(ss(&h.body)); "ExceptHandler" }
        N::Keyword(k) => { own = k.arg.as_ref().map(|n| n.as_str()); v.push(N::E(&k.value)); "keyword" }
        N::Value(i) => { v.push(N::E(&i.expression)); v.extend(i.format_spec.iter().map(|s| N::Spec(s))); "FormattedValue" }
        N::Spec(s) => { v.extend(s.elements.iter().filter_map(|e| if let InterpolatedStringElement::Interpolation(i) = e { Some(N::Value(i)) } else { None })); "JoinedStr" }
    };
    (name, own, v)
}
/// Whether a width in {x:...} has three digits or more, also inside its own { }.
fn wide(s: &InterpolatedStringFormatSpec) -> bool {
    struct Look(bool);
    impl<'a> Visitor<'a> for Look {
        fn visit_expr(&mut self, e: &'a Expr) {
            let text = match e {
                Expr::Name(n) => n.id.to_string(),
                Expr::Attribute(a) => a.attr.to_string(),
                Expr::StringLiteral(s) => py::repr(s.value.to_str()),
                Expr::NumberLiteral(n) => match &n.value { Number::Int(i) => i.to_string(), Number::Float(f) => crate::format::float(*f), _ => String::new() },
                _ => String::new(),
            };
            self.0 |= re!(r"\d{3}").is_match(&text).unwrap_or(false);
            visitor::walk_expr(self, e);
        }
        fn visit_interpolated_string_element(&mut self, e: &'a InterpolatedStringElement) {
            if let InterpolatedStringElement::Literal(l) = e {
                self.0 |= re!(r"\d{3}").is_match(&py::repr(l)).unwrap_or(false);
            }
            visitor::walk_interpolated_string_element(self, e);
        }
    }
    let mut look = Look(false);
    s.elements.iter().for_each(|e| look.visit_interpolated_string_element(e));
    look.0
}
fn no<T>(why: impl Into<String>) -> Result<T, Fault> {
    Err(Fault::Failed(why.into()))
}

/// Checks every part of the code against a short list of what is allowed, and returns it ready to run.
pub fn compile(code: &str, known: &[&str]) -> Result<Program, Fault> {
    let code = code.trim();
    let code = re!(r"^```\w*\n|\n```$").replace_all(code, "");
    if code.len() > 64_000 {
        return no("a reflex cannot be that long");
    }
    let parsed = ruff_python_parser::parse_unchecked(&code, ParseOptions::from(Mode::Module).with_target_version(PythonVersion::PY312));
    if let Some(words) = syntax::error(&code, &parsed) {
        return no(format!("the reflex is not valid Python: {words}"));
    }
    let ruff_python_ast::Mod::Module(tree) = parsed.syntax() else { return no("a reflex needs a function step(s)") };
    let mut todo: VecDeque<N> = tree.body.iter().map(N::S).collect();
    while let Some(n) = todo.pop_front() {
        let (name, own, inside) = open(&n);
        if !NODES.contains(&format!(" {name} ")) {
            return no(format!("a reflex cannot use {name}"));
        }
        if let N::E(Expr::Attribute(a)) = n && Method::named(&a.attr).is_none() {
            return no(format!("a reflex cannot use .{}", a.attr));
        }
        if own.is_some_and(|n| n.contains("__")) {
            return no("a reflex cannot use names with __");
        }
        if let N::S(Stmt::FunctionDef(f)) = n && !f.decorator_list.is_empty() {
            return no("a reflex cannot use decorators");
        }
        if let N::Value(i) = n && i.format_spec.as_ref().is_some_and(|s| wide(s)) {
            return no("a reflex cannot write numbers that wide");
        }
        todo.extend(inside);
    }
    if !tree.body.iter().any(|s| matches!(s, Stmt::FunctionDef(f) if f.name.as_str() == "step")) {
        return no("a reflex needs a function step(s)");
    }
    let mut l = Lower { lines: syntax::Lines::new(&code), globals: known.iter().map(|s| s.to_string()).collect(), frames: vec![Frame::default()], scopes: vec![Scope::default()], loops: vec![0] };
    let made = l.module(&tree.body);
    let body = made.map_err(|(words, line)| Fault::Failed(format!("{words} (reflex, line {line})")))?;
    let step = l.global("step");
    let f = l.frames.remove(0);
    Ok(Program { code: Rc::new(Code { full: "<module>".into(), line: 1, params: Params::default(), into: vec![], slots: f.slots, cells: f.cells, frees: vec![], body: Body::Steps(body) }), globals: l.globals, step })
}

// --- names ---------------------------------------------------------------------
/// What a function does with its names: which ones it sets, and which ones functions inside it use.
#[derive(Default)]
struct Names {
    set: Vec<String>,
    /// with the places where they are declared
    global: HashMap<String, u32>,
    outer: HashMap<String, u32>,
    inner: HashSet<String>,
    /// for the order of global and use: true when it was set
    seen: HashMap<String, bool>,
    /// inside a list or set in brackets with for, whose names are its own
    comp: usize,
    /// inside a function in this one
    deep: usize,
    wrong: Option<(String, u32)>,
}
impl Names {
    fn add(&mut self, n: &str) {
        if self.deep == 0 {
            self.seen.insert(n.into(), true);
            if !self.set.iter().any(|s| s == n) {
                self.set.push(n.into());
            }
        }
    }
    fn fault(&mut self, words: String, at: u32) {
        self.wrong.get_or_insert((words, at));
    }
}
impl<'a> Visitor<'a> for Names {
    fn visit_stmt(&mut self, s: &'a Stmt) {
        match s {
            Stmt::FunctionDef(f) => {
                self.add(&f.name);
                self.visit_parameters(&f.parameters);
                f.returns.iter().for_each(|r| self.visit_annotation(r));
                self.deep += 1;
                visitor::walk_body(self, &f.body);
                self.deep -= 1;
            }
            Stmt::Global(_) | Stmt::Nonlocal(_) => {
                let (names, word) = match s { Stmt::Global(g) => (&g.names, "global"), Stmt::Nonlocal(n) => (&n.names, "nonlocal"), _ => return };
                for n in names {
                    if self.deep > 0 {
                        if word == "nonlocal" { self.inner.insert(n.to_string()); }
                        continue;
                    }
                    let at = u32::from(s.range().start());
                    match self.seen.get(n.as_str()) {
                        Some(true) => self.fault(format!("name '{n}' is assigned to before {word} declaration"), at),
                        Some(false) => self.fault(format!("name '{n}' is used prior to {word} declaration"), at),
                        None => (),
                    }
                    if word == "global" { self.global.insert(n.to_string(), at) } else { self.outer.insert(n.to_string(), at) };
                }
            }
            s => visitor::walk_stmt(self, s),
        }
    }
    fn visit_except_handler(&mut self, h: &'a ExceptHandler) {
        let ExceptHandler::ExceptHandler(e) = h;
        e.name.iter().for_each(|n| self.add(n));
        visitor::walk_except_handler(self, h);
    }
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Name(n) => {
                if self.deep > 0 {
                    self.inner.insert(n.id.to_string());
                } else if n.ctx != ExprContext::Load && self.comp == 0 {
                    self.add(&n.id);
                } else {
                    self.seen.entry(n.id.to_string()).or_insert(false);
                }
            }
            Expr::Named(n) => {
                if let Expr::Name(t) = &*n.target {
                    self.add(&t.id);
                    self.inner.extend((self.deep > 0).then(|| t.id.to_string()));
                }
                self.visit_expr(&n.value);
            }
            Expr::Lambda(l) => {
                l.parameters.iter().for_each(|p| self.visit_parameters(p));
                self.deep += 1;
                self.visit_expr(&l.body);
                self.deep -= 1;
            }
            Expr::Generator(_) => {
                // its names are its own, but one set with := belongs to the function around it
                struct Walrus<'b>(&'b mut Names);
                impl<'a> Visitor<'a> for Walrus<'_> {
                    fn visit_expr(&mut self, e: &'a Expr) {
                        if let Expr::Named(n) = e && let Expr::Name(t) = &*n.target { self.0.add(&t.id) }
                        if !matches!(e, Expr::Lambda(_)) { visitor::walk_expr(self, e) }
                    }
                }
                Walrus(self).visit_expr(e);
                self.deep += 1;
                visitor::walk_expr(self, e);
                self.deep -= 1;
            }
            Expr::ListComp(_) | Expr::SetComp(_) | Expr::DictComp(_) => {
                self.comp += 1;
                visitor::walk_expr(self, e);
                self.comp -= 1;
            }
            e => visitor::walk_expr(self, e),
        }
    }
}
fn targets(e: &Expr, out: &mut Vec<String>) {
    match e {
        Expr::Name(n) => out.push(n.id.to_string()),
        Expr::Tuple(t) => t.elts.iter().for_each(|e| targets(e, out)),
        Expr::List(t) => t.elts.iter().for_each(|e| targets(e, out)),
        Expr::Starred(s) => targets(&s.value, out),
        _ => (),
    }
}

#[derive(Default)]
struct Frame {
    slots: Vec<String>,
    cells: Vec<String>,
    frees: Vec<(String, Place)>,
    /// its first scope
    base: usize,
    full: String,
    gen_: bool,
}
#[derive(Default)]
struct Scope {
    vars: HashMap<String, Place>,
    global: HashSet<String>,
}
struct Lower {
    lines: syntax::Lines,
    globals: Vec<String>,
    frames: Vec<Frame>,
    scopes: Vec<Scope>,
    /// how many loops the code is in, for each function
    loops: Vec<usize>,
}
type Made<T> = Result<T, (String, u32)>;

impl Lower {
    fn global(&mut self, name: &str) -> usize {
        self.globals.iter().position(|g| g == name).unwrap_or_else(|| {
            self.globals.push(name.into());
            self.globals.len() - 1
        })
    }
    fn seek(&mut self, name: &str, frame: usize) -> Place {
        let to = self.frames.get(frame + 1).map_or(self.scopes.len(), |f| f.base);
        for s in self.scopes[self.frames[frame].base..to].iter().rev() {
            if let Some(p) = s.vars.get(name) {
                return *p;
            }
            if s.global.contains(name) {
                return Place::Global(self.global(name) as u32);
            }
        }
        if frame == 0 {
            return Place::Global(self.global(name) as u32);
        }
        if let Some(i) = self.frames[frame].frees.iter().position(|f| f.0 == name) {
            return Place::Free(i as u32);
        }
        match self.seek(name, frame - 1) {
            g @ Place::Global(_) => g,
            p => {
                self.frames[frame].frees.push((name.into(), p));
                Place::Free(self.frames[frame].frees.len() as u32 - 1)
            }
        }
    }
    fn place(&mut self, name: &str) -> Place {
        self.seek(name, self.frames.len() - 1)
    }
    /// Makes room for a variable in the function being read.
    fn new_var(&mut self, name: &str, boxed: bool) -> Place {
        let f = self.frames.last_mut().expect("a frame");
        let row = if boxed { &mut f.cells } else { &mut f.slots };
        row.push(name.into());
        let i = row.len() as u32 - 1;
        let p = if boxed { Place::Cell(i) } else { Place::Slot(i) };
        self.scopes.last_mut().expect("a scope").vars.insert(name.into(), p);
        p
    }
    fn line(&self, r: &impl Ranged) -> u32 {
        self.lines.at(u32::from(r.range().start()))
    }

    fn module(&mut self, body: &[Stmt]) -> Made<Vec<S>> {
        let mut n = Names::default();
        visitor::walk_body(&mut n, body);
        if let Some((words, at)) = n.wrong {
            return Err((words, self.lines.at(at)));
        }
        if !n.outer.is_empty() {
            return Err(("nonlocal declaration not allowed at module level".into(), body.iter().find(|s| matches!(s, Stmt::Nonlocal(_))).map_or(1, |s| self.line(s))));
        }
        self.block(body)
    }
    fn block(&mut self, body: &[Stmt]) -> Made<Vec<S>> {
        body.iter().map(|s| self.stmt(s)).collect::<Made<Vec<_>>>().map(|v| v.into_iter().flatten().collect())
    }
    fn in_loop(&mut self, body: &[Stmt]) -> Made<Vec<S>> {
        *self.loops.last_mut().expect("a function") += 1;
        let made = self.block(body);
        *self.loops.last_mut().expect("a function") -= 1;
        made
    }
    fn stmt(&mut self, s: &Stmt) -> Made<Vec<S>> {
        let line = self.line(s);
        let at_top = self.frames.len() == 1;
        let k = match s {
            Stmt::Expr(e) => SK::Expr(self.expr(&e.value)?),
            Stmt::Assign(a) => SK::Assign(a.targets.iter().map(|t| self.target(t)).collect::<Made<_>>()?, self.expr(&a.value)?),
            Stmt::AugAssign(a) => {
                let (left, right) = (self.expr(&a.target)?, self.expr(&a.value)?);
                SK::Assign(vec![self.target(&a.target)?], E { line, k: K::Bin(self.op(a.op, line)?, Box::new(left), Box::new(right)) })
            }
            Stmt::AnnAssign(a) => {
                let mut out = vec![];
                if let Some(v) = &a.value {
                    out.push(S { line, k: SK::Assign(vec![self.target(&a.target)?], self.expr(v)?) });
                }
                if at_top {
                    out.push(S { line, k: SK::Expr(self.expr(&a.annotation)?) });
                }
                return Ok(out);
            }
            Stmt::Return(r) => {
                if at_top {
                    return Err(("'return' outside function".into(), line));
                }
                SK::Return(r.value.as_ref().map(|v| self.expr(v)).transpose()?)
            }
            Stmt::Delete(d) => SK::Delete(d.targets.iter().map(|t| self.target(t)).collect::<Made<_>>()?),
            Stmt::For(f) => SK::For(self.target(&f.target)?, self.source(&f.iter)?, self.in_loop(&f.body)?, self.block(&f.orelse)?),
            Stmt::While(w) => SK::While(self.expr(&w.test)?, self.in_loop(&w.body)?, self.block(&w.orelse)?),
            Stmt::If(i) => {
                let (test, body) = (self.expr(&i.test)?, self.block(&i.body)?);
                SK::If(test, body, self.elif(&i.elif_else_clauses)?)
            }
            Stmt::Try(t) => {
                let body = self.block(&t.body)?;
                let mut handlers = vec![];
                for (i, ExceptHandler::ExceptHandler(h)) in t.handlers.iter().enumerate() {
                    if h.type_.is_none() && i + 1 < t.handlers.len() {
                        return Err(("default 'except:' must be last".into(), self.line(h)));
                    }
                    handlers.push((h.type_.as_ref().map(|e| self.expr(e)).transpose()?, self.block(&h.body)?));
                }
                SK::Try { body, handlers, orelse: self.block(&t.orelse)?, last: self.block(&t.finalbody)? }
            }
            Stmt::Break(_) | Stmt::Continue(_) if self.loops.last() == Some(&0) => {
                return Err((if matches!(s, Stmt::Break(_)) { "'break' outside loop" } else { "'continue' not properly in loop" }.into(), line));
            }
            Stmt::Break(_) => SK::Break,
            Stmt::Continue(_) => SK::Continue,
            Stmt::FunctionDef(f) => {
                let def = self.function(&f.name, Some(&f.parameters), f.returns.as_deref(), line, |l| Ok(Body::Steps(l.block(&f.body)?)), |n| visitor::walk_body(n, &f.body))?;
                SK::Def(self.place(&f.name), Rc::new(def))
            }
            _ => SK::Pass,
        };
        Ok(vec![S { line, k }])
    }
    fn elif(&mut self, c: &[ElifElseClause]) -> Made<Vec<S>> {
        let Some((first, rest)) = c.split_first() else { return Ok(vec![]) };
        let Some(test) = &first.test else { return self.block(&first.body) };
        let (test, body) = (self.expr(test)?, self.block(&first.body)?);
        Ok(vec![S { line: self.line(first), k: SK::If(test, body, self.elif(rest)?) }])
    }
    fn op(&self, o: Operator, line: u32) -> Made<Op> {
        Ok(match o {
            Operator::Add => Op::Add,
            Operator::Sub => Op::Sub,
            Operator::Mult => Op::Mult,
            Operator::Div => Op::Div,
            Operator::FloorDiv => Op::FloorDiv,
            Operator::Mod => Op::Mod,
            Operator::BitOr => Op::Or,
            Operator::BitAnd => Op::And,
            Operator::BitXor => Op::Xor,
            o => return Err((format!("a reflex cannot use {}", op(o)), line)), // refused before it gets here
        })
    }
    fn target(&mut self, e: &Expr) -> Made<T> {
        let line = self.line(e);
        let k = match e {
            Expr::Name(n) => Target::Name(self.place(&n.id)),
            Expr::Attribute(a) => Target::Attr(self.expr(&a.value)?, self.method(a)?),
            Expr::Subscript(s) => Target::Index(self.expr(&s.value)?, self.expr(&s.slice)?),
            Expr::Tuple(_) | Expr::List(_) => {
                let elts = match e { Expr::Tuple(t) => &t.elts, Expr::List(l) => &l.elts, _ => return Err(("invalid syntax".into(), line)) };
                let stars: Vec<usize> = elts.iter().enumerate().filter(|(_, e)| matches!(e, Expr::Starred(_))).map(|(i, _)| i).collect();
                if stars.len() > 1 {
                    return Err(("multiple starred expressions in assignment".into(), line));
                }
                Target::Row(elts.iter().map(|e| self.target(if let Expr::Starred(s) = e { &s.value } else { e })).collect::<Made<_>>()?, stars.first().copied())
            }
            Expr::Starred(_) => return Err(("starred assignment target must be in a list or tuple".into(), line)),
            _ => return Err(("invalid syntax".into(), line)),
        };
        Ok(T { line, k })
    }
    fn method(&self, a: &ruff_python_ast::ExprAttribute) -> Made<Method> {
        Method::named(&a.attr).ok_or_else(|| (format!("a reflex cannot use .{}", a.attr), self.line(a)))
    }
    /// Where a method stands when its call goes over several lines. Python names that line in an error
    fn end(&self, e: &Expr) -> u32 {
        self.lines.at(u32::from(e.range().end()).saturating_sub(1))
    }
    fn exprs(&mut self, v: &[Expr]) -> Made<Vec<E>> {
        v.iter().map(|e| match e {
            Expr::Starred(s) => Ok(E { line: self.line(e), k: K::Star(Box::new(self.expr(&s.value)?)) }),
            e => self.expr(e),
        }).collect()
    }
    /// What a for goes through. A set of constants keeps the order Python gives it.
    fn source(&mut self, e: &Expr) -> Made<E> {
        if let Expr::Set(s) = e && let Some(v) = s.elts.iter().map(constant).collect::<Option<Vec<_>>>() {
            return Ok(E { line: self.line(e), k: K::Frozen(v, false) });
        }
        self.expr(e)
    }
    fn boxed(&mut self, e: &Expr) -> Made<Box<E>> {
        self.expr(e).map(Box::new)
    }
    fn expr(&mut self, e: &Expr) -> Made<E> {
        let mut line = self.line(e);
        let k = match e {
            Expr::BoolOp(b) => {
                let v = self.exprs(&b.values)?;
                if b.op == BoolOp::And { K::And(v) } else { K::Or(v) }
            }
            Expr::Named(n) => {
                let v = self.boxed(&n.value)?;
                let Expr::Name(t) = &*n.target else { return Err(("cannot use assignment expressions with expression".into(), line)) };
                let top = self.frames.last().map_or(0, |f| f.base) + if self.frames.last().is_some_and(|f| f.gen_) { 0 } else { 1 };
                if self.scopes[top.min(self.scopes.len())..].iter().any(|s| s.vars.contains_key(t.id.as_str())) {
                    return Err((format!("assignment expression cannot rebind comprehension iteration variable '{}'", t.id), line));
                }
                K::Walrus(self.place(&t.id), v)
            }
            Expr::BinOp(b) => K::Bin(self.op(b.op, line)?, self.boxed(&b.left)?, self.boxed(&b.right)?),
            Expr::UnaryOp(u) => {
                let v = self.boxed(&u.operand)?;
                match u.op { UnaryOp::Not => K::Not(v), UnaryOp::UAdd => K::Pos(v), _ => K::Neg(v) }
            }
            Expr::Lambda(l) => {
                let def = self.function("<lambda>", l.parameters.as_deref(), None, line, |s| Ok(Body::Value(s.expr(&l.body)?)), |n| n.visit_expr(&l.body))?;
                K::Lambda(Rc::new(def))
            }
            Expr::If(i) => K::If(self.boxed(&i.test)?, self.boxed(&i.body)?, self.boxed(&i.orelse)?),
            Expr::Dict(d) => K::Dict(d.items.iter().map(|i| Ok((i.key.as_ref().map(|k| self.expr(k)).transpose()?, self.expr(&i.value)?))).collect::<Made<_>>()?),
            Expr::Set(s) => match s.elts.iter().map(constant).collect::<Option<Vec<_>>>() {
                Some(v) if v.len() > 2 => K::Frozen(v, true),
                _ => K::Set(self.exprs(&s.elts)?),
            },
            Expr::ListComp(c) => K::Comp(Box::new(self.comp(Kind::List, e, &c.elt, None, &c.generators, line)?)),
            Expr::SetComp(c) => K::Comp(Box::new(self.comp(Kind::Set, e, &c.elt, None, &c.generators, line)?)),
            Expr::DictComp(c) => {
                let Some(key) = &c.key else { return Err(("dict unpacking cannot be used in dict comprehension".into(), line)) };
                K::Comp(Box::new(self.comp(Kind::Dict, e, key, Some(&c.value), &c.generators, line)?))
            }
            Expr::Generator(g) => {
                let first = self.first(&g.generators, line)?;
                let full = self.inside("<genexpr>");
                self.frames.push(Frame { base: self.scopes.len(), full, gen_: true, ..Frame::default() });
                let made = self.comp(Kind::Gen, e, &g.elt, None, &g.generators, line);
                let f = self.frames.pop().expect("a frame");
                let code = Code { full: f.full, line, params: Params::default(), into: vec![], slots: f.slots, cells: f.cells, frees: f.frees, body: Body::Gen(made?) };
                K::Gen(Box::new(first), Rc::new(code))
            }
            Expr::Compare(c) => {
                let Some((first, rest)) = c.operands.split_first() else { return Err(("invalid syntax".into(), line)) };
                let ops = c.ops.iter().map(|o| match o {
                    CmpOp::Eq => C::Eq,
                    CmpOp::NotEq => C::Ne,
                    CmpOp::Lt => C::Order(Cmp::Lt),
                    CmpOp::LtE => C::Order(Cmp::Le),
                    CmpOp::Gt => C::Order(Cmp::Gt),
                    CmpOp::GtE => C::Order(Cmp::Ge),
                    CmpOp::Is => C::Is,
                    CmpOp::IsNot => C::IsNot,
                    CmpOp::In => C::In,
                    CmpOp::NotIn => C::NotIn,
                });
                K::Compare(self.boxed(first)?, ops.zip(rest).map(|(o, e)| Ok((o, self.expr(e)?))).collect::<Made<_>>()?)
            }
            Expr::Call(c) => {
                let plain = !c.arguments.args.iter().any(|a| matches!(a, Expr::Starred(_))) && c.arguments.keywords.iter().all(|k| k.arg.is_some());
                let mut names = HashSet::new();
                let mut named = vec![];
                for k in &c.arguments.keywords {
                    if let Some(a) = &k.arg && !names.insert(a.as_str()) {
                        return Err((format!("keyword argument repeated: {a}"), self.line(k)));
                    }
                    named.push((k.arg.as_ref().map(|a| Rc::from(a.as_str())), self.expr(&k.value)?));
                }
                let args = Args { list: self.exprs(&c.arguments.args)?, named };
                if let Expr::Attribute(a) = &*c.func {
                    if plain {
                        line = self.end(&c.func);
                    }
                    K::Method(self.boxed(&a.value)?, self.method(a)?, args)
                } else {
                    K::Call(self.boxed(&c.func)?, args)
                }
            }
            Expr::FString(f) => {
                let mut out = vec![];
                for p in f.value.iter() {
                    match p {
                        FStringPartRef::Literal(l) => out.push(Piece::Text(l.value.to_string())),
                        FStringPartRef::FString(f) => self.pieces(f.elements.iter(), &mut out)?,
                    }
                }
                K::Text(out)
            }
            Expr::Attribute(a) => {
                line = self.end(e);
                K::Attr(self.boxed(&a.value)?, self.method(a)?)
            }
            Expr::Subscript(s) => K::Index(self.boxed(&s.value)?, self.boxed(&s.slice)?),
            Expr::Starred(_) => return Err(("can't use starred expression here".into(), line)),
            Expr::Name(n) => K::Get(self.place(&n.id)),
            Expr::List(l) => K::List(self.exprs(&l.elts)?),
            Expr::Tuple(t) => match constant(e) {
                Some(v) => K::Const(v),
                None => K::Tuple(self.exprs(&t.elts)?),
            },
            Expr::Slice(s) => K::Slice(Box::new([&s.lower, &s.upper, &s.step].map(|p| p.as_ref().map(|e| self.expr(e))).into_iter().map(Option::transpose).collect::<Made<Vec<_>>>()?.try_into().map_err(|_| ("invalid syntax".to_string(), line))?)),
            e => match constant(e) {
                Some(v) => K::Const(v),
                None => return Err(("invalid syntax".into(), line)),
            },
        };
        Ok(E { line, k })
    }
    fn pieces<'a>(&mut self, elements: impl Iterator<Item = &'a InterpolatedStringElement>, out: &mut Vec<Piece>) -> Made<()> {
        for e in elements {
            match e {
                InterpolatedStringElement::Literal(l) => out.push(Piece::Text(l.value.to_string())),
                InterpolatedStringElement::Interpolation(i) => {
                    let mut conversion = i.conversion.to_char();
                    if let Some(d) = &i.debug_text {
                        out.push(Piece::Text(format!("{}{}{}", d.leading(), d.expression(), d.trailing())));
                        conversion = conversion.or(i.format_spec.is_none().then_some('r'));
                    }
                    let mut spec = vec![];
                    if let Some(s) = &i.format_spec {
                        self.pieces(s.elements.iter(), &mut spec)?;
                    }
                    out.push(Piece::Value(self.expr(&i.expression)?, conversion, spec));
                }
            }
        }
        Ok(())
    }
    /// The first source of a comprehension belongs to the code around it.
    fn first(&mut self, g: &[Comprehension], line: u32) -> Made<E> {
        if g.iter().any(|g| g.is_async) {
            return Err(("asynchronous comprehension outside of an asynchronous function".into(), line));
        }
        self.source(&g[0].iter)
    }
    fn comp(&mut self, kind: Kind, whole: &Expr, key: &Expr, value: Option<&Expr>, g: &[Comprehension], line: u32) -> Made<Comp> {
        let first = if kind == Kind::Gen { None } else { Some(self.first(g, line)?) };
        // which of its own variables do functions inside it use?
        let mut names = Names::default();
        visitor::walk_expr(&mut names, whole);
        let mut own = vec![];
        g.iter().for_each(|c| targets(&c.target, &mut own));
        self.scopes.push(Scope::default());
        let mut places: Vec<Place> = vec![];
        for n in own {
            if !self.scopes.last().is_some_and(|s| s.vars.contains_key(&n)) {
                places.push(self.new_var(&n, names.inner.contains(&n)));
            }
        }
        let made = (|| {
            let mut loops = vec![];
            for (i, c) in g.iter().enumerate() {
                let to = self.target(&c.target)?;
                let from = if i == 0 { None } else { Some(self.expr(&c.iter)?) };
                loops.push(Loop { to, from, ifs: self.exprs(&c.ifs)? });
            }
            Ok(Comp { kind, line, key: self.expr(key)?, value: value.map(|v| self.expr(v)).transpose()?, loops, own: places })
        })();
        self.scopes.pop();
        made.map(|mut c| { c.loops[0].from = first; c })
    }
    fn inside(&self, name: &str) -> String {
        let f = self.frames.last().expect("a frame");
        if self.frames.len() == 1 { name.into() } else { format!("{}{}.{name}", f.full, if f.gen_ { "" } else { ".<locals>" }) }
    }
    fn function(&mut self, name: &str, params: Option<&Parameters>, returns: Option<&Expr>, line: u32, body: impl FnOnce(&mut Self) -> Made<Body>, look: impl FnOnce(&mut Names)) -> Made<Def> {
        let none = Parameters::default();
        let p = params.unwrap_or(&none);
        let by_place = || p.posonlyargs.iter().chain(&p.args);
        let defaults = by_place().filter_map(|a| a.default.as_ref()).map(|d| self.expr(d)).collect::<Made<Vec<_>>>()?;
        let count = p.posonlyargs.len() + p.args.len();
        let named_defaults = p.kwonlyargs.iter().enumerate().filter_map(|(i, a)| a.default.as_ref().map(|d| (count + i, d))).map(|(i, d)| Ok((i, self.expr(d)?))).collect::<Made<Vec<_>>>()?;
        let all: Vec<&Parameter> = by_place().chain(&p.kwonlyargs).map(|a| &a.parameter).chain(p.vararg.as_deref()).chain(p.kwarg.as_deref()).collect();
        let note_order = p.args.iter().chain(&p.posonlyargs).map(|a| &a.parameter).chain(p.vararg.as_deref()).chain(p.kwonlyargs.iter().map(|a| &a.parameter)).chain(p.kwarg.as_deref());
        let notes = note_order.filter_map(|a| a.annotation.as_deref()).chain(returns).map(|e| self.expr(e)).collect::<Made<Vec<_>>>()?;

        let mut n = Names::default();
        look(&mut n);
        for (i, a) in all.iter().enumerate() {
            if all[..i].iter().any(|o| o.name.as_str() == a.name.as_str()) {
                return Err((format!("duplicate argument '{}' in function definition", a.name), line));
            }
        }
        for (names, word) in [(&n.global, "global"), (&n.outer, "nonlocal")] {
            if let Some((a, at)) = all.iter().find_map(|a| names.get(a.name.as_str()).map(|at| (a, *at))) {
                return Err((format!("name '{}' is parameter and {word}", a.name), self.lines.at(at)));
            }
        }
        if let Some((words, at)) = n.wrong {
            return Err((words, self.lines.at(at)));
        }
        if let Some(b) = n.global.keys().find(|g| n.outer.contains_key(*g)) {
            return Err((format!("name '{b}' is nonlocal and global"), line));
        }
        let full = if self.scopes.last().is_some_and(|s| s.global.contains(name)) { name.into() } else { self.inside(name) };
        self.frames.push(Frame { base: self.scopes.len(), full, ..Frame::default() });
        self.scopes.push(Scope { global: n.global.keys().cloned().collect(), ..Scope::default() });
        self.loops.push(0);
        let into: Vec<Place> = all.iter().map(|a| self.new_var(&a.name, n.inner.contains(a.name.as_str()))).collect();
        for s in &n.set {
            if !n.global.contains_key(s) && !n.outer.contains_key(s) && !self.scopes.last().is_some_and(|c| c.vars.contains_key(s)) {
                self.new_var(s, n.inner.contains(s));
            }
        }
        let made = (|| {
            for (o, at) in &n.outer {
                if matches!(self.place(o), Place::Global(_)) {
                    return Err((format!("no binding for nonlocal '{o}' found"), self.lines.at(*at)));
                }
            }
            body(self)
        })();
        self.loops.pop();
        self.scopes.pop();
        let f = self.frames.pop().expect("a frame");
        let params = Params { names: all[..count + p.kwonlyargs.len()].iter().map(|a| Rc::from(a.name.as_str())).collect(), only: p.posonlyargs.len(), places: count, rest: p.vararg.is_some(), named_rest: p.kwarg.is_some() };
        Ok(Def { code: Rc::new(Code { full: f.full, line, params, into, slots: f.slots, cells: f.cells, frees: f.frees, body: made? }), defaults, named_defaults, notes })
    }
}
/// The value of something that is always the same
fn constant(e: &Expr) -> Option<Value> {
    Some(match e {
        Expr::StringLiteral(s) => s.value.to_str().into(),
        Expr::BooleanLiteral(b) => Value::Bool(b.value),
        Expr::NoneLiteral(_) => Value::None,
        Expr::EllipsisLiteral(_) => Value::Dots,
        Expr::NumberLiteral(n) => match &n.value {
            Number::Int(i) => i.as_i64().map(Value::Int).or_else(|| to_int(&i.to_string().as_str().into(), Some(0)).ok())?,
            Number::Float(x) => Value::Float(*x),
            Number::Complex { .. } => return None,
        },
        Expr::UnaryOp(u) if u.op == UnaryOp::USub && matches!(&*u.operand, Expr::NumberLiteral(_)) => negative(&constant(&u.operand)?).ok()?,
        Expr::Tuple(t) => Value::tuple(t.elts.iter().map(constant).collect::<Option<_>>()?),
        _ => return None,
    })
}
