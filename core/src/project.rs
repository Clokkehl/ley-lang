//! Loading a project folder (or one file): `ley.toml`, every `.ley` file in sorted order, `libs/` imports.
use crate::ast::Item;
use crate::config::Config;
use crate::{LeyError, R};
use std::path::{Path, PathBuf};

fn collect(dir: &Path, skip: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if p != skip {
                    collect(&p, skip, out);
                }
            } else if p.extension().map(|x| x == "ley").unwrap_or(false) {
                out.push(p);
            }
        }
    }
}

pub fn load_project(path: &str) -> R<(Config, Vec<Item>)> {
    let p = Path::new(path);
    let (files, cfg_path, root): (Vec<PathBuf>, PathBuf, PathBuf) = if p.is_dir() {
        let mut files = vec![];
        collect(p, &p.join("libs"), &mut files);
        files.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
        (files, p.join("ley.toml"), p.to_path_buf())
    } else {
        let dir = p.parent().map(|d| if d.as_os_str().is_empty() { Path::new(".") } else { d }).unwrap_or(Path::new("."));
        (vec![p.to_path_buf()], dir.join("ley.toml"), dir.to_path_buf())
    };
    let cfg = if cfg_path.exists() {
        let text = std::fs::read_to_string(&cfg_path).map_err(|e| LeyError::new(format!("cannot read ley.toml: {}", e), 0))?;
        Config::from_toml(&text)?
    } else {
        Config::default_config()
    };
    let mut items = vec![];
    for f in &files {
        let src = std::fs::read_to_string(f).map_err(|e| LeyError::new(format!("cannot read {}: {}", f.display(), e), 0))?;
        items.extend(crate::parse_file(&src, &f.to_string_lossy())?);
    }
    if items.iter().any(|i| matches!(i, Item::Import(_))) {
        items = crate::modules::resolve_imports(items, &root)?;
    }
    Ok((cfg, items))
}
