//! The functions and methods a reflex can call: a few of Python's own, and what Dive adds to look at the screen and to press keys.
use std::collections::{HashSet, VecDeque};
use std::rc::Rc;

use num_bigint::BigInt;

use crate::format::{round_even, round_to, round_whole, to_float, to_int};
use crate::interp::{Interp, It, bind, name_key, things};
use crate::look::Blob;
use crate::ops::{self, Cmp, Num, Op, compare, index_type, key, len, num, truth, type_name};
use crate::set::Set;
use crate::value::{Kind, Map, Method, Native, Result, Ty, Value, View, raise, refused, wrong};
use crate::code::Params;

type Named = Vec<(Rc<str>, Value)>;

/// The arguments of Dive's own functions as Python has them, and how many must be given.
fn shape(n: Native) -> (&'static str, &'static [&'static str], usize) {
    match n {
        Native::Path => ("path", &["start", "goal", "blocked", "cols", "rows"], 5),
        Native::Room => ("room", &["start", "blocked", "cols", "rows"], 4),
        Native::Secs => ("Reflex.run.<locals>.<lambda>", &[], 0),
        Native::Range => ("<lambda>", &[], 0),
        Native::Print | Native::Log => ("Reflex.log", &["self"], 1),
        Native::Cells => ("Reflex.cells", &["self", "x0", "y0", "x1", "y1", "cols", "rows"], 7),
        Native::Snake => ("Reflex.snake", &["self", "x0", "y0", "x1", "y1", "cols", "rows", "me", "food"], 7),
        Native::Find => ("Reflex.find", &["self", "color", "x0", "y0", "x1", "y1", "least"], 2),
        Native::Moving => ("Reflex.moving", &["self", "color", "x0", "y0", "x1", "y1", "least"], 2),
        Native::Coming => ("Reflex.coming", &["self", "color", "x0", "y0", "x1", "y1", "at", "way"], 7),
        Native::Gap => ("Reflex.gap", &["self", "color", "x0", "y0", "x1", "y1"], 6),
        Native::Lanes => ("Reflex.lanes", &["self", "color", "x0", "y0", "x1", "y1", "n"], 7),
        Native::Share => ("Reflex.share", &["self", "x0", "y0", "x1", "y1", "color"], 6),
        Native::Color => ("Reflex.color", &["self", "x", "y"], 3),
        Native::Press => ("Reflex.press", &["self", "key"], 2),
        Native::Hold => ("Reflex.hold", &["self", "key"], 2),
        Native::Release => ("Reflex.release", &["self", "key"], 2),
        Native::Click => ("Reflex.click", &["self", "x", "y"], 3),
        Native::Move => ("Reflex.move", &["self", "x", "y"], 3),
        n => (n.name(), &[], 0),
    }
}
pub fn full(n: Native) -> &'static str {
    shape(n).0
}
/// What an argument is when it is left out
fn left_out(n: Native, name: &str) -> Value {
    match (n, name) {
        (Native::Snake, "me") => "blue".into(),
        (Native::Snake, "food") => "red".into(),
        (_, "least") => Value::Int(30),
        (_, "way") => "left".into(),
        _ => Value::None,
    }
}
fn no_names(what: &str, named: &Named) -> Result<()> {
    if named.is_empty() { Ok(()) } else { wrong(format!("{what}() takes no keyword arguments")) }
}
fn whole_number(v: &Value) -> Result<i64> {
    match index_type(v) {
        Some(Some(n)) => Ok(n),
        Some(None) => raise(Kind::OverflowError, "Python int too large to convert to C ssize_t"),
        None => wrong(format!("'{}' object cannot be interpreted as an integer", type_name(v))),
    }
}
fn int(v: &Value) -> Result<i64> {
    match to_int(v, None)? {
        Value::Int(n) => Ok(n),
        Value::Big(b) => Ok(if b.sign() == num_bigint::Sign::Minus { i64::MIN } else { i64::MAX }),
        _ => Ok(0),
    }
}
/// A number to compute with, where a text would be wrong in Python as well
fn number(v: &Value, op: Op) -> Result<f64> {
    match num(v) {
        Some(n) => ops::as_float(&n),
        None => ops::binary(op, v, &Value::Int(1)).and_then(|v| to_float(&v)),
    }
}
/// The size of a board, which places are compared with
fn below(v: &Value) -> Result<f64> {
    compare(Cmp::Lt, &Value::Int(0), v)?;
    to_float(v)
}
fn blobs(v: Vec<Blob>) -> Value {
    Value::list(v.iter().map(|b| Value::floats(b)).collect())
}

