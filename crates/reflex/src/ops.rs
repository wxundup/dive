//! How Python's values behave: comparing, hashing, arithmetic, and writing them down. The words of the errors are Python 3.12's, because the model reads them.
use std::cmp::Ordering;
use std::rc::Rc;

use dive_types::py;
use num_bigint::{BigInt, Sign};

use crate::format::float;
use crate::set::Set;
use crate::value::{Dict, Key, Kind, Map, Native, Range, Result, Value, View, raise, refused, wrong};

/// Lists inside lists may be this deep before something has to go through all of them.
const DEEPEST: u32 = 2000;

pub fn type_name(v: &Value) -> &'static str {
    match v {
        Value::None => "NoneType",
        Value::Dots => "ellipsis",
        Value::Bool(_) => "bool",
        Value::Int(_) | Value::Big(_) => "int",
        Value::Float(_) => "float",
        Value::Str(_) => "str",
        Value::List(_) => "list",
        Value::Tuple(_) => "tuple",
        Value::Dict(_) => "dict",
        Value::Set(_) => "set",
        Value::Range(_) => "range",
        Value::View(_, View::Keys) => "dict_keys",
        Value::View(_, View::Values) => "dict_values",
        Value::View(_, View::Items) => "dict_items",
        Value::Slice(_) => "slice",
        Value::Func(_) => "function",
        Value::Native(n) if (*n as u8) < Native::Range as u8 => "builtin_function_or_method",
        Value::Native(Native::Range | Native::Path | Native::Room | Native::Secs) => "function",
        Value::Native(_) => "method",
        Value::Type(_) => "type",
        Value::Bound(_) => "builtin_function_or_method",
        Value::Unbound(..) => "method_descriptor",
        Value::Iter(it) => it.0.borrow().as_ref().map_or("generator", |i| i.name()),
        Value::Hint(h) => if h.types.is_some() { "types.UnionType" } else { "types.GenericAlias" },
    }
}

pub fn truth(v: &Value) -> bool {
    match v {
        Value::None => false,
        Value::Bool(b) => *b,
        Value::Int(n) => *n != 0,
        Value::Float(x) => *x != 0.0,
        v => len(v).is_none_or(|n| n > 0),
    }
}
/// len(), for what has one
pub fn len(v: &Value) -> Option<usize> {
    Some(match v {
        Value::Str(s) => chars(s),
        Value::List(l) => l.0.borrow().len(),
        Value::Tuple(t) => t.0.len(),
        Value::Dict(d) | Value::View(d, _) => d.0.borrow().len(),
        Value::Set(s) => s.0.borrow().len(),
        Value::Range(r) => r.len() as usize,
        _ => return None,
    })
}
pub fn chars(s: &str) -> usize {
    if s.is_ascii() { s.len() } else { s.chars().count() }
}

// --- numbers -------------------------------------------------------------------
pub enum Num {
    I(i64),
    B(Rc<BigInt>),
    F(f64),
}
pub fn num(v: &Value) -> Option<Num> {
    Some(match v {
        Value::Bool(b) => Num::I(*b as i64),
        Value::Int(n) => Num::I(*n),
        Value::Big(n) => Num::B(n.clone()),
        Value::Float(x) => Num::F(*x),
        _ => return None,
    })
}
impl Num {
    fn big(&self) -> BigInt {
        match self {
            Num::I(n) => BigInt::from(*n),
            Num::B(n) => (**n).clone(),
            Num::F(_) => BigInt::ZERO,
        }
    }
}
/// float(n) of a long whole number, to the nearest one
pub fn big_float(n: &BigInt) -> Result<f64> {
    match n.to_string().parse::<f64>() {
        Ok(x) if x.is_finite() => Ok(x),
        _ => raise(Kind::OverflowError, "int too large to convert to float"),
    }
}
pub fn as_float(n: &Num) -> Result<f64> {
    match n {
        Num::I(n) => Ok(*n as f64),
        Num::B(n) => big_float(n),
        Num::F(x) => Ok(*x),
    }
}
/// The whole part of a float
pub fn whole(x: f64) -> BigInt {
    let (bits, exp) = (x.to_bits(), (x.to_bits() >> 52 & 0x7ff) as i64 - 1075);
    let m = BigInt::from(bits & ((1 << 52) - 1) | 1 << 52);
    let n = if exp >= 0 { m << exp as usize } else if exp > -64 { m >> (-exp) as usize } else { BigInt::ZERO };
    if x < 0.0 { -n } else { n }
}
fn order(a: &Num, b: &Num) -> Option<Ordering> {
    Some(match (a, b) {
        (Num::I(a), Num::I(b)) => a.cmp(b),
        (Num::F(a), Num::F(b)) => return a.partial_cmp(b),
        (Num::F(_), _) => return order(b, a).map(Ordering::reverse),
        (n, Num::F(x)) if x.is_nan() => { let _ = n; return None }
        (_, Num::F(x)) if x.is_infinite() => if *x > 0.0 { Ordering::Less } else { Ordering::Greater },
        (Num::I(n), Num::F(x)) if n.unsigned_abs() < 1 << 53 => return (*n as f64).partial_cmp(x),
        (n, Num::F(x)) => n.big().cmp(&whole(*x)).then_with(|| 0.0.partial_cmp(&x.fract()).unwrap_or(Ordering::Equal)),
        (a, b) => a.big().cmp(&b.big()),
    })
}

