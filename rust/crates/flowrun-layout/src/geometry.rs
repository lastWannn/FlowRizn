//! Geometry constants and column widths for the FlowRun flowchart.
//!
//! Port of `formatgen/DotFormatting.scala` and the non-compact parts of
//! `formatgen/FlowchartLayout.scala`: Graphviz gets inches, the editor thinks in
//! 120x90 px cells, and the y axis is flipped because neato's origin is the
//! bottom-left corner.

use flowrun_core::{Function, Statement};

pub const X_INCREMENT: i32 = 120;
pub const Y_INCREMENT: i32 = 90;
pub const PX_IN_INCH: f64 = 96.0;

/// Java/Scala double `toString` shape: always keep a fractional part.
pub fn fmt_double(v: f64) -> String {
    if v.is_finite() && v.fract() == 0.0 {
        format!("{v:.1}")
    } else {
        format!("{v}")
    }
}

/// `pos="x,y!"` in inches, with (0,0) at the top-centre of the diagram.
pub fn pos(x: i32, y: i32, y_off: i32) -> String {
    let x_px = if x == 0 {
        0.0
    } else {
        f64::from(x * X_INCREMENT) / PX_IN_INCH
    };
    let y_px = if y == 0 {
        0.0
    } else {
        f64::from(y * Y_INCREMENT + y_off) / PX_IN_INCH
    };
    format!(
        "pos=\"{},{}!\"",
        fmt_double(x_px),
        fmt_double(10_000.0 - y_px)
    )
}

