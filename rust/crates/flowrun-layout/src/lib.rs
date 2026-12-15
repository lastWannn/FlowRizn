//! Layout/rendering boundary for FlowRun.
//!
//! Two layers live here:
//!
//! - [`diagram`] — a semantic graph (nodes, edges, stable AST ids) for anything
//!   that wants structure without pixels.
//! - [`dot::generate`] — the flowchart DOT the editor renders with `d3-graphviz`,
//!   a port of the Scala `formatgen` package: fixed `pos` attributes in inches,
//!   120x90 px cells, and `id="<stmt>@<block>"` on every edge so the editor can
//!   resolve insertion points.

pub mod choice;
pub mod dot;
pub mod geometry;
pub mod theme;

use flowrun_core::{Function, Statement};
use std::collections::HashSet;

pub use geometry::{fmt_double, node_width, pos, Layout};
pub use theme::{Color, FlowRunTheme};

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
        extract(function, stmt, &mut out, &mut seen, &mut previous);
    }
    out
}

fn extract(
    function: &Function,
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
        label: geometry::label(function, stmt),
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
                extract(function, child, out, seen, previous);
            }
            for child in &false_block.statements {
                extract(function, child, out, seen, previous);
            }
        }
        Statement::While { body, .. }
        | Statement::DoWhile { body, .. }
        | Statement::ForLoop { body, .. } => {
            for child in &body.statements {
                extract(function, child, out, seen, previous);
            }
        }
        Statement::Block { statements, .. } => {
            for child in statements {
                extract(function, child, out, seen, previous);
            }
        }
        _ => {}
    }
}

/// Render the DOT document for a function with the default theme.
pub fn generate_dot(function: &Function) -> String {
    dot::generate(function, &FlowRunTheme::default())
}
