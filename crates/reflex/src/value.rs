//! What a reflex computes with: Python's values, as far as a reflex can reach them. How they behave is in ops.rs.
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use indexmap::IndexMap;
use num_bigint::BigInt;

use crate::interp::{Func, It};
use crate::ops;
use crate::set::Set;

#[derive(Clone)]
pub enum Value {
    None,
    Dots,
    Bool(bool),
    Int(i64),
    /// only what does not fit in an Int
    Big(Rc<BigInt>),
    Float(f64),
    Str(Rc<String>),
    List(Rc<List>),
    Tuple(Rc<Tuple>),
    Dict(Rc<Dict>),
    Set(Rc<SetCell>),
    Range(Rc<Range>),
    View(Rc<Dict>, View),
    Slice(Rc<[Value; 3]>),
    Func(Rc<Func>),
    Native(Native),
    Type(Ty),
    /// [].append without the call
    Bound(Rc<(Value, Method)>),
    /// list.append without the call
    Unbound(Ty, Method),
    Iter(Rc<Iter>),
    /// list[int] or int | None: only good for notes about types and for isinstance
    Hint(Rc<Hint>),
}
pub struct Hint {
    pub text: String,
    /// None: list[int], which isinstance does not take
    pub types: Option<Vec<Value>>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View {
    Keys,
    Values,
    Items,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Range {
    pub start: i64,
    pub stop: i64,
    pub step: i64,
}
impl Range {
    pub fn len(&self) -> i64 {
        let (a, b, s) = (self.start as i128, self.stop as i128, self.step as i128);
        let n = if s > 0 && a < b { (b - a - 1) / s + 1 } else if s < 0 && a > b { (a - b - 1) / -s + 1 } else { 0 };
        n.min(i64::MAX as i128) as i64
    }
    pub fn at(&self, i: i64) -> Value {
        Value::Int(self.start + self.step * i)
    }
}

macro_rules! names {
    ($(#[$m:meta])* $t:ident: $($v:ident $s:literal),* $(,)?) => {
        $(#[$m])* #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum $t { $($v),* }
        impl $t {
            pub fn name(self) -> &'static str { match self { $($t::$v => $s),* } }
            pub fn named(s: &str) -> Option<Self> { match s { $($s => Some($t::$v),)* _ => None } }
        }
    };
}
names!(Ty: Int "int", Float "float", Str "str", Bool "bool", List "list", Dict "dict", Set "set", Tuple "tuple", Reversed "reversed", Enumerate "enumerate", Zip "zip");
names!(Native: Abs "abs", Min "min", Max "max", Sum "sum", Len "len", Round "round", Sorted "sorted", Any "any", All "all", Isinstance "isinstance", Range "range",
    // what Dive adds
    Path "path", Room "room", Secs "secs", Print "print", Log "log", Cells "cells", Snake "snake", Moving "moving", Coming "coming", Gap "gap", Lanes "lanes", Share "share", Find "find", Color "color",
    Press "press", Hold "hold", Release "release", Click "click", Move "move");
names!(Method: Append "append", Pop "pop", Get "get", Items "items", Keys "keys", Values "values", Add "add", Remove "remove", Discard "discard", Clear "clear", Index "index", Count "count", Insert "insert",
    Sort "sort", Reverse "reverse", Update "update", Setdefault "setdefault", Copy "copy", Popleft "popleft", Union "union", Difference "difference");

/// Key of a dict or a set, with its hash. Only what can be hashed gets here.
#[derive(Clone)]
pub struct Key(pub Value, pub i64);
impl PartialEq for Key {
    fn eq(&self, o: &Key) -> bool {
        self.1 == o.1 && ops::same(&self.0, &o.0)
    }
}
impl Eq for Key {}
impl std::hash::Hash for Key {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        h.write_i64(self.1);
    }
}
pub type Map = IndexMap<Key, Value>;

pub struct List(pub RefCell<Vec<Value>>);
pub struct Tuple(pub Vec<Value>);
pub struct Dict(pub RefCell<Map>);
pub struct SetCell(pub RefCell<Set>);
/// None while it is being asked for its next thing
pub struct Iter(pub RefCell<Option<It>>);
/// A variable that inner functions can see too.
pub struct Var(pub RefCell<Option<Value>>);

thread_local! {
    static GRAVE: RefCell<Vec<Value>> = const { RefCell::new(vec![]) };
    static DIGGING: Cell<bool> = const { Cell::new(false) };
}
/// Lists in lists in lists, a million deep, would end the whole program when they are thrown away one inside the other. So they queue up here.
pub fn bury(v: impl IntoIterator<Item = Value>) {
    let deep = |v: &Value| matches!(v, Value::List(_) | Value::Tuple(_) | Value::Dict(_) | Value::Set(_) | Value::Func(_) | Value::Iter(_) | Value::Bound(_) | Value::View(..) | Value::Slice(_));
    GRAVE.with_borrow_mut(|g| g.extend(v.into_iter().filter(deep)));
    if !DIGGING.replace(true) {
        while let Some(v) = GRAVE.with_borrow_mut(Vec::pop) {
            drop(v);
        }
        DIGGING.set(false);
    }
}

/// What can hold itself, directly or around a few corners: a list in itself, a function that calls itself. Counting owners never frees that,
/// so everything of this kind is remembered here and emptied when the reflex ends.
enum Held {
    List(Weak<List>),
    Dict(Weak<Dict>),
    Var(Weak<Var>),
    Func(Weak<Func>),
}
thread_local! {
    /// and how many may gather before those that are gone are thrown out
    static HELD: RefCell<(Vec<Held>, usize)> = const { RefCell::new((vec![], 0)) };
}
fn hold(h: Held) {
    HELD.with_borrow_mut(|(all, room)| {
        if all.len() >= *room {
            all.retain(|h| match h {
                Held::List(w) => w.strong_count(),
                Held::Dict(w) => w.strong_count(),
                Held::Var(w) => w.strong_count(),
                Held::Func(w) => w.strong_count(),
            } > 0);
            *room = (all.len() * 2).max(1024);
        }
        all.push(h);
    });
}
/// The reflex of this thread has ended: nothing of it stays behind.
pub fn end() {
    for h in HELD.take().0 {
        match h {
            Held::List(w) => if let Some(l) = w.upgrade() { bury(l.0.take()) },
            Held::Dict(w) => if let Some(d) = w.upgrade() { bury(d.0.take().into_iter().flat_map(|(k, v)| [k.0, v])) },
            Held::Var(w) => if let Some(v) = w.upgrade() { bury(v.0.take()) },
            Held::Func(w) => if let Some(f) = w.upgrade() { bury(f.forget()) },
        }
    }
}
pub fn var() -> Rc<Var> {
    let v = Rc::new(Var(RefCell::new(None)));
    hold(Held::Var(Rc::downgrade(&v)));
    v
}

impl Drop for List {
    fn drop(&mut self) {
        bury(self.0.take());
    }
}
impl Drop for Tuple {
    fn drop(&mut self) {
        bury(std::mem::take(&mut self.0));
    }
}
impl Drop for Dict {
    fn drop(&mut self) {
        bury(self.0.take().into_iter().flat_map(|(k, v)| [k.0, v]));
    }
}
impl Drop for SetCell {
    fn drop(&mut self) {
        bury(self.0.get_mut().drain());
    }
}
impl Drop for Var {
    fn drop(&mut self) {
        bury(self.0.take());
    }
}
impl Drop for Iter {
    fn drop(&mut self) {
        let mut left = vec![];
        if let Some(it) = self.0.take() {
            it.into_values(&mut left);
        }
        bury(left);
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::Str(Rc::new(s.into()))
    }
}
impl From<String> for Value {
    fn from(s: String) -> Self {
        Value::Str(Rc::new(s))
    }
}
impl From<BigInt> for Value {
    fn from(n: BigInt) -> Self {
        i64::try_from(&n).map(Value::Int).unwrap_or_else(|_| Value::Big(Rc::new(n)))
    }
}
impl From<Range> for Value {
    fn from(r: Range) -> Self {
        Value::Range(Rc::new(r))
    }
}
impl Value {
    pub fn list(v: Vec<Value>) -> Self {
        let l = Rc::new(List(RefCell::new(v)));
        hold(Held::List(Rc::downgrade(&l)));
        Value::List(l)
    }
    pub fn tuple(v: Vec<Value>) -> Self {
        Value::Tuple(Rc::new(Tuple(v)))
    }
    pub fn dict(m: Map) -> Self {
        let d = Rc::new(Dict(RefCell::new(m)));
        hold(Held::Dict(Rc::downgrade(&d)));
        Value::Dict(d)
    }
    pub fn set(s: Set) -> Self {
        Value::Set(Rc::new(SetCell(RefCell::new(s))))
    }
    pub fn func(f: Func) -> Self {
        let f = Rc::new(f);
        hold(Held::Func(Rc::downgrade(&f)));
        Value::Func(f)
    }
    pub fn iter(it: It) -> Self {
        Value::Iter(Rc::new(Iter(RefCell::new(Some(it)))))
    }
    pub fn floats(v: &[f64]) -> Self {
        Value::tuple(v.iter().map(|&x| Value::Float(x)).collect())
    }
}

/// Why the code did not go on.
pub enum Stop {
    /// like in Python: the kind, the words, and the line of the code or 0
    Raise(Kind, String, u32),
    /// not a thing a reflex may do
    Refused(String),
    /// the game has ended
    Over(String),
}
pub type Result<T = Value> = std::result::Result<T, Box<Stop>>;
names!(Kind: TypeError "TypeError", ValueError "ValueError", IndexError "IndexError", KeyError "KeyError", NameError "NameError", UnboundLocalError "UnboundLocalError", AttributeError "AttributeError",
    ZeroDivisionError "ZeroDivisionError", OverflowError "OverflowError", RecursionError "RecursionError", RuntimeError "RuntimeError", MemoryError "MemoryError");

pub fn raise<T>(kind: Kind, words: impl Into<String>) -> Result<T> {
    Err(Box::new(Stop::Raise(kind, words.into(), 0)))
}
pub fn wrong<T>(words: impl Into<String>) -> Result<T> {
    raise(Kind::TypeError, words)
}
pub fn refused<T>(words: impl Into<String>) -> Result<T> {
    Err(Box::new(Stop::Refused(words.into())))
}
