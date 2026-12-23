//! Runs a checked program. It can reach nothing but its own values and what Reflex hands it. Every round of a loop and every call is counted, so no reflex can hang.
use std::cell::RefCell;
use std::rc::Rc;

use crate::Reflex;
use crate::code::{Args, Body, C, Code, Comp, Def, E, K, Kind as Made, Loop, Params, Piece, Place, Program, S, SK, T, Target};
use crate::format::format;
use crate::ops::{self, Op, key, truth, type_name};
use crate::set::Set;
use crate::value::{Dict, Iter, Key, Kind, List, Map, Method, Native, Range, Result, SetCell, Stop, Tuple, Ty, Value, Var, View, raise, refused, var, wrong};

/// Python allows a thousand calls inside each other, and some are taken before a reflex starts.
const DEEPEST: u32 = 993;

pub struct Func {
    pub code: Rc<Code>,
    defaults: Vec<Value>,
    named_defaults: Vec<(usize, Value)>,
    frees: Vec<Rc<Var>>,
    /// step.count = 1
    notes: RefCell<Vec<(Method, Value)>>,
}
impl Func {
    /// Lets go of what was written onto it.
    pub fn forget(&self) -> impl Iterator<Item = Value> {
        self.notes.take().into_iter().map(|n| n.1)
    }
}
impl Drop for Func {
    fn drop(&mut self) {
        let named = std::mem::take(&mut self.named_defaults).into_iter().map(|n| n.1);
        crate::value::bury(std::mem::take(&mut self.defaults).into_iter().chain(named).chain(self.forget()));
    }
}
pub struct Frame {
    slots: Vec<Option<Value>>,
    cells: Vec<Rc<Var>>,
    frees: Vec<Rc<Var>>,
    code: Rc<Code>,
}
impl Frame {
    pub fn new(code: &Rc<Code>, frees: Vec<Rc<Var>>) -> Self {
        Self { slots: vec![None; code.slots.len()], cells: code.cells.iter().map(|_| var()).collect(), frees, code: code.clone() }
    }
}
enum Flow {
    Next,
    Break,
    Continue,
    Return(Value),
}

/// Something that hands out one thing after the other.
pub enum It {
    Done,
    List(Rc<List>, usize),
    Tuple(Rc<Tuple>, usize),
    Str(Rc<String>, usize),
    Range(Range, i64),
    /// how many it had at the start
    Dict(Rc<Dict>, View, usize, usize),
    Set(Rc<SetCell>, usize, usize),
    /// from the end, and what Python calls it
    Back(Value, usize, &'static str),
    Enumerate(Box<It>, Value),
    Zip(Vec<It>, bool),
    Gen(Box<Gen>),
    Shared(Rc<Iter>),
}
pub struct Gen {
    frame: Frame,
    /// one for each for that has begun
    going: Vec<It>,
}
impl It {
    pub fn name(&self) -> &'static str {
        match self {
            It::Back(_, _, s) => s,
            It::Enumerate(..) => "enumerate",
            It::Zip(..) => "zip",
            _ => "generator",
        }
    }
    /// What it still holds, for throwing it away one after the other
    pub fn into_values(self, out: &mut Vec<Value>) {
        match self {
            It::Shared(i) => out.push(Value::Iter(i)),
            It::Enumerate(i, _) => i.into_values(out),
            It::Zip(v, _) => v.into_iter().for_each(|i| i.into_values(out)),
            It::Gen(g) => {
                g.going.into_iter().for_each(|i| i.into_values(out));
                out.extend(g.frame.slots.into_iter().flatten());
            }
            It::Back(v, ..) => out.push(v),
            It::List(l, _) => out.push(Value::List(l)),
            It::Tuple(t, _) => out.push(Value::Tuple(t)),
            _ => (),
        }
    }
}
/// Everything in a list, tuple, dict and so on. None when it cannot be stepped through, or only by running code
pub fn things(v: &Value) -> Result<Option<Vec<Value>>> {
    Ok(Some(match v {
        Value::List(l) => l.0.borrow().clone(),
        Value::Tuple(t) => t.0.clone(),
        Value::Str(s) => s.chars().map(|c| c.to_string().into()).collect(),
        Value::Dict(d) => ops::view(d, View::Keys),
        Value::View(d, w) => ops::view(d, *w),
        Value::Set(s) => s.0.borrow().keys().map(|k| k.0.clone()).collect(),
        Value::Range(r) => {
            if r.len() > 50_000_000 {
                return raise(Kind::MemoryError, "");
            }
            (0..r.len()).map(|i| r.at(i)).collect()
        }
        _ => return Ok(None),
    }))
}

pub struct Interp<'a, 'r> {
    pub r: &'a mut Reflex<'r>,
    globals: Vec<Option<Value>>,
    /// what a name means when the code has not set it
    known: Vec<Option<Value>>,
    names: Vec<String>,
    depth: u32,
    /// the edges of the player. The code can change them, and gap() goes by that
    me: Value,
}
fn unset<T>(name: &str) -> Result<T> {
    raise(Kind::UnboundLocalError, format!("cannot access local variable '{name}' where it is not associated with a value"))
}
/// Notes the line where something went wrong, unless one deeper inside is known.
fn at<T>(r: Result<T>, line: u32) -> Result<T> {
    r.map_err(|mut s| {
        if let Stop::Raise(_, _, l) = &mut *s && *l == 0 {
            *l = line;
        }
        s
    })
}
/// Behind Python's own code between two parts of the reflex the line inside does not count.
fn hidden<T>(r: Result<T>) -> Result<T> {
    r.map_err(|mut s| {
        if let Stop::Raise(_, _, l) = &mut *s {
            *l = 0;
        }
        s
    })
}

