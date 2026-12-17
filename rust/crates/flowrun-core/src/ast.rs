//! The `.flowrun` document model.
//!
//! Field names and `@type` tags follow the Scala AST (`ast/program.scala`,
//! `ast/statement.scala`, `ast/expression.scala`) so existing projects load.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// `Expression.Type`: the FlowRun value types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ExpressionType {
    #[default]
    Void,
    Integer,
    Real,
    String,
    Boolean,
    IntegerArray,
    RealArray,
    StringArray,
    BooleanArray,
    IntegerMatrix,
    RealMatrix,
    StringMatrix,
    BooleanMatrix,
    /// User-defined composite record (`struct Name { ... }`).
    Struct,
    /// Fixed-length 1D array of a user-defined struct (`Name[]`).
    StructArray,
    /// Dynamic key-value dictionary (`Map`).
    Map,
}

impl ExpressionType {
    /// The JSON spelling used by `.flowrun` files (`"Integer"`, `"Integer[]"`).
    pub fn as_str(self) -> &'static str {
        match self {
            ExpressionType::Void => "Void",
            ExpressionType::Integer => "Integer",
            ExpressionType::Real => "Real",
            ExpressionType::String => "String",
            ExpressionType::Boolean => "Boolean",
            ExpressionType::IntegerArray => "Integer[]",
            ExpressionType::RealArray => "Real[]",
            ExpressionType::StringArray => "String[]",
            ExpressionType::BooleanArray => "Boolean[]",
            ExpressionType::IntegerMatrix => "Integer[][]",
            ExpressionType::RealMatrix => "Real[][]",
            ExpressionType::StringMatrix => "String[][]",
            ExpressionType::BooleanMatrix => "Boolean[][]",
            ExpressionType::Struct => "Struct",
            ExpressionType::StructArray => "Struct[]",
            ExpressionType::Map => "Map",
        }
    }

    /// Human-readable type label, substituting a struct's concrete name when present.
    pub fn display_name(self, struct_name: Option<&str>) -> String {
        match (self, struct_name) {
            (ExpressionType::Struct, Some(s)) if !s.is_empty() => s.to_string(),
            (ExpressionType::StructArray, Some(s)) if !s.is_empty() => format!("{s}[]"),
            _ => self.as_str().to_string(),
        }
    }

    /// The JSON spelling: the Scala enum case name (`"IntegerArray"`).
    ///
    /// The editor writes case names, so this is what serialization must produce;
    /// [`ExpressionType::as_str`] stays the human/Graphviz spelling (`"Integer[]"`).
    pub fn json_name(self) -> &'static str {
        match self {
            ExpressionType::Void => "Void",
            ExpressionType::Integer => "Integer",
            ExpressionType::Real => "Real",
            ExpressionType::String => "String",
            ExpressionType::Boolean => "Boolean",
            ExpressionType::IntegerArray => "IntegerArray",
            ExpressionType::RealArray => "RealArray",
            ExpressionType::StringArray => "StringArray",
            ExpressionType::BooleanArray => "BooleanArray",
            ExpressionType::IntegerMatrix => "IntegerMatrix",
            ExpressionType::RealMatrix => "RealMatrix",
            ExpressionType::StringMatrix => "StringMatrix",
            ExpressionType::BooleanMatrix => "BooleanMatrix",
            ExpressionType::Struct => "Struct",
            ExpressionType::StructArray => "StructArray",
            ExpressionType::Map => "Map",
        }
    }

    /// Accept both spellings: editor exports use the case name, hand-written and
    /// older files use the bracket form.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "Void" => ExpressionType::Void,
            "Integer" => ExpressionType::Integer,
            "Real" => ExpressionType::Real,
            "String" => ExpressionType::String,
            "Boolean" => ExpressionType::Boolean,
            "IntegerArray" | "Integer[]" => ExpressionType::IntegerArray,
            "RealArray" | "Real[]" => ExpressionType::RealArray,
            "StringArray" | "String[]" => ExpressionType::StringArray,
            "BooleanArray" | "Boolean[]" => ExpressionType::BooleanArray,
            "IntegerMatrix" | "Integer[][]" => ExpressionType::IntegerMatrix,
            "RealMatrix" | "Real[][]" => ExpressionType::RealMatrix,
            "StringMatrix" | "String[][]" => ExpressionType::StringMatrix,
            "BooleanMatrix" | "Boolean[][]" => ExpressionType::BooleanMatrix,
            "Struct" => ExpressionType::Struct,
            "StructArray" | "Struct[]" => ExpressionType::StructArray,
            "Map" => ExpressionType::Map,
            _ => return None,
        })
    }

    pub fn is_array(self) -> bool {
        matches!(
            self,
            ExpressionType::IntegerArray
                | ExpressionType::RealArray
                | ExpressionType::StringArray
                | ExpressionType::BooleanArray
                | ExpressionType::StructArray
        )
    }

    pub fn is_struct(self) -> bool {
        matches!(self, ExpressionType::Struct | ExpressionType::StructArray)
    }

    pub fn is_matrix(self) -> bool {
        matches!(
            self,
            ExpressionType::IntegerMatrix
                | ExpressionType::RealMatrix
                | ExpressionType::StringMatrix
                | ExpressionType::BooleanMatrix
        )
    }

    /// The element type of an array, or the cell type of a matrix.
    pub fn element(self) -> ExpressionType {
        match self {
            ExpressionType::IntegerArray | ExpressionType::IntegerMatrix => ExpressionType::Integer,
            ExpressionType::RealArray | ExpressionType::RealMatrix => ExpressionType::Real,
            ExpressionType::StringArray | ExpressionType::StringMatrix => ExpressionType::String,
            ExpressionType::BooleanArray | ExpressionType::BooleanMatrix => ExpressionType::Boolean,
            ExpressionType::StructArray => ExpressionType::Struct,
            other => other,
        }
    }
}

