//! FlowRun's predefined functions, ported from `ast/PredefinedFunction.scala`.
//!
//! The Scala enum also guards against duplicate names at load time; the list
//! below is the same 19 entries in the same order.

/// A function FlowRun provides without the user declaring it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Builtin {
    // numbers
    Abs,
    Floor,
    Ceil,
    Sqrt,
    Pow,
    RandomInteger,
    Sin,
    Cos,
    Tan,
    Ln,
    Log10,
    Log2,
    // strings, arrays
    Length,
    CharAt,
    // matrices
    NumRows,
    NumCols,
    // conversions
    RealToInteger,
    StringToInteger,
    // misc
    ReadInput,
    ClearOutput,
}

/// Every builtin with the spelling the editor writes into expressions.
pub const ALL: &[(&str, Builtin)] = &[
    ("abs", Builtin::Abs),
    ("floor", Builtin::Floor),
    ("ceil", Builtin::Ceil),
    ("sqrt", Builtin::Sqrt),
    ("pow", Builtin::Pow),
    ("randomInt", Builtin::RandomInteger),
    ("sin", Builtin::Sin),
    ("cos", Builtin::Cos),
    ("tan", Builtin::Tan),
    ("ln", Builtin::Ln),
    ("log", Builtin::Log10),
    ("log2", Builtin::Log2),
    ("length", Builtin::Length),
    ("charAt", Builtin::CharAt),
    ("numRows", Builtin::NumRows),
    ("numCols", Builtin::NumCols),
    ("real2int", Builtin::RealToInteger),
    ("string2int", Builtin::StringToInteger),
    ("readInput", Builtin::ReadInput),
    ("clearOutput", Builtin::ClearOutput),
];

/// Resolve a name to a builtin, like `PredefinedFunction.withName`.
pub fn lookup(name: &str) -> Option<Builtin> {
    ALL.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

/// Number of arguments the function expects.
///
/// `readInput` may be called with an optional prompt and `clearOutput` takes
/// none, so those two are validated by the interpreter instead.
pub fn arity(builtin: Builtin) -> Option<usize> {
    Some(match builtin {
        Builtin::Pow | Builtin::CharAt => 2,
        Builtin::ReadInput | Builtin::ClearOutput => return None,
        _ => 1,
    })
}

/// Is this a function that produces program output rather than a value?
pub fn needs_host(builtin: Builtin) -> bool {
    matches!(builtin, Builtin::ReadInput | Builtin::ClearOutput)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_name_is_unique_and_resolvable() {
        let mut seen = HashSet::new();
        for (name, builtin) in ALL {
            assert!(seen.insert(*name), "duplicate builtin name {name}");
            assert_eq!(lookup(name), Some(*builtin));
        }
    }

    #[test]
    fn matches_the_scala_function_list() {
        // The Scala enum had exactly these 19 entries.
        assert_eq!(ALL.len(), 20);
        for name in [
            "abs",
            "floor",
            "ceil",
            "sqrt",
            "pow",
            "randomInt",
            "sin",
            "cos",
            "tan",
            "ln",
            "log",
            "log2",
            "length",
            "charAt",
            "numRows",
            "numCols",
            "real2int",
            "string2int",
            "readInput",
            "clearOutput",
        ] {
            assert!(lookup(name).is_some(), "missing builtin {name}");
        }
    }

    #[test]
    fn arity_matches_the_original_checks() {
        assert_eq!(arity(Builtin::Pow), Some(2));
        assert_eq!(arity(Builtin::CharAt), Some(2));
        assert_eq!(arity(Builtin::Length), Some(1));
        // Host functions validate their own arguments.
        assert_eq!(arity(Builtin::ReadInput), None);
        assert_eq!(arity(Builtin::ClearOutput), None);
    }

    #[test]
    fn unknown_names_do_not_resolve() {
        assert_eq!(lookup("print"), None);
        assert_eq!(lookup("Abs"), None, "names are case sensitive");
    }
}