/// Sorts by <, keeping the order of what is the same. It asks for the same pairs first as Python, so that things which cannot be compared give the same error.
fn sort(v: Vec<(Value, Value)>, less: &dyn Fn(&Value, &Value) -> Result<bool>) -> Result<Vec<(Value, Value)>> {
    let n = v.len();
    if n < 2 {
        return Ok(v);
    }
    let mut run = 2;
    let down = less(&v[1].0, &v[0].0)?;
    while run < n && less(&v[run].0, &v[run - 1].0)? == down {
        run += 1;
    }
    let mut v: Vec<Option<(Value, Value)>> = v.into_iter().map(Some).collect();
    if down {
        v[..run].reverse();
    }
    let k = |x: &Option<(Value, Value)>| x.as_ref().map_or(Value::None, |x| x.0.clone());
    if n <= 64 {
        for i in run..n {
            let (one, mut l, mut r) = (k(&v[i]), 0, i);
            while l < r {
                let m = (l + r) / 2;
                if less(&one, &k(&v[m]))? { r = m } else { l = m + 1 }
            }
            v[l..=i].rotate_right(1);
        }
    } else if run < n {
        let mut width = 1;
        while width < n {
            let mut out = Vec::with_capacity(n);
            for start in (0..n).step_by(2 * width) {
                let (mid, end) = ((start + width).min(n), (start + 2 * width).min(n));
                let (mut a, mut b) = (start, mid);
                while a < mid && b < end {
                    if less(&k(&v[b]), &k(&v[a]))? { out.push(v[b].take()); b += 1 } else { out.push(v[a].take()); a += 1 }
                }
                out.extend(v[a..mid].iter_mut().map(Option::take));
                out.extend(v[b..end].iter_mut().map(Option::take));
            }
            v = out;
            width *= 2;
        }
    }
    Ok(v.into_iter().flatten().collect())
}
fn sorted(keys: Vec<(Value, Value)>, backwards: bool) -> Result<Vec<Value>> {
    let mut v = keys;
    if backwards {
        v.reverse();
    }
    let mut v: Vec<Value> = sort(v, &|a, b| compare(Cmp::Lt, a, b))?.into_iter().map(|x| x.1).collect();
    if backwards {
        v.reverse();
    }
    Ok(v)
}

impl Interp<'_, '_> {
    fn with_keys(&mut self, v: Vec<Value>, by: &Value) -> Result<Vec<(Value, Value)>> {
        v.into_iter().map(|x| Ok((if matches!(by, Value::None) { x.clone() } else { self.call(by, vec![x.clone()], vec![])? }, x))).collect()
    }
    fn first(&mut self, v: &Value) -> Result<It> {
        self.iter(v)
    }
    /// Whether a function was given only names it knows, and those as values
    fn options(what: &str, known: &[&str], named: Named) -> Result<Vec<Option<Value>>> {
        let mut out: Vec<Option<Value>> = vec![None; known.len()];
        for (n, v) in named {
            match known.iter().position(|k| **k == *n) {
                Some(i) => out[i] = Some(v),
                None => return wrong(format!("'{n}' is an invalid keyword argument for {what}()")),
            }
        }
        Ok(out)
    }

