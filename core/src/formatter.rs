//! `ley format`: layout only, never changes what a program means (checked by comparing the token streams).
//! Port of the format half of proto/ley_proto/formatter.py.
use crate::lexer::tokenize;
use crate::{LeyError, R};
use std::path::{Path, PathBuf};

const DECLS: &[&str] = &["scene", "rule", "entity", "fn", "event", "enum", "trait", "record", "relation", "modifier", "whenever"];

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

fn is_decl(l: &str) -> bool {
    DECLS.iter().any(|d| l.starts_with(d) && !l[d.len()..].chars().next().map_or(false, is_word))
}

/// `Name name` with nothing else but an optional comment (an instance header).
fn is_inst(l: &str) -> bool {
    let ident = |s: &str| -> usize {
        let mut it = s.char_indices();
        match it.next() {
            Some((_, c)) if c.is_ascii_alphabetic() || c == '_' => {}
            _ => return 0,
        }
        let mut end = 1;
        for (i, c) in it {
            if c.is_ascii_alphanumeric() || c == '_' {
                end = i + c.len_utf8();
            } else {
                break;
            }
        }
        end
    };
    let a = ident(l);
    if a == 0 {
        return false;
    }
    let rest = &l[a..];
    let r2 = rest.trim_start_matches(py_space);
    if r2.len() == rest.len() {
        return false; // needs at least one space between the two names
    }
    let b = ident(r2);
    if b == 0 {
        return false;
    }
    let tail = r2[b..].trim_start_matches(py_space);
    tail.is_empty() || tail.starts_with('#')
}

fn token_list(src: &str) -> R<Vec<(&'static str, String)>> {
    Ok(tokenize(src)?.into_iter().map(|t| (t.kind.word(), t.val)).collect())
}

pub fn format_text(src: &str) -> R<String> {
    let norm = src.replace("\r\n", "\n");
    let lines: Vec<String> = norm.split('\n').map(|l| l.trim_end_matches(py_space).to_string()).collect();
    let mut out: Vec<String> = Vec::new();
    for l in lines {
        if l.is_empty() && out.last().map_or(true, |p| p.is_empty()) {
            continue;
        }
        out.push(l);
    }
    while out.last().map_or(false, |l| l.is_empty()) {
        out.pop();
    }
    let n = out.len();
    let mut starts = std::collections::HashSet::new();
    for (i, l) in out.iter().enumerate() {
        if is_decl(l) || (is_inst(l) && i + 1 < n && out[i + 1].starts_with("  ")) {
            let mut b = i;
            while b > 0 && out[b - 1].starts_with('#') {
                b -= 1;
            }
            starts.insert(b);
        }
    }
    let mut fin: Vec<&str> = Vec::new();
    for (i, l) in out.iter().enumerate() {
        if starts.contains(&i) && fin.last().map_or(false, |p| !p.is_empty()) {
            fin.push("");
        }
        fin.push(l);
    }
    let new = format!("{}\n", fin.join("\n"));
    let trimmed = src.trim_end_matches(py_space);
    let reference = if src.trim_matches(py_space).is_empty() { src.to_string() } else { format!("{}\n", trimmed) };
    if token_list(&new)? != token_list(&reference)? {
        return Err(LeyError::new(
            "formatting would change the meaning of this file, so it was left alone (this is a bug in `ley format`)",
            0,
        ));
    }
    Ok(new)
}

/// Every `.ley` file of a project except the ones under `libs/`, sorted.
pub fn project_files(path: &str) -> Vec<PathBuf> {
    let p = Path::new(path);
    if p.is_file() {
        return vec![p.to_path_buf()];
    }
    let libs = std::fs::canonicalize(p.join("libs")).unwrap_or_else(|_| p.join("libs"));
    let mut out = Vec::new();
    fn walk(d: &Path, libs: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let fp = e.path();
            if fp.is_dir() {
                walk(&fp, libs, out);
            } else if fp.extension().map_or(false, |x| x == "ley") {
                let abs = std::fs::canonicalize(&fp).unwrap_or(fp.clone());
                if !abs.starts_with(libs) {
                    out.push(fp);
                }
            }
        }
    }
    walk(p, &libs, &mut out);
    out.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
    out
}
