//! The Rust random generator and maths must match the Python prototype bit for bit (vectors made by Python).
use ley_core::rng::*;
use std::fs;

fn vectors() -> serde_free::Json {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/rng_vectors.json");
    serde_free::parse(&fs::read_to_string(p).unwrap())
}

// A tiny JSON reader, so the core needs no dependencies.
mod serde_free {
    #[derive(Debug, Clone)]
    pub enum Json {
        Num(f64),
        Str(String),
        Arr(Vec<Json>),
        Obj(Vec<(String, Json)>),
    }
    impl Json {
        pub fn get(&self, k: &str) -> &Json {
            match self {
                Json::Obj(v) => &v.iter().find(|(a, _)| a == k).unwrap().1,
                _ => panic!("not an object"),
            }
        }
        pub fn arr(&self) -> &Vec<Json> {
            match self {
                Json::Arr(v) => v,
                _ => panic!("not an array"),
            }
        }
        pub fn u64s(&self) -> Vec<u64> {
            self.arr().iter().map(|x| x.as_u64()).collect()
        }
        pub fn as_u64(&self) -> u64 {
            match self {
                Json::Str(s) => s.parse().unwrap(),
                Json::Num(n) => *n as u64,
                _ => panic!(),
            }
        }
        pub fn as_str(&self) -> &str {
            match self {
                Json::Str(s) => s,
                _ => panic!(),
            }
        }
    }
    pub fn parse(s: &str) -> Json {
        let c: Vec<char> = s.chars().collect();
        let mut i = 0;
        val(&c, &mut i)
    }
    fn ws(c: &[char], i: &mut usize) {
        while *i < c.len() && c[*i].is_whitespace() {
            *i += 1;
        }
    }
    fn val(c: &[char], i: &mut usize) -> Json {
        ws(c, i);
        match c[*i] {
            '{' => {
                *i += 1;
                let mut v = vec![];
                loop {
                    ws(c, i);
                    if c[*i] == '}' {
                        *i += 1;
                        return Json::Obj(v);
                    }
                    if c[*i] == ',' {
                        *i += 1;
                        continue;
                    }
                    let k = match val(c, i) {
                        Json::Str(s) => s,
                        _ => panic!(),
                    };
                    ws(c, i);
                    *i += 1; // colon
                    v.push((k, val(c, i)));
                }
            }
            '[' => {
                *i += 1;
                let mut v = vec![];
                loop {
                    ws(c, i);
                    if c[*i] == ']' {
                        *i += 1;
                        return Json::Arr(v);
                    }
                    if c[*i] == ',' {
                        *i += 1;
                        continue;
                    }
                    v.push(val(c, i));
                }
            }
            '"' => {
                *i += 1;
                let mut s = String::new();
                while c[*i] != '"' {
                    if c[*i] == '\\' {
                        *i += 1;
                        match c[*i] {
                            'u' => {
                                let h: String = c[*i + 1..*i + 5].iter().collect();
                                s.push(char::from_u32(u32::from_str_radix(&h, 16).unwrap()).unwrap());
                                *i += 4;
                            }
                            'n' => s.push('\n'),
                            o => s.push(o),
                        }
                    } else {
                        s.push(c[*i]);
                    }
                    *i += 1;
                }
                *i += 1;
                Json::Str(s)
            }
            _ => {
                let st = *i;
                while *i < c.len() && !",]}".contains(c[*i]) && !c[*i].is_whitespace() {
                    *i += 1;
                }
                Json::Num(c[st..*i].iter().collect::<String>().parse().unwrap())
            }
        }
    }
}

#[test]
fn streams_match_python() {
    let v = vectors();
    for s in v.get("streams").arr() {
        let seed = s.get("seed").as_str();
        let mut r = LeyRandom::new(seed);
        let want: Vec<u64> = s.get("next").u64s();
        let got: Vec<u64> = (0..want.len()).map(|_| r.next()).collect();
        assert_eq!(got, want, "next() for {}", seed);
        let mut r = LeyRandom::new(seed);
        let want = s.get("random_bits").u64s();
        let got: Vec<u64> = (0..want.len()).map(|_| r.random().to_bits()).collect();
        assert_eq!(got, want, "random() for {}", seed);
        let mut r = LeyRandom::new(seed);
        let ns = [1u64, 2, 3, 6, 7, 100, 1000, (1u64 << 40) + 1];
        let got: Vec<u64> = ns.iter().map(|&n| r.below(n)).collect();
        assert_eq!(got, s.get("below").u64s(), "below() for {}", seed);
        let mut r = LeyRandom::new(seed);
        let got: Vec<i64> = [(1, 6), (-5, 5), (10, 10), (0, 99)].iter().map(|&(a, b)| r.randint(a, b)).collect();
        let want: Vec<i64> = s.get("randint").arr().iter().map(|x| match x { serde_free::Json::Num(n) => *n as i64, _ => panic!() }).collect();
        assert_eq!(got, want, "randint() for {}", seed);
        let mut r = LeyRandom::new(seed);
        let mut l: Vec<u64> = (0..10).collect();
        r.shuffle(&mut l);
        assert_eq!(l, s.get("shuffle").u64s(), "shuffle() for {}", seed);
        let mut r = LeyRandom::new(seed);
        let got: Vec<u64> = (0..8).map(|_| r.weighted(&[1.0, 2.0, 3.0, 0.5]) as u64).collect();
        assert_eq!(got, s.get("weighted").u64s(), "weighted() for {}", seed);
    }
}

#[test]
fn maths_match_python() {
    let v = vectors();
    let m = v.get("maths");
    for (name, f) in [("ln", ln as fn(f64) -> f64), ("exp", exp), ("cos", cos)] {
        for pair in m.get(name).arr() {
            let x = f64::from_bits(pair.arr()[0].as_u64());
            let want = pair.arr()[1].as_u64();
            assert_eq!(f(x).to_bits(), want, "{}({})", name, x);
        }
    }
}
