//! FlowRun project format: `.flowrun` JSON AST (version 0.3).
//!
//! Mirrors `interpreter/shared/src/main/scala/dev/sacode/flowrun/ast/*.scala`
//! so files written by the Scala editor load unchanged.

pub mod ast;
pub mod errors;

pub use ast::*;
pub use errors::FlowRunError;

/// Result type shared by the core crate.
pub type Result<T> = std::result::Result<T, FlowRunError>;
