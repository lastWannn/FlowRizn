//! Layout/rendering boundary for FlowRun.
//!
//! This crate starts with graph extraction and stable node identity. A later
//! phase can add the selected layout engine without coupling it to the AST.

use flowrun_core::{Function, Statement};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramNode {
    pub id: String,
    pub kind: &'static str,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramEdge {
    pub from: String,
    pub to: String,
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Diagram {
    pub nodes: Vec<DiagramNode>,
    pub edges: Vec<DiagramEdge>,
}

/// Extract statement nodes and their visual control-flow edges from a function.
/// The current pass preserves stable AST IDs; coordinates/layout come later.
pub fn diagram(function: &Function) -> Diagram {
    let mut out = Diagram::default();
    let mut seen = HashSet::new();
    let mut previous = None;
    for stmt in &function.statements {
        extract(stmt, &mut out, &mut seen, &mut previous);
    }
    out
}

fn extract(
    stmt: &Statement,
    out: &mut Diagram,
    seen: &mut HashSet<String>,
    previous: &mut Option<String>,
) {
    let id = stmt.id().to_owned();
    if !seen.insert(id.clone()) {
        return;
    }
    out.nodes.push(DiagramNode {
        id: id.clone(),
        kind: stmt.type_name(),
        label: label(stmt),
    });
    if let Some(from) = previous.replace(id.clone()) {
        out.edges.push(DiagramEdge {
            from,
            to: id.clone(),
            label: None,
        });
    }
    match stmt {
        Statement::If {
            true_block,
            false_block,
            ..
        } => {
            for child in &true_block.statements {
                extract(child, out, seen, previous);
            }
            for child in &false_block.statements {
                extract(child, out, seen, previous);
            }
        }
        Statement::While { body, .. }
        | Statement::DoWhile { body, .. }
        | Statement::ForLoop { body, .. } => {
            for child in &body.statements {
                extract(child, out, seen, previous);
            }
        }
        Statement::Block { statements, .. } => {
            for child in statements {
                extract(child, out, seen, previous);
            }
        }
        _ => {}
    }
}

fn label(stmt: &Statement) -> String {
    match stmt {
        Statement::Begin { .. } => "Begin".into(),
        Statement::Return { maybe_value, .. } => maybe_value
            .as_ref()
            .map(|v| format!("return {v}"))
            .unwrap_or_else(|| "return".into()),
        Statement::Declare {
            name,
            init_value,
            tpe,
            ..
        } => {
            if tpe.is_array() {
                name.clone()
            } else {
                init_value
                    .as_ref()
                    .map(|v| format!("{name} = {v}"))
                    .unwrap_or_else(|| name.clone())
            }
        }
        Statement::Assign { name, value, .. } => format!("{name} = {value}"),
        Statement::Call { value, .. } | Statement::Output { value, .. } => value.clone(),
        Statement::Input { name, .. } => name.clone(),
        Statement::Block { .. } => String::new(),
        Statement::If { condition, .. }
        | Statement::While { condition, .. }
        | Statement::DoWhile { condition, .. } => condition.clone(),
        Statement::ForLoop {
            var_name,
            start,
            end,
            incr,
            ..
        } => format!("{var_name} = {start} to {end} by {incr}"),
        Statement::Comment { text, .. } => text.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flowrun_core::{ExpressionType, Parameter};

    #[test]
    fn extracts_stable_ids_and_linear_edges() {
        let f = Function {
            raw_id: "main".into(),
            name: "main".into(),
            parameters: Vec::<Parameter>::new(),
            tpe: ExpressionType::Void,
            statements: vec![
                Statement::Begin { id: "begin".into() },
                Statement::Output {
                    id: "out".into(),
                    value: "\"hi\"".into(),
                    newline: true,
                },
                Statement::Return {
                    id: "ret".into(),
                    maybe_value: None,
                },
            ],
        };
        let d = diagram(&f);
        assert_eq!(
            d.nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(),
            ["begin", "out", "ret"]
        );
        assert_eq!(d.edges.len(), 2);
        assert_eq!(d.edges[0].from, "begin");
        assert_eq!(d.edges[0].to, "out");
    }
}