impl Drop for Interp<'_, '_> {
    fn drop(&mut self) {
        crate::value::end();
    }
}
impl<'a, 'r> Interp<'a, 'r> {
    /// `known`: the names a reflex can use, for the same places as in compile().
    pub fn new(r: &'a mut Reflex<'r>, p: &Program, known: Vec<Value>, me: Value) -> Self {
        let mut known: Vec<Option<Value>> = known.into_iter().map(Some).collect();
        known.resize(p.globals.len(), None);
        Self { r, globals: vec![None; p.globals.len()], known, names: p.globals.clone(), depth: 0, me }
    }
    pub fn module(&mut self, p: &Program) -> Result<()> {
        let mut f = Frame::new(&p.code, vec![]);
        match &p.code.body {
            Body::Steps(b) => self.block(b, &mut f).map(|_| ()),
            _ => Ok(()),
        }
    }
    /// step(state)
    pub fn step(&mut self, p: &Program, state: &Value) -> Result {
        match self.globals[p.step].clone() {
            Some(step) => self.call(&step, vec![state.clone()], vec![]),
            None => raise(Kind::KeyError, "'step'"),
        }
    }
    pub fn follow(&mut self) {
        if let (Some(old), Value::List(l)) = (self.r.me, &self.me) {
            let l = l.0.borrow();
            self.r.me = Some([0, 1, 2, 3].map(|i| l.get(i).and_then(|v| crate::format::to_float(v).ok()).unwrap_or(old[i])));
        }
    }
    pub fn round(&mut self) -> Result<()> {
        self.r.rounds += 1;
        if self.r.rounds > 200_000 || self.r.rounds.is_multiple_of(200) && self.r.now() - self.r.at > 1.5 {
            self.r.rounds = 200_000; // it stays over, also when the code catches this
            return refused("one call of step takes too long");
        }
        Ok(())
    }

    // --- variables ------------------------------------------------------------
    fn load(&self, p: Place, f: &Frame) -> Result {
        match p {
            Place::Slot(i) => f.slots[i as usize].clone().map_or_else(|| unset(&f.code.slots[i as usize]), Ok),
            Place::Cell(i) => f.cells[i as usize].0.borrow().clone().map_or_else(|| unset(&f.code.cells[i as usize]), Ok),
            Place::Free(i) => f.frees[i as usize].0.borrow().clone().map_or_else(|| raise(Kind::NameError, format!("cannot access free variable '{}' where it is not associated with a value in enclosing scope", f.code.frees[i as usize].0)), Ok),
            Place::Global(i) => self.globals[i as usize].as_ref().or(self.known[i as usize].as_ref()).cloned().map_or_else(|| raise(Kind::NameError, format!("name '{}' is not defined", self.names[i as usize])), Ok),
        }
    }
    fn set(&mut self, p: Place, f: &mut Frame, v: Option<Value>) -> Option<Value> {
        match p {
            Place::Slot(i) => std::mem::replace(&mut f.slots[i as usize], v),
            Place::Cell(i) => f.cells[i as usize].0.replace(v),
            Place::Free(i) => f.frees[i as usize].0.replace(v),
            Place::Global(i) => std::mem::replace(&mut self.globals[i as usize], v),
        }
    }
    fn assign(&mut self, t: &T, v: Value, f: &mut Frame) -> Result<()> {
        let done = match &t.k {
            Target::Name(p) => {
                self.set(*p, f, Some(v));
                Ok(())
            }
            Target::Index(o, i) => {
                let (o, i) = (self.eval(o, f)?, self.eval(i, f)?);
                let v = if matches!((&i, &v), (Value::Slice(_), Value::Iter(_))) { Value::list(at(self.collect(&v), t.line)?) } else { v };
                ops::put(&o, &i, v)
            }
            Target::Attr(o, m) => match self.eval(o, f)? {
                Value::Func(o) => {
                    let mut n = o.notes.borrow_mut();
                    n.retain(|n| n.0 != *m);
                    n.push((*m, v));
                    Ok(())
                }
                o => self.fixed(&o, *m),
            },
            Target::Row(ts, star) => at(self.unpack(&v, ts.len(), *star), t.line).and_then(|vs| ts.iter().zip(vs).try_for_each(|(t, v)| self.assign(t, v, f))),
        };
        at(done, t.line)
    }
    fn fixed<T>(&self, o: &Value, m: Method) -> Result<T> {
        if let Value::Type(t) = o {
            return wrong(format!("cannot set '{}' attribute of immutable type '{}'", m.name(), t.name()));
        }
        raise(Kind::AttributeError, if has(o, m) { format!("'{}' object attribute '{}' is read-only", type_name(o), m.name()) } else { format!("'{}' object has no attribute '{}'", type_name(o), m.name()) })
    }
    fn unpack(&mut self, v: &Value, n: usize, star: Option<usize>) -> Result<Vec<Value>> {
        let mut out = vec![];
        let mut it = match self.iter(v) {
            Ok(i) => i,
            Err(_) => return wrong(format!("cannot unpack non-iterable {} object", type_name(v))),
        };
        let first = star.unwrap_or(n);
        while out.len() < first {
            match self.next(&mut it)? {
                Some(v) => out.push(v),
                None => return raise(Kind::ValueError, format!("not enough values to unpack (expected {}{}, got {})", if star.is_some() { "at least " } else { "" }, if star.is_some() { n - 1 } else { n }, out.len())),
            }
        }
        if star.is_none() {
            return if self.next(&mut it)?.is_some() { raise(Kind::ValueError, format!("too many values to unpack (expected {n})")) } else { Ok(out) };
        }
        let mut rest = vec![];
        while let Some(v) = self.next(&mut it)? {
            rest.push(v);
        }
        let after = n - 1 - first;
        if rest.len() < after {
            return raise(Kind::ValueError, format!("not enough values to unpack (expected at least {}, got {})", n - 1, first + rest.len()));
        }
        let end = rest.split_off(rest.len() - after);
        out.push(Value::list(rest));
        out.extend(end);
        Ok(out)
    }
    fn delete(&mut self, t: &T, f: &mut Frame) -> Result<()> {
        let done = match &t.k {
            Target::Name(p) => {
                if self.set(*p, f, None).is_some() {
                    return Ok(());
                }
                match p {
                    Place::Global(i) => raise(Kind::NameError, format!("name '{}' is not defined", self.names[*i as usize])),
                    p => self.load(*p, f).map(|_| ()),
                }
            }
            Target::Index(o, i) => {
                let (o, i) = (self.eval(o, f)?, self.eval(i, f)?);
                ops::delete(&o, &i)
            }
            Target::Attr(o, m) => match self.eval(o, f)? {
                Value::Func(o) if o.notes.borrow().iter().any(|n| n.0 == *m) => {
                    o.notes.borrow_mut().retain(|n| n.0 != *m);
                    Ok(())
                }
                o => self.fixed(&o, *m),
            },
            Target::Row(ts, _) => ts.iter().try_for_each(|t| self.delete(t, f)),
        };
        at(done, t.line)
    }