/// Wrap a long label containing spaces into multiple lines separated by `\n`
/// (up to `max_lines`) so long Output / Comment / Assign blocks stay compact
/// and legible without forcing the entire flowchart to zoom way out.
/// Single unspaced tokens (like test strings `"x".repeat(90)`) are left intact.
pub fn wrap_label(text: &str, max_cols: usize, max_lines: usize) -> String {
    if text.chars().count() <= max_cols + 4 || !text.contains(' ') {
        return text.to_string();
    }
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split(' ') {
        if cur.is_empty() {
            cur.push_str(word);
        } else if cur.chars().count() + 1 + word.chars().count() <= max_cols
            || lines.len() + 1 >= max_lines
        {
            cur.push(' ');
            cur.push_str(word);
        } else {
            lines.push(cur);
            cur = word.to_string();
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines.join("\n")
}

/// Graphviz node width in inches for a label, with the diamond/parallelogram `luft` slack.
/// Supports multiline labels separated by `\n` or Graphviz-escaped `\\n`.
/// Multiline slanted shapes (`luft == true`) get extra horizontal slack so top-left
/// and bottom-right characters never touch the slanted parallelogram walls.
pub fn node_width(label: &str, luft: bool) -> f64 {
    let lines: Vec<&str> = label.split('\n').flat_map(|s| s.split("\\n")).collect();
    let line_count = lines.len().max(1);
    let extra = if luft {
        0.5 + if line_count > 1 {
            0.35 + (line_count - 1) as f64 * 0.35
        } else {
            0.0
        }
    } else {
        0.2
    };
    let max_chars = lines
        .iter()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0);
    (max_chars as f64 * 0.11 + extra).max(1.0)
}

/// `height=… width=… fixedsize=true`, so neato never resizes a node to its text.
pub fn dimensions(label: &str, luft: bool) -> String {
    let base_h = if luft { 0.5 } else { 0.4 };
    let line_count = label
        .split('\n')
        .flat_map(|s| s.split("\\n"))
        .count()
        .max(1);
    let height = if line_count <= 1 {
        base_h
    } else {
        (base_h + (line_count - 1) as f64 * 0.18).min(0.84)
    };
    format!(
        "height={} width={} fixedsize=true",
        fmt_double(height),
        fmt_double(node_width(label, luft))
    )
}

/// Edge attributes; edges into a routing dummy must not grow an arrowhead.
pub fn edge_attrs(next_stmt_id: &str) -> String {
    if next_stmt_id.contains("dummy") {
        "tailtooltip=\" \" edgetooltip=\" \" arrowhead=none".to_string()
    } else {
        "tailtooltip=\" \" edgetooltip=\" \"".to_string()
    }
}

/// Escape a label the way the Scala generator does before it goes into DOT.
pub fn to_graphviz_lbl(s: &str) -> String {
    let escaped = s.replace('"', "\\\"").replace('\n', "\\n");
    if escaped.ends_with('\\') {
        format!("{escaped}\\")
    } else {
        escaped
    }
}

/// The label the flowchart draws for a statement, in the owning function's
/// context (`Begin` and `Return` are re-labelled for `main`).
pub fn label(function: &Function, stmt: &Statement) -> String {
    match stmt {
        Statement::Begin { .. } => {
            if function.is_main() {
                "Begin".to_string()
            } else {
                function_label(function)
            }
        }
        Statement::Return { maybe_value, .. } => {
            if function.is_main() {
                "End".to_string()
            } else {
                maybe_value
                    .as_ref()
                    .map(|v| format!("return {v}"))
                    .unwrap_or_else(|| "return".to_string())
            }
        }
        Statement::Declare {
            name,
            init_value,
            tpe,
            struct_name,
            length_value,
            length_value1,
            length_value2,
            ..
        } => {
            let len1 = if length_value1.trim().is_empty() && *length_value >= 0 {
                length_value.to_string()
            } else {
                length_value1.trim().to_string()
            };
            let len2 = length_value2.trim();
            match init_value {
                Some(v) if !tpe.is_array() && !tpe.is_matrix() && !v.trim().is_empty() => {
                    format!("{name} = {v}")
                }
                _ if *tpe == flowrun_core::ExpressionType::Struct => {
                    format!("{name}: {}", tpe.display_name(struct_name.as_deref()))
                }
                _ if *tpe == flowrun_core::ExpressionType::StructArray => {
                    let sname = struct_name.as_deref().unwrap_or("Struct");
                    if len1.is_empty() {
                        format!("{name}: {sname}[]")
                    } else {
                        format!("{name}: {sname}[{len1}]")
                    }
                }
                _ if *tpe == flowrun_core::ExpressionType::Map => format!("{name}: Map"),
                _ if tpe.is_array() => {
                    let elem = tpe.element().display_name(None);
                    if len1.is_empty() {
                        format!("{name}: {elem}[]")
                    } else {
                        format!("{name}: {elem}[{len1}]")
                    }
                }
                _ if tpe.is_matrix() => {
                    let elem = tpe.element().display_name(None);
                    if len1.is_empty() && len2.is_empty() {
                        format!("{name}: {elem}[][]")
                    } else {
                        format!("{name}: {elem}[{len1}][{len2}]")
                    }
                }
                _ => format!("{name}: {}", tpe.display_name(None)),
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

/// `main` stays `main`; a user function shows its parameters.
pub fn function_label(function: &Function) -> String {
    let title = if function.is_main() {
        "main".to_string()
    } else {
        function.name.clone()
    };
    if function.is_main() {
        title
    } else {
        let params = function
            .parameters
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        format!("{title}({params})")
    }
}

/// The first node a block draws when it is entered — a `DoWhile` starts at its
/// merge circle, not at its diamond.
pub fn first_node_id(stmt: &Statement) -> String {
    match stmt {
        Statement::DoWhile { id, .. } => format!("end_{id}"),
        other => other.id().to_string(),
    }
}

/// Column widths reserved to the left/right of a statement.
///
/// Mirrors `FlowchartLayout.widthFalse`/`widthTrue` without the compact-choice
/// (`fork`/`lane`) special cases: those rewrite the emitted DOT and land in a
/// follow-up unit, so an ordinary nested `if` is laid out here.
#[derive(Clone, Copy)]
pub struct Layout<'a> {
    pub function: &'a Function,
}

impl<'a> Layout<'a> {
    pub fn new(function: &'a Function) -> Self {
        Layout { function }
    }

    /// `floor(max_line_len / 19)` — how many cells a node's wrapped label eats.
    fn width(&self, stmt: &Statement) -> i32 {
        let raw = label(self.function, stmt);
        let wrapped = wrap_label(&raw, 38, 3);
        let max_line = wrapped
            .lines()
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(0);
        (max_line as f64 / 19.0).floor() as i32
    }

    fn max_width_false(&self, stmts: &[Statement], depth: i32) -> i32 {
        stmts
            .iter()
            .map(|s| self.width_false(s, depth))
            .max()
            .unwrap_or(0)
    }

    fn max_width_true(&self, stmts: &[Statement], depth: i32) -> i32 {
        stmts
            .iter()
            .map(|s| self.width_true(s, depth))
            .max()
            .unwrap_or(0)
    }

    pub fn width_false(&self, stmt: &Statement, depth: i32) -> i32 {
        match stmt {
            Statement::If { false_block, .. } => {
                let wl = self.max_width_false(&false_block.statements, depth + 1);
                let wr = self.max_width_true(&false_block.statements, depth + 1);
                self.width(stmt) + 1 + if depth == 0 { wr } else { wl + wr }
            }
            Statement::While { .. } | Statement::ForLoop { .. } => self.width(stmt) + 1,
            Statement::DoWhile { .. } => self.width(stmt),
            other => self.width(other),
        }
    }

    pub fn width_true(&self, stmt: &Statement, depth: i32) -> i32 {
        match stmt {
            Statement::If { true_block, .. } => {
                let wl = self.max_width_false(&true_block.statements, depth + 1);
                let wr = self.max_width_true(&true_block.statements, depth + 1);
                self.width(stmt) + 1 + if depth == 0 { wl } else { wl + wr }
            }
            Statement::While { body, .. } | Statement::ForLoop { body, .. } => {
                let wl = self.max_width_false(&body.statements, depth + 1);
                let wr = self.max_width_true(&body.statements, depth + 1);
                self.width(stmt) + 1 + if depth == 0 { wl } else { wl + wr }
            }
            Statement::DoWhile { body, .. } => {
                let wl = self.max_width_false(&body.statements, depth + 1);
                let wr = self.max_width_true(&body.statements, depth + 1);
                self.width(stmt) + 1 + if depth == 0 { wr } else { wl + wr }
            }
            other => self.width(other),
        }
    }
}
