// word line, then pool line (tab separated); prints the close matches (tab separated). Used by tools/run_tests.py.
use std::io::BufRead;
fn main() {
    let mut lines = std::io::stdin().lock().lines();
    while let (Some(w), Some(p)) = (lines.next(), lines.next()) {
        let pool: Vec<String> = p.unwrap().split('\t').filter(|s| !s.is_empty()).map(String::from).collect();
        println!("{}", ley_core::difflib::get_close_matches(&w.unwrap(), &pool, 3, 0.6).join("\t"));
    }
}
