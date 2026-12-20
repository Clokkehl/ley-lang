//! `ley format`: layout only, never changes what a program means (checked by comparing the token streams).
//! Port of the format half of proto/ley_proto/formatter.py.
use crate::lexer::tokenize;
use crate::{LeyError, R};
use std::path::{Path, PathBuf};

const DECLS: &[&str] = &["scene", "rule", "entity", "fn", "event", "enum", "trait", "record", "relation", "modifier", "whenever", "grammar"];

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

// ------------------------------------------------------------------ fix
fn indent_of(l: &str) -> usize {
    l.chars().take_while(|c| *c == ' ').count()
}

fn py_strip(s: &str) -> &str {
    s.trim_matches(py_space)
}

/// (code, comment) where comment is a trailing `# ...` that is not inside quoted text.
fn split_comment(line: &str) -> (String, String) {
    if let Some(k) = line.rfind('#') {
        if !line[k..].contains('"') {
            return (line[..k].trim_end_matches(py_space).to_string(), line[k..].to_string());
        }
    }
    (line.to_string(), String::new())
}

fn join_note(parts: &[&str]) -> String {
    parts.iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" ")
}

pub struct LintLine {
    pub code: String,
    pub line: usize,
}

/// Applies the suggestions the linter can do by itself. Returns the new text and the (code, line) pairs fixed.
pub fn fix_text(src: &str, warnings: &[LintLine]) -> (String, Vec<(String, usize)>) {
    let mut lines: Vec<String> = src.split('\n').map(|x| x.to_string()).collect();
    let mut fixed: Vec<(String, usize)> = Vec::new();
    let mut ws: Vec<&LintLine> = warnings.iter().collect();
    ws.sort_by_key(|w| std::cmp::Reverse(w.line)); // bottom up, so line numbers stay valid (stable)
    for w in ws {
        if w.line == 0 || w.line - 1 >= lines.len() {
            continue;
        }
        let i = w.line - 1;
        let code = w.code.as_str();
        let l = lines[i].clone();
        let ind = indent_of(&l);
        if code == "S004" && py_strip(&l).starts_with("if not ") {
            lines[i] = format!("{}unless {}", " ".repeat(ind), &py_strip(&l)["if not ".len()..]);
            fixed.push((code.into(), w.line));
        } else if code == "S003" && i + 3 < lines.len() {
            let parts: Vec<(String, String)> = lines[i..i + 4].iter().map(|x| split_comment(py_strip(x))).collect();
            let (c, cc) = &parts[0];
            let (a, ca) = &parts[1];
            let (e, ce) = &parts[2];
            let (b, cb) = &parts[3];
            let note = join_note(&[cc, ca, ce, cb]);
            if c.starts_with("if ")
                && e == "else"
                && indent_of(&lines[i + 1]) == ind + 2
                && indent_of(&lines[i + 3]) == ind + 2
                && indent_of(&lines[i + 2]) == ind
                && a.contains(" = ")
                && b.contains(" = ")
            {
                let (ta, va) = a.split_once(" = ").unwrap();
                let (tb, vb) = b.split_once(" = ").unwrap();
                if ta == tb {
                    let tail = if note.is_empty() { String::new() } else { format!("   {}", note) };
                    lines.splice(i..i + 4, [format!("{}{} = {} if {} else {}{}", " ".repeat(ind), ta, va, &c[3..], vb, tail)]);
                    fixed.push((code.into(), w.line));
                }
            }
        } else if code == "S001" && py_strip(&l).starts_with("for each ") && !l.contains(" where ") && i + 1 < lines.len() {
            let nxt = lines[i + 1].clone();
            let (lc, lcom) = split_comment(&l);
            let (nc, ncom) = split_comment(&nxt);
            if py_strip(&nc).starts_with("if ") && indent_of(&nxt) == ind + 2 {
                let mut j = i + 2;
                while j < lines.len() && (py_strip(&lines[j]).is_empty() || indent_of(&lines[j]) >= ind + 4) {
                    j += 1;
                }
                let body: Vec<String> = lines[i + 2..j].to_vec();
                if !body.is_empty() && !(j < lines.len() && py_strip(&lines[j]).starts_with("else") && indent_of(&lines[j]) == ind + 2) {
                    let note = join_note(&[&lcom, &ncom]);
                    let tail = if note.is_empty() { String::new() } else { format!("   {}", note) };
                    let head = format!("{} where {}{}", lc, &py_strip(&nc)[3..], tail);
                    let mut repl = vec![head];
                    for x in body {
                        repl.push(if py_strip(&x).is_empty() { x } else { x.chars().skip(2).collect() });
                    }
                    lines.splice(i..j, repl);
                    fixed.push((code.into(), w.line));
                }
            }
        }
    }
    (lines.join("\n"), fixed)
}