// --- comparing -----------------------------------------------------------------
fn deep<T>(what: &str) -> Result<T> {
    raise(Kind::RecursionError, format!("maximum recursion depth exceeded{what}"))
}
/// The same thing, or equal: how lists and dicts look for something
pub fn same(a: &Value, b: &Value) -> bool {
    equal(a, b, 0).unwrap_or(false)
}
pub fn eq(a: &Value, b: &Value) -> Result<bool> {
    match (a, b) {
        (Value::Float(a), Value::Float(b)) => Ok(a == b),
        _ => equal(a, b, 0),
    }
}
/// Not a number counts as equal to itself in here, since it is the same thing
fn equal(a: &Value, b: &Value, d: u32) -> Result<bool> {
    if d > DEEPEST {
        return deep(" in comparison");
    }
    let all = |a: &[Value], b: &[Value]| -> Result<bool> {
        for (a, b) in a.iter().zip(b) {
            if !equal(a, b, d + 1)? {
                return Ok(false);
            }
        }
        Ok(a.len() == b.len())
    };
    Ok(match (a, b) {
        (Value::Int(a), Value::Int(b)) => a == b,
        (Value::Float(a), Value::Float(b)) => a == b || a.is_nan() && b.is_nan(),
        (Value::Str(a), Value::Str(b)) => a == b,
        (Value::Tuple(a), Value::Tuple(b)) => Rc::ptr_eq(a, b) || a.0.len() == b.0.len() && all(&a.0, &b.0)?,
        (Value::List(a), Value::List(b)) => Rc::ptr_eq(a, b) || a.0.borrow().len() == b.0.borrow().len() && all(&a.0.borrow(), &b.0.borrow())?,
        (Value::Dict(a), Value::Dict(b)) => {
            if Rc::ptr_eq(a, b) {
                return Ok(true);
            }
            let (a, b) = (a.0.borrow(), b.0.borrow());
            if a.len() != b.len() {
                return Ok(false);
            }
            for (k, v) in a.iter() {
                match b.get(k) {
                    Some(o) if equal(v, o, d + 1)? => (),
                    _ => return Ok(false),
                }
            }
            true
        }
        (Value::Set(_) | Value::View(_, View::Keys | View::Items), Value::Set(_) | Value::View(_, View::Keys | View::Items)) => {
            let (a, b) = (as_set(a)?, as_set(b)?);
            a.len() == b.len() && a.keys().all(|k| b.has(k))
        }
        (Value::Range(a), Value::Range(b)) => {
            let n = a.len();
            n == b.len() && (n == 0 || a.start == b.start && (n == 1 || a.step == b.step))
        }
        (Value::Hint(a), Value::Hint(b)) => a.text == b.text,
        (Value::Slice(a), Value::Slice(b)) => all(&a[..], &b[..])?,
        (a, b) => match (num(a), num(b)) {
            (Some(a), Some(b)) => order(&a, &b) == Some(Ordering::Equal),
            _ => is(a, b),
        },
    })
}
/// a is b. Python keeps one copy of small numbers and of the names in the code, so they count as the same thing
pub fn is(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::None, Value::None) | (Value::Dots, Value::Dots) => true,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Int(a), Value::Int(b)) => a == b,
        (Value::Big(a), Value::Big(b)) => a == b,
        (Value::Float(a), Value::Float(b)) => a.to_bits() == b.to_bits(),
        (Value::Str(a), Value::Str(b)) => a == b,
        (Value::List(a), Value::List(b)) => Rc::ptr_eq(a, b),
        (Value::Tuple(a), Value::Tuple(b)) => Rc::ptr_eq(a, b) || a.0.is_empty() && b.0.is_empty(),
        (Value::Dict(a), Value::Dict(b)) => Rc::ptr_eq(a, b),
        (Value::Set(a), Value::Set(b)) => Rc::ptr_eq(a, b),
        (Value::Range(a), Value::Range(b)) => Rc::ptr_eq(a, b),
        (Value::Func(a), Value::Func(b)) => Rc::ptr_eq(a, b),
        (Value::Iter(a), Value::Iter(b)) => Rc::ptr_eq(a, b),
        (Value::Native(a), Value::Native(b)) => a == b,
        (Value::Type(a), Value::Type(b)) => a == b,
        (Value::Bound(a), Value::Bound(b)) => a.1 == b.1 && is(&a.0, &b.0),
        (Value::Unbound(a, m), Value::Unbound(b, n)) => a == b && m == n,
        _ => false,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmp {
    Lt,
    Le,
    Gt,
    Ge,
}
impl Cmp {
    fn holds(self, o: Ordering) -> bool {
        match self {
            Cmp::Lt => o == Ordering::Less,
            Cmp::Le => o != Ordering::Greater,
            Cmp::Gt => o == Ordering::Greater,
            Cmp::Ge => o != Ordering::Less,
        }
    }
    fn sign(self) -> &'static str {
        ["<", "<=", ">", ">="][self as usize]
    }
}
pub fn compare(op: Cmp, a: &Value, b: &Value) -> Result<bool> {
    compared(op, a, b, 0)
}
fn compared(op: Cmp, a: &Value, b: &Value, d: u32) -> Result<bool> {
    if d > DEEPEST {
        return deep(" in comparison");
    }
    // the first place where they differ decides
    let rows = |a: &[Value], b: &[Value]| -> Result<bool> {
        for (a, b) in a.iter().zip(b) {
            if !equal(a, b, d + 1)? {
                return compared(op, a, b, d + 1);
            }
        }
        Ok(op.holds(a.len().cmp(&b.len())))
    };
    match (a, b) {
        (Value::Int(a), Value::Int(b)) => return Ok(op.holds(a.cmp(b))),
        (Value::Str(a), Value::Str(b)) => return Ok(op.holds(a.as_str().cmp(b.as_str()))),
        (Value::List(a), Value::List(b)) => {
            let (a, b) = (a.0.borrow(), b.0.borrow());
            return rows(&a, &b);
        }
        (Value::Tuple(a), Value::Tuple(b)) => return rows(&a.0, &b.0),
        (Value::Set(_) | Value::View(_, View::Keys | View::Items), Value::Set(_) | Value::View(_, View::Keys | View::Items)) => {
            let (a, b) = (as_set(a)?, as_set(b)?);
            let (small, big) = if matches!(op, Cmp::Lt | Cmp::Le) { (&a, &b) } else { (&b, &a) };
            return Ok(small.keys().all(|k| big.has(k)) && (matches!(op, Cmp::Le | Cmp::Ge) || small.len() < big.len()));
        }
        _ => (),
    }
    match (num(a), num(b)) {
        (Some(a), Some(b)) => Ok(order(&a, &b).is_some_and(|o| op.holds(o))),
        _ => wrong(format!("'{}' not supported between instances of '{}' and '{}'", op.sign(), type_name(a), type_name(b))),
    }
}
/// x in things, for what can be searched without stepping through it
pub fn contains(things: &Value, x: &Value) -> Result<Option<bool>> {
    Ok(Some(match things {
        Value::List(l) => {
            let l = l.0.borrow();
            find(&l, x)?.is_some()
        }
        Value::Tuple(t) => find(&t.0, x)?.is_some(),
        Value::Dict(d) | Value::View(d, View::Keys) => d.0.borrow().contains_key(&key(x)?),
        Value::Set(s) => {
            let k = match x {
                Value::Set(o) => { let _ = o; return Ok(Some(false)) } // Python looks for a frozen copy of it, and nobody here can make one
                x => key(x)?,
            };
            s.0.borrow().has(&k)
        }
        Value::View(d, View::Items) => match x {
            Value::Tuple(t) if t.0.len() == 2 => {
                let d = d.0.borrow();
                match d.get(&key(&t.0[0])?) {
                    Some(v) => equal(v, &t.0[1], 0)?,
                    None => false,
                }
            }
            _ => false,
        },
        Value::Str(s) => match x {
            Value::Str(x) => s.contains(x.as_str()),
            x => return wrong(format!("'in <string>' requires string as left operand, not {}", type_name(x))),
        },
        Value::Range(r) => match x {
            Value::Int(_) | Value::Bool(_) => {
                let n = if let Some(Num::I(n)) = num(x) { n as i128 } else { 0 };
                let (a, b, s) = (r.start as i128, r.stop as i128, r.step as i128);
                (if s > 0 { a <= n && n < b } else { b < n && n <= a }) && (n - a) % s == 0
            }
            Value::Float(f) => f.fract() == 0.0 && f.abs() < 1e18 && contains(things, &Value::Int(*f as i64))? == Some(true),
            _ => false,
        },
        _ => return Ok(None),
    }))
}
pub fn find(things: &[Value], x: &Value) -> Result<Option<usize>> {
    for (i, v) in things.iter().enumerate() {
        if equal(v, x, 0)? {
            return Ok(Some(i));
        }
    }
    Ok(None)
}

