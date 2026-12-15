use std::fmt;

/// Everything that can go wrong while loading or running a FlowRun project.
///
/// Messages are worded like the Scala interpreter's so recorded behaviour in
/// `rust-anything` cases stays comparable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlowRunError {
    /// The JSON is not a valid FlowRun document.
    Json(String),
    /// A statement or block declares the same id twice.
    DuplicateId(String),
    /// A referenced variable was never declared.
    UndeclaredVariable(String),
    /// A variable is declared twice in the same scope.
    DuplicateVariable(String),
    /// Expression text could not be parsed.
    Expr(String),
    /// A type does not support the requested operation.
    Type(String),
    /// Array or matrix index out of bounds.
    IndexOutOfBounds {
        name: String,
        index: i64,
        length: usize,
    },
    /// `Return` inside `main`, or a function that never returns.
    Return(String),
    /// Program asked for input but none is available.
    Input(String),
    /// Internal to the step debugger: execution paused before this statement.
    /// Never leaves the interpreter: [`Interpreter::run`] converts it into
    /// [`crate::interpreter::RunOutcome::Paused`].
    Paused(String),
}

impl fmt::Display for FlowRunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FlowRunError::Json(m) => write!(f, "Invalid program JSON: {m}"),
            FlowRunError::DuplicateId(id) => write!(f, "Duplicate statement id: {id}"),
            FlowRunError::UndeclaredVariable(n) => write!(f, "Variable '{n}' is not declared"),
            FlowRunError::DuplicateVariable(n) => write!(f, "Variable '{n}' is already declared"),
            FlowRunError::Expr(m) => write!(f, "Invalid expression: {m}"),
            FlowRunError::Type(m) => write!(f, "Type error: {m}"),
            FlowRunError::IndexOutOfBounds {
                name,
                index,
                length,
            } => {
                write!(
                    f,
                    "Index {index} out of bounds for '{name}' (length {length})"
                )
            }
            FlowRunError::Return(m) => write!(f, "Invalid return: {m}"),
            FlowRunError::Input(m) => write!(f, "Input error: {m}"),
            FlowRunError::Paused(id) => write!(f, "Paused before statement {id}"),
        }
    }
}

impl std::error::Error for FlowRunError {}

impl From<serde_json::Error> for FlowRunError {
    fn from(e: serde_json::Error) -> Self {
        FlowRunError::Json(e.to_string())
    }
}