    // --- statements -----------------------------------------------------------
    fn block(&mut self, b: &[S], f: &mut Frame) -> Result<Flow> {
        for s in b {
            match self.stmt(s, f) {
                Ok(Flow::Next) => (),
                Ok(other) => return Ok(other),
                Err(e) => return at(Err(e), s.line),
            }
        }
        Ok(Flow::Next)
    }
    fn stmt(&mut self, s: &S, f: &mut Frame) -> Result<Flow> {
        match &s.k {
            SK::Expr(e) => {
                self.eval(e, f)?;
            }
            SK::Assign(ts, e) => {
                let v = self.eval(e, f)?;
                let Some((last, first)) = ts.split_last() else { return Ok(Flow::Next) };
                for t in first {
                    self.assign(t, v.clone(), f)?;
                }
                self.assign(last, v, f)?;
            }
            SK::If(test, yes, no) => return if truth(&self.eval(test, f)?) { self.block(yes, f) } else { self.block(no, f) },
            SK::Return(e) => return Ok(Flow::Return(e.as_ref().map_or(Ok(Value::None), |e| self.eval(e, f))?)),
            SK::For(to, from, body, orelse) => {
                let v = self.eval(from, f)?;
                let mut it = at(self.iter(&v), from.line)?;
                drop(v);
                while let Some(v) = at(self.next(&mut it), from.line)? {
                    self.assign(to, v, f)?;
                    self.round()?;
                    match self.block(body, f)? {
                        Flow::Break => return Ok(Flow::Next),
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        _ => (),
                    }
                }
                return self.block(orelse, f);
            }
            SK::While(test, body, orelse) => {
                while truth(&self.eval(test, f)?) {
                    self.round()?;
                    match self.block(body, f)? {
                        Flow::Break => return Ok(Flow::Next),
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        _ => (),
                    }
                }
                return self.block(orelse, f);
            }
            SK::Break => return Ok(Flow::Break),
            SK::Continue => return Ok(Flow::Continue),
            SK::Pass => (),
            SK::Def(p, d) => {
                let v = self.define(d, f)?;
                self.set(*p, f, Some(v));
            }
            SK::Delete(ts) => ts.iter().try_for_each(|t| self.delete(t, f))?,
            SK::Try { body, handlers, orelse, last } => {
                let mut end = self.block(body, f);
                if let Ok(Flow::Next) = end {
                    end = self.block(orelse, f);
                } else if end.is_err() {
                    for (kind, body) in handlers {
                        let Some(kind) = kind else {
                            end = self.block(body, f);
                            break;
                        };
                        // a reflex cannot name any kind of error, so this always goes wrong, as in Python
                        match self.eval(kind, f) {
                            Err(e) => { end = Err(e); break }
                            Ok(Value::Tuple(t)) if t.0.is_empty() => (),
                            Ok(_) => { end = at(wrong("catching classes that do not inherit from BaseException is not allowed"), kind.line); break }
                        }
                    }
                }
                return match self.block(last, f)? { Flow::Next => end, other => Ok(other) };
            }
        }
        Ok(Flow::Next)
    }
    fn define(&mut self, d: &Rc<Def>, f: &mut Frame) -> Result {
        let defaults = d.defaults.iter().map(|e| self.eval(e, f)).collect::<Result<_>>()?;
        let named_defaults = d.named_defaults.iter().map(|(i, e)| Ok((*i, self.eval(e, f)?))).collect::<Result<_>>()?;
        for n in &d.notes {
            self.eval(n, f)?;
        }
        Ok(Value::func(Func { code: d.code.clone(), defaults, named_defaults, frees: boxes(&d.code, f), notes: RefCell::default() }))
    }

