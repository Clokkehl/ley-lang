//! Library imports (`import combat as fight`). Not ported yet: the Rust core reports a clear error.
use crate::ast::Item;
use crate::{LeyError, R};
use std::path::Path;

pub fn resolve_imports(_items: Vec<Item>, _root: &Path) -> R<Vec<Item>> {
    Err(LeyError::new("`import` is not supported by the Rust core yet (use the Python tool for projects that import libraries)", 0))
}
