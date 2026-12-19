//! Every example project in the repository must be accepted by the Rust parser.
use std::fs;
use std::path::Path;

fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().map_or(false, |x| x == "ley") {
            out.push(p);
        }
    }
}

#[test]
fn all_examples_parse() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    walk(&root.join("examples"), &mut files);
    walk(&root.join("tests"), &mut files);
    assert!(files.len() > 100, "found only {} files", files.len());
    for f in files {
        let src = fs::read_to_string(&f).unwrap();
        if let Err(e) = ley_core::check(&src) {
            panic!("{}: {}", f.display(), e);
        }
    }
}

#[test]
fn rejects_the_usual_mistakes() {
    for (src, want) in [
        ("scene a\n\twhen true\n", "tabs"),
        ("scene a\n  when true\n  goto b\n", "not a statement"),
        ("scene a\n  when true\n  \"hello {x\n", "closing quote"),
        ("scene a\n  when 1 < x < 3\n  finish_game\n", "chained"),
    ] {
        let e = ley_core::check(src).expect_err(src);
        assert!(e.to_string().contains(want), "{} -> {}", src, e);
    }
}
