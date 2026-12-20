//! `ley.toml`: a small reader for the TOML subset Ley uses (tables, strings, numbers, booleans, inline tables),
//! plus the settings the runtime reads.
use crate::{LeyError, R};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub enum Tv {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Table(Vec<(String, Tv)>),
    List(Vec<Tv>),
}

pub fn strip_comment(line: &str) -> &str {
    let mut in_str = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_str = !in_str,
            '#' if !in_str => return &line[..i],
            _ => {}
        }
    }
    line
}

pub fn parse_value(s: &str) -> R<Tv> {
    let s = s.trim();
    let bad = || LeyError::new(format!("ley.toml: I cannot read the value `{}`", s), 0);
    if s.starts_with('"') && s.ends_with('"') && s.len() >= 2 {
        return Ok(Tv::Str(s[1..s.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\")));
    }
    if s == "true" || s == "false" {
        return Ok(Tv::Bool(s == "true"));
    }
    if s.starts_with('[') && s.ends_with(']') {
        let inner = &s[1..s.len() - 1];
        let (mut depth, mut start, mut in_str) = (0, 0, false);
        let mut parts = Vec::new();
        for (i, c) in inner.char_indices() {
            match c {
                '"' => in_str = !in_str,
                '{' | '[' if !in_str => depth += 1,
                '}' | ']' if !in_str => depth -= 1,
                ',' if !in_str && depth == 0 => {
                    parts.push(&inner[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        parts.push(&inner[start..]);
        let mut out = Vec::new();
        for p in parts {
            if !p.trim().is_empty() {
                out.push(parse_value(p)?);
            }
        }
        return Ok(Tv::List(out));
    }
    if s.starts_with('{') && s.ends_with('}') {
        let inner = &s[1..s.len() - 1];
        let mut out = Vec::new();
        let (mut depth, mut start, mut in_str) = (0, 0, false);
        let mut parts = Vec::new();
        for (i, c) in inner.char_indices() {
            match c {
                '"' => in_str = !in_str,
                '{' | '[' if !in_str => depth += 1,
                '}' | ']' if !in_str => depth -= 1,
                ',' if !in_str && depth == 0 => {
                    parts.push(&inner[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        parts.push(&inner[start..]);
        for p in parts {
            if p.trim().is_empty() {
                continue;
            }
            let (k, v) = p.split_once('=').ok_or_else(bad)?;
            out.push((k.trim().to_string(), parse_value(v)?));
        }
        return Ok(Tv::Table(out));
    }
    let clean = s.replace('_', "");
    if let Ok(i) = clean.parse::<i64>() {
        return Ok(Tv::Int(i));
    }
    if let Ok(f) = clean.parse::<f64>() {
        return Ok(Tv::Float(f));
    }
    Err(bad())
}

pub fn parse_toml(text: &str) -> R<HashMap<String, Vec<(String, Tv)>>> {
    let mut tables: HashMap<String, Vec<(String, Tv)>> = HashMap::new();
    let mut cur = String::new();
    for raw in text.lines() {
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            cur = line[1..line.len() - 1].trim().to_string();
            tables.entry(cur.clone()).or_default();
        } else if let Some((k, v)) = line.split_once('=') {
            tables.entry(cur.clone()).or_default().push((k.trim().to_string(), parse_value(v)?));
        } else {
            return Err(LeyError::new(format!("ley.toml: I cannot read the line `{}`", line), 0));
        }
    }
    Ok(tables)
}

#[derive(Debug, Clone)]
pub struct Config {
    pub seed: i64,
    pub tick_name: String,
    pub units: Vec<(String, i64)>,
    pub start: i64,
    pub check_model: String,
    pub loop_rounds: i64,
    pub hub_rounds: i64,
    pub settle_rounds: i64,
    pub call_depth: i64,
    pub scenes: i64,
    pub output_chars: i64,
    pub allow_force: bool,
    pub percent_mode: String,
    pub allow_back: bool,
    pub answer_chars: i64,
    pub renamed: Vec<(String, String)>,
    pub achievements: Vec<(String, String)>,
    pub ach_meta: Vec<(String, String, i64, bool)>,
    pub title: String,
    pub author: String,
    pub game_id: String,
}

impl Config {
    pub fn default_config() -> Config {
        Config {
            seed: 1,
            tick_name: "tick".into(),
            units: vec![],
            start: 1,
            check_model: "linear".into(),
            loop_rounds: 100_000,
            hub_rounds: 500,
            settle_rounds: 100,
            call_depth: 200,
            scenes: 2000,
            output_chars: 5_000_000,
            allow_force: false,
            percent_mode: "plain".to_string(),
            allow_back: true,
            answer_chars: 200,
            renamed: vec![],
            achievements: vec![],
            ach_meta: vec![],
            title: String::new(),
            author: String::new(),
            game_id: String::new(),
        }
    }

    pub fn from_toml(text: &str) -> R<Config> {
        let t = parse_toml(text)?;
        let mut c = Config::default_config();
        let get = |tab: &str, key: &str| t.get(tab).and_then(|v| v.iter().find(|(k, _)| k == key)).map(|(_, v)| v.clone());
        let int = |v: Option<Tv>| match v {
            Some(Tv::Int(i)) => Some(i),
            Some(Tv::Float(f)) => Some(f as i64),
            _ => None,
        };
        if let Some(i) = int(get("project", "seed")) {
            c.seed = i;
        }
        if let Some(Tv::Str(s)) = get("time", "tick") {
            c.tick_name = s;
        }
        if let Some(Tv::Table(u)) = get("time", "units") {
            for (k, v) in u {
                if let Tv::Int(i) = v {
                    c.units.push((k, i));
                }
            }
        }
        if let Some(i) = int(get("time", "start")) {
            c.start = i;
        }
        if let Some(Tv::Str(s)) = get("checks", "model") {
            c.check_model = s;
        }
        for (key, slot) in [
            ("loop_rounds", &mut c.loop_rounds),
            ("hub_rounds", &mut c.hub_rounds),
            ("settle_rounds", &mut c.settle_rounds),
            ("call_depth", &mut c.call_depth),
            ("scenes", &mut c.scenes),
            ("output_chars", &mut c.output_chars),
        ] {
            if let Some(i) = int(get("limits", key)) {
                *slot = i;
            }
        }
        if let Some(tab) = t.get("achievements") {
            for (k, v) in tab {
                if let Tv::Str(s) = v {
                    c.achievements.push((k.clone(), s.clone()));
                }
            }
        }
        if let Some(Tv::Bool(b)) = get("project", "allow_back") {
            c.allow_back = b;
        }
        if let Some(i) = int(get("limits", "answer_chars")) {
            c.answer_chars = i;
        }
        if let Some(tab) = t.get("renamed") {
            for (k, v) in tab {
                if let Tv::Str(s) = v {
                    c.renamed.push((k.trim_matches('"').to_string(), s.clone()));
                }
            }
        }
        if let Some(Tv::Str(s)) = get("project", "percent_mode") {
            if s != "plain" && s != "fairmath" {
                return Err(LeyError::new(format!("`percent_mode` must be \"plain\" or \"fairmath\", not \"{}\" (under [project] in ley.toml)", s), 0));
            }
            c.percent_mode = s.clone();
        }
        for (key, slot) in [("title", &mut c.title), ("author", &mut c.author), ("id", &mut c.game_id)] {
            if let Some(Tv::Str(s)) = get("project", key) {
                *slot = s.clone();
            }
        }
        let mut sections: Vec<&String> = t.keys().filter(|k| k.starts_with("achievements.")).collect();
        sections.sort();
        let mut order: Vec<(String, Vec<(String, Tv)>)> = vec![];
        for s in sections {
            order.push((s["achievements.".len()..].to_string(), t[s].clone()));
        }
        for (name, tab) in order {
            let find = |k: &str| tab.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
            let desc = match find("description") { Some(Tv::Str(s)) => s, _ => String::new() };
            let title = match find("title") { Some(Tv::Str(s)) => s, _ => name.clone() };
            let points = match find("points") { Some(Tv::Int(i)) => i, _ => 0 };
            let hidden = matches!(find("hidden"), Some(Tv::Bool(true)));
            c.achievements.push((name.clone(), desc));
            c.ach_meta.push((name, title, points, hidden));
        }
        if let Some(Tv::Bool(b)) = get("project", "allow_force") {
            c.allow_force = b;
        }
        Ok(c)
    }
}
