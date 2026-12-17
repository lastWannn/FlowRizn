//! Runtime values, ported from `eval/RunVal.scala`.
//!
//! `Value` keeps the static type alongside the payload because the Scala
//! interpreter preserves the runtime type during evaluation (`IntegerVal` and
//! `RealVal` stay distinct even though JavaScript could not tell them apart).
//!
//! Number formatting follows the original `valueString`: integers print bare and
//! reals print with Rust's shortest round-trip form, which matches Scala.js
//! `Double.toString` for every value FlowRun can produce.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use crate::ast::ExpressionType;
use crate::errors::FlowRunError;

/// Runtime instance of a user-defined `struct`.
#[derive(Debug, Clone, PartialEq)]
pub struct StructValue {
    pub type_name: String,
    /// Ordered `(field_name, value)` pairs preserving declaration order.
    pub fields: Vec<(String, Value)>,
}

impl StructValue {
    /// Deep-copy all fields (including nested structs and inner arrays) so
    /// assigning `b = a` reproduces C++ struct value-copy semantics without aliasing.
    pub fn deep_clone(&self) -> Self {
        Self {
            type_name: self.type_name.clone(),
            fields: self
                .fields
                .iter()
                .map(|(k, v)| (k.clone(), v.deep_clone_field()))
                .collect(),
        }
    }

    pub fn render(&self) -> String {
        let body: Vec<String> = self
            .fields
            .iter()
            .map(|(k, v)| format!("{k}: {}", v.value_string()))
            .collect();
        format!("{{{}}}", body.join(", "))
    }
}

/// A runtime value: the `RunVal` enum of the Scala interpreter.
///
/// Arrays and matrices are wrapped in `Rc<RefCell<...>>` so passing them into
/// user functions shares the underlying mutable buffer by reference — matching
/// Scala `Array[T]` / `Array[Array[T]]` semantics (e.g. in-place sorting).
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// `NoVal`: the absence of a value (`Void`, prints as `()`).
    None,
    Integer(i32),
    Real(f64),
    String(String),
    Boolean(bool),
    IntegerArray(Rc<RefCell<Vec<i32>>>),
    RealArray(Rc<RefCell<Vec<f64>>>),
    StringArray(Rc<RefCell<Vec<String>>>),
    BooleanArray(Rc<RefCell<Vec<bool>>>),
    IntegerMatrix(Rc<RefCell<Vec<Vec<i32>>>>),
    RealMatrix(Rc<RefCell<Vec<Vec<f64>>>>),
    StringMatrix(Rc<RefCell<Vec<Vec<String>>>>),
    BooleanMatrix(Rc<RefCell<Vec<Vec<bool>>>>),
    Struct(Rc<RefCell<StructValue>>),
    StructArray {
        type_name: String,
        items: Rc<RefCell<Vec<Rc<RefCell<StructValue>>>>>,
    },
    /// Insertion-ordered key-value dictionary (`Map`).
    Map(Rc<RefCell<Vec<(String, Value)>>>),
}

impl Value {
    pub fn map_empty() -> Self {
        Value::Map(Rc::new(RefCell::new(Vec::new())))
    }

    pub fn struct_val(sv: StructValue) -> Self {
        Value::Struct(Rc::new(RefCell::new(sv)))
    }

    pub fn struct_array(type_name: String, items: Vec<StructValue>) -> Self {
        let wrapped = items
            .into_iter()
            .map(|s| Rc::new(RefCell::new(s)))
            .collect();
        Value::StructArray {
            type_name,
            items: Rc::new(RefCell::new(wrapped)),
        }
    }

    /// Deep-clone a struct value for value-copy assignment (`b = a`, `tmp = arr[i]`).
    /// Non-struct values clone normally (arrays and maps remain shared references).
    pub fn deep_clone_struct(&self) -> Self {
        match self {
            Value::Struct(sv) => Value::struct_val(sv.borrow().deep_clone()),
            other => other.clone(),
        }
    }

    /// Deep-clone a struct field (also clones inner arrays so struct copies do not alias).
    pub fn deep_clone_field(&self) -> Self {
        match self {
            Value::Struct(sv) => Value::struct_val(sv.borrow().deep_clone()),
            Value::IntegerArray(v) => Value::int_array(v.borrow().clone()),
            Value::RealArray(v) => Value::real_array(v.borrow().clone()),
            Value::StringArray(v) => Value::string_array(v.borrow().clone()),
            Value::BooleanArray(v) => Value::bool_array(v.borrow().clone()),
            Value::StructArray { type_name, items } => {
                let cloned: Vec<StructValue> = items
                    .borrow()
                    .iter()
                    .map(|it| it.borrow().deep_clone())
                    .collect();
                Value::struct_array(type_name.clone(), cloned)
            }
            other => other.clone(),
        }
    }

    /// Struct type name when this value is a `Struct` or `StructArray`.
    pub fn struct_type_name(&self) -> Option<String> {
        match self {
            Value::Struct(sv) => Some(sv.borrow().type_name.clone()),
            Value::StructArray { type_name, .. } => Some(type_name.clone()),
            _ => None,
        }
    }
    pub fn int_array(values: Vec<i32>) -> Self {
        Value::IntegerArray(Rc::new(RefCell::new(values)))
    }

