//! The Ley random generator (SPEC row 65): xoshiro256** seeded from FNV-1a 64 plus SplitMix64, with `ln`, `exp` and `cos`
//! built only from + - * / so they are identical everywhere. A line-for-line port of `proto/ley_proto/rng.py`;
//! `tests/rng_vectors.json` (made by the Python version) pins the two together bit for bit.

const LN2: f64 = 0.6931471805599453;
const TWO_PI: f64 = 6.283185307179586;

pub fn fnv1a64(data: &[u8]) -> u64 {
    let mut h: u64 = 0xCBF29CE484222325;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001B3);
    }
    h
}

fn splitmix64(x: u64) -> (u64, u64) {
    let x = x.wrapping_add(0x9E3779B97F4A7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    (x, z ^ (z >> 31))
}

#[derive(Clone, Debug, PartialEq)]
pub struct LeyRandom {
    pub s: [u64; 4],
}

impl LeyRandom {
    pub fn new(seed_text: &str) -> Self {
        let mut x = fnv1a64(seed_text.as_bytes());
        let mut s = [0u64; 4];
        for w in s.iter_mut() {
            let (nx, z) = splitmix64(x);
            x = nx;
            *w = z;
        }
        LeyRandom { s }
    }

    pub fn next(&mut self) -> u64 {
        let s = &mut self.s;
        let result = s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= t;
        s[3] = s[3].rotate_left(45);
        result
    }

    pub fn random(&mut self) -> f64 {
        (self.next() >> 11) as f64 * (1.0 / 9007199254740992.0)
    }

    /// Unbiased number in 0..n (n > 0).
    pub fn below(&mut self, n: u64) -> u64 {
        let rem = (u64::MAX % n + 1) % n; // 2**64 % n
        loop {
            let x = self.next();
            if rem == 0 || x < u64::MAX - rem + 1 {
                return x % n;
            }
        }
    }

    pub fn randint(&mut self, a: i64, b: i64) -> i64 {
        a + self.below((b - a + 1) as u64) as i64
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        let mut i = items.len();
        while i > 1 {
            i -= 1;
            let j = self.below(i as u64 + 1) as usize;
            items.swap(i, j);
        }
    }

    pub fn weighted(&mut self, weights: &[f64]) -> usize {
        let mut total = 0.0;
        for w in weights {
            total += w;
        }
        let r = self.random() * total;
        let mut run = 0.0;
        for (i, w) in weights.iter().enumerate() {
            run += w;
            if r < run {
                return i;
            }
        }
        weights.len() - 1
    }
}

fn frexp(x: f64) -> (f64, i64) {
    let mut x = x;
    let mut bits = x.to_bits();
    let mut e = ((bits >> 52) & 0x7FF) as i64;
    if e == 0 {
        x *= 18014398509481984.0;
        bits = x.to_bits();
        e = ((bits >> 52) & 0x7FF) as i64 - 54;
    }
    let m_bits = (bits & !(0x7FFu64 << 52)) | (1022u64 << 52);
    (f64::from_bits(m_bits), e - 1022)
}

fn pow2(k: i64) -> f64 {
    f64::from_bits(((k + 1023) as u64) << 52)
}

pub fn ln(x: f64) -> f64 {
    let (mut m, mut e) = frexp(x);
    if m < 0.7071067811865476 {
        m *= 2.0;
        e -= 1;
    }
    let z = (m - 1.0) / (m + 1.0);
    let z2 = z * z;
    let mut term = z;
    let mut total = 0.0;
    let mut k = 1.0;
    for _ in 0..40 {
        total += term / k;
        term *= z2;
        k += 2.0;
    }
    e as f64 * LN2 + 2.0 * total
}

pub fn exp(x: f64) -> f64 {
    if x < -700.0 {
        return 0.0;
    }
    let k = (x / LN2 + 0.5).floor();
    let r = x - k * LN2;
    let mut term = 1.0;
    let mut total = 1.0;
    for i in 1..30 {
        term = term * r / i as f64;
        total += term;
    }
    let k = k as i64;
    if k < -1000 {
        return total * pow2(-1000) * pow2(k + 1000);
    }
    total * pow2(k)
}

pub fn cos(x: f64) -> f64 {
    let n = (x / TWO_PI + 0.5).floor();
    let r = x - n * TWO_PI;
    let r2 = r * r;
    let mut term = 1.0;
    let mut total = 1.0;
    for i in 1..20 {
        term = -term * r2 / ((2 * i - 1) * (2 * i)) as f64;
        total += term;
    }
    total
}