    pub fn native(&mut self, n: Native, args: Vec<Value>, named: Named) -> Result {
        use Native::*;
        let what = n.name();
        let one = |args: &[Value], named: &Named| -> Result<()> {
            no_names(what, named)?;
            if args.len() == 1 { Ok(()) } else { wrong(format!("{what}() takes exactly one argument ({} given)", args.len())) }
        };
        match n {
            Abs => {
                one(&args, &named)?;
                match num(&args[0]) {
                    Some(Num::F(x)) => Ok(Value::Float(x.abs())),
                    Some(_) if compare(Cmp::Lt, &args[0], &Value::Int(0))? => ops::negative(&args[0]),
                    Some(_) => ops::positive(&args[0]),
                    None => wrong(format!("bad operand type for abs(): '{}'", type_name(&args[0]))),
                }
            }
            Len => {
                one(&args, &named)?;
                len(&args[0]).map_or_else(|| wrong(format!("object of type '{}' has no len()", type_name(&args[0]))), |n| Ok(Value::Int(n as i64)))
            }
            Any | All => {
                one(&args, &named)?;
                let mut it = self.first(&args[0])?;
                while let Some(v) = self.next(&mut it)? {
                    if truth(&v) == (n == Any) {
                        return Ok(Value::Bool(n == Any));
                    }
                }
                Ok(Value::Bool(n == All))
            }
            Isinstance => {
                no_names(what, &named)?;
                if args.len() != 2 {
                    return wrong(format!("isinstance expected 2 arguments, got {}", args.len()));
                }
                isinstance(&args[0], &args[1]).map(Value::Bool)
            }
            Min | Max => {
                let mut o = Self::options(what, &["key", "default"], named)?;
                let (by, or) = (o[0].take().unwrap_or(Value::None), o[1].take());
                if args.is_empty() {
                    return wrong(format!("{what} expected at least 1 argument, got 0"));
                }
                if args.len() > 1 && or.is_some() {
                    return wrong(format!("Cannot specify a default for {what}() with multiple positional arguments"));
                }
                let all = if args.len() > 1 { Value::tuple(args) } else { args.into_iter().next().unwrap_or(Value::None) };
                let mut it = self.first(&all)?;
                let mut best: Option<(Value, Value)> = None;
                while let Some(v) = self.next(&mut it)? {
                    let k = if matches!(by, Value::None) { v.clone() } else { self.call(&by, vec![v.clone()], vec![])? };
                    match &best {
                        Some((b, _)) if !compare(if n == Max { Cmp::Gt } else { Cmp::Lt }, &k, b)? => (),
                        _ => best = Some((k, v)),
                    }
                }
                best.map(|b| b.1).or(or).map_or_else(|| raise(Kind::ValueError, format!("{what}() iterable argument is empty")), Ok)
            }
            Sum => self.sum(args, named),
            Round => {
                if args.len() + named.len() > 2 {
                    return wrong(format!("round() takes at most 2 arguments ({} given)", args.len() + named.len()));
                }
                match (args.is_empty(), named.iter().any(|(n, _)| **n == *"number")) {
                    (true, false) => return wrong("round() missing required argument 'number' (pos 1)"),
                    (false, true) => return wrong("argument for round() given by name ('number') and position (1)"),
                    _ => (),
                }
                let mut o = Self::options(what, &["number", "ndigits"], named)?;
                args.into_iter().enumerate().for_each(|(i, v)| o[i] = Some(v));
                let x = o[0].take().unwrap_or(Value::None);
                let digits = o[1].take().filter(|d| !matches!(d, Value::None));
                match (num(&x), digits) {
                    (None, _) => wrong(format!("type {} doesn't define __round__ method", type_name(&x))),
                    (Some(Num::F(x)), None) => round_even(x),
                    (Some(Num::F(x)), Some(d)) => Ok(Value::Float(round_to(x, whole_number(&d)?)?)),
                    (Some(_), None) => ops::positive(&x),
                    (Some(i), Some(d)) => match whole_number(&d)? {
                        0.. => ops::positive(&x),
                        d => {
                            let i = match i { Num::I(i) => BigInt::from(i), Num::B(b) => (*b).clone(), Num::F(_) => BigInt::ZERO };
                            Ok(if d < -10_000 { Value::Int(0) } else { round_whole(&i, -d as u32, false).into() })
                        }
                    },
                }
            }
            Sorted => {
                if args.len() != 1 {
                    return wrong(format!("sorted expected 1 argument, got {}", args.len()));
                }
                let all = self.collect(&args[0])?;
                let mut o = Self::options("sort", &["key", "reverse"], named)?;
                let keys = self.with_keys(all, &o[0].take().unwrap_or(Value::None))?;
                sorted(keys, o[1].take().is_some_and(|v| truth(&v))).map(Value::list)
            }
            Range => {
                if let Some((n, _)) = named.first() {
                    return wrong(format!("<lambda>() got an unexpected keyword argument '{n}'"));
                }
                let words = match args.len() { 0 => "range expected at least 1 argument, got 0".into(), 4.. => format!("range expected at most 3 arguments, got {}", args.len()), _ => String::new() };
                if !words.is_empty() {
                    return wrong(words);
                }
                let mut p = vec![];
                for a in &args {
                    p.push(whole_number(a)?);
                }
                let (start, stop, step) = match p[..] { [b] => (0, b, 1), [a, b] => (a, b, 1), [a, b, s, ..] => (a, b, s), [] => (0, 0, 1) };
                if step == 0 {
                    return raise(Kind::ValueError, "range() arg 3 must not be zero");
                }
                let r = crate::value::Range { start, stop, step };
                if r.len() == i64::MAX {
                    return raise(Kind::OverflowError, "Python int too large to convert to C ssize_t");
                }
                Ok(if r.len() <= 200_000 { r } else { crate::value::Range { start: 0, stop: 200_000, step: 1 } }.into())
            }
            Print | Log => {
                if let Some((n, _)) = named.first() {
                    return wrong(format!("Reflex.log() got an unexpected keyword argument '{n}'"));
                }
                if self.r.logged.len() < 25 {
                    let words = args.iter().map(ops::str).collect::<Result<Vec<_>>>()?.join(" ");
                    self.r.logged.push(dive_types::py::head(&words, 200).into());
                }
                Ok(Value::None)
            }
            _ => {
                let (full, names, need) = shape(n);
                let own = names.first() == Some(&"self");
                let count = args.len() + own as usize;
                let args = if named.is_empty() && count >= need && count <= names.len() {
                    let mut a = args;
                    a.extend(names[count..].iter().map(|x| left_out(n, x)));
                    a
                } else {
                    let p = Params { names: names.iter().map(|n| Rc::from(*n)).collect(), places: names.len(), ..Params::default() };
                    let defaults: Vec<Value> = names[need..].iter().map(|x| left_out(n, x)).collect();
                    let mut a = if own { vec![Value::None] } else { vec![] };
                    a.extend(args);
                    let mut a = bind(full, &p, &defaults, &[], a, named)?;
                    if own {
                        a.remove(0);
                    }
                    a
                };
                self.own(n, &args)
            }
        }
    }
    /// What Dive adds. The arguments are complete here.
    fn own(&mut self, n: Native, a: &[Value]) -> Result {
        // Python finds this out when the function looks at the picture
        if !self.r.looking && !matches!(n, Native::Path | Native::Room | Native::Secs | Native::Press | Native::Hold | Native::Release | Native::Click | Native::Move) {
            return raise(Kind::AttributeError, "'Reflex' object has no attribute 'now'");
        }
        let place = |v: &[Value]| -> Result<[f64; 4]> { Ok([to_float(&v[0])?, to_float(&v[1])?, to_float(&v[2])?, to_float(&v[3])?]) };
        let least = |v: &Value| match num(v) { Some(n) => ops::as_float(&n), None => ops::binary(Op::Mult, v, &Value::Float(1.0)).map(|_| 0.0) };
        // a side of an area that is compared first
        let side = |v: &Value, o: &Value| if num(v).is_some() { to_float(v) } else { compare(Cmp::Lt, if n == Native::Gap { v } else { &Value::Int(0) }, o).and_then(|_| to_float(v)) };
        match n {
            Native::Secs => Ok(Value::Float(self.r.now() - self.r.start)),
            Native::Path => self.path(a),
            Native::Room => self.room(a),
            Native::Share => {
                let at = place(a)?;
                self.r.share(at, &a[4]).map(Value::Float)
            }
            Native::Color => {
                let (x, y) = (number(&a[0], Op::Add)?, number(&a[1], Op::Add)?);
                Ok(self.r.color(x, y)?.into())
            },
            Native::Find => {
                let at = if matches!(a[1], Value::None) { None } else { Some(place(&a[1..])?) };
                Ok(blobs(self.r.find(&a[0], at, &|| least(&a[5]))?))
            }
            Native::Moving => {
                let at = if matches!(a[1], Value::None) { None } else { Some(place(&a[1..])?) };
                let v = self.r.moving(&a[0], at, &|| least(&a[5]))?;
                Ok(Value::list(v.iter().map(|(b, x, y)| Value::tuple(b.iter().map(|&x| Value::Float(x)).chain([Value::Int(*x), Value::Int(*y)]).collect())).collect()))
            }
            Native::Coming => {
                let at = place(&a[1..])?;
                let way = if let Value::Str(s) = &a[6] { s.as_str() } else { "left" };
                let to = &a[5];
                Ok(self.r.coming(&a[0], at, &|| number(to, Op::Sub), way)?.map_or(Value::None, Value::Float))
            }
            Native::Lanes => {
                let n = int(&a[5])?.clamp(1, 40);
                if num(&a[1]).is_none() || num(&a[3]).is_none() {
                    ops::binary(Op::Sub, &a[3], &a[1])?;
                }
                let (x0, x1) = (to_float(&a[1])?, to_float(&a[3])?);
                let (y0, y1) = (to_float(&a[2])?, to_float(&a[4])?);
                Ok(Value::list(self.r.lanes(&a[0], [x0, y0, x1, y1], n)?.into_iter().map(Value::Int).collect()))
            }
            Native::Gap => {
                self.follow();
                let at = if self.r.me.is_some() { [side(&a[1], &Value::Float(0.0))?, to_float(&a[2])?, side(&a[3], &Value::Float(0.0))?, to_float(&a[4])?] } else { place(&a[1..])? };
                Ok(self.r.gap(&a[0], at)?.map_or(Value::None, |g| Value::floats(&g)))
            }
            Native::Cells => {
                let (cols, rows) = (int(&a[4])?.clamp(1, 80), int(&a[5])?.clamp(1, 80));
                let g = self.r.cells(place(a)?, cols as usize, rows as usize);
                let cell = |c: &[f64; 12]| {
                    let mut d = Map::default();
                    for (i, v) in c.iter().enumerate().filter(|(_, v)| **v > 0.0) {
                        d.insert(name_key(crate::NAMES[i]), Value::Float(*v));
                    }
                    Value::dict(d)
                };
                Ok(Value::list(g.iter().map(|row| Value::list(row.iter().map(cell).collect())).collect()))
            }
            Native::Snake => {
                let (cols, rows) = (int(&a[4])?, int(&a[5])?);
                let at = place(a)?;
                self.r.snake(at, cols, rows, &a[6], &a[7]).map(Value::Int)
            }
            Native::Press => self.r.press(&ops::str(&a[0])?).map(|_| Value::None),
            Native::Hold => self.r.hold(&ops::str(&a[0])?).map(|_| Value::None),
            Native::Release => self.r.release(&ops::str(&a[0])?).map(|_| Value::None),
            Native::Click => self.r.click(to_float(&a[0])?, to_float(&a[1])?).map(|_| Value::None),
            Native::Move => self.r.move_to(to_float(&a[0])?, to_float(&a[1])?).map(|_| Value::None),
            _ => Ok(Value::None),
        }
    }
    fn sum(&mut self, args: Vec<Value>, named: Named) -> Result {
        match args.len() { 0 => return wrong("sum() takes at least 1 positional argument (0 given)"), n if n + named.len() > 2 => return wrong(format!("sum() takes at most 2 arguments ({} given)", n + named.len())), _ => () }
        let mut o = Self::options("sum", &["start"], named)?;
        let mut args = args.into_iter();
        let things = args.next().unwrap_or(Value::None);
        let mut total = args.next().or(o[0].take()).unwrap_or(Value::Int(0));
        let mut it = self.first(&things)?;
        if let Value::Str(_) = total {
            return wrong("sum() can't sum strings [use ''.join(seq) instead]");
        }
        // Python keeps what gets lost behind the last digit of floats, and adds it at the end
        let mut lost = 0.0;
        let mut floats = matches!(total, Value::Float(_));
        while let Some(v) = self.next(&mut it)? {
            if let (true, Value::Float(sum)) = (floats, &total) {
                let s = *sum;
                match &v {
                    Value::Float(x) => {
                        let t = s + x;
                        lost += if s.abs() >= x.abs() { (s - t) + x } else { (x - t) + s };
                        total = Value::Float(t);
                        continue;
                    }
                    Value::Int(n) => { total = Value::Float(s + *n as f64); continue }
                    _ => (),
                }
                total = Value::Float(if lost != 0.0 && lost.is_finite() { s + lost } else { s });
                (floats, lost) = (false, 0.0);
            }
            total = plus(&total, &v)?;
            floats |= matches!((&total, &v), (Value::Float(_), Value::Float(_)));
        }
        match total {
            Value::Float(s) if lost != 0.0 && lost.is_finite() => Ok(Value::Float(s + lost)),
            t => Ok(t),
        }
    }
    /// int(), list() and so on
    pub fn make(&mut self, t: Ty, args: Vec<Value>, named: Named) -> Result {
        let what = t.name();
        let many = |least: usize, most: usize| -> Result<()> {
            let n = args.len();
            if n >= least && n <= most { return Ok(()) }
            let (word, k) = if n < least { ("least", least) } else { ("most", most) };
            if matches!(t, Ty::Int | Ty::Str) { return wrong(format!("{what}() takes at {word} {k} arguments ({n} given)")) }
            let word = if least == most { String::new() } else { format!("at {word} ") };
            wrong(format!("{what} expected {word}{k} argument{}, got {n}", if k == 1 { "" } else { "s" }))
        };
        if !matches!(t, Ty::Int | Ty::Str | Ty::Dict | Ty::Enumerate | Ty::Zip) {
            no_names(what, &named)?;
        }
        match t {
            Ty::Int => {
                many(0, 2)?;
                let base = Self::options("int", &["base"], named)?.remove(0).or(args.get(1).cloned());
                let base = base.map(|b| whole_number(&b)).transpose()?;
                match args.first() { None if base.is_some() => wrong("int() missing string argument"), None => Ok(Value::Int(0)), Some(v) => to_int(v, base) }
            }
            Ty::Float => { many(0, 1)?; args.first().map_or(Ok(0.0), to_float).map(Value::Float) }
            Ty::Str => {
                many(0, 3)?;
                if let Some(v) = args.get(1) { return wrong(if let Value::Str(_) = v { format!("decoding to str: need a bytes-like object, {} found", type_name(&args[0])) } else { format!("str() argument 'encoding' must be str, not {}", type_name(v)) }) }
                let object = Self::options("str", &["object", "encoding", "errors"], named)?.remove(0);
                match args.first().or(object.as_ref()) { None => Ok("".into()), Some(v @ Value::Str(_)) => Ok(v.clone()), Some(v) => ops::str(v).map(Into::into) }
            }
            Ty::Bool => { many(0, 1)?; Ok(Value::Bool(args.first().is_some_and(truth))) }
            Ty::List => { many(0, 1)?; Ok(Value::list(args.first().map_or(Ok(vec![]), |v| self.collect(v))?)) }
            Ty::Tuple => {
                many(0, 1)?;
                match args.first() { Some(t @ Value::Tuple(_)) => Ok(t.clone()), Some(v) => self.collect(v).map(Value::tuple), None => Ok(Value::tuple(vec![])) }
            }
            Ty::Set => {
                many(0, 1)?;
                let mut s = Set::default();
                if let Some(v) = args.first() { self.fill(&mut s, v)? }
                Ok(Value::set(s))
            }
            Ty::Dict => {
                many(0, 1)?;
                let mut d = Map::default();
                self.pairs(&mut d, args.first(), named)?;
                Ok(Value::dict(d))
            }
            Ty::Reversed => {
                many(1, 1)?;
                let v = &args[0];
                let name = match v {
                    Value::List(_) => "list_reverseiterator",
                    Value::Tuple(_) | Value::Str(_) => "reversed",
                    Value::Range(_) => "range_iterator",
                    Value::Dict(_) | Value::View(_, View::Keys) => "dict_reversekeyiterator",
                    Value::View(_, View::Values) => "dict_reversevalueiterator",
                    Value::View(_, View::Items) => "dict_reverseitemiterator",
                    v => return wrong(format!("'{}' object is not reversible", type_name(v))),
                };
                Ok(Value::iter(It::Back(v.clone(), len(v).unwrap_or(0), name)))
            }
            Ty::Enumerate => {
                if args.len() + named.len() > 2 && !args.is_empty() { return wrong(format!("enumerate() takes at most 2 arguments ({} given)", args.len() + named.len())) }
                if let Some((n, _)) = named.iter().find(|(n, _)| **n == *"iterable" && !args.is_empty() || **n != *"iterable" && args.is_empty() && !named.iter().any(|(n, _)| **n == *"iterable")) {
                    return wrong(format!("'{n}' is an invalid keyword argument for enumerate()"));
                }
                let mut o = Self::options("enumerate", &["iterable", "start"], named)?;
                args.into_iter().enumerate().for_each(|(i, v)| o[i] = Some(v));
                let Some(v) = o[0].take() else { return wrong("enumerate() missing required argument 'iterable'") };
                let start = o[1].take().unwrap_or(Value::Int(0));
                if index_type(&start).is_none() { return wrong(format!("'{}' object cannot be interpreted as an integer", type_name(&start))) }
                Ok(Value::iter(It::Enumerate(Box::new(self.iter(&v)?), ops::positive(&start)?)))
            }
            Ty::Zip => {
                let strict = Self::options("zip", &["strict"], named)?.remove(0).is_some_and(|v| truth(&v));
                let mut all = vec![];
                for v in &args {
                    all.push(self.iter(v)?);
                }
                Ok(Value::iter(It::Zip(all, strict)))
            }
        }
    }
    fn fill(&mut self, s: &mut Set, from: &Value) -> Result<()> {
        match from {
            Value::Set(o) => s.merge(&o.0.borrow()),
            v => {
                if let Value::Dict(d) = v {
                    s.expect(d.0.borrow().len());
                }
                for v in self.collect(v)? {
                    s.add(key(&v)?);
                }
            }
        }
        Ok(())
    }
    /// What dict() and update() take: a dict, pairs, and names
    fn pairs(&mut self, d: &mut Map, from: Option<&Value>, named: Named) -> Result<()> {
        match from {
            Some(Value::Dict(o)) => ops::merge(d, &o.0.borrow()),
            Some(v) => for (i, p) in self.collect(v)?.into_iter().enumerate() {
                let Ok(p) = self.collect(&p) else { return wrong(format!("cannot convert dictionary update sequence element #{i} to a sequence")) };
                let [k, v] = &p[..] else { return raise(Kind::ValueError, format!("dictionary update sequence element #{i} has length {}; 2 is required", p.len())) };
                d.insert(key(k)?, v.clone());
            },
            None => (),
        }
        for (n, v) in named {
            d.insert(key(&(&*n).into())?, v);
        }
        Ok(())
    }