    pub fn real_array(values: Vec<f64>) -> Self {
        Value::RealArray(Rc::new(RefCell::new(values)))
    }

    pub fn string_array(values: Vec<String>) -> Self {
        Value::StringArray(Rc::new(RefCell::new(values)))
    }

    pub fn bool_array(values: Vec<bool>) -> Self {
        Value::BooleanArray(Rc::new(RefCell::new(values)))
    }

    pub fn int_matrix(values: Vec<Vec<i32>>) -> Self {
        Value::IntegerMatrix(Rc::new(RefCell::new(values)))
    }

    pub fn real_matrix(values: Vec<Vec<f64>>) -> Self {
        Value::RealMatrix(Rc::new(RefCell::new(values)))
    }

    pub fn string_matrix(values: Vec<Vec<String>>) -> Self {
        Value::StringMatrix(Rc::new(RefCell::new(values)))
    }

    pub fn bool_matrix(values: Vec<Vec<bool>>) -> Self {
        Value::BooleanMatrix(Rc::new(RefCell::new(values)))
    }

    /// The static type this value carries (`RunVal.tpe`).
    pub fn tpe(&self) -> ExpressionType {
        match self {
            Value::None => ExpressionType::Void,
            Value::Integer(_) => ExpressionType::Integer,
            Value::Real(_) => ExpressionType::Real,
            Value::String(_) => ExpressionType::String,
            Value::Boolean(_) => ExpressionType::Boolean,
            Value::IntegerArray(_) => ExpressionType::IntegerArray,
            Value::RealArray(_) => ExpressionType::RealArray,
            Value::StringArray(_) => ExpressionType::StringArray,
            Value::BooleanArray(_) => ExpressionType::BooleanArray,
            Value::IntegerMatrix(_) => ExpressionType::IntegerMatrix,
            Value::RealMatrix(_) => ExpressionType::RealMatrix,
            Value::StringMatrix(_) => ExpressionType::StringMatrix,
            Value::BooleanMatrix(_) => ExpressionType::BooleanMatrix,
            Value::Struct(_) => ExpressionType::Struct,
            Value::StructArray { .. } => ExpressionType::StructArray,
            Value::Map(_) => ExpressionType::Map,
        }
    }

    /// `RunVal.valueString`: how a value is rendered inside program output.
    pub fn value_string(&self) -> String {
        match self {
            Value::None => "()".into(),
            Value::Integer(v) => v.to_string(),
            Value::Real(v) => v.to_string(),
            Value::String(s) => s.clone(),
            Value::Boolean(b) => b.to_string(),
            Value::IntegerArray(v) => join(&v.borrow(), |x| x.to_string()),
            Value::RealArray(v) => join(&v.borrow(), |x| x.to_string()),
            Value::StringArray(v) => join(&v.borrow(), |x| x.clone()),
            Value::BooleanArray(v) => join(&v.borrow(), |x| x.to_string()),
            Value::IntegerMatrix(v) => matrix(&v.borrow(), |x| x.to_string()),
            Value::RealMatrix(v) => matrix(&v.borrow(), |x| x.to_string()),
            Value::StringMatrix(v) => matrix(&v.borrow(), |x| x.clone()),
            Value::BooleanMatrix(v) => matrix(&v.borrow(), |x| x.to_string()),
            Value::Struct(sv) => sv.borrow().render(),
            Value::StructArray { items, .. } => {
                let list = items.borrow();
                let body: Vec<String> = list.iter().map(|it| it.borrow().render()).collect();
                format!("[{}]", body.join(", "))
            }
            Value::Map(entries) => {
                let list = entries.borrow();
                let body: Vec<String> = list
                    .iter()
                    .map(|(k, v)| format!("{k}: {}", v.value_string()))
                    .collect();
                format!("{{{}}}", body.join(", "))
            }
        }
    }

    /// `RunVal.valueAndTypeString`, used by the debugger and by errors.
    pub fn value_and_type_string(&self) -> String {
        match self {
            Value::None => "(): Void".into(),
            Value::Struct(sv) => format!("{}: {}", sv.borrow().render(), sv.borrow().type_name),
            Value::StructArray { type_name, .. } => {
                format!("{}: {}[]", self.value_string(), type_name)
            }
            _ => format!("{}: {}", self.value_string(), self.tpe().as_str()),
        }
    }

    /// `RunVal.promote`: allow an Integer where a Real is expected.
    ///
    /// `expected_name` is the variable/parameter name used in the error message
    /// (`""` when the original passed an empty name for arithmetic).
    pub fn promote(
        &self,
        node_id: &str,
        expected_name: &str,
        expected: ExpressionType,
    ) -> Result<Value, FlowRunError> {
        if expected == ExpressionType::Real {
            match self {
                Value::Real(v) => return Ok(Value::Real(*v)),
                Value::Integer(v) => return Ok(Value::Real(*v as f64)),
                _ => {}
            }
        } else if self.tpe() == expected {
            return Ok(self.clone());
        }
        Err(eval_error(
            node_id,
            format!(
                "Expected '{}: {}' but got '{}: {}'",
                expected_name,
                expected.as_str(),
                self.value_string(),
                self.tpe().as_str()
            ),
        ))
    }

