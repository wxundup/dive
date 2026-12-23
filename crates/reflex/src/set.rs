//! A set that hands out its things in the same order as Python's: the order of a set of places can decide where a reflex goes. The layout follows setobject.c of Python 3.12.
use crate::value::{Key, Value};

const PROBES: usize = 9;

#[derive(Clone)]
enum Entry {
    Empty,
    /// something was here
    Gone,
    Has(Key),
}
#[derive(Clone)]
pub struct Set {
    table: Vec<Entry>,
    /// places that are not Empty
    fill: usize,
    used: usize,
    /// where pop looks next
    finger: usize,
}
impl Default for Set {
    fn default() -> Self {
        Self { table: vec![Entry::Empty; 8], fill: 0, used: 0, finger: 0 }
    }
}
impl Set {
    pub fn len(&self) -> usize {
        self.used
    }
    /// The place of a key, or the one where it would go: where something was taken away on its way there, or the first empty one.
    fn seek(&self, k: &Key) -> std::result::Result<usize, usize> {
        let mut gone = None;
        let mask = self.table.len() - 1;
        let (mut i, mut perturb) = (k.1 as usize & mask, k.1 as usize);
        loop {
            for j in i..=if i + PROBES <= mask { i + PROBES } else { i } {
                match &self.table[j] {
                    Entry::Empty => return Err(gone.unwrap_or(j)),
                    Entry::Has(o) if o == k => return Ok(j),
                    Entry::Gone => gone = Some(j),
                    _ => (),
                }
            }
            perturb >>= 5;
            i = i.wrapping_mul(5).wrapping_add(1).wrapping_add(perturb) & mask;
        }
    }
    pub fn has(&self, k: &Key) -> bool {
        self.seek(k).is_ok()
    }
    pub fn add(&mut self, k: Key) {
        if let Err(at) = self.seek(&k) {
            let again = matches!(std::mem::replace(&mut self.table[at], Entry::Has(k)), Entry::Gone);
            self.used += 1;
            if again {
                return;
            }
            self.fill += 1;
            if self.fill * 5 >= (self.table.len() - 1) * 3 {
                self.resize(if self.used > 50_000 { self.used * 2 } else { self.used * 4 });
            }
        }
    }
    fn resize(&mut self, least: usize) {
        let mut n = 8;
        while n <= least {
            n <<= 1;
        }
        for e in std::mem::replace(&mut self.table, vec![Entry::Empty; n]) {
            if let Entry::Has(k) = e {
                self.put(k);
            }
        }
        self.fill = self.used;
    }
    /// For a key that is surely not there, into a table without gaps.
    fn put(&mut self, k: Key) {
        if let Err(at) = self.seek(&k) {
            self.table[at] = Entry::Has(k);
        }
    }
    pub fn discard(&mut self, k: &Key) -> bool {
        let at = self.seek(k);
        if let Ok(at) = at {
            self.table[at] = Entry::Gone;
            self.used -= 1;
        }
        at.is_ok()
    }
    pub fn pop(&mut self) -> Option<Value> {
        if self.used == 0 {
            return None;
        }
        let mut i = self.finger & (self.table.len() - 1);
        while !matches!(self.table[i], Entry::Has(_)) {
            i = (i + 1) % self.table.len();
        }
        self.finger = i + 1;
        self.used -= 1;
        match std::mem::replace(&mut self.table[i], Entry::Gone) {
            Entry::Has(k) => Some(k.0),
            _ => None,
        }
    }
    pub fn drain(&mut self) -> impl Iterator<Item = Value> + use<> {
        std::mem::take(self).table.into_iter().filter_map(|e| if let Entry::Has(k) = e { Some(k.0) } else { None })
    }
    pub fn keys(&self) -> impl Iterator<Item = &Key> {
        self.table.iter().filter_map(|e| if let Entry::Has(k) = e { Some(k) } else { None })
    }
    /// The next thing from this place of the table on, and the place after it.
    pub fn next(&self, from: usize) -> Option<(Value, usize)> {
        (from..self.table.len()).find_map(|i| if let Entry::Has(k) = &self.table[i] { Some((k.0.clone(), i + 1)) } else { None })
    }
    /// Makes room for the things of another set or dict.
    pub fn expect(&mut self, more: usize) {
        if (self.fill + more) * 5 >= (self.table.len() - 1) * 3 {
            self.resize((self.used + more) * 2);
        }
    }
    pub fn merge(&mut self, o: &Set) {
        if o.used == 0 {
            return;
        }
        self.expect(o.used);
        if self.fill == 0 && self.table.len() == o.table.len() && o.fill == o.used {
            (self.table, self.fill, self.used) = (o.table.clone(), o.used, o.used);
        } else if self.fill == 0 {
            (self.fill, self.used) = (o.used, o.used);
            o.keys().for_each(|k| self.put(k.clone()));
        } else {
            o.keys().for_each(|k| self.add(k.clone()));
        }
    }
    pub fn copy(&self) -> Set {
        let mut s = Set::default();
        s.merge(self);
        s
    }
    pub fn both(&self, o: &Set) -> Set {
        let (big, small) = if o.used > self.used { (o, self) } else { (self, o) };
        let mut s = Set::default();
        small.keys().filter(|k| big.has(k)).for_each(|k| s.add(k.clone()));
        s
    }
    /// The things of this one that are not in the other. `whole`: the other is no set, so everything is copied first.
    pub fn without(&self, o: &Set, whole: bool) -> Set {
        if whole || self.used >> 2 > o.used {
            let mut s = self.copy();
            o.keys().for_each(|k| { s.discard(k); });
            if s.fill - s.used > (s.table.len() - 1) / 4 {
                s.resize(if s.used > 50_000 { s.used * 2 } else { s.used * 4 });
            }
            return s;
        }
        let mut s = Set::default();
        self.keys().filter(|k| !o.has(k)).for_each(|k| s.add(k.clone()));
        s
    }
    pub fn either(&self, o: &Set) -> Set {
        let mut s = o.copy();
        for k in self.keys() {
            if !s.discard(k) {
                s.add(k.clone());
            }
        }
        s
    }
}
