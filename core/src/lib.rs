//! Ley core. Stage 1: lexer and a checking parser that accepts exactly the grammar in GRAMMAR.md.
//!
//! This is a line-for-line port of `tools/check_grammar.py`. The two must give the same verdict and the same
//! message for every input; `tools/run_tests.py rust` checks that on every example and on thousands of damaged copies.
pub mod lexer;
pub mod analysis;
pub mod ast;
pub mod builtins;
pub mod exec;
pub mod formatter;
pub mod interp;
pub mod config;
pub mod difflib;
pub mod parse;
pub mod parser;
pub mod modules;
pub mod project;
pub mod rng;
pub mod save;
pub mod setup;
pub mod value;

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct LeyError {
    pub msg: String,
    pub line: usize,
    /// True for a `MissingError`: something that is not there (`??` and `default=` catch these).
    pub missing: bool,
}

impl LeyError {
    pub fn new(msg: impl Into<String>, line: usize) -> Self {
        LeyError { msg: msg.into(), line, missing: false }
    }
    pub fn missing(msg: impl Into<String>, line: usize) -> Self {
        LeyError { msg: msg.into(), line, missing: true }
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
    "scene", "once", "always", "takes", "finish_game", "rule", "entity", "trait", "is", "has", "requires", "hub", "choice", "pause", "toward", "call", "return",
    "continue", "when", "priority", "fn", "enum", "force", "sequence", "every", "on", "event", "fire", "if", "else", "for",
    "each", "in", "match", "and", "or", "not", "true", "false", "import", "as", "first_time", "relation", "record",
    "whenever", "modifier", "while", "after", "unless", "repeat", "stop", "skip", "todo", "gain", "gains", "lose", "loses",
    "lasting", "until", "cooldown", "where", "by", "let", "grammar",
];

pub fn is_reserved(s: &str) -> bool {
    RESERVED.contains(&s)
}

/// Check a whole source file. Ok(()) when it is valid.
pub fn check(src: &str) -> R {
    let toks = lexer::tokenize(src)?;
    parser::Parser::new(toks).file()
}

/// Same verdict as `check`, but through the real parser that builds the syntax tree.
pub fn check_ast(src: &str) -> R {
    parse::parse_source(src).map(|_| ())
}

/// Parse a source file into a syntax tree. Like the Python reference's `parse_source`, this is a little more
/// forgiving than the strict grammar checker (`check`), which is what editors and `ley check` use.
pub fn parse(src: &str) -> R<Vec<ast::Item>> {
    parse::parse_source(src)
}

/// Like `parse`, remembering which file each scene came from (shown in the branch map).
pub fn parse_file(src: &str, filename: &str) -> R<Vec<ast::Item>> {
    parse::parse_source_file(src, filename)
}
