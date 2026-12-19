use crate::{LeyError, R};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Int,
    Double,
    Percent,
    Name,
    Op,
    Newline,
    Indent,
    Dedent,
    Eof,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Int => "int",
            Kind::Double => "double",
            Kind::Percent => "percent",
            Kind::Name => "name",
            Kind::Op => "op",
            Kind::Newline => "newline",
            Kind::Indent => "indent",
            Kind::Dedent => "dedent",
            Kind::Eof => "eof",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Tok {
    pub kind: Kind,
    pub val: String,
    pub line: usize,
}

fn tok(kind: Kind, val: String, line: usize) -> Tok {
    Tok { kind, val, line }
}

const OPS2: &[&str] = &["==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "->", "..", "??"];
const OPS1: &str = "+-*/%<>=()[]{},.:|";

fn slice(s: &[char], a: usize, b: usize) -> String {
    let b = b.min(s.len());
    let a = a.min(b);
    s[a..b].iter().collect()
}

/// Python's `repr` of a one-character string, for the "unexpected character" message.
fn py_repr_char(c: char) -> String {
    match c {
        '\'' => "\"'\"".to_string(),
        '\\' => "'\\\\'".to_string(),
        '\n' => "'\\n'".to_string(),
        '\t' => "'\\t'".to_string(),
        '\r' => "'\\r'".to_string(),
        c if (c as u32) < 0x20 || c as u32 == 0x7f => format!("'\\x{:02x}'", c as u32),
        c => format!("'{}'", c),
    }
}

/// `s[j-1]` is an opening quote. Return the index of its closing quote. Inside { } a nested quoted text may appear.
pub fn scan_string(s: &[char], mut j: usize, lineno: usize) -> R<usize> {
    let mut depth: i64 = 0;
    let n = s.len();
    while j < n {
        let c = s[j];
        if c == '\\' {
            j += 2;
            continue;
        }
        if c == '{' {
            depth += 1;
        } else if c == '}' {
            depth = (depth - 1).max(0);
        } else if c == '"' {
            if depth == 0 {
                return Ok(j);
            }
            j = scan_string(s, j + 1, lineno)?;
        }
        j += 1;
    }
    Err(LeyError::new("this text is missing its closing quote (or a `{` in it is never closed)", lineno))
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit() || (!c.is_ascii() && c.is_numeric() && c.to_digit(10).is_some())
}

fn is_alnum(c: char) -> bool {
    c.is_alphanumeric()
}

/// Lex one physical line (without indentation). Returns the tokens and the new bracket depth.
pub fn lex_line(s: &[char], lineno: usize, mut depth: i64) -> R<(Vec<Tok>, i64)> {
    let mut toks = Vec::new();
    let mut i = 0;
    let n = s.len();
    while i < n {
        let c = s[i];
        if c == ' ' {
            i += 1;
        } else if c == '#' {
            break;
        } else if c == '"' {
            let j = scan_string(s, i + 1, lineno)?;
            toks.push(tok(Kind::Text, slice(s, i + 1, j), lineno));
            i = j + 1;
        } else if is_digit(c) {
            let mut j = i;
            while j < n && is_digit(s[j]) {
                j += 1;
            }
            let mut kind = Kind::Int;
            if j + 1 < n && s[j] == '.' && is_digit(s[j + 1]) {
                j += 1;
                while j < n && is_digit(s[j]) {
                    j += 1;
                }
                kind = Kind::Double;
            }
            if j < n && s[j] == '%' && (j + 1 >= n || !(is_alnum(s[j + 1]) || "_(-.".contains(s[j + 1]))) {
                toks.push(tok(Kind::Percent, slice(s, i, j), lineno));
                i = j + 1;
            } else {
                toks.push(tok(kind, slice(s, i, j), lineno));
                i = j;
            }
        } else if c.is_alphabetic() || c == '_' {
            let mut j = i;
            while j < n && (is_alnum(s[j]) || s[j] == '_') {
                j += 1;
            }
            toks.push(tok(Kind::Name, slice(s, i, j), lineno));
            i = j;
        } else if i + 2 <= n && OPS2.contains(&slice(s, i, i + 2).as_str()) {
            toks.push(tok(Kind::Op, slice(s, i, i + 2), lineno));
            i += 2;
        } else if OPS1.contains(c) {
            if "([{".contains(c) {
                depth += 1;
            } else if ")]}".contains(c) {
                depth -= 1;
            }
            toks.push(tok(Kind::Op, c.to_string(), lineno));
            i += 1;
        } else {
            return Err(LeyError::new(format!("unexpected character {}", py_repr_char(c)), lineno));
        }
    }
    Ok((toks, depth))
}

pub fn tokenize(src: &str) -> R<Vec<Tok>> {
    let mut toks: Vec<Tok> = Vec::new();
    let mut indents: Vec<usize> = vec![0];
    let mut depth: i64 = 0;
    let mut lineno = 0;
    for (k, raw) in src.split('\n').enumerate() {
        lineno = k + 1;
        let raw: Vec<char> = raw.chars().collect();
        let line_toks;
        if depth == 0 {
            let lead = raw.iter().take_while(|&&c| c == ' ' || c == '\t').count();
            if raw[..lead].contains(&'\t') {
                return Err(LeyError::new("tabs are not allowed for indentation; use 2 spaces", lineno));
            }
            let ind = raw.iter().take_while(|&&c| c == ' ').count();
            let body = &raw[ind..];
            if body.is_empty() || body[0] == '#' {
                continue;
            }
            if ind % 2 != 0 {
                return Err(LeyError::new("indentation must be a multiple of 2 spaces", lineno));
            }
            let top = *indents.last().unwrap();
            if ind > top {
                if ind != top + 2 {
                    return Err(LeyError::new("indent by exactly 2 spaces per level", lineno));
                }
                indents.push(ind);
                toks.push(tok(Kind::Indent, String::new(), lineno));
            } else {
                while ind < *indents.last().unwrap() {
                    indents.pop();
                    toks.push(tok(Kind::Dedent, String::new(), lineno));
                }
                if ind != *indents.last().unwrap() {
                    return Err(LeyError::new("this line does not line up with any block above", lineno));
                }
            }
            let (t, d) = lex_line(body, lineno, depth)?;
            line_toks = t;
            depth = d;
        } else {
            let st: String = raw.iter().collect();
            let trimmed: Vec<char> = st.trim().chars().collect();
            let (t, d) = lex_line(&trimmed, lineno, depth)?;
            line_toks = t;
            depth = d;
        }
        let had = !line_toks.is_empty();
        toks.extend(line_toks);
        if depth == 0 && had {
            toks.push(tok(Kind::Newline, String::new(), lineno));
        }
        if depth < 0 {
            return Err(LeyError::new("unmatched closing bracket", lineno));
        }
    }
    if depth != 0 {
        return Err(LeyError::new("a bracket is never closed", lineno));
    }
    while indents.len() > 1 {
        indents.pop();
        toks.push(tok(Kind::Dedent, String::new(), lineno));
    }
    toks.push(tok(Kind::Eof, String::new(), lineno));
    Ok(toks)
}
