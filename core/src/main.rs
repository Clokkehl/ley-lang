//! `ley-check FILE...`: check Ley files against the grammar. Output matches `tools/check_grammar.py`:
//! `ok    PATH` or `error PATH: line N: message`. Exit status 1 if any file is invalid.
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut status = ExitCode::SUCCESS;
    for path in std::env::args().skip(1) {
        let read = if path == "-" {
            let mut buf = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut buf).map(|_| buf)
        } else {
            std::fs::read_to_string(&path)
        };
        match read {
            Ok(src) => {
            let res = if std::env::var("LEY_AST").is_ok() { ley_core::check_ast(&src) } else { ley_core::check(&src) };
            match res {
                Ok(()) => println!("ok    {}", path),
                Err(e) => {
                    status = ExitCode::from(1);
                    println!("error {}: {}", path, e);
                }
            }
            }
            Err(e) => {
                status = ExitCode::from(2);
                println!("error {}: cannot read: {}", path, e);
            }
        }
    }
    status
}
