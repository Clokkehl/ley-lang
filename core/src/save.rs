//! Save files. A save is a replay: the seed, the numbered choices made so far, and a fingerprint of the program.
//! The file format is identical to the Python tool's (`ley_save` 1), so either tool can load the other's saves.
use std::fs;
use std::path::{Path, PathBuf};

pub const SAVE_FORMAT: i64 = 1;

// ---------------------------------------------------------------- SHA-256
pub struct Sha256 {
    h: [u32; 8],
    buf: Vec<u8>,
    len: u64,
}

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
    0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
    0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

impl Sha256 {
    pub fn new() -> Sha256 {
        Sha256 {
            h: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19],
            buf: Vec::new(),
            len: 0,
        }
    }

    fn block(&mut self, b: &[u8]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = self.h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v[7] = v[6];
            v[6] = v[5];
            v[5] = v[4];
            v[4] = v[3].wrapping_add(t1);
            v[3] = v[2];
            v[2] = v[1];
            v[1] = v[0];
            v[0] = t1.wrapping_add(t2);
        }
        for i in 0..8 {
            self.h[i] = self.h[i].wrapping_add(v[i]);
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        self.len += data.len() as u64;
        self.buf.extend_from_slice(data);
        while self.buf.len() >= 64 {
            let chunk: Vec<u8> = self.buf.drain(..64).collect();
            self.block(&chunk);
        }
    }

    pub fn hex(mut self) -> String {
        let bits = self.len * 8;
        let mut pad = vec![0x80u8];
        while (self.buf.len() + pad.len()) % 64 != 56 {
            pad.push(0);
        }
        pad.extend_from_slice(&bits.to_be_bytes());
        let len = self.len;
        self.update(&pad);
        self.len = len;
        self.h.iter().map(|x| format!("{:08x}", x)).collect()
    }
}

// ---------------------------------------------------------------- fingerprint
fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || (name == "generated" && e.path().is_dir()) {
            continue;
        }
        if p.is_dir() {
            walk(&p, out);
        } else if name.ends_with(".ley") {
            out.push(p);
        }
    }
}

/// A hash of every source file and ley.toml, so a save can tell when the game has changed since it was made.
pub fn program_fingerprint(project: &str) -> String {
    let path = Path::new(project);
    let mut h = Sha256::new();
    let (files, base): (Vec<PathBuf>, PathBuf) = if path.is_dir() {
        let mut v = Vec::new();
        walk(path, &mut v);
        v.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
        v.push(path.join("ley.toml"));
        if let Ok(rd) = fs::read_dir(path.join("setup")) {
            let mut s: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|x| x == "csv" || x == "toml").unwrap_or(false)).collect();
            s.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
            v.extend(s);
        }
        (v, path.to_path_buf())
    } else {
        let dir = path.parent().map(|p| p.to_path_buf()).filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| PathBuf::from("."));
        (vec![path.to_path_buf(), dir.join("ley.toml")], dir)
    };
    for f in files {
        if let Ok(bytes) = fs::read(&f) {
            let rel = f.strip_prefix(&base).unwrap_or(&f).to_string_lossy().replace('\\', "/");
            h.update(rel.as_bytes());
            h.update(&bytes);
        }
    }
    h.hex()
}

// ---------------------------------------------------------------- JSON (just enough)
pub fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '\u{8}' => o.push_str("\\b"),
            '\u{c}' => o.push_str("\\f"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                let mut b = [0u16; 2];
                for u in c.encode_utf16(&mut b) {
                    o.push_str(&format!("\\u{:04x}", u));
                }
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// `save castle` keeps the save in the project's `.ley-saves` folder. A slot name is letters, digits, `-` and `_` only (up
/// to 40), so typing at the game can never write anywhere else. Mirror of `slot_path` in ley.py.
pub fn slot_path(project: &str, name: &str) -> Result<String, String> {
    if name.is_empty() || name.chars().count() > 40 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("a save name is letters, digits, `-` and `_` (up to 40), for example `save castle`".into());
    }
    Ok(format!("{}/.ley-saves/{}.leysave", slot_root(project), name))
}

fn slot_root(project: &str) -> String {
    let p = std::path::Path::new(project);
    if p.is_dir() {
        project.trim_end_matches('/').to_string()
    } else {
        p.parent().map(|d| d.to_string_lossy().to_string()).filter(|d| !d.is_empty()).unwrap_or_else(|| ".".into())
    }
}

pub fn list_slots(project: &str) -> Vec<String> {
    let dir = format!("{}/.ley-saves", slot_root(project));
    let mut v: Vec<String> = fs::read_dir(dir).map(|d| d.filter_map(|e| e.ok()).filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".leysave")).map(String::from)).collect()).unwrap_or_default();
    v.sort();
    v
}

pub struct Save {
    pub seed: i64,
    pub choices: Vec<usize>,
    pub answers: Vec<String>,
    pub picks: Vec<String>,
    pub program: String,
}

