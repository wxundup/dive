//! Python's random.Random, number for number: the same seed gives the same hand-drawn line and the same ids as in the Python version, so the two can be compared.

pub struct Random {
    mt: [u32; 624],
    at: usize,
}

/// hash(x) of a float, which is what Python takes a float seed for.
fn hash(x: f64) -> u64 {
    const BITS: u32 = 61;
    const PRIME: u64 = (1 << BITS) - 1;
    if !x.is_finite() || x == 0.0 {
        return if x.is_infinite() { 314159 } else { 0 };
    }
    let (mut m, mut e) = (x.abs(), 0i32);
    while m >= 1.0 { m /= 2.0; e += 1 }
    while m < 0.5 { m *= 2.0; e -= 1 }
    let mut out = 0u64;
    while m != 0.0 {
        out = ((out << 28) & PRIME) | (out >> (BITS - 28));
        m *= 268435456.0;
        e -= 28;
        let y = m as u64;
        m -= y as f64;
        out += y;
        if out >= PRIME { out -= PRIME }
    }
    let e = e.rem_euclid(BITS as i32) as u32;
    out = ((out << e) & PRIME) | if e == 0 { 0 } else { out >> (BITS - e) };
    if x < 0.0 { (out as i64).wrapping_neg() as u64 } else { out }
}

impl Random {
    pub fn new(seed: f64) -> Self {
        Self::from_int(hash(seed))
    }
    pub fn from_int(seed: u64) -> Self {
        let key = if seed >> 32 == 0 { vec![seed as u32] } else { vec![seed as u32, (seed >> 32) as u32] };
        let mut mt = [0u32; 624];
        mt[0] = 19650218;
        for i in 1..624 {
            mt[i] = 1812433253u32.wrapping_mul(mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_add(i as u32);
        }
        let (mut i, mut j) = (1, 0);
        for _ in 0..624 {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1664525)).wrapping_add(key[j]).wrapping_add(j as u32);
            i += 1;
            j = (j + 1) % key.len();
            if i >= 624 { mt[0] = mt[623]; i = 1 }
        }
        for _ in 0..623 {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1566083941)).wrapping_sub(i as u32);
            i += 1;
            if i >= 624 { mt[0] = mt[623]; i = 1 }
        }
        mt[0] = 0x8000_0000;
        Self { mt, at: 624 }
    }
    /// Another one every time.
    pub fn any() -> Self {
        Self::from_int(chance())
    }
    fn word(&mut self) -> u32 {
        if self.at >= 624 {
            for i in 0..624 {
                let y = (self.mt[i] & 0x8000_0000) | (self.mt[(i + 1) % 624] & 0x7fff_ffff);
                self.mt[i] = self.mt[(i + 397) % 624] ^ (y >> 1) ^ if y & 1 == 1 { 0x9908_b0df } else { 0 };
            }
            self.at = 0;
        }
        let mut y = self.mt[self.at];
        self.at += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }
    pub fn random(&mut self) -> f64 {
        let (a, b) = (self.word() >> 5, self.word() >> 6);
        (a as f64 * 67108864.0 + b as f64) / 9007199254740992.0
    }
    pub fn uniform(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.random()
    }
    /// A whole number from 0 up to and without n.
    pub fn below(&mut self, n: u32) -> u32 {
        let shift = n.leading_zeros();
        loop {
            let r = self.word() >> shift;
            if r < n { return r }
        }
    }
}

/// 64 bits that nobody can foresee. The standard library draws them for its hash maps, which saves a crate.
fn chance() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish()
}
/// random.random()
pub fn random() -> f64 {
    (chance() >> 11) as f64 / 9007199254740992.0
}