// --- hashing -------------------------------------------------------------------
/// Numbers and tuples of them get the hash Python gives them, since the order of a set follows from it.
fn hash(v: &Value, d: u32) -> Result<i64> {
    const PRIME: i64 = (1 << 61) - 1;
    let id = |p: usize| p.rotate_right(4) as i64;
    let small = |n: i64| if n == -1 { -2 } else { n };
    Ok(match v {
        Value::None => 0xFCA86420,
        Value::Bool(b) => *b as i64,
        Value::Int(n) => small(n % PRIME),
        Value::Big(n) => small(i64::try_from(&**n % PRIME).unwrap_or(0)),
        Value::Float(x) if x.is_nan() => 0x7ff8,
        Value::Float(x) if x.is_infinite() => if *x > 0.0 { 314159 } else { -314159 },
        Value::Float(x) if x.fract() == 0.0 => small(i64::try_from(whole(*x) % PRIME).unwrap_or(0)),
        Value::Float(x) => {
            // its binary digits, 28 at a time, turned round in 61 bits
            let (mut m, mut e, mut h) = (x.abs(), 0i32, 0u64);
            while m >= 1.0 { m /= 2.0; e += 1; }
            while m < 0.5 { m *= 2.0; e -= 1; }
            let p = PRIME as u64;
            while m != 0.0 {
                h = (h << 28) & p | h >> 33;
                m *= 268435456.0;
                e -= 28;
                let y = m as u64;
                m -= y as f64;
                h += y;
                if h >= p { h -= p }
            }
            let e = e.rem_euclid(61) as u32;
            h = (h << e) & p | h >> (61 - e);
            small(if *x < 0.0 { -(h as i64) } else { h as i64 })
        }
        Value::Str(s) => s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) as i64,
        Value::Tuple(t) => {
            if d > DEEPEST {
                return deep("");
            }
            let mut acc = 2870177450012600261u64;
            for v in &t.0 {
                acc = acc.wrapping_add((hash(v, d + 1)? as u64).wrapping_mul(14029467366897019727)).rotate_left(31).wrapping_mul(11400714785074694791);
            }
            acc = acc.wrapping_add(t.0.len() as u64 ^ (2870177450012600261 ^ 3527539));
            if acc == u64::MAX { 1546275796 } else { acc as i64 }
        }
        Value::Range(r) => {
            let n = r.len();
            let (a, b) = (if n > 0 { Value::Int(r.start) } else { Value::None }, if n > 1 { Value::Int(r.step) } else { Value::None });
            hash(&Value::tuple(vec![Value::Int(n), a, b]), d)?
        }
        Value::Func(f) => id(Rc::as_ptr(f) as usize),
        Value::Iter(i) => id(Rc::as_ptr(i) as usize),
        Value::Native(n) => *n as i64 + 1000,
        Value::Type(t) => *t as i64 + 2000,
        Value::Unbound(t, m) => *t as i64 * 64 + *m as i64 + 3000,
        Value::Bound(b) => b.1 as i64 + 5000,
        Value::View(d, View::Values) => id(Rc::as_ptr(d) as usize),
        Value::Hint(h) => h.text.len() as i64 + 6000,
        Value::Dots => 7000,
        Value::Slice(s) => hash(&Value::tuple(s.to_vec()), d)? ^ 1,
        v => return wrong(format!("unhashable type: '{}'", type_name(v))),
    })
}
pub fn key(v: &Value) -> Result<Key> {
    Ok(Key(v.clone(), hash(v, 0)?))
}
/// A set, or the keys or pairs of a dict, as a set
pub fn as_set(v: &Value) -> Result<Set> {
    match v {
        Value::Set(s) => Ok(s.0.borrow().clone()),
        Value::View(d, w) => {
            let mut s = Set::default();
            if *w == View::Keys {
                s.expect(d.0.borrow().len());
            }
            for (k, v) in d.0.borrow().iter() {
                s.add(if *w == View::Keys { k.clone() } else { key(&Value::tuple(vec![k.0.clone(), v.clone()]))? });
            }
            Ok(s)
        }
        _ => Ok(Set::default()),
    }
}

