//! FlowRun project format: `.flowrun` JSON AST (version 0.3).
//!
//! Mirrors `interpreter/shared/src/main/scala/dev/sacode/flowrun/ast/*.scala`
//! so files written by the Scala editor load unchanged.

pub mod ast;
pub mod builtins;
pub mod debug;
pub mod errors;
pub mod evaluator;
pub mod expression;
pub mod interpreter;
pub mod lexer;
pub mod symbol_table;
pub mod value;

pub use ast::*;
pub use builtins::Builtin;
pub use errors::FlowRunError;
pub use expression::{
    parse_expression, Atom, BoolAndComparison, BoolOrComparison, Expression, Factor, NumComparison,
    Term, Unary,
};
pub use interpreter::{Interpreter, RunOutcome, StepEvent};
pub use lexer::{lex, Token, TokenType};
pub use symbol_table::{Symbol, SymbolKind, SymbolTable};
pub use value::{StructValue, Value};

/// Result type shared by the core crate.
pub type Result<T> = std::result::Result<T, FlowRunError>;
