//! Ley core. Stage 1: lexer and a checking parser that accepts exactly the grammar in GRAMMAR.md.
//!
//! This is a line-for-line port of `tools/check_grammar.py`. The two must give the same verdict and the same
//! message for every input; `tools/run_tests.py rust` checks that on every example and on thousands of damaged copies.
pub mod lexer;
pub mod ast;
pub mod parse;
pub mod parser;
pub mod rng;

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct LeyError {
    pub msg: String,
    pub line: usize,
}

impl LeyError {
    pub fn new(msg: impl Into<String>, line: usize) -> Self {
        LeyError { msg: msg.into(), line }
    }
}

impl fmt::Display for LeyError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.msg)
    }
}

impl std::error::Error for LeyError {}

pub type R<T = ()> = Result<T, LeyError>;

pub const RESERVED: &[&str] = &[
    "scene", "once", "takes", "finish_game", "rule", "entity", "trait", "is", "has", "requires", "hub", "call", "return",
    "continue", "when", "priority", "fn", "enum", "force", "sequence", "every", "on", "event", "fire", "if", "else", "for",
    "each", "in", "match", "and", "or", "not", "true", "false", "import", "as", "first_time", "relation", "record",
    "whenever", "modifier", "while", "after", "unless", "repeat", "stop", "skip", "todo", "gain", "gains", "lose", "loses",
    "lasting", "until", "cooldown", "where", "by",
];

pub fn is_reserved(s: &str) -> bool {
    RESERVED.contains(&s)
}

/// Check a whole source file. Ok(()) when it is valid.
pub fn check(src: &str) -> R {
    let toks = lexer::tokenize(src)?;
    parser::Parser::new(toks).file()
}