// --- arithmetic ----------------------------------------------------------------
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op {
    Add,
    Sub,
    Mult,
    Div,
    FloorDiv,
    Mod,
    Or,
    And,
    Xor,
}
impl Op {
    fn sign(self) -> &'static str {
        ["+", "-", "*", "/", "//", "%", "|", "&", "^"][self as usize]
    }
}
const BIG: &str = "a reflex cannot make anything that big";
fn sized(v: Value) -> Result {
    let big = match &v {
        Value::Big(n) => n.magnitude() > BigInt::from(10).pow(40).magnitude(),
        Value::Int(_) | Value::Float(_) => false,
        v => len(v).is_some_and(|n| n > 50_000),
    };
    if big { refused(BIG) } else { Ok(v) }
}
/// a op b. What + and * make may not be too big, so nothing can fill the memory
pub fn binary(op: Op, a: &Value, b: &Value) -> Result {
    if let (Value::Int(x), Value::Int(y)) = (a, b) {
        let fast = match op {
            Op::Add => x.checked_add(*y),
            Op::Sub => x.checked_sub(*y),
            Op::Mult => x.checked_mul(*y),
            _ => None,
        };
        if let Some(n) = fast {
            return Ok(Value::Int(n));
        }
    }
    if let (Op::Mod, Value::Str(_)) = (op, a) {
        return wrong("% only works with numbers");
    }
    if let (Some(x), Some(y)) = (num(a), num(b)) {
        return match (op, a, b) {
            (Op::Or | Op::And | Op::Xor, Value::Bool(x), Value::Bool(y)) => Ok(Value::Bool(match op { Op::Or => x | y, Op::And => x & y, _ => x ^ y })),
            (Op::Or | Op::And | Op::Xor, ..) if matches!((&x, &y), (Num::F(_), _) | (_, Num::F(_))) => unsupported(op, a, b),
            (Op::Add | Op::Mult, ..) => sized(arithmetic(op, &x, &y)?),
            _ => arithmetic(op, &x, &y),
        };
    }
    match (op, a, b) {
        (Op::Add, Value::Str(x), Value::Str(y)) => sized(format!("{x}{y}").into()),
        (Op::Add, Value::List(x), Value::List(y)) => sized(Value::list([&x.0.borrow()[..], &y.0.borrow()].concat())),
        (Op::Add, Value::Tuple(x), Value::Tuple(y)) => sized(Value::tuple([&x.0[..], &y.0].concat())),
        (Op::Add, Value::Str(_) | Value::List(_) | Value::Tuple(_), _) => wrong(format!("can only concatenate {0} (not \"{1}\") to {0}", type_name(a), type_name(b))),
        (Op::Mult, x, y) if len(x).is_some() || len(y).is_some() => {
            let (long, n) = if len(x).is_some() { (x, y) } else { (y, x) };
            let much = match num(n) {
                Some(Num::I(n)) => len(long).unwrap_or(0) as i128 * n as i128 > 50_000,
                Some(Num::B(n)) => n.sign() == Sign::Plus && len(long) != Some(0),
                _ => false,
            };
            if much {
                return refused(BIG);
            }
            let row = |v: &Value| matches!(v, Value::Str(_) | Value::List(_) | Value::Tuple(_));
            let (long, n) = if row(x) { (x, y) } else { (y, x) };
            if !row(long) {
                return unsupported(op, a, b);
            }
            let n = match index_type(n) {
                Some(Some(n)) => n,
                Some(None) => return raise(Kind::OverflowError, "cannot fit 'int' into an index-sized integer"),
                None => return wrong(format!("can't multiply sequence by non-int of type '{}'", type_name(n))),
            };
            Ok(match long {
                Value::Str(s) => s.repeat(if s.is_empty() { 0 } else { n.max(0) as usize }).into(),
                Value::List(l) => Value::list(again(&l.0.borrow(), n)),
                Value::Tuple(t) => Value::tuple(again(&t.0, n)),
                v => v.clone(),
            })
        }
        (Op::Or, Value::Dict(x), Value::Dict(y)) => {
            let mut d = x.0.borrow().clone();
            merge(&mut d, &y.0.borrow());
            Ok(Value::dict(d))
        }
        (Op::Or | Op::And | Op::Xor | Op::Sub, Value::Set(x), Value::Set(y)) => {
            let (x, y) = (x.0.borrow(), y.0.borrow());
            Ok(Value::set(match op {
                Op::Or => { let mut s = x.copy(); s.merge(&y); s }
                Op::And => x.both(&y),
                Op::Xor => x.either(&y),
                _ => x.without(&y, false),
            }))
        }
        // the keys of a dict work like a set, also with anything that can be stepped through
        (Op::Or | Op::And | Op::Xor | Op::Sub, x, y) if [x, y].iter().any(|v| matches!(v, Value::View(_, View::Keys | View::Items))) => {
            let (Some(p), Some(q)) = (crate::interp::things(x)?, crate::interp::things(y)?) else {
                let odd = if crate::interp::things(x)?.is_none() { x } else { y };
                return wrong(format!("'{}' object is not iterable", type_name(odd)));
            };
            let mut s = Set::default();
            let set = |v: &[Value]| -> Result<Set> {
                let mut s = Set::default();
                for v in v { s.add(key(v)?) }
                Ok(s)
            };
            match op {
                Op::Or => for v in p.iter().chain(&q) { s.add(key(v)?) },
                Op::And => {
                    let (few, many) = if q.len() > p.len() { (p, set(&q)?) } else { (q, set(&p)?) };
                    for v in &few { let k = key(v)?; if many.has(&k) { s.add(k) } }
                }
                Op::Xor => s = set(&p)?.either(&set(&q)?),
                _ => { s = set(&p)?; for v in &q { s.discard(&key(v)?); } }
            }
            Ok(Value::set(s))
        }
        (Op::Or, Value::Type(_) | Value::Hint(_) | Value::None, Value::Type(_) | Value::Hint(_) | Value::None) if !matches!((a, b), (Value::None, Value::None)) => {
            let mut types: Vec<Value> = vec![];
            for v in [a, b] {
                let each = match v { Value::Hint(h) if h.types.is_some() => h.types.clone().unwrap_or_default(), v => vec![v.clone()] };
                for t in each { if !types.iter().any(|o| same(o, &t)) { types.push(t) } }
            }
            if types.len() == 1 { return Ok(types.remove(0)) }
            let text = types.iter().map(|t| match t { Value::Type(t) => t.name().into(), Value::Hint(h) => h.text.clone(), _ => "None".into() }).collect::<Vec<String>>().join(" | ");
            Ok(Value::Hint(Rc::new(crate::value::Hint { text, types: Some(types) })))
        }
        _ => unsupported(op, a, b),
    }
}
fn again(v: &[Value], n: i64) -> Vec<Value> {
    (0..if v.is_empty() { 0 } else { n.max(0) }).flat_map(|_| v.iter().cloned()).collect()
}
fn unsupported(op: Op, a: &Value, b: &Value) -> Result {
    wrong(format!("unsupported operand type(s) for {}: '{}' and '{}'", op.sign(), type_name(a), type_name(b)))
}
pub fn merge(d: &mut Map, o: &Map) {
    for (k, v) in o {
        d.insert(k.clone(), v.clone());
    }
}
fn arithmetic(op: Op, a: &Num, b: &Num) -> Result {
    if let (Num::F(_), _) | (_, Num::F(_)) = (a, b) {
        let (x, y) = (as_float(a)?, as_float(b)?);
        let zero = |words: &str| if y == 0.0 { raise(Kind::ZeroDivisionError, words) } else { Ok(()) };
        return Ok(Value::Float(match op {
            Op::Add => x + y,
            Op::Sub => x - y,
            Op::Mult => x * y,
            Op::Div => { zero("float division by zero")?; x / y }
            Op::Mod => { zero("float modulo")?; rest(x, y) }
            _ => {
                zero("float floor division by zero")?;
                let q = (x - x % y) / y;
                let q = if x % y != 0.0 && (y < 0.0) != (x % y < 0.0) { q - 1.0 } else { q };
                if q == 0.0 { 0f64.copysign(x / y) } else { let f = q.floor(); if q - f > 0.5 { f + 1.0 } else { f } }
            }
        }));
    }
    if let (Num::I(x), Num::I(y)) = (a, b) {
        if *y == 0 && matches!(op, Op::Div | Op::FloorDiv | Op::Mod) {
            return raise(Kind::ZeroDivisionError, match op { Op::Div => "division by zero", Op::Mod => "integer modulo by zero", _ => "integer division or modulo by zero" });
        }
        let small = |n: &i64| n.unsigned_abs() <= 1 << 53;
        match op {
            Op::Div if small(x) && small(y) => return Ok(Value::Float(*x as f64 / *y as f64)),
            Op::FloorDiv | Op::Mod if *y != -1 => {
                let (q, r) = (x / y, x % y);
                let off = r != 0 && (r < 0) != (*y < 0);
                return Ok(Value::Int(if op == Op::Mod { if off { r + y } else { r } } else { q - off as i64 }));
            }
            Op::Or => return Ok(Value::Int(x | y)),
            Op::And => return Ok(Value::Int(x & y)),
            Op::Xor => return Ok(Value::Int(x ^ y)),
            _ => (),
        }
    }
    let (x, y) = (a.big(), b.big());
    if y.sign() == Sign::NoSign && matches!(op, Op::Div | Op::FloorDiv | Op::Mod) {
        return raise(Kind::ZeroDivisionError, match op { Op::Div => "division by zero", Op::Mod => "integer modulo by zero", _ => "integer division or modulo by zero" });
    }
    let floor = || {
        let (q, r) = (&x / &y, &x % &y);
        if r.sign() != Sign::NoSign && r.sign() != y.sign() { (q - 1, r + &y) } else { (q, r) }
    };
    Ok(match op {
        Op::Add => (x + y).into(),
        Op::Sub => (x - y).into(),
        Op::Mult => (x * y).into(),
        Op::FloorDiv => floor().0.into(),
        Op::Mod => floor().1.into(),
        Op::Or => (x | y).into(),
        Op::And => (x & y).into(),
        Op::Xor => (x ^ y).into(),
        Op::Div => Value::Float(quotient(&x, &y)?),
    })
}
/// a / b of long whole numbers, rounded once
fn quotient(a: &BigInt, b: &BigInt) -> Result<f64> {
    if a.sign() == Sign::NoSign {
        return Ok(if b.sign() == Sign::Minus { -0.0 } else { 0.0 });
    }
    let shift = 66 - (a.bits() as i64 - b.bits() as i64);
    let (x, y) = if shift >= 0 { (a << shift as usize, b.clone()) } else { (a.clone(), b << (-shift) as usize) };
    let mut q: BigInt = &x / &y;
    if (&x % &y).sign() != Sign::NoSign && !q.bit(0) {
        q += if q.sign() == Sign::Minus { -1 } else { 1 }; // so that a half is not taken for exactly a half
    }
    let f = big_float(&q)?;
    let r = if shift > 1000 { f * 2f64.powi(-1000) * 2f64.powi((1000 - shift) as i32) } else { f * 2f64.powi(-shift as i32) };
    if r.is_infinite() { raise(Kind::OverflowError, "integer division result too large for a float") } else { Ok(r) }
}
/// x % y with the sign of y
fn rest(x: f64, y: f64) -> f64 {
    let r = x % y;
    if r == 0.0 { 0f64.copysign(y) } else if (y < 0.0) != (r < 0.0) { r + y } else { r }
}
pub fn negative(v: &Value) -> Result {
    match num(v) {
        Some(Num::I(n)) => Ok(n.checked_neg().map(Value::Int).unwrap_or_else(|| (-BigInt::from(n)).into())),
        Some(Num::B(n)) => Ok((-&*n).into()),
        Some(Num::F(x)) => Ok(Value::Float(-x)),
        None => wrong(format!("bad operand type for unary -: '{}'", type_name(v))),
    }
}
pub fn positive(v: &Value) -> Result {
    match num(v) {
        Some(Num::I(n)) => Ok(Value::Int(n)),
        Some(_) => Ok(v.clone()),
        None => wrong(format!("bad operand type for unary +: '{}'", type_name(v))),
    }
}

