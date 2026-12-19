// Reads one float per line (as Python repr text) and prints ley's number printing; used by tools/run_tests.py.
use std::io::BufRead;
fn main() {
    for line in std::io::stdin().lock().lines() {
        let v: f64 = line.unwrap().trim().parse().unwrap();
        println!("{}", ley_core::value::fmt_float(v));
    }
}