pub fn write_save(out: &str, project: &str, seed: i64, choices: &[usize], answers: &[String], picks: &[String], checkpoints: &[(String, usize, usize)], tick: i64, scenes: i64, ending: &Option<String>) -> Result<(), String> {
    let mut s = String::from("{\n");
    s.push_str(&format!("  \"ley_save\": {},\n  \"seed\": {},\n", SAVE_FORMAT, seed));
    if choices.is_empty() {
        s.push_str("  \"choices\": [],\n");
    } else {
        s.push_str("  \"choices\": [\n");
        s.push_str(&choices.iter().map(|c| format!("    {}", c)).collect::<Vec<_>>().join(",\n"));
        s.push_str("\n  ],\n");
    }
    if !answers.is_empty() {
        s.push_str("  \"answers\": [\n");
        s.push_str(&answers.iter().map(|x| format!("    {}", json_str(x))).collect::<Vec<_>>().join(",\n"));
        s.push_str("\n  ],\n");
    }
    s.push_str("  \"picks\": [");
    s.push_str(&picks.iter().map(|x| format!("\n    {}", json_str(x))).collect::<Vec<_>>().join(","));
    s.push_str(if picks.is_empty() { "],\n" } else { "\n  ],\n" });
    if !checkpoints.is_empty() {
        s.push_str("  \"checkpoints\": [");
        s.push_str(&checkpoints.iter().map(|(n, c, a)| format!("\n    [\n      {},\n      {},\n      {}\n    ]", json_str(n), c, a)).collect::<Vec<_>>().join(","));
        s.push_str("\n  ],\n");
    }
    s.push_str(&format!("  \"program\": {},\n  \"tick\": {},\n  \"scenes\": {},\n", json_str(&program_fingerprint(project)), tick, scenes));
    s.push_str(&format!("  \"ending\": {}\n}}\n", match ending { Some(e) => json_str(e), None => "null".into() }));
    fs::write(out, s).map_err(|e| format!("cannot write {}: {}", out, e))
}

/// The text items of a JSON array under `key` (empty when the key is missing).
fn str_array(text: &str, key: &str) -> Result<Vec<String>, ()> {
    let not = || ();
    let mut answers: Vec<String> = vec![];
    let k = format!("\"{}\"", key);
    let field = |_: &str| -> Option<usize> { text.find(&k).map(|i| i + k.len()) };
    if let Some(ai) = field(key) {
        let rest = &text[ai..];
        let a = rest.find('[').ok_or_else(not)?;
        let mut chars = rest[a + 1..].chars().peekable();
        loop {
            match chars.next() {
                Some('"') => {
                    let mut cur = String::new();
                    let mut units: Vec<u16> = vec![];
                    let flush = |units: &mut Vec<u16>, cur: &mut String| {
                        if !units.is_empty() {
                            cur.push_str(&String::from_utf16_lossy(units));
                            units.clear();
                        }
                    };
                    loop {
                        match chars.next() {
                            Some('"') | None => break,
                            Some('\\') => match chars.next() {
                                Some('u') => {
                                    let hex: String = (0..4).filter_map(|_| chars.next()).collect();
                                    units.push(u16::from_str_radix(&hex, 16).map_err(|_| not())?);
                                }
                                Some(e) => {
                                    flush(&mut units, &mut cur);
                                    cur.push(match e { 'n' => '\n', 'r' => '\r', 't' => '\t', 'b' => '\u{8}', 'f' => '\u{c}', o => o });
                                }
                                None => break,
                            },
                            Some(c) => {
                                flush(&mut units, &mut cur);
                                cur.push(c);
                            }
                        }
                    }
                    flush(&mut units, &mut cur);
                    answers.push(cur);
                }
                Some(']') | None => break,
                _ => {}
            }
        }
    }
    Ok(answers)
}

pub fn read_save(path: &str) -> Result<Save, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("cannot read {}: {}", path, e))?;
    let not = || format!("{} is not a Ley save file this version understands", path);
    let field = |key: &str| -> Option<usize> {
        let k = format!("\"{}\"", key);
        text.find(&k).map(|i| i + k.len())
    };
    let num_after = |key: &str| -> Option<i64> {
        let i = field(key)?;
        let rest = text[i..].trim_start_matches(|c: char| c == ':' || c.is_whitespace());
        let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '-')).unwrap_or(rest.len());
        rest[..end].parse().ok()
    };
    if num_after("ley_save") != Some(SAVE_FORMAT) {
        return Err(not());
    }
    let seed = num_after("seed").ok_or_else(not)?;
    let ci = field("choices").ok_or_else(not)?;
    let rest = &text[ci..];
    let (a, b) = (rest.find('[').ok_or_else(not)?, rest.find(']').ok_or_else(not)?);
    let choices = rest[a + 1..b].split(',').filter_map(|x| x.trim().parse().ok()).collect();
    let answers = str_array(&text, "answers").map_err(|_| not())?;
    let picks = str_array(&text, "picks").map_err(|_| not())?;
    let pi = field("program").ok_or_else(not)?;
    let rest = &text[pi..];
    let q1 = rest.find('"').ok_or_else(not)?;
    let q2 = rest[q1 + 1..].find('"').ok_or_else(not)? + q1 + 1;
    Ok(Save { seed, choices, answers, picks, program: rest[q1 + 1..q2].to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sha() {
        let mut h = Sha256::new();
        h.update(b"abc");
        assert_eq!(h.hex(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let mut h = Sha256::new();
        h.update(&vec![b'a'; 1000]);
        assert_eq!(h.hex(), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3");
    }
}