// --- places in a row -----------------------------------------------------------
pub fn index_type(v: &Value) -> Option<Option<i64>> {
    match num(v)? {
        Num::I(n) => Some(Some(n)),
        Num::B(_) => Some(None),
        Num::F(_) => None,
    }
}
/// start, stop and step of a slice over that many things
pub fn slice(s: &[Value; 3], n: usize) -> Result<(i64, i64, i64)> {
    let part = |v: &Value| -> Result<Option<i64>> {
        match v {
            Value::None => Ok(None),
            Value::Big(b) => Ok(Some(if b.sign() == Sign::Minus { i64::MIN / 2 } else { i64::MAX / 2 })),
            v => index_type(v).flatten().map(|n| Some(n.clamp(i64::MIN / 2, i64::MAX / 2))).map_or_else(|| wrong("slice indices must be integers or None or have an __index__ method"), Ok),
        }
    };
    let (n, step) = (n as i64, part(&s[2])?.unwrap_or(1));
    if step == 0 {
        return raise(Kind::ValueError, "slice step cannot be zero");
    }
    let (low, high) = if step < 0 { (-1, n - 1) } else { (0, n) };
    let at = |v: Option<i64>, or: i64| v.map_or(or, |v| (if v < 0 { v + n } else { v }).clamp(low, high));
    let (start, stop) = (at(part(&s[0])?, if step < 0 { high } else { low }), at(part(&s[1])?, if step < 0 { low } else { high }));
    Ok((start, stop, step))
}
pub fn steps((start, stop, step): (i64, i64, i64)) -> impl Iterator<Item = usize> {
    let r = Range { start, stop, step };
    (0..r.len()).map(move |i| (start + step * i) as usize)
}
pub fn get(v: &Value, i: &Value) -> Result {
    let at = |n: usize, kind: &str| -> Result<Option<usize>> {
        match index_type(i) {
            Some(Some(k)) => Ok(usize::try_from(if k < 0 { k + n as i64 } else { k }).ok().filter(|k| *k < n)),
            Some(None) => raise(Kind::IndexError, "cannot fit 'int' into an index-sized integer"),
            None if kind == "string" => wrong(format!("string indices must be integers, not '{}'", type_name(i))),
            None => wrong(format!("{kind} indices must be integers or slices, not {}", type_name(i))),
        }
    };
    let out = |kind: &str| raise(Kind::IndexError, format!("{kind} index out of range"));
    match (v, i) {
        (Value::Dict(d), i) => {
            let k = key(i)?;
            let got = d.0.borrow().get(&k).cloned();
            got.map_or_else(|| raise(Kind::KeyError, repr(i)?), Ok)
        }
        (Value::List(l), Value::Slice(s)) => {
            let l = l.0.borrow();
            Ok(Value::list(steps(slice(s, l.len())?).map(|i| l[i].clone()).collect()))
        }
        (Value::Tuple(t), Value::Slice(s)) => Ok(Value::tuple(steps(slice(s, t.0.len())?).map(|i| t.0[i].clone()).collect())),
        (Value::Str(t), Value::Slice(s)) => {
            let c: Vec<char> = t.chars().collect();
            Ok(steps(slice(s, c.len())?).map(|i| c[i]).collect::<String>().into())
        }
        (Value::Range(r), Value::Slice(s)) => {
            let (a, b, c) = slice(s, r.len() as usize)?;
            Ok(Range { start: r.start + a * r.step, stop: r.start + b * r.step, step: r.step * c }.into())
        }
        (Value::List(l), _) => {
            let l = l.0.borrow();
            at(l.len(), "list")?.map_or_else(|| out("list"), |i| Ok(l[i].clone()))
        }
        (Value::Tuple(t), _) => at(t.0.len(), "tuple")?.map_or_else(|| out("tuple"), |i| Ok(t.0[i].clone())),
        (Value::Str(s), _) => at(chars(s), "string")?.and_then(|i| s.chars().nth(i)).map_or_else(|| out("string"), |c| Ok(c.to_string().into())),
        (Value::Range(r), _) => at(r.len() as usize, "range")?.map_or_else(|| out("range object"), |i| Ok(r.at(i as i64))),
        (Value::Type(t), i) => {
            use crate::value::Ty;
            if !matches!(t, Ty::List | Ty::Dict | Ty::Tuple | Ty::Set | Ty::Enumerate) {
                return wrong(format!("type '{}' is not subscriptable", t.name()));
            }
            let write = |v: &Value| match v { Value::Type(t) => Ok(t.name().to_string()), v => repr(v) };
            let text = match i { Value::Tuple(t) if !t.0.is_empty() => t.0.iter().map(write).collect::<Result<Vec<_>>>()?.join(", "), i => write(i)? };
            Ok(Value::Hint(Rc::new(crate::value::Hint { text: format!("{}[{text}]", t.name()), types: None })))
        }
        _ => wrong(format!("'{}' object is not subscriptable", type_name(v))),
    }
}
pub fn put(v: &Value, i: &Value, x: Value) -> Result<()> {
    match (v, i) {
        (Value::Dict(d), i) => {
            let k = key(i)?;
            let old = d.0.borrow_mut().insert(k, x);
            drop(old); // only now, since throwing it away can touch the dict again
            Ok(())
        }
        (Value::List(l), Value::Slice(s)) => {
            let Some(new) = crate::interp::things(&x)? else {
                return wrong(if s[2].clone_is_none() { "can only assign an iterable".to_string() } else { "must assign iterable to extended slice".to_string() });
            };
            let mut l = l.0.borrow_mut();
            let (a, b, c) = slice(s, l.len())?;
            if c == 1 {
                l.splice(a as usize..b.max(a) as usize, new);
                return Ok(());
            }
            let at: Vec<usize> = steps((a, b, c)).collect();
            if at.len() != new.len() {
                return raise(Kind::ValueError, format!("attempt to assign sequence of size {} to extended slice of size {}", new.len(), at.len()));
            }
            at.into_iter().zip(new).for_each(|(i, v)| l[i] = v);
            Ok(())
        }
        (Value::List(l), _) => {
            let i = place(l, i, "list assignment index out of range")?;
            let old = std::mem::replace(&mut l.0.borrow_mut()[i], x);
            drop(old);
            Ok(())
        }
        _ => wrong(format!("'{}' object does not support item assignment", type_name(v))),
    }
}
fn place(l: &crate::value::List, i: &Value, out: &str) -> Result<usize> {
    let n = l.0.borrow().len();
    match index_type(i) {
        Some(Some(k)) => usize::try_from(if k < 0 { k + n as i64 } else { k }).ok().filter(|k| *k < n).map_or_else(|| raise(Kind::IndexError, out), Ok),
        Some(None) => raise(Kind::IndexError, "cannot fit 'int' into an index-sized integer"),
        None => wrong(format!("list indices must be integers or slices, not {}", type_name(i))),
    }
}
pub fn delete(v: &Value, i: &Value) -> Result<()> {
    match (v, i) {
        (Value::Dict(d), i) => {
            let k = key(i)?;
            let old = d.0.borrow_mut().shift_remove(&k);
            if old.is_none() { raise(Kind::KeyError, repr(i)?) } else { Ok(()) }
        }
        (Value::List(l), Value::Slice(s)) => {
            let mut at: Vec<usize> = steps(slice(s, l.0.borrow().len())?).collect();
            at.sort_unstable();
            let (mut next, mut i) = (0, 0);
            let old: Vec<Value> = l.0.borrow_mut().extract_if(.., |_| {
                let hit = at.get(next) == Some(&i);
                next += hit as usize;
                i += 1;
                hit
            }).collect();
            drop(old);
            Ok(())
        }
        (Value::List(l), _) => {
            let i = place(l, i, "list assignment index out of range")?;
            let old = l.0.borrow_mut().remove(i);
            drop(old);
            Ok(())
        }
        _ => wrong(format!("'{}' object {} support item deletion", type_name(v), if matches!(v, Value::Tuple(_) | Value::Str(_) | Value::Range(_)) { "doesn't" } else { "does not" })),
    }
}
impl Value {
    fn clone_is_none(&self) -> bool {
        matches!(self, Value::None)
    }
}

