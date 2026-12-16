//! Scoped symbol table, ported from `eval/SymbolTable.scala`.
//!
//! The Scala version keeps one `Scope` per function plus a `GLOBAL` scope and
//! resolves names up the parent chain. Lookup walks the same chain here, but
//! writes always land in the scope that owns the symbol — matching
//! `Scope.setValue`, which updates `sym.scope`.

use std::collections::HashMap;

use crate::ast::ExpressionType;
use crate::errors::FlowRunError;
use crate::value::{eval_error, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SymbolKind {
    Variable,
    Function,
}

impl SymbolKind {
    fn as_str(self) -> &'static str {
        match self {
            SymbolKind::Variable => "Variable",
            SymbolKind::Function => "Function",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Symbol {
    pub name: String,
    pub kind: SymbolKind,
    pub tpe: ExpressionType,
    pub struct_name: Option<String>,
    pub value: Option<Value>,
}

impl Symbol {
    /// `Symbol.asVar`: `name: Type`, used in assignment error messages.
    pub fn as_var(&self) -> String {
        format!(
            "{}: {}",
            self.name,
            self.tpe.display_name(self.struct_name.as_deref())
        )
    }
}

#[derive(Debug, Clone)]
struct Scope {
    id: String,
    #[allow(dead_code)]
    name: String,
    parent: Option<usize>,
    symbols: HashMap<(String, SymbolKind), Symbol>,
}

/// One variable/function per name and kind, resolved through scope parents.
#[derive(Debug, Clone)]
pub struct SymbolTable {
    scopes: Vec<Scope>,
    current: usize,
}

impl Default for SymbolTable {
    fn default() -> Self {
        Self::new()
    }
}

impl SymbolTable {
    /// A table containing only the `GLOBAL` scope, as in the original.
    pub fn new() -> Self {
        Self {
            scopes: vec![Scope {
                id: "GLOBAL".into(),
                name: "GLOBAL".into(),
                parent: None,
                symbols: HashMap::new(),
            }],
            current: 0,
        }
    }

    pub fn enter_scope(&mut self, id: &str, name: &str) {
        let parent = self.current;
        self.scopes.push(Scope {
            id: id.to_string(),
            name: name.to_string(),
            parent: Some(parent),
            symbols: HashMap::new(),
        });
        self.current = self.scopes.len() - 1;
    }

    /// Leave the current scope. Returns `false` at the global scope, where the
    /// Scala version throws "Cannot exit scope".
    pub fn exit_scope(&mut self) -> bool {
        match self.scopes[self.current].parent {
            Some(parent) => {
                self.current = parent;
                true
            }
            None => false,
        }
    }

    /// Id of the scope currently being executed (`currentScope.id`).
    pub fn current_scope_id(&self) -> &str {
        &self.scopes[self.current].id
    }

    fn index_of(&self, name: &str, kind: SymbolKind) -> Option<usize> {
        let key = (name.to_string(), kind);
        let mut cursor = Some(self.current);
        while let Some(idx) = cursor {
            if self.scopes[idx].symbols.contains_key(&key) {
                return Some(idx);
            }
            cursor = self.scopes[idx].parent;
        }
        None
    }

    fn owner_of(&self, name: &str, kind: SymbolKind, node_id: &str) -> Result<usize, FlowRunError> {
        self.index_of(name, kind).ok_or_else(|| {
            eval_error(
                node_id,
                format!("{} '{}' is not declared.", kind.as_str(), name),
            )
        })
    }

    fn define(
        &mut self,
        node_id: &str,
        name: &str,
        kind: SymbolKind,
        tpe: ExpressionType,
        struct_name: Option<String>,
        value: Option<Value>,
    ) -> Result<(), FlowRunError> {
        let key = (name.to_string(), kind);
        if self.scopes[self.current].symbols.contains_key(&key) {
            return Err(eval_error(
                node_id,
                format!("{} '{}' is already declared.", kind.as_str(), name),
            ));
        }
        self.scopes[self.current].symbols.insert(
            key,
            Symbol {
                name: name.to_string(),
                kind,
                tpe,
                struct_name,
                value,
            },
        );
        Ok(())
    }

    pub fn add_var(
        &mut self,
        node_id: &str,
        name: &str,
        tpe: ExpressionType,
        value: Option<Value>,
    ) -> Result<(), FlowRunError> {
        self.define(node_id, name, SymbolKind::Variable, tpe, None, value)
    }

    pub fn add_struct_var(
        &mut self,
        node_id: &str,
        name: &str,
        tpe: ExpressionType,
        struct_name: Option<String>,
        value: Option<Value>,
    ) -> Result<(), FlowRunError> {
        self.define(node_id, name, SymbolKind::Variable, tpe, struct_name, value)
    }

    pub fn add_function(
        &mut self,
        node_id: &str,
        name: &str,
        tpe: ExpressionType,
    ) -> Result<(), FlowRunError> {
        self.define(node_id, name, SymbolKind::Function, tpe, None, None)
    }

    pub fn set_value(
        &mut self,
        node_id: &str,
        name: &str,
        value: Value,
    ) -> Result<(), FlowRunError> {
        let idx = self.owner_of(name, SymbolKind::Variable, node_id)?;
        let key = (name.to_string(), SymbolKind::Variable);
        let sym = self.scopes[idx].symbols.get(&key).cloned().unwrap();
        if value.tpe() != sym.tpe {
            return Err(eval_error(
                node_id,
                format!(
                    "Expected '{}: {}' but got '{}'",
                    name,
                    sym.tpe.as_str(),
                    value.value_and_type_string()
                ),
            ));
        }
        let mut updated = sym;
        updated.value = Some(value);
        self.scopes[idx].symbols.insert(key, updated);
        Ok(())
    }

    pub fn get_value(&self, node_id: &str, name: &str) -> Result<Value, FlowRunError> {
        let idx = self.owner_of(name, SymbolKind::Variable, node_id)?;
        let key = (name.to_string(), SymbolKind::Variable);
        let sym = &self.scopes[idx].symbols[&key];
        sym.value
            .clone()
            .ok_or_else(|| eval_error(node_id, format!("Variable '{name}' is not initialized.")))
    }

    pub fn get_symbol(&self, node_id: &str, name: &str) -> Result<Symbol, FlowRunError> {
        let idx = self.owner_of(name, SymbolKind::Variable, node_id)?;
        Ok(self.scopes[idx]
            .symbols
            .get(&(name.to_string(), SymbolKind::Variable))
            .cloned()
            .unwrap())
    }

    pub fn is_declared_var(&self, name: &str) -> bool {
        self.index_of(name, SymbolKind::Variable).is_some()
    }

    pub fn is_declared_function(&self, name: &str) -> bool {
        self.index_of(name, SymbolKind::Function).is_some()
    }

    /// Variables visible from the current scope, for the debugger panel.
    pub fn visible_variables(&self) -> Vec<Symbol> {
        let mut cursor = Some(self.current);
        let mut seen: HashMap<String, Symbol> = HashMap::new();
        while let Some(idx) = cursor {
            for ((name, kind), sym) in &self.scopes[idx].symbols {
                if *kind == SymbolKind::Variable && !seen.contains_key(name) {
                    seen.insert(name.clone(), sym.clone());
                }
            }
            cursor = self.scopes[idx].parent;
        }
        let mut vars: Vec<Symbol> = seen.into_values().collect();
        vars.sort_by(|a, b| a.name.cmp(&b.name));
        vars
    }
}

/// Validate a variable/function name the way `NameUtils.validateIdentifier` did
/// for names the editor generates. FlowRun only reserves the boolean literals.
pub fn validate_identifier(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("Name can not be empty");
    }
    if matches!(name, "true" | "false") {
        return Some("Name is a reserved word");
    }
    if name.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return Some("Name can not start with a digit");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> SymbolTable {
        let mut t = SymbolTable::new();
        t.add_var("n1", "a", ExpressionType::Integer, Some(Value::Integer(1)))
            .unwrap();
        t
    }

    #[test]
    fn reads_and_writes_a_global_variable() {
        let mut t = table();
        assert_eq!(t.get_value("n2", "a").unwrap(), Value::Integer(1));
        t.set_value("n2", "a", Value::Integer(2)).unwrap();
        assert_eq!(t.get_value("n2", "a").unwrap(), Value::Integer(2));
    }

    #[test]
    fn rejects_a_type_mismatch_on_assignment() {
        let mut t = table();
        let err = t.set_value("n2", "a", Value::Real(1.0)).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Type error: Expected 'a: Integer' but got '1: Real' (node n2)"
        );
    }

    #[test]
    fn rejects_a_duplicate_declaration_in_the_same_scope() {
        let mut t = table();
        let err = t
            .add_var("n3", "a", ExpressionType::Integer, None)
            .unwrap_err();
        assert_eq!(
            err.to_string(),
            "Type error: Variable 'a' is already declared. (node n3)"
        );
    }

    #[test]
    fn inner_scopes_see_and_update_outer_variables() {
        let mut t = table();
        t.enter_scope("fun-helper", "helper");
        assert_eq!(t.get_value("n4", "a").unwrap(), Value::Integer(1));
        t.set_value("n4", "a", Value::Integer(9)).unwrap();
        assert!(t.exit_scope());
        assert_eq!(t.get_value("n5", "a").unwrap(), Value::Integer(9));
    }

    #[test]
    fn inner_declarations_disappear_after_exit() {
        let mut t = table();
        t.enter_scope("fun-helper", "helper");
        t.add_var("n6", "local", ExpressionType::String, None)
            .unwrap();
        assert!(t.is_declared_var("local"));
        assert!(t.exit_scope());
        assert!(!t.is_declared_var("local"));
    }

    #[test]
    fn uninitialised_variables_are_reported() {
        let mut t = SymbolTable::new();
        t.add_var("n7", "x", ExpressionType::Integer, None).unwrap();
        let err = t.get_value("n8", "x").unwrap_err();
        assert_eq!(
            err.to_string(),
            "Type error: Variable 'x' is not initialized. (node n8)"
        );
    }

    #[test]
    fn cannot_exit_the_global_scope() {
        let mut t = SymbolTable::new();
        assert!(!t.exit_scope());
        assert_eq!(t.current_scope_id(), "GLOBAL");
    }
}