/// One field inside a user-defined `struct`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StructField {
    pub id: String,
    pub name: String,
    pub tpe: ExpressionType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub struct_name: Option<String>,
}

/// A user-defined composite record (`struct Name { ... }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StructDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub fields: Vec<StructField>,
}

impl Serialize for ExpressionType {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.json_name())
    }
}

impl<'de> Deserialize<'de> for ExpressionType {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(d)?;
        ExpressionType::parse(&raw)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown FlowRun type '{raw}'")))
    }
}

/// A `Begin`/`Return`/... statement, tagged by its `@type` field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "@type")]
pub enum Statement {
    Begin {
        id: String,
    },
    Return {
        id: String,
        #[serde(rename = "maybeValue", default)]
        maybe_value: Option<String>,
    },
    Declare {
        id: String,
        name: String,
        tpe: ExpressionType,
        #[serde(
            rename = "structName",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        struct_name: Option<String>,
        #[serde(rename = "initValue", default)]
        init_value: Option<String>,
        #[serde(rename = "lengthValue", default = "minus_one")]
        length_value: i32,
        #[serde(rename = "lengthValue1", default)]
        length_value1: String,
        #[serde(rename = "lengthValue2", default)]
        length_value2: String,
    },
    Assign {
        id: String,
        name: String,
        value: String,
    },
    Call {
        id: String,
        value: String,
    },
    Input {
        id: String,
        name: String,
        #[serde(default)]
        prompt: Option<String>,
    },
    Output {
        id: String,
        value: String,
        #[serde(default)]
        newline: bool,
    },
    Block {
        id: String,
        #[serde(default)]
        statements: Vec<Statement>,
    },
    If {
        id: String,
        condition: String,
        #[serde(rename = "trueBlock")]
        true_block: Block,
        #[serde(rename = "falseBlock")]
        false_block: Block,
    },
    While {
        id: String,
        condition: String,
        body: Block,
    },
    DoWhile {
        id: String,
        condition: String,
        body: Block,
    },
    ForLoop {
        id: String,
        #[serde(rename = "varName")]
        var_name: String,
        start: String,
        incr: String,
        end: String,
        body: Block,
    },
    Comment {
        id: String,
        text: String,
    },
}