    /// of.m(...)
    pub fn method(&mut self, of: &Value, m: Method, args: Vec<Value>, named: Named) -> Result {
        use Method::*;
        let (what, n) = (format!("{}.{}", type_name(of), m.name()), args.len());
        if !named.is_empty() && !matches!((of, m), (Value::List(_), Sort) | (Value::Dict(_), Update)) {
            return wrong(format!("{what}() takes no keyword arguments"));
        }
        let (least, most) = match (of, m) {
            (Value::Str(_), Count) => (1, 3),
            (_, Append | Remove | Add | Discard | Count) => (1, 1),
            (Value::List(_), Pop) => (0, 1),
            (Value::Dict(_), Pop | Get | Setdefault) => (1, 2),
            (Value::Str(_) | Value::List(_) | Value::Tuple(_), Index) => (1, 3),
            (Value::Range(_), Index) => (1, 1),
            (_, Insert) => (2, 2),
            (Value::Dict(_), Update) => (0, 1),
            (Value::Set(_), Update | Union | Difference) => (0, usize::MAX),
            (_, Sort) => (0, 0),
            _ => (0, 0),
        };
        if n < least || n > most {
            return wrong(match (least, most, m) {
                (_, _, Sort) => if n > 2 { format!("sort() takes at most 2 arguments ({n} given)") } else { "sort() takes no positional arguments".into() },
                (0, 0, _) => format!("{what}() takes no arguments ({n} given)"),
                (1, 1, _) => format!("{what}() takes exactly one argument ({n} given)"),
                (1, 3, _) if matches!(of, Value::Str(_)) => format!("{}() takes {} argument{} ({n} given)", m.name(), if n < 1 { "at least 1" } else { "at most 3" }, if n < 1 { "" } else { "s" }),
                (a, b, _) => format!("{} expected {}{} argument{}, got {n}", m.name(), if a == b { "" } else if n < a { "at least " } else { "at most " }, if n < a { a } else { b }, if (if n < a { a } else { b }) == 1 { "" } else { "s" }),
            });
        }
        // where to look: start and stop, counted from the end when they are negative
        let part = |total: usize| -> Result<(usize, usize)> {
            let at = |v: Option<&Value>, or: usize| -> Result<usize> {
                let Some(v) = v.filter(|v| !matches!(v, Value::None) || !matches!(of, Value::Str(_))) else { return Ok(or) };
                match index_type(v) {
                    Some(k) => { let k = k.unwrap_or(i64::MAX); Ok((if k < 0 { (k + total as i64).max(0) } else { k } as usize).min(total)) }
                    None => wrong(if matches!(of, Value::Str(_)) { "slice indices must be integers or None or have an __index__ method" } else { "slice indices must be integers or have an __index__ method" }),
                }
            };
            Ok((at(args.get(1), 0)?, at(args.get(2), total)?))
        };
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::None);
        match of {
            Value::List(l) => {
                let l = &l.0;
                match m {
                    Append => l.borrow_mut().push(arg(0)),
                    Clear => { let old = l.take(); drop(old) }
                    Copy => { let v = l.borrow().clone(); return Ok(Value::list(v)) }
                    Reverse => l.borrow_mut().reverse(),
                    Insert => {
                        let i = whole_number(&arg(0))?;
                        let mut l = l.borrow_mut();
                        let n = l.len() as i64;
                        l.insert(if i < 0 { (i + n).max(0) } else { i.min(n) } as usize, arg(1));
                    }
                    Pop => {
                        let i = if n == 0 { -1 } else { whole_number(&args[0])? };
                        let mut l = l.borrow_mut();
                        if l.is_empty() {
                            return raise(Kind::IndexError, "pop from empty list");
                        }
                        let i = if i < 0 { i + l.len() as i64 } else { i };
                        return if i >= 0 && (i as usize) < l.len() { Ok(l.remove(i as usize)) } else { raise(Kind::IndexError, "pop index out of range") };
                    }
                    Remove => {
                        let found = ops::find(&l.borrow(), &args[0])?;
                        let Some(i) = found else { return raise(Kind::ValueError, "list.remove(x): x not in list") };
                        let old = l.borrow_mut().remove(i);
                        drop(old);
                    }
                    Index => {
                        let l = l.borrow();
                        let (a, b) = part(l.len())?;
                        return match ops::find(&l[a..b.max(a)], &args[0])? { Some(i) => Ok(Value::Int((a + i) as i64)), None => raise(Kind::ValueError, format!("{} is not in list", ops::repr(&args[0])?)) };
                    }
                    Count => return Ok(Value::Int(l.borrow().iter().filter(|v| ops::same(v, &args[0])).count() as i64)),
                    _ => {
                        let mut o = Self::options("sort", &["key", "reverse"], named)?;
                        let all = l.take(); // it looks empty meanwhile, as in Python
                        let made = self.with_keys(all.clone(), &o[0].take().unwrap_or(Value::None)).and_then(|k| sorted(k, o[1].take().is_some_and(|v| truth(&v))));
                        let touched = !l.borrow().is_empty();
                        let (new, done) = match made { Ok(v) => (v, Ok(())), Err(e) => (all, Err(e)) };
                        let old = l.replace(new);
                        drop(old);
                        done?;
                        if touched {
                            return raise(Kind::ValueError, "list modified during sort");
                        }
                    }
                }
            }
            Value::Dict(d) => {
                let map = &d.0;
                match m {
                    Items | Keys | Values => return Ok(Value::View(d.clone(), match m { Items => View::Items, Keys => View::Keys, _ => View::Values })),
                    Get => { let v = map.borrow().get(&key(&args[0])?).cloned(); return Ok(v.unwrap_or(arg(1))) }
                    Setdefault => { let k = key(&args[0])?; return Ok(map.borrow_mut().entry(k).or_insert_with(|| arg(1)).clone()) }
                    Pop => {
                        // an empty dict does not even look at the key
                        let old = if map.borrow().is_empty() { None } else { let k = key(&args[0])?; map.borrow_mut().shift_remove(&k) };
                        return old.or(args.get(1).cloned()).map_or_else(|| raise(Kind::KeyError, ops::repr(&args[0])?), Ok);
                    }
                    Clear => { let old = map.take(); drop(old) }
                    Copy => { let v = map.borrow().clone(); return Ok(Value::dict(v)) }
                    _ => {
                        let mut more = Map::default();
                        self.pairs(&mut more, args.first(), named)?;
                        ops::merge(&mut map.borrow_mut(), &more);
                    }
                }
            }
            Value::Set(s) => {
                let set = &s.0;
                match m {
                    Add => { let k = key(&args[0])?; set.borrow_mut().add(k) }
                    Discard | Remove => {
                        let there = match &args[0] { Value::Set(_) => false, v => { let k = key(v)?; set.borrow_mut().discard(&k) } };
                        if m == Remove && !there {
                            return raise(Kind::KeyError, ops::repr(&args[0])?);
                        }
                    }
                    Pop => { let v = set.borrow_mut().pop(); return v.map_or_else(|| raise(Kind::KeyError, "'pop from an empty set'"), Ok) }
                    Clear => { let old = set.take(); drop(old) }
                    Copy => { let c = set.borrow().copy(); return Ok(Value::set(c)) }
                    Update => for v in &args {
                        if matches!(v, Value::Set(o) if Rc::ptr_eq(o, s)) { continue }
                        let mut own = set.take();
                        let done = self.fill(&mut own, v);
                        let old = set.replace(own);
                        drop(old);
                        done?;
                    },
                    Union => {
                        let mut out = set.borrow().copy();
                        for v in &args { if !matches!(v, Value::Set(o) if Rc::ptr_eq(o, s)) { self.fill(&mut out, v)? } }
                        return Ok(Value::set(out));
                    }
                    _ => {
                        if args.is_empty() {
                            let c = set.borrow().copy();
                            return Ok(Value::set(c));
                        }
                        let mut out: Option<Set> = None;
                        for v in &args {
                            let (whole, o) = match v {
                                Value::Set(o) => (false, o.0.borrow().clone()),
                                v => { let mut o = Set::default(); self.fill(&mut o, v)?; (!matches!(v, Value::Dict(_)), o) }
                            };
                            out = Some(match out { None => set.borrow().without(&o, whole), Some(s) => s.without(&o, true) });
                        }
                        return Ok(Value::set(out.unwrap_or_default()));
                    }
                }
            }
            Value::Tuple(t) => {
                if m == Count {
                    return Ok(Value::Int(t.0.iter().filter(|v| ops::same(v, &args[0])).count() as i64));
                }
                let (a, b) = part(t.0.len())?;
                return match ops::find(&t.0[a..b.max(a)], &args[0])? { Some(i) => Ok(Value::Int((a + i) as i64)), None => raise(Kind::ValueError, "tuple.index(x): x not in tuple") };
            }
            Value::Str(s) => {
                let (a, b) = part(ops::chars(s))?;
                let Value::Str(x) = &args[0] else { return wrong(format!("must be str, not {}", type_name(&args[0]))) };
                let piece: String = s.chars().skip(a).take(b.saturating_sub(a)).collect();
                return match m {
                    Count => Ok(Value::Int(if x.is_empty() { ops::chars(&piece) + 1 } else { piece.matches(x.as_str()).count() } as i64)),
                    _ => piece.find(x.as_str()).map_or_else(|| raise(Kind::ValueError, "substring not found"), |i| Ok(Value::Int((a + ops::chars(&piece[..i])) as i64))),
                };
            }
            Value::Range(r) => {
                let there = ops::contains(of, &args[0])? == Some(true);
                if m == Count {
                    return Ok(Value::Int(there as i64));
                }
                return match (there, num(&args[0])) {
                    (true, Some(n)) => Ok(Value::Int((ops::as_float(&n)? as i64 - r.start) / r.step)),
                    _ => raise(Kind::ValueError, if index_type(&args[0]).is_some() { format!("{} is not in range", ops::repr(&args[0])?) } else { "sequence.index(x): x not in sequence".into() }),
                };
            }
            _ => (),
        }
        Ok(Value::None)
    }

    // --- boards ---------------------------------------------------------------
    /// A square of a board, and whether each number of it is a float
    fn square(&mut self, v: &Value) -> Result<(Vec<Value>, Option<[f64; 2]>)> {
        let v = self.collect(v)?;
        let at = match &v[..] { [a, b, ..] => num(a).zip(num(b)), _ => None };
        Ok((v, at.map(|(a, b)| Ok::<_, Box<crate::value::Stop>>([ops::as_float(&a)?, ops::as_float(&b)?])).transpose()?))
    }
    fn taken(&mut self, v: &Value) -> Result<HashSet<[u64; 2]>> {
        let mut out = HashSet::new();
        for c in self.collect(v)? {
            key(&c)?;
            if let Value::Tuple(t) = &c && let [a, b] = &t.0[..] && let (Some(a), Some(b)) = (num(a), num(b)) {
                out.insert(bits([ops::as_float(&a)?, ops::as_float(&b)?]));
            }
        }
        Ok(out)
    }
    fn path(&mut self, a: &[Value]) -> Result {
        let ((start, s), (goal, g)) = (self.square(&a[0])?, self.square(&a[1])?);
        let blocked = self.taken(&a[2])?;
        if start.len() == goal.len() && start.iter().zip(&goal).all(|(a, b)| ops::same(a, b)) {
            return Ok(Value::list(vec![]));
        }
        let Some(s) = s else { return if start.len() < 2 { raise(Kind::IndexError, "tuple index out of range") } else { ops::binary(Op::Add, start.iter().find(|v| num(v).is_none()).unwrap_or(&Value::None), &Value::Int(1)) } };
        let (cols, rows) = (below(&a[3])?, below(&a[4])?);
        let goal = g.filter(|_| goal.len() == 2).map(bits);
        let float = [matches!(start[0], Value::Float(_)), matches!(start[1], Value::Float(_))];
        let mut came = std::collections::HashMap::from([(bits(s), None)]);
        let mut todo = VecDeque::from([s]);
        while let Some(at) = todo.pop_front() {
            if Some(bits(at)) == goal {
                let (mut way, mut at) = (vec![], at);
                while let Some(Some(before)) = came.get(&bits(at)) {
                    let one = |i: usize| if float[i] { Value::Float(at[i]) } else { Value::Int(at[i] as i64) };
                    way.push(Value::tuple(vec![one(0), one(1)]));
                    at = *before;
                }
                way.reverse();
                return Ok(Value::list(way));
            }
            for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                let n = [at[0] + dx, at[1] + dy];
                let k = bits(n);
                if 0.0 <= n[0] && n[0] < cols && 0.0 <= n[1] && n[1] < rows && !came.contains_key(&k) && (!blocked.contains(&k) || Some(k) == goal) {
                    came.insert(k, Some(at));
                    todo.push_back(n);
                }
            }
            if came.len() > 1_000_000 {
                return refused("one call of step takes too long"); // Python would go on without end on a board of that size
            }
        }
        Ok(Value::list(vec![]))
    }
    fn room(&mut self, a: &[Value]) -> Result {
        let (start, s) = self.square(&a[0])?;
        let Some(s) = s.filter(|_| start.len() == 2) else {
            return if start.len() < 2 { raise(Kind::ValueError, format!("not enough values to unpack (expected 2, got {})", start.len())) } else if start.len() > 2 { raise(Kind::ValueError, "too many values to unpack (expected 2)") } else { ops::binary(Op::Add, &start[0], &Value::Int(1)) };
        };
        let (cols, rows) = (below(&a[2])?, below(&a[3])?);
        if things(&a[1])?.is_none() {
            return wrong(format!("argument of type '{}' is not iterable", type_name(&a[1])));
        }
        let blocked = self.taken(&a[1])?;
        let (mut seen, mut todo) = (HashSet::from([bits(s)]), vec![s]);
        while let Some([x, y]) = todo.pop() {
            for n in [[x + 1.0, y], [x - 1.0, y], [x, y + 1.0], [x, y - 1.0]] {
                if 0.0 <= n[0] && n[0] < cols && 0.0 <= n[1] && n[1] < rows && !blocked.contains(&bits(n)) && seen.insert(bits(n)) {
                    todo.push(n);
                }
            }
            if seen.len() > 1_000_000 {
                return refused("one call of step takes too long");
            }
        }
        Ok(Value::Int(seen.len() as i64))
    }
}
fn bits(p: [f64; 2]) -> [u64; 2] {
    p.map(|x| (x + 0.0).to_bits())
}
/// a + b without the limit on how big it gets, for sum()
fn plus(a: &Value, b: &Value) -> Result {
    match (a, b) {
        (Value::List(x), Value::List(y)) => Ok(Value::list([&x.0.borrow()[..], &y.0.borrow()].concat())),
        (Value::Tuple(x), Value::Tuple(y)) => Ok(Value::tuple([&x.0[..], &y.0].concat())),
        _ => ops::binary(Op::Add, a, b),
    }
}
fn isinstance(v: &Value, t: &Value) -> Result<bool> {
    let bad = "isinstance() arg 2 must be a type, a tuple of types, or a union";
    match t {
        Value::Type(t) => Ok(type_name(v) == t.name() || *t == Ty::Int && matches!(v, Value::Bool(_))),
        Value::Tuple(ts) => {
            for t in &ts.0 {
                if isinstance(v, t)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Value::Hint(h) => match &h.types {
            Some(ts) => {
                for t in ts {
                    if matches!(t, Value::None) { if matches!(v, Value::None) { return Ok(true) } } else if isinstance(v, t)? { return Ok(true) }
                }
                Ok(false)
            }
            None => wrong("isinstance() argument 2 cannot be a parameterized generic"),
        },
        _ => wrong(bad),
    }
}