    /// `RunVal.fromString`: parse text entered by the user.
    ///
    /// Order matters and matches the original: boolean, then integer, then
    /// real, then fall back to a raw string.
    pub fn from_string(input: &str) -> Value {
        if let Ok(b) = input.parse::<bool>() {
            return Value::Boolean(b);
        }
        if let Ok(i) = input.parse::<i32>() {
            return Value::Integer(i);
        }
        if let Ok(r) = input.parse::<f64>() {
            return Value::Real(r);
        }
        Value::String(input.to_string())
    }

    pub fn as_integer(&self) -> Option<i32> {
        match self {
            Value::Integer(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Boolean(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_string(&self) -> Option<&str> {
        match self {
            Value::String(v) => Some(v),
            _ => None,
        }
    }

    /// Number of elements of an array, rows of a matrix, or chars of a string.
    pub fn len(&self) -> Option<usize> {
        match self {
            Value::String(s) => Some(s.chars().count()),
            Value::IntegerArray(v) => Some(v.borrow().len()),
            Value::RealArray(v) => Some(v.borrow().len()),
            Value::StringArray(v) => Some(v.borrow().len()),
            Value::BooleanArray(v) => Some(v.borrow().len()),
            Value::IntegerMatrix(v) => Some(v.borrow().len()),
            Value::RealMatrix(v) => Some(v.borrow().len()),
            Value::StringMatrix(v) => Some(v.borrow().len()),
            Value::BooleanMatrix(v) => Some(v.borrow().len()),
            Value::StructArray { items, .. } => Some(items.borrow().len()),
            _ => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len().is_some_and(|n| n == 0)
    }
}

/// Build the shared `EvalException` shape: `message` plus owning node id.
pub fn eval_error(node_id: &str, msg: impl Into<String>) -> FlowRunError {
    FlowRunError::Type(format!("{} (node {node_id})", msg.into()))
}

fn join<T, F: Fn(&T) -> String>(items: &[T], render: F) -> String {
    let body: Vec<String> = items.iter().map(&render).collect();
    format!("[{}]", body.join(","))
}

fn matrix<T, F: Fn(&T) -> String>(rows: &[Vec<T>], render: F) -> String {
    let body: Vec<String> = rows.iter().map(|row| join(row, &render)).collect();
    format!("[{}]", body.join(",\n "))
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.value_and_type_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_scalars_like_the_original() {
        assert_eq!(Value::None.value_string(), "()");
        assert_eq!(Value::Integer(5).value_string(), "5");
        assert_eq!(Value::Real(5.0).value_string(), "5");
        assert_eq!(Value::Real(5.5).value_string(), "5.5");
        assert_eq!(Value::Boolean(true).value_string(), "true");
        assert_eq!(Value::String("hi".into()).value_string(), "hi");
    }

    #[test]
    fn renders_arrays_and_matrices_like_the_original() {
        assert_eq!(Value::int_array(vec![1, 2, 3]).value_string(), "[1,2,3]");
        assert_eq!(
            Value::string_array(vec!["a".into(), "b".into()]).value_string(),
            "[a,b]"
        );
        assert_eq!(
            Value::int_matrix(vec![vec![1, 2], vec![3, 4]]).value_string(),
            "[[1,2],\n [3,4]]"
        );
        assert_eq!(Value::int_array(vec![]).value_string(), "[]");
    }

    #[test]
    fn renders_value_and_type() {
        assert_eq!(Value::None.value_and_type_string(), "(): Void");
        assert_eq!(Value::Integer(1).value_and_type_string(), "1: Integer");
        assert_eq!(Value::Real(1.5).value_and_type_string(), "1.5: Real");
        assert_eq!(
            Value::int_matrix(vec![vec![1]]).value_and_type_string(),
            "[[1]]: Integer[][]"
        );
    }

    #[test]
    fn promotes_integer_to_real_but_never_the_reverse() {
        let promoted = Value::Integer(3)
            .promote("n1", "x", ExpressionType::Real)
            .unwrap();
        assert_eq!(promoted, Value::Real(3.0));

        let err = Value::Real(3.0)
            .promote("n1", "x", ExpressionType::Integer)
            .unwrap_err();
        assert_eq!(
            err.to_string(),
            "Type error: Expected 'x: Integer' but got '3: Real' (node n1)"
        );
    }

    #[test]
    fn parses_input_strings_in_the_original_order() {
        assert_eq!(Value::from_string("true"), Value::Boolean(true));
        assert_eq!(Value::from_string("42"), Value::Integer(42));
        assert_eq!(Value::from_string("4.25"), Value::Real(4.25));
        assert_eq!(Value::from_string("halo"), Value::String("halo".into()));
    }
}