    // --- expressions ----------------------------------------------------------
    fn eval(&mut self, e: &E, f: &mut Frame) -> Result {
        match self.value(e, f) {
            Ok(v) => Ok(v),
            Err(s) => at(Err(s), e.line),
        }
    }
    fn many(&mut self, es: &[E], f: &mut Frame) -> Result<Vec<Value>> {
        let mut out = Vec::with_capacity(es.len());
        for e in es {
            if let K::Star(s) = &e.k {
                let v = self.eval(s, f)?;
                match self.iter(&v) {
                    Ok(_) => out.extend(self.collect(&v)?),
                    Err(_) => return at(wrong(format!("Value after * must be an iterable, not {}", type_name(&v))), e.line),
                }
            } else {
                out.push(self.eval(e, f)?);
            }
        }
        Ok(out)
    }
    fn value(&mut self, e: &E, f: &mut Frame) -> Result {
        Ok(match &e.k {
            K::Const(v) => v.clone(),
            K::Get(Place::Slot(i)) if f.slots[*i as usize].is_some() => f.slots[*i as usize].clone().unwrap_or(Value::None),
            K::Get(p) => self.load(*p, f)?,
            K::Bin(op, a, b) => {
                if self.depth + 2 > DEEPEST && matches!(op, Op::Add | Op::Mult) {
                    return raise(Kind::RecursionError, "maximum recursion depth exceeded"); // Python calls its own check here
                }
                let (mut a, mut b) = (self.eval(a, f)?, self.eval(b, f)?);
                if matches!((&a, &b), (Value::View(..), Value::Iter(_)) | (Value::Iter(_), Value::View(..))) && matches!(op, Op::Or | Op::And | Op::Xor | Op::Sub) {
                    (a, b) = (self.listed(a)?, self.listed(b)?);
                }
                ops::binary(*op, &a, &b)?
            }
            K::Not(v) => Value::Bool(!truth(&self.eval(v, f)?)),
            K::Neg(v) => ops::negative(&self.eval(v, f)?)?,
            K::Pos(v) => ops::positive(&self.eval(v, f)?)?,
            K::And(vs) | K::Or(vs) => {
                let stop = matches!(e.k, K::Or(_));
                let mut v = Value::None;
                for e in vs {
                    v = self.eval(e, f)?;
                    if truth(&v) == stop {
                        break;
                    }
                }
                v
            }
            K::If(test, yes, no) => if truth(&self.eval(test, f)?) { self.eval(yes, f)? } else { self.eval(no, f)? },
            K::Compare(first, rest) => {
                let mut a = self.eval(first, f)?;
                let mut out = true;
                for (c, b) in rest {
                    let b = self.eval(b, f)?;
                    out = match c {
                        C::Eq => ops::eq(&a, &b)?,
                        C::Ne => !ops::eq(&a, &b)?,
                        C::Is => ops::is(&a, &b),
                        C::IsNot => !ops::is(&a, &b),
                        C::In => self.within(&a, &b)?,
                        C::NotIn => !self.within(&a, &b)?,
                        C::Order(o) => ops::compare(*o, &a, &b)?,
                    };
                    if !out {
                        break;
                    }
                    a = b;
                }
                Value::Bool(out)
            }
            K::Call(what, args) => {
                let what = self.eval(what, f)?;
                let (list, named) = self.args(args, f, &what)?;
                self.call(&what, list, named)?
            }
            K::Method(of, m, args) => {
                let of = self.eval(of, f)?;
                if !has(&of, *m) || matches!(of, Value::Func(_) | Value::Type(_)) {
                    let what = self.attribute(&of, *m)?;
                    let (list, named) = self.args(args, f, &what)?;
                    return self.call(&what, list, named);
                }
                let (list, named) = self.args(args, f, &Value::None)?;
                self.method(&of, *m, list, named)?
            }
            K::Attr(of, m) => {
                let of = self.eval(of, f)?;
                self.attribute(&of, *m)?
            }
            K::Index(of, i) => {
                let (of, i) = (self.eval(of, f)?, self.eval(i, f)?);
                ops::get(&of, &i)?
            }
            K::Slice(p) => {
                let mut part = |e: &Option<E>| e.as_ref().map_or(Ok(Value::None), |e| self.eval(e, f));
                Value::Slice(Rc::new([part(&p[0])?, part(&p[1])?, part(&p[2])?]))
            }
            K::List(es) => Value::list(self.many(es, f)?),
            K::Tuple(es) => Value::tuple(self.many(es, f)?),
            K::Set(es) => {
                let mut s = Set::default();
                for v in self.many(es, f)? {
                    s.add(key(&v)?);
                }
                Value::set(s)
            }
            K::Frozen(vs, shown) => {
                // Python builds it when it reads the code and copies it once more. A for goes through that, elsewhere a new set is filled from it
                let (mut a, mut b, mut c) = (Set::default(), Set::default(), Set::default());
                for v in vs {
                    a.add(key(v)?);
                }
                a.keys().for_each(|k| b.add(k.clone()));
                if *shown {
                    c.merge(&b);
                }
                Value::set(if *shown { c } else { b })
            }
            K::Dict(items) => {
                let mut d = Map::default();
                for (k, v) in items {
                    match k {
                        Some(k) => {
                            let (k, v) = (self.eval(k, f)?, self.eval(v, f)?);
                            d.insert(key(&k)?, v);
                        }
                        None => match self.eval(v, f)? {
                            Value::Dict(o) => ops::merge(&mut d, &o.0.borrow()),
                            o => return wrong(format!("'{}' object is not a mapping", type_name(&o))),
                        },
                    }
                }
                Value::dict(d)
            }
            K::Comp(c) => self.comp(c, f)?,
            K::Gen(first, code) => {
                let v = self.eval(first, f)?;
                let it = self.each(&v)?;
                Value::iter(It::Gen(Box::new(Gen { frame: Frame::new(code, boxes(code, f)), going: vec![it] })))
            }
            K::Lambda(d) => self.define(d, f)?,
            K::Star(_) => return wrong("can't use starred expression here"),
            K::Walrus(p, e) => {
                let v = self.eval(e, f)?;
                self.set(*p, f, Some(v.clone()));
                v
            }
            K::Text(ps) => self.text(ps, f)?.into(),
        })
    }
    fn text(&mut self, ps: &[Piece], f: &mut Frame) -> Result<String> {
        let mut out = String::new();
        for p in ps {
            match p {
                Piece::Text(t) => out.push_str(t),
                Piece::Value(e, how, spec) => {
                    let v = self.eval(e, f)?;
                    let v: Value = match how {
                        Some('r') => ops::repr(&v)?.into(),
                        Some('a') => ops::repr(&v)?.chars().map(|c| match c as u32 { 0..=127 => c.to_string(), n @ 128..=255 => format!("\\x{n:02x}"), n @ 256..=65535 => format!("\\u{n:04x}"), n => format!("\\U{n:08x}") }).collect::<String>().into(),
                        Some(_) => ops::str(&v)?.into(),
                        None => v,
                    };
                    let spec = self.text(spec, f)?;
                    out.push_str(&format(&v, &spec)?);
                }
            }
        }
        Ok(out)
    }
    fn args(&mut self, a: &Args, f: &mut Frame, what: &Value) -> Result<(Vec<Value>, Vec<(Rc<str>, Value)>)> {
        let list = match &a.list[..] {
            [E { k: K::Star(s), line }] => {
                let v = self.eval(s, f)?;
                match self.iter(&v) {
                    Ok(_) => self.collect(&v)?,
                    Err(_) => return at(wrong(format!("{} argument after * must be an iterable, not {}", called(what), type_name(&v))), *line),
                }
            }
            list => self.many(list, f)?,
        };
        let mut named: Vec<(Rc<str>, Value)> = vec![];
        for (n, e) in &a.named {
            let v = self.eval(e, f)?;
            match n {
                Some(n) => named.push((n.clone(), v)),
                None => {
                    let Value::Dict(d) = &v else { return wrong(format!("{} argument after ** must be a mapping, not {}", called(what), type_name(&v))) };
                    for (k, v) in d.0.borrow().iter() {
                        let Value::Str(k) = &k.0 else { return wrong("keywords must be strings") };
                        named.push((k.as_str().into(), v.clone()));
                    }
                }
            }
        }
        for (i, (n, _)) in named.iter().enumerate() {
            if named[..i].iter().any(|o| o.0 == *n) {
                return wrong(format!("{} got multiple values for keyword argument '{n}'", called(what)));
            }
        }
        Ok((list, named))
    }
    pub fn within(&mut self, x: &Value, things: &Value) -> Result<bool> {
        if let Some(b) = ops::contains(things, x)? {
            return Ok(b);
        }
        let mut it = match self.iter(things) {
            Ok(it) => it,
            Err(_) => return wrong(format!("argument of type '{}' is not iterable", type_name(things))),
        };
        while let Some(v) = self.next(&mut it)? {
            if ops::same(&v, x) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    // --- one after the other --------------------------------------------------
    pub fn iter(&mut self, v: &Value) -> Result<It> {
        Ok(match v {
            Value::List(l) => It::List(l.clone(), 0),
            Value::Tuple(t) => It::Tuple(t.clone(), 0),
            Value::Str(s) => It::Str(s.clone(), 0),
            Value::Range(r) => It::Range(**r, 0),
            Value::Dict(d) => It::Dict(d.clone(), View::Keys, 0, d.0.borrow().len()),
            Value::View(d, w) => It::Dict(d.clone(), *w, 0, d.0.borrow().len()),
            Value::Set(s) => It::Set(s.clone(), 0, s.0.borrow().len()),
            Value::Iter(i) => It::Shared(i.clone()),
            v => return wrong(format!("'{}' object is not iterable", type_name(v))),
        })
    }
    /// The source of a comprehension: Python only looks at it when the first thing is needed, so a wrong one is no error yet.
    fn each(&mut self, v: &Value) -> Result<It> {
        Ok(self.iter(v).unwrap_or_else(|_| It::Back(v.clone(), usize::MAX, "")))
    }
    fn next_each(&mut self, it: &mut It) -> Result<Option<Value>> {
        if let It::Back(v, usize::MAX, _) = it {
            let words = format!("'{}' object is not iterable", type_name(v));
            *it = It::Done;
            return wrong(words);
        }
        let v = hidden(self.next(it))?;
        if v.is_some() {
            self.round()?;
        }
        Ok(v)
    }
    pub fn next(&mut self, it: &mut It) -> Result<Option<Value>> {
        let got = match it {
            It::Done => None,
            It::List(l, i) => { *i += 1; l.0.borrow().get(*i - 1).cloned() }
            It::Tuple(t, i) => { *i += 1; t.0.get(*i - 1).cloned() }
            It::Str(s, i) => s[*i..].chars().next().map(|c| { *i += c.len_utf8(); c.to_string().into() }),
            It::Range(r, i) => { *i += 1; (*i <= r.len()).then(|| r.at(*i - 1)) }
            It::Dict(d, w, i, n) => {
                let d = d.0.borrow();
                if d.len() != *n {
                    *n = usize::MAX;
                    return raise(Kind::RuntimeError, "dictionary changed size during iteration");
                }
                *i += 1;
                d.get_index(*i - 1).map(|(k, v)| match w { View::Keys => k.0.clone(), View::Values => v.clone(), View::Items => Value::tuple(vec![k.0.clone(), v.clone()]) })
            }
            It::Set(s, i, n) => {
                let s = s.0.borrow();
                if s.len() != *n {
                    *n = usize::MAX;
                    return raise(Kind::RuntimeError, "Set changed size during iteration");
                }
                s.next(*i).map(|(v, next)| { *i = next; v })
            }
            It::Back(v, left, _) => if *left == 0 { None } else {
                *left -= 1;
                match v {
                    Value::List(l) => l.0.borrow().get(*left).cloned(),
                    Value::Dict(d) | Value::View(d, View::Keys) => d.0.borrow().get_index(*left).map(|(k, _)| k.0.clone()),
                    Value::View(d, View::Values) => d.0.borrow().get_index(*left).map(|(_, v)| v.clone()),
                    Value::View(d, View::Items) => d.0.borrow().get_index(*left).map(|(k, v)| Value::tuple(vec![k.0.clone(), v.clone()])),
                    v => Some(ops::get(v, &Value::Int(*left as i64))?),
                }
            },
            It::Enumerate(from, n) => match self.next(from)? {
                Some(v) => {
                    let next = ops::binary(Op::Add, n, &Value::Int(1))?;
                    Some(Value::tuple(vec![std::mem::replace(n, next), v]))
                }
                None => None,
            },
            It::Zip(from, strict) => {
                let mut row = Vec::with_capacity(from.len());
                let strict = *strict;
                for i in 0..from.len() {
                    match self.next(&mut from[i])? {
                        Some(v) => row.push(v),
                        None => {
                            if strict {
                                let before = |i: usize| if i == 1 { " 1".to_string() } else { format!("s 1-{i}") };
                                if i > 0 {
                                    return raise(Kind::ValueError, format!("zip() argument {} is shorter than argument{}", i + 1, before(i)));
                                }
                                for (j, o) in from.iter_mut().enumerate().skip(1) {
                                    if self.next(o)?.is_some() {
                                        return raise(Kind::ValueError, format!("zip() argument {} is longer than argument{}", j + 1, before(j)));
                                    }
                                }
                            }
                            *from = vec![];
                            return Ok(None);
                        }
                    }
                }
                (!row.is_empty()).then(|| Value::tuple(row))
            }
            It::Gen(g) => {
                self.enter()?;
                let r = self.generate(g);
                self.depth -= 1;
                if r.is_err() {
                    *it = It::Done;
                }
                r?
            }
            It::Shared(i) => {
                let i = i.clone();
                let Some(mut inner) = i.0.borrow_mut().take() else { return raise(Kind::ValueError, "generator already executing") };
                self.enter()?;
                let r = self.next(&mut inner);
                self.depth -= 1;
                *i.0.borrow_mut() = Some(inner);
                return r;
            }
        };
        if got.is_none() {
            // once it is empty it stays empty, also when the list grows later. What it is called stays too
            match it {
                It::Enumerate(from, _) => **from = It::Done,
                It::Back(_, left, _) => *left = 0,
                It::Zip(from, _) => *from = vec![],
                it => *it = It::Done,
            }
        }
        Ok(got)
    }
    fn enter(&mut self) -> Result<()> {
        if self.depth >= DEEPEST {
            return raise(Kind::RecursionError, "maximum recursion depth exceeded");
        }
        self.depth += 1;
        Ok(())
    }
    pub fn collect(&mut self, v: &Value) -> Result<Vec<Value>> {
        if let Some(v) = things(v)? {
            return Ok(v);
        }
        let (mut it, mut out) = (self.iter(v)?, vec![]);
        while let Some(v) = self.next(&mut it)? {
            out.push(v);
        }
        Ok(out)
    }
    fn listed(&mut self, v: Value) -> Result {
        if matches!(v, Value::Iter(_)) { Ok(Value::list(self.collect(&v)?)) } else { Ok(v) }
    }
    fn generate(&mut self, g: &mut Gen) -> Result<Option<Value>> {
        let code = g.frame.code.clone();
        let Body::Gen(c) = &code.body else { return Ok(None) };
        at(self.advance(&c.loops, &mut g.going, &mut g.frame).and_then(|more| if more { self.eval(&c.key, &mut g.frame).map(Some) } else { Ok(None) }), c.line)
    }
    /// Goes on to the next round of nested for ... in ... if ...
    fn advance(&mut self, loops: &[Loop], going: &mut Vec<It>, f: &mut Frame) -> Result<bool> {
        'round: while let Some(it) = going.last_mut() {
            let Some(v) = self.next_each(it)? else {
                going.pop();
                continue;
            };
            let l = &loops[going.len() - 1];
            self.assign(&l.to, v, f)?;
            for t in &l.ifs {
                if !truth(&self.eval(t, f)?) {
                    continue 'round;
                }
            }
            match loops.get(going.len()) {
                None => return Ok(true),
                Some(l) => {
                    let v = l.from.as_ref().map_or(Ok(Value::None), |e| self.eval(e, f))?;
                    going.push(self.each(&v)?);
                }
            }
        }
        Ok(false)
    }
    fn comp(&mut self, c: &Comp, f: &mut Frame) -> Result {
        let first = c.loops[0].from.as_ref().map_or(Ok(Value::None), |e| self.eval(e, f))?;
        for p in &c.own {
            match p {
                Place::Cell(i) => f.cells[*i as usize] = var(),
                p => { self.set(*p, f, None); }
            }
        }
        let mut going = vec![self.each(&first)?];
        drop(first);
        let (mut list, mut set, mut dict) = (vec![], Set::default(), Map::default());
        while self.advance(&c.loops, &mut going, f)? {
            let k = self.eval(&c.key, f)?;
            match (&c.value, c.kind) {
                (Some(v), _) => {
                    let v = self.eval(v, f)?;
                    dict.insert(key(&k)?, v);
                }
                (_, Made::Set) => set.add(key(&k)?),
                _ => list.push(k),
            }
        }
        Ok(match c.kind {
            Made::Set => Value::set(set),
            Made::Dict => Value::dict(dict),
            _ => Value::list(list),
        })
    }

    // --- calls ----------------------------------------------------------------
    pub fn call(&mut self, what: &Value, args: Vec<Value>, named: Vec<(Rc<str>, Value)>) -> Result {
        match what {
            Value::Func(func) => {
                let code = &func.code;
                let p = &code.params;
                let args = if named.is_empty() && args.len() == p.places && p.names.len() == p.places && !p.rest && !p.named_rest { args } else { bind(&code.full, p, &func.defaults, &func.named_defaults, args, named)? };
                if self.depth + 1 >= DEEPEST {
                    return at(raise(Kind::RecursionError, "maximum recursion depth exceeded"), code.line);
                }
                self.round()?;
                self.depth += 1;
                let mut f = Frame::new(code, func.frees.clone());
                for (p, v) in code.into.iter().zip(args) {
                    self.set(*p, &mut f, Some(v));
                }
                let r = match &code.body {
                    Body::Steps(b) => self.block(b, &mut f).map(|r| if let Flow::Return(v) = r { v } else { Value::None }),
                    Body::Value(e) => self.eval(e, &mut f),
                    Body::Gen(_) => Ok(Value::None),
                };
                self.depth -= 1;
                crate::value::bury(f.slots.into_iter().flatten());
                r
            }
            Value::Native(n) => self.native(*n, args, named),
            Value::Type(t) => self.make(*t, args, named),
            Value::Bound(b) => self.method(&b.0, b.1, args, named),
            Value::Unbound(t, m) => {
                let mut args = args;
                if args.is_empty() {
                    return wrong(format!("unbound method {}.{}() needs an argument", t.name(), m.name()));
                }
                let of = args.remove(0);
                if type_name(&of) != t.name() {
                    return wrong(format!("descriptor '{}' for '{}' objects doesn't apply to a '{}' object", m.name(), t.name(), type_name(&of)));
                }
                self.method(&of, *m, args, named)
            }
            v => wrong(format!("'{}' object is not callable", type_name(v))),
        }
    }
    fn attribute(&self, v: &Value, m: Method) -> Result {
        if let Value::Func(f) = v && let Some(n) = f.notes.borrow().iter().find(|n| n.0 == m) {
            return Ok(n.1.clone());
        }
        if let Value::Type(t) = v {
            let example = match t {
                Ty::Str => "".into(),
                Ty::List => Value::list(vec![]),
                Ty::Tuple => Value::tuple(vec![]),
                Ty::Dict => Value::dict(Map::default()),
                Ty::Set => Value::set(Set::default()),
                _ => Value::None,
            };
            return if has(&example, m) { Ok(Value::Unbound(*t, m)) } else { raise(Kind::AttributeError, format!("type object '{}' has no attribute '{}'", t.name(), m.name())) };
        }
        if has(v, m) {
            return Ok(Value::Bound(Rc::new((v.clone(), m))));
        }
        raise(Kind::AttributeError, format!("'{}' object has no attribute '{}'", type_name(v), m.name()))
    }
}
/// The boxes a function takes along from where it is made
fn boxes(code: &Code, f: &Frame) -> Vec<Rc<Var>> {
    code.frees.iter().filter_map(|(_, p)| match p {
        Place::Cell(i) => Some(f.cells[*i as usize].clone()),
        Place::Free(i) => Some(f.frees[*i as usize].clone()),
        _ => None,
    }).collect()
}
/// Whether that kind of thing has the method
pub fn has(v: &Value, m: Method) -> bool {
    use Method::*;
    match v {
        Value::List(_) => matches!(m, Append | Pop | Remove | Clear | Index | Count | Insert | Sort | Reverse | Copy),
        Value::Dict(_) => matches!(m, Pop | Get | Items | Keys | Values | Clear | Update | Setdefault | Copy),
        Value::Set(_) => matches!(m, Add | Remove | Discard | Clear | Pop | Update | Copy | Union | Difference),
        Value::Str(_) | Value::Tuple(_) | Value::Range(_) => matches!(m, Index | Count),
        _ => false,
    }
}
/// What Python calls it in an error about its arguments
fn called(v: &Value) -> String {
    match v {
        Value::Func(f) => format!("{}()", f.code.full),
        Value::Native(n) if (*n as u8) < Native::Range as u8 => format!("{}()", n.name()),
        Value::Native(n) => format!("reflex.{}()", crate::natives::full(*n)),
        Value::Type(t) => format!("{}()", t.name()),
        Value::Bound(b) => format!("{}.{}()", type_name(&b.0), b.1.name()),
        _ => "function".into(),
    }
}
fn listing(names: &[&str]) -> String {
    let q: Vec<String> = names.iter().map(|n| format!("'{n}'")).collect();
    match &q[..] {
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [first @ .., last] => format!("{}, and {last}", first.join(", ")),
        [] => String::new(),
    }
}
/// Puts the arguments of a call where they belong: the names in order, then *rest, then **rest.
pub fn bind(full: &str, p: &Params, defaults: &[Value], named_defaults: &[(usize, Value)], mut args: Vec<Value>, named: Vec<(Rc<str>, Value)>) -> Result<Vec<Value>> {
    let given = args.len();
    let rest = args.split_off(given.min(p.places));
    let mut out: Vec<Option<Value>> = args.into_iter().map(Some).collect();
    out.resize(p.names.len(), None);
    let mut more = Map::default();
    let mut only: Vec<&str> = vec![];
    for (n, v) in &named {
        match p.names.iter().skip(p.only).position(|o| o == n) {
            Some(i) if out[i + p.only].is_some() => return wrong(format!("{full}() got multiple values for argument '{n}'")),
            Some(i) => out[i + p.only] = Some(v.clone()),
            None if p.named_rest => { more.insert(key(&(&**n).into())?, v.clone()); }
            None if p.names[..p.only].contains(n) => only.push(n),
            None => return wrong(format!("{full}() got an unexpected keyword argument '{n}'")),
        }
    }
    if !only.is_empty() {
        return wrong(format!("{full}() got some positional-only arguments passed as keyword arguments: '{}'", only.join(", ")));
    }
    if given > p.places && !p.rest {
        let by_name = out[p.places..].iter().flatten().count();
        let takes = if defaults.is_empty() { p.places.to_string() } else { format!("from {} to {}", p.places - defaults.len(), p.places) };
        let s = |n: usize| if n == 1 { "" } else { "s" };
        let extra = if by_name > 0 { format!(" positional argument{} (and {by_name} keyword-only argument{})", s(given), s(by_name)) } else { String::new() };
        return wrong(format!("{full}() takes {takes} positional argument{} but {given}{extra} {} given", if defaults.is_empty() { s(p.places) } else { "s" }, if given == 1 && by_name == 0 { "was" } else { "were" }));
    }
    let need = p.places - defaults.len();
    let short = |missing: Vec<&str>, how: &str| wrong(format!("{full}() missing {} required {how} argument{}: {}", missing.len(), if missing.len() == 1 { "" } else { "s" }, listing(&missing)));
    let missing: Vec<&str> = (0..need).filter(|&i| out[i].is_none()).map(|i| &*p.names[i]).collect();
    if !missing.is_empty() {
        return short(missing, "positional");
    }
    for (i, d) in defaults.iter().enumerate() {
        out[need + i].get_or_insert_with(|| d.clone());
    }
    for (i, d) in named_defaults {
        out[*i].get_or_insert_with(|| d.clone());
    }
    let missing: Vec<&str> = (p.places..p.names.len()).filter(|&i| out[i].is_none()).map(|i| &*p.names[i]).collect();
    if !missing.is_empty() {
        return short(missing, "keyword-only");
    }
    let mut out: Vec<Value> = out.into_iter().flatten().collect();
    if p.rest {
        out.push(Value::tuple(rest));
    }
    if p.named_rest {
        out.push(Value::dict(more));
    }
    Ok(out)
}
/// One thing as a key, for the dicts that Dive itself fills
pub fn name_key(s: &'static str) -> Key {
    key(&s.into()).unwrap_or(Key(Value::None, 0))
}