fn minus_one() -> i32 {
    -1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub id: String,
    #[serde(default)]
    pub statements: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Parameter {
    pub id: String,
    pub name: String,
    pub tpe: ExpressionType,
    #[serde(
        rename = "structName",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub struct_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Function {
    #[serde(rename = "rawId")]
    pub raw_id: String,
    pub name: String,
    #[serde(default)]
    pub parameters: Vec<Parameter>,
    #[serde(default)]
    pub tpe: ExpressionType,
    #[serde(
        rename = "returnStructName",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub return_struct_name: Option<String>,
    #[serde(default)]
    pub statements: Vec<Statement>,
}

impl Function {
    /// Editor node id of this function (`fun-<rawId>`), as in the Scala AST.
    pub fn id(&self) -> String {
        format!("fun-{}", self.raw_id)
    }

    pub fn is_main(&self) -> bool {
        self.raw_id == "main"
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowRunConfig {
    #[serde(default = "default_lang")]
    pub lang: String,
    #[serde(rename = "showFunctions", default)]
    pub show_functions: bool,
    #[serde(rename = "showGenCode", default)]
    pub show_gen_code: bool,
    #[serde(rename = "showDebugVars", default = "default_true")]
    pub show_debug_vars: bool,
    #[serde(rename = "showIoBtns", default = "default_true")]
    pub show_io_btns: bool,
    #[serde(rename = "useInputPrompt", default)]
    pub use_input_prompt: bool,
    #[serde(rename = "echoEnteredValue", default)]
    pub echo_entered_value: bool,
}

fn default_lang() -> String {
    "java".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for FlowRunConfig {
    fn default() -> Self {
        FlowRunConfig {
            lang: default_lang(),
            show_functions: false,
            show_gen_code: false,
            show_debug_vars: true,
            show_io_btns: true,
            use_input_prompt: false,
            echo_entered_value: false,
        }
    }
}

/// A whole `.flowrun` project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Program {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub config: FlowRunConfig,
    pub main: Function,
    #[serde(default)]
    pub functions: Vec<Function>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub structs: Vec<StructDef>,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default = "default_revision")]
    pub revision: i32,
}

fn default_version() -> String {
    "0.3".to_string()
}

fn default_revision() -> i32 {
    1
}

impl Program {
    /// `main` first, then the user functions — the order the editor lists them.
    pub fn all_functions(&self) -> Vec<&Function> {
        let mut all = vec![&self.main];
        all.extend(self.functions.iter());
        all
    }

    pub fn function(&self, raw_id: &str) -> Option<&Function> {
        self.all_functions()
            .into_iter()
            .find(|f| f.raw_id == raw_id)
    }

    pub fn struct_def(&self, name: &str) -> Option<&StructDef> {
        self.structs.iter().find(|s| s.name == name)
    }

    /// Load from `.flowrun` JSON text.
    pub fn from_json(text: &str) -> crate::Result<Self> {
        let program: Program = serde_json::from_str(text)?;
        program.validate_ids()?;
        Ok(program)
    }

    /// Serialize back to `.flowrun` JSON text.
    pub fn to_json(&self) -> crate::Result<String> {
        Ok(serde_json::to_string(self)?)
    }

    /// Reject a project whose statement or block ids repeat.
    ///
    /// The editor addresses nodes by id, so a duplicate silently edits the
    /// wrong node; the Scala side relies on generated ids being unique.
    pub fn validate_ids(&self) -> crate::Result<()> {
        let mut seen = std::collections::HashSet::new();
        for function in self.all_functions() {
            if !seen.insert(function.raw_id.clone()) {
                return Err(crate::FlowRunError::DuplicateId(function.raw_id.clone()));
            }
            for statement in &function.statements {
                statement.visit_ids(&mut |id| {
                    if !seen.insert(id.to_string()) {
                        return Err(crate::FlowRunError::DuplicateId(id.to_string()));
                    }
                    Ok(())
                })?;
            }
        }
        Ok(())
    }
}

impl Block {
    fn visit_ids(&self, f: &mut impl FnMut(&str) -> crate::Result<()>) -> crate::Result<()> {
        f(&self.id)?;
        for statement in &self.statements {
            statement.visit_ids(f)?;
        }
        Ok(())
    }
}

impl Statement {
    pub fn id(&self) -> &str {
        match self {
            Statement::Begin { id }
            | Statement::Return { id, .. }
            | Statement::Declare { id, .. }
            | Statement::Assign { id, .. }
            | Statement::Call { id, .. }
            | Statement::Input { id, .. }
            | Statement::Output { id, .. }
            | Statement::Block { id, .. }
            | Statement::If { id, .. }
            | Statement::While { id, .. }
            | Statement::DoWhile { id, .. }
            | Statement::ForLoop { id, .. }
            | Statement::Comment { id, .. } => id,
        }
    }

    /// The `@type` discriminator as written in JSON.
    pub fn type_name(&self) -> &'static str {
        match self {
            Statement::Begin { .. } => "Begin",
            Statement::Return { .. } => "Return",
            Statement::Declare { .. } => "Declare",
            Statement::Assign { .. } => "Assign",
            Statement::Call { .. } => "Call",
            Statement::Input { .. } => "Input",
            Statement::Output { .. } => "Output",
            Statement::Block { .. } => "Block",
            Statement::If { .. } => "If",
            Statement::While { .. } => "While",
            Statement::DoWhile { .. } => "DoWhile",
            Statement::ForLoop { .. } => "ForLoop",
            Statement::Comment { .. } => "Comment",
        }
    }

    /// This statement's id and every id nested below it.
    pub fn visit_ids(&self, f: &mut impl FnMut(&str) -> crate::Result<()>) -> crate::Result<()> {
        f(self.id())?;
        match self {
            Statement::Block { statements, .. } => {
                for statement in statements {
                    statement.visit_ids(f)?;
                }
            }
            Statement::If {
                true_block,
                false_block,
                ..
            } => {
                true_block.visit_ids(f)?;
                false_block.visit_ids(f)?;
            }
            Statement::While { body, .. }
            | Statement::DoWhile { body, .. }
            | Statement::ForLoop { body, .. } => body.visit_ids(f)?,
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod type_names {
    use super::*;
    use serde_json::json;

    #[test]
    fn editor_case_names_round_trip() {
        // The editor exports `"IntegerArray"`; older files may use `"Integer[]"`.
        for raw in ["IntegerArray", "Integer[]"] {
            let t: ExpressionType = serde_json::from_value(json!(raw)).expect("parses");
            assert_eq!(t, ExpressionType::IntegerArray);
            let back = serde_json::to_value(t).expect("serialises");
            assert_eq!(back, json!("IntegerArray"));
        }
        let matrix: ExpressionType =
            serde_json::from_value(json!("BooleanMatrix")).expect("parses");
        assert_eq!(matrix, ExpressionType::BooleanMatrix);
        assert_eq!(matrix.as_str(), "Boolean[][]");
    }
}