// --- writing -------------------------------------------------------------------
pub fn str(v: &Value) -> Result<String> {
    match v {
        Value::Str(s) => Ok(s.to_string()),
        v => repr(v),
    }
}
pub fn repr(v: &Value) -> Result<String> {
    let mut out = String::new();
    write(v, &mut out, &mut vec![])?;
    Ok(out)
}
fn write(v: &Value, out: &mut String, inside: &mut Vec<usize>) -> Result<()> {
    if inside.len() > DEEPEST as usize {
        return deep(" while getting the repr of an object");
    }
    if out.len() > 100_000_000 {
        return raise(Kind::MemoryError, "");
    }
    let mut row = |things: &[Value], (open, close): (&str, &str), at: usize, out: &mut String| -> Result<()> {
        if inside.contains(&at) {
            out.push_str(open);
            out.push_str("...");
            out.push_str(close);
            return Ok(());
        }
        inside.push(at);
        out.push_str(open);
        for (i, v) in things.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            write(v, out, inside)?;
        }
        inside.pop();
        out.push_str(close);
        Ok(())
    };
    match v {
        Value::None => out.push_str("None"),
        Value::Dots => out.push_str("Ellipsis"),
        Value::Bool(b) => out.push_str(if *b { "True" } else { "False" }),
        Value::Int(n) => out.push_str(&n.to_string()),
        Value::Big(n) => {
            let s = n.to_string();
            if s.len() > 4300 {
                return raise(Kind::ValueError, "Exceeds the limit (4300 digits) for integer string conversion; use sys.set_int_max_str_digits() to increase the limit");
            }
            out.push_str(&s);
        }
        Value::Float(x) => out.push_str(&float(*x)),
        Value::Str(s) => out.push_str(&py::repr(s)),
        Value::List(l) => row(&l.0.borrow(), ("[", "]"), Rc::as_ptr(l) as usize, out)?,
        Value::Tuple(t) => row(&t.0, ("(", if t.0.len() == 1 { ",)" } else { ")" }), Rc::as_ptr(t) as usize, out)?,
        Value::Dict(d) => {
            let at = Rc::as_ptr(d) as usize;
            if inside.contains(&at) {
                out.push_str("{...}");
                return Ok(());
            }
            inside.push(at);
            out.push('{');
            for (i, (k, v)) in d.0.borrow().iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write(&k.0, out, inside)?;
                out.push_str(": ");
                write(v, out, inside)?;
            }
            inside.pop();
            out.push('}');
        }
        Value::Set(s) => {
            let all: Vec<Value> = s.0.borrow().keys().map(|k| k.0.clone()).collect();
            if all.is_empty() { out.push_str("set()") } else { row(&all, ("{", "}"), Rc::as_ptr(s) as usize, out)? }
        }
        Value::Range(r) => out.push_str(&if r.step == 1 { format!("range({}, {})", r.start, r.stop) } else { format!("range({}, {}, {})", r.start, r.stop, r.step) }),
        Value::View(d, w) => {
            let all: Vec<Value> = view(d, *w);
            out.push_str(type_name(v));
            row(&all, ("([", "])"), Rc::as_ptr(d) as usize ^ 1, out)?;
        }
        Value::Slice(s) => {
            out.push_str("slice");
            row(&s[..], ("(", ")"), Rc::as_ptr(s) as usize, out)?;
        }
        Value::Func(f) => out.push_str(&format!("<function {} at 0x{:016X}>", f.code.full, Rc::as_ptr(f) as usize)),
        Value::Native(n) => out.push_str(&match type_name(v) {
            "method" => format!("<bound method Reflex.{} of <reflex.Reflex object>>", n.name()),
            "function" => format!("<function {}>", n.name()),
            _ => format!("<built-in function {}>", n.name()),
        }),
        Value::Type(t) => out.push_str(&format!("<class '{}'>", t.name())),
        Value::Bound(b) => out.push_str(&format!("<built-in method {} of {} object>", b.1.name(), type_name(&b.0))),
        Value::Unbound(t, m) => out.push_str(&format!("<method '{}' of '{}' objects>", m.name(), t.name())),
        Value::Iter(i) => out.push_str(&format!("<{} object at 0x{:016X}>", type_name(v), Rc::as_ptr(i) as usize)),
        Value::Hint(h) => out.push_str(&h.text),
    }
    Ok(())
}
pub fn view(d: &Dict, w: View) -> Vec<Value> {
    let d = d.0.borrow();
    d.iter().map(|(k, v)| match w { View::Keys => k.0.clone(), View::Values => v.clone(), View::Items => Value::tuple(vec![k.0.clone(), v.clone()]) }).collect()
}
