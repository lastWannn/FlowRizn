//! DOT emission: port of `formatgen/DotGenerator.scala` and
//! `formatgen/CompactChoiceDotGenerator.scala`.
//!
//! The output is what `d3-graphviz` renders with `neato`, so coordinates are
//! emitted as fixed `pos` attributes and the graph is laid out by us, not by
//! Graphviz. Every edge carries `id="<stmt>@<block>"` — the editor relies on that
//! pair to know where an insertion lands.

use crate::choice::{Choice, ChoiceFork, ChoiceLane};
use crate::geometry::{dimensions, edge_attrs, first_node_id, label, pos, to_graphviz_lbl, Layout};
use crate::theme::{FlowRunTheme, SymbolStyle};
use flowrun_core::{Function, Statement};

fn record_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '{' | '}' | '|' | '<' | '>' | '"' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// Emit the whole `digraph { … }` document for one function.
pub fn generate(function: &Function, theme: &FlowRunTheme) -> String {
    let mut gen = Gen::new(function, theme);
    let nodes = gen.nodes_block();
    let edges = gen.edges_block();
    format!(
        "digraph {{\n  bgcolor=\"transparent\"\n\n  node [penwidth={npw} fontsize=\"12\" shape=\"box\" style=\"filled\" fontcolor=\"{nfc}\" fontname=\"{font}\"]\n  edge [penwidth={epw} fontsize=\"10\" color=\"{ec}\" arrowsize={asize} fontname=\"{font}\"]\n\n#########\n# NODES #\n#########\n{nodes}\n\n#########\n# EDGES #\n#########\n{edges}\n\n}}\n",
        npw = theme.node_penwidth,
        nfc = theme.node_fontcolor,
        epw = theme.edge_penwidth,
        ec = theme.edge_color,
        asize = theme.arrow_size,
        font = theme.font_name,
        nodes = indent(&nodes, 2),
        edges = indent(&edges, 2),
    )
}

fn indent(text: &str, spaces: usize) -> String {
    let pad = " ".repeat(spaces);
    text.lines()
        .map(|l| format!("{pad}{l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

struct Gen<'a> {
    function: &'a Function,
    theme: &'a FlowRunTheme,
    choice: Choice<'a>,
}

impl<'a> Gen<'a> {
    fn new(function: &'a Function, theme: &'a FlowRunTheme) -> Self {
        Gen {
            function,
            theme,
            choice: Choice::new(Layout::new(function)),
        }
    }

    /* NODES */

    fn nodes_block(&mut self) -> String {
        let mut out = Vec::new();
        let mut y = 0;
        for stmt in &self.function.statements {
            let (dot, next_y) = self.node(stmt, &self.function.id(), 0, y);
            out.push(dot);
            y = next_y + 1;
        }
        out.join("\n")
    }

    /// Node DOT for one statement plus the y baseline the next sibling starts on.
    fn node(&mut self, stmt: &Statement, block_id: &str, x: i32, y: i32) -> (String, i32) {
        let group = format!("group=\"{block_id}\"");
        let stmt_id = format!("{}#{}", stmt.id(), stmt.type_name());
        let lbl = label(self.function, stmt);
        let theme = self.theme;
        let g = to_graphviz_lbl(&lbl);

        match stmt {
            Statement::Begin { id } => {
                let is_main = self.function.is_main();
                let l = if is_main {
                    "Begin".to_string()
                } else {
                    g.clone()
                };
                let tooltip = if is_main {
                    "Begin".to_string()
                } else {
                    to_graphviz_lbl(&verbose_function_label(self.function))
                };
                let dot = flat(&format!(
                    "{id} [id=\"{stmt_id}\" {} {} {group} label=\"{l}\" tooltip=\"{tooltip}\" shape=\"ellipse\" {}]",
                    pos(x, y, 0),
                    dimensions(&l, false),
                    theme.start_end_node.graphviz_colors()
                ));
                (dot, y)
            }
            Statement::Return { id, .. } => {
                let l = if self.function.is_main() {
                    "End".to_string()
                } else {
                    g.clone()
                };
                let dot = flat(&format!(
                    "{id} [id=\"{stmt_id}\" {} {} {group} label=\"{l}\" tooltip=\"{l}\" shape=\"ellipse\" {}]",
                    pos(x, y, 0),
                    dimensions(&l, false),
                    theme.start_end_node.graphviz_colors()
                ));
                (dot, y)
            }
            Statement::Declare { id, .. } => {
                let verbose = declare_verbose(stmt);
                let dot = if theme.symbol_style == SymbolStyle::Iso5807 {
                    flat(&format!(
                        "{id} [id=\"{stmt_id}\" {} {} {group} label=\"{g}\" tooltip=\"{verbose}\" shape=\"hexagon\" {}]",
                        pos(x, y, 0),
                        dimensions(&g, true),
                        theme.declare_node.graphviz_colors()
                    ))
                } else {
                    flat(&format!(
                        "{id} [id=\"{stmt_id}\" {} {} {group} label=\"{g}\" tooltip=\"{verbose}\" {}]",
                        pos(x, y, 0),
                        dimensions(&g, false),
                        theme.declare_node.graphviz_colors()
                    ))
                };
                (dot, y)
            }
            Statement::Assign { id, .. } => {
                let dot = flat(&format!(
                    "{id} [id=\"{stmt_id}\" {} {} {group} label=\"{g}\" tooltip=\"{g}\" {}]",
                    pos(x, y, 0),
                    dimensions(&g, false),
                    theme.assign_node.graphviz_colors()
                ));
                (dot, y)
            }
            Statement::Input { id, .. } => {
                let dot = if theme.symbol_style == SymbolStyle::Iso5807 {
                    let iso_lbl = to_graphviz_lbl(&format!("Input {lbl}"));
                    flat(&format!(
                        "{id} [id=\"{stmt_id}\" {} {} {group} label=\"{iso_lbl}\" tooltip=\"{iso_lbl}\" shape=\"parallelogram\" {}]",
                        pos(x, y, 0),
                        dimensions(&iso_lbl, true),
                        theme.io_node.graphviz_colors()
                    ))
                } else {
                    flat(&format!(
                        "{id} [id=\"{stmt_id}\" {} {} {group} label=\"{g}\" tooltip=\"{g}\" shape=\"invtrapezium\" {}]",
                        pos(x, y, 0),
                        dimensions(&g, false),
                        theme.io_node.graphviz_colors()
                    ))
                };
                (dot, y)
            }
            Statement::Output { id, .. } => {
                let dot = if theme.symbol_style == SymbolStyle::Iso5807 {
                    let iso_lbl = to_graphviz_lbl(&format!("Output {lbl}"));
                    flat(&format!(
                        "{id} [id=\"{stmt_id}\" {} {} {group} label=\"{iso_lbl}\" tooltip=\"{iso_lbl}\" shape=\"parallelogram\" {}]",
                        pos(x, y, 0),
                        dimensions(&iso_lbl, true),
                        theme.output_node.graphviz_colors()
                    ))
                } else {
                    flat(&format!(
                        "{id} [id=\"{stmt_id}\" {} {} {group} label=\"{g}\" tooltip=\"{g}\" shape=\"trapezium\" {}]",
                        pos(x, y, 0),
                        dimensions(&g, false),
                        theme.io_node.graphviz_colors()
                    ))
                };
                (dot, y)
            }
            Statement::Call { id, .. } => {
                let dot = if theme.symbol_style == SymbolStyle::Iso5807 {
                    let rec_lbl = record_escape(&lbl);
                    let padded = format!("   {lbl}   ");
                    flat(&format!(
                        "{id} [id=\"{stmt_id}\" {} {} {group} shape=\"record\" label=\" |  {rec_lbl}  | \" tooltip=\"{g}\" {}]",
                        pos(x, y, 0),
                        dimensions(&padded, true),
                        theme.call_node.graphviz_colors()
                    ))
                } else {
                    flat(&format!(
                        "{id} [id=\"{stmt_id}\" {} {} {group} label=\"{g}\" tooltip=\"{g}\" {}]",
                        pos(x, y, 0),
                        dimensions(&g, false),
                        theme.call_node.graphviz_colors()
                    ))
                };
                (dot, y)
            }
            Statement::Comment { id, .. } => {
                let dot = if theme.symbol_style == SymbolStyle::Iso5807 {
                    flat(&format!(
                        "{id} [id=\"{stmt_id}\" {} {} {group} label=\"{g}\" tooltip=\"{g}\" shape=\"note\" style=\"filled,dashed\" {}]",
                        pos(x, y, 0),
                        dimensions(&g, true),
                        theme.comment_node.graphviz_colors()
                    ))
                } else {
                    flat(&format!(
                        "{id} [id=\"{stmt_id}\" {} {} {group} label=\"{g}\" tooltip=\"{g}\" shape=\"parallelogram\" {}]",
                        pos(x, y, 0),
                        dimensions(&g, false),
                        theme.comment_node.graphviz_colors()
                    ))
                };
                (dot, y)
            }
            Statement::Block { .. } => (String::new(), y),
            Statement::If { .. } if self.choice.supports(stmt) => {
                self.choice_nodes(stmt, block_id, x, y)
            }
            Statement::If {
                id,
                true_block,
                false_block,
                ..
            } => {
                let true_x = x + self.choice.layout.width_true(stmt, 0);
                let false_x = x - self.choice.layout.width_false(stmt, 0);
                let mut true_dots = Vec::new();
                let mut ty = y + 1;
                for child in &true_block.statements {
                    let (d, ny) = self.node(child, &true_block.id, true_x, ty);
                    true_dots.push(d);
                    ty = ny + 1;
                }
                let mut false_dots = Vec::new();
                let mut fy = y + 1;
                for child in &false_block.statements {
                    let (d, ny) = self.node(child, &false_block.id, false_x, fy);
                    false_dots.push(d);
                    fy = ny + 1;
                }
                let max_branch_y = ty.max(fy);
                let if_end_id = format!("end_{id}");
                let dot = format!(
                    "{id} [id=\"{stmt_id}\" {} {} {group} label=\"{g}\" tooltip=\"{g}\" shape=\"diamond\" {}]\n\n\
                     true_dummy_up_{id} [{} shape=point width=0]\n\
                     false_dummy_up_{id} [{} shape=point width=0]\n\n\
                     {true_nodes}\n{false_nodes}\n\
                     true_dummy_down_{id} [{} shape=point width=0]\n\
                     false_dummy_down_{id} [{} shape=point width=0]\n\n\
                     {if_end_id} [id=\"{if_end_id}#IfEnd\" class=\"flowrun-not-selectable\" {} {group} {} label=\"\" tooltip=\" \" shape=\"circle\" fixedsize=true width=0.2 height=0.2]\n",
                    pos(x, y, 0),
                    dimensions(&g, true),
                    theme.loop_node.graphviz_colors(),
                    pos(true_x, y, 0),
                    pos(false_x, y, 0),
                    pos(true_x, max_branch_y, 0),
                    pos(false_x, max_branch_y, 0),
                    pos(x, max_branch_y, 0),
                    theme.loop_node.graphviz_colors(),
                    true_nodes = true_dots.join("\n"),
                    false_nodes = false_dots.join("\n"),
                );
                (dot, max_branch_y)
            }
            Statement::While { id, body, .. } | Statement::ForLoop { id, body, .. } => {
                let x_true = x + self.choice.layout.width_true(stmt, 0);
                let false_x = x - self.choice.layout.width_false(stmt, 0);
                let mut body_dots = Vec::new();
                let mut by = y + 1;
                for child in &body.statements {
                    let (d, ny) = self.node(child, &body.id, x_true, by);
                    body_dots.push(d);
                    by = ny + 1;
                }
                let max_branch_y = by;
                let loop_shape = if theme.symbol_style == SymbolStyle::Iso5807
                    && matches!(stmt, Statement::ForLoop { .. })
                {
                    "hexagon"
                } else {
                    "diamond"
                };
                let dot = format!(
                    "{id} [id=\"{stmt_id}\" {} {} {group} label=\"{g}\" tooltip=\"{g}\" shape=\"{loop_shape}\" {}]\n\n\
                     true_dummy_up_{id} [{} shape=point width=0]\n\
                     false_dummy_up_{id} [{} shape=point width=0]\n\n\
                     {body}\n\n\
                     true_dummy_down_{id} [{} shape=point width=0]\n\
                     true_dummy_down_left_{id} [{} shape=point width=0]\n\
                     false_dummy_down_{id} [{} shape=point width=0]\n\
                     end_dummy_down_{id} [{} {group} shape=point width=0]\n",
                    pos(x, y, 0),
                    dimensions(&g, true),
                    theme.loop_node.graphviz_colors(),
                    pos(x_true, y, 0),
                    pos(false_x, y, 0),
                    pos(x_true, max_branch_y, -10),
                    pos(x, max_branch_y, -10),
                    pos(false_x, max_branch_y, 0),
                    pos(x, max_branch_y, 0),
                    body = body_dots.join("\n"),
                );
                (dot, max_branch_y)
            }
            Statement::DoWhile { id, body, .. } => {
                let mut body_dots = Vec::new();
                let mut by = y + 1;
                for child in &body.statements {
                    let (d, ny) = self.node(child, &body.id, x, by);
                    body_dots.push(d);
                    by = ny + 1;
                }
                let true_x = x + self.choice.layout.width_true(stmt, 0);
                let max_branch_y = by;
                let do_while_end = format!("end_{id}");
                let dot = format!(
                    "{do_while_end} [id=\"{do_while_end}#DoWhileEndId\" class=\"flowrun-not-selectable\" {} {group} label=\"\" tooltip=\" \" shape=\"circle\" fixedsize=true width=0.2 height=0.2 {}]\n\n\
                     {body}\n\n\
                     {id} [id=\"{stmt_id}\" {} {} {group} label=\"{g}\" tooltip=\"{g}\" shape=\"diamond\" {}]\n\n\
                     true_dummy_up_{id} [{} shape=point width=0]\n\
                     true_dummy_down_{id} [{} shape=point width=0]\n",
                    pos(x, y, 0),
                    theme.loop_node.graphviz_colors(),
                    pos(x, max_branch_y, 0),
                    dimensions(&g, true),
                    theme.loop_node.graphviz_colors(),
                    pos(true_x, y, 0),
                    pos(true_x, max_branch_y, 0),
                    body = body_dots.join("\n"),
                );
                (dot, max_branch_y)
            }
        }
    }

    /* COMPACT CHOICES */

    fn choice_nodes(&mut self, stmt: &Statement, block_id: &str, x: i32, y: i32) -> (String, i32) {
        if let Some(fork) = self.choice.fork(stmt) {
            let bodies: Vec<Body> = vec![
                self.choice_body(&fork.true_lane, x + fork.true_x, y),
                self.choice_body(&fork.false_lane, x + fork.false_x, y),
            ];
            let bottom = bodies.iter().map(|b| b.bottom).max().unwrap_or(y);
            let children = vec![
                self.choice_node_block(
                    &fork.true_lane,
                    &fork.root_true_block_id(),
                    x + fork.true_x,
                    y,
                    &bodies[0],
                    bottom,
                ),
                self.choice_node_block(
                    &fork.false_lane,
                    &fork.root_false_block_id(),
                    x + fork.false_x,
                    y,
                    &bodies[1],
                    bottom,
                ),
            ];
            let s = &fork.root;
            let id = s.id();
            let g = to_graphviz_lbl(&label(self.function, s));
            let root = format!(
                "{id} [id=\"{id}#If\" {} {} group=\"{block_id}\" label=\"{g}\" tooltip=\"{g}\" shape=\"diamond\" {}]\n\
                 end_{id} [id=\"end_{id}#IfEnd\" class=\"flowrun-not-selectable\" {} group=\"{block_id}\" label=\"\" tooltip=\" \" shape=\"circle\" fixedsize=true width=0.2 height=0.2 {}]\n",
                pos(x, y, 0),
                dimensions(&g, true),
                self.theme.loop_node.graphviz_colors(),
                pos(x, bottom, 0),
                self.theme.loop_node.graphviz_colors(),
            );
            let mut all = vec![root];
            all.extend(children);
            return (all.join("\n"), bottom);
        }

        let lane = self
            .choice
            .lane(stmt)
            .expect("supports() implies fork or lane");
        let body = self.choice_body(&lane, x, y);
        let bottom = body.bottom;
        let dot = self.choice_node_block(&lane, block_id, x, y, &body, bottom);
        (dot, bottom)
    }

    fn choice_node_block(
        &mut self,
        lane: &ChoiceLane,
        block_id: &str,
        x: i32,
        y: i32,
        body: &Body,
        bottom: i32,
    ) -> String {
        let mut out = Vec::new();
        for (i, cond) in lane.conditions.iter().enumerate() {
            let parent_block = if i == 0 {
                block_id.to_string()
            } else {
                lane.continuing(&lane.conditions[i - 1]).id
            };
            let id = cond.id();
            let g = to_graphviz_lbl(&label(self.function, cond));
            let cx = x + lane.xs[i];
            out.push(format!(
                "{id} [id=\"{id}#If\" {} {} group=\"{parent_block}\" label=\"{g}\" tooltip=\"{g}\" shape=\"diamond\" {}]\n\
                 end_{id} [id=\"end_{id}#IfEnd\" class=\"flowrun-not-selectable\" {} group=\"{parent_block}\" label=\"\" tooltip=\" \" shape=\"circle\" fixedsize=true width=0.2 height=0.2 {}]",
                pos(cx, y, 0),
                dimensions(&g, true),
                self.theme.loop_node.graphviz_colors(),
                pos(cx, bottom, 0),
                self.theme.loop_node.graphviz_colors(),
            ));
        }
        let last = lane.conditions.last().map(|s| s.id()).unwrap_or_default();
        let fallback_x = x + lane.xs.last().copied().unwrap_or(0);
        out.push(format!(
            "choice_dummy_up_{last} [{} shape=point width=0]\nchoice_dummy_down_{last} [{} shape=point width=0]",
            pos(fallback_x, y, 0),
            pos(fallback_x, bottom, 0)
        ));
        out.push(body.dot.clone());
        out.join("\n")
    }

    fn choice_body(&mut self, lane: &ChoiceLane, x: i32, y: i32) -> Body {
        let mut dots = Vec::new();
        let mut bottoms = Vec::new();
        for (block, offset) in lane.blocks.iter().zip(lane.xs.iter()) {
            let mut next_y = y + 1;
            for child in &block.statements {
                let (d, ny) = self.node(child, &block.id, x + offset, next_y);
                dots.push(d);
                next_y = ny + 1;
            }
            bottoms.push(next_y);
        }
        Body {
            dot: dots.join("\n"),
            bottom: bottoms.into_iter().max().unwrap_or(y),
        }
    }

    /* EDGES */

    fn edges_block(&mut self) -> String {
        let stmts = &self.function.statements;
        let fun_id = self.function.id();
        let mut out = Vec::new();
        for pair in stmts.windows(2) {
            let (prev, next) = (&pair[0], &pair[1]);
            out.push(self.edge(prev, &fun_id, &first_node_id(next), "n"));
        }
        out.join("\n")
    }

    fn edge(&mut self, stmt: &Statement, block_id: &str, next_id: &str, next_dir: &str) -> String {
        let id = stmt.id();
        let edge_id = format!("{id}@{block_id}");
        match stmt {
            Statement::Return { .. } => String::new(),
            Statement::Block { .. } => String::new(),
            Statement::If { .. } if self.choice.supports(stmt) => {
                self.choice_edges(stmt, block_id, next_id, next_dir)
            }
            Statement::If {
                id,
                true_block,
                false_block,
                ..
            } => {
                let if_end = format!("end_{id}");
                let (true_edges, first_true, last_true) = self.branch_edges(
                    &true_block.statements,
                    &true_block.id,
                    &format!("true_dummy_down_{id}"),
                );
                let (false_edges, first_false, last_false) = self.branch_edges(
                    &false_block.statements,
                    &false_block.id,
                    &format!("false_dummy_down_{id}"),
                );
                format!(
                    "## IF-TRUE\n\
                     {id}:e -> true_dummy_up_{id} [id=\"{id}@{tb}\" {} taillabel=\"true\" fontcolor=\"forestgreen\"]\n\
                     true_dummy_up_{id} -> {first_true}:n [id=\"{id}@{tb}\" {}]\n\n\
                     {true_edges}\n\n\
                     true_dummy_down_{id} -> {if_end} [id=\"{last_true}@{tb}\" {}]\n\n\
                     ## IF-FALSE\n\
                     {id}:w -> false_dummy_up_{id} [id=\"{id}@{fb}\" {} taillabel=\"false\" fontcolor=\"red\"]\n\
                     false_dummy_up_{id} -> {first_false}:n [id=\"{id}@{fb}\" {}]\n\n\
                     {false_edges}\n\n\
                     false_dummy_down_{id} -> {if_end} [id=\"{last_false}@{fb}\" {}]\n\n\
                     ## IF-END\n\
                     {if_end}:s -> {next_id}:{next_dir} [id=\"{if_end}@{block_id}\" {}]\n",
                    edge_attrs(&format!("true_dummy_up_{id}")),
                    edge_attrs(&first_true),
                    edge_attrs(&if_end),
                    edge_attrs(&format!("false_dummy_up_{id}")),
                    edge_attrs(&first_false),
                    edge_attrs(&if_end),
                    edge_attrs(next_id),
                    tb = true_block.id,
                    fb = false_block.id,
                )
            }
            Statement::While { id, body, .. } | Statement::ForLoop { id, body, .. } => {
                let (body_edges, first, last) =
                    self.branch_edges(&body.statements, &body.id, &format!("true_dummy_down_{id}"));
                format!(
                    "## LOOP-TRUE\n\
                     {id}:e -> true_dummy_up_{id} [id=\"{id}@{body_id}\" {} taillabel=\"true\" fontcolor=\"forestgreen\"]\n\
                     true_dummy_up_{id} -> {first}:n [id=\"{id}@{body_id}\" {}]\n\n\
                     {body_edges}\n\n\
                     true_dummy_down_{id} -> true_dummy_down_left_{id} [id=\"{last}@{body_id}\" {}]\n\
                     true_dummy_down_left_{id} -> {id}:s [id=\"{last}@{body_id}\" {}]\n\n\
                     ## LOOP-FALSE\n\
                     {id}:w -> false_dummy_up_{id} [id=\"{id}@{block_id}\" {} taillabel=\"false\" fontcolor=\"red\"]\n\
                     false_dummy_up_{id} -> false_dummy_down_{id} [id=\"{id}@{block_id}\" {}]\n\
                     false_dummy_down_{id} -> end_dummy_down_{id} [id=\"{id}@{block_id}\" {}]\n\
                     end_dummy_down_{id} -> {next_id} [id=\"{id}@{block_id}\" {}]\n",
                    edge_attrs(&format!("true_dummy_up_{id}")),
                    edge_attrs(&first),
                    edge_attrs(&format!("true_dummy_down_left_{id}")),
                    edge_attrs(id),
                    edge_attrs(&format!("false_dummy_up_{id}")),
                    edge_attrs(&format!("false_dummy_down_{id}")),
                    edge_attrs(&format!("end_dummy_down_{id}")),
                    edge_attrs(next_id),
                    body_id = body.id,
                )
            }
            Statement::DoWhile { id, body, .. } => {
                let do_while_end = format!("end_{id}");
                let next_ids: Vec<String> = body
                    .statements
                    .iter()
                    .skip(1)
                    .map(|s| s.id().to_string())
                    .chain(std::iter::once(id.clone()))
                    .collect();
                let mut body_edges = Vec::new();
                for (prev, next) in body.statements.iter().zip(next_ids.iter()) {
                    body_edges.push(self.edge(prev, &body.id, next, "n"));
                }
                let first = body
                    .statements
                    .first()
                    .map(first_node_id)
                    .unwrap_or_else(|| id.clone());
                let _last = body
                    .statements
                    .last()
                    .map(|s| s.id().to_string())
                    .unwrap_or_else(|| id.clone());
                format!(
                    "## DOWHILE-BODY\n\
                     {do_while_end} -> {first} [id=\"{id}@{body_id}\" {}]\n\
                     {body_edges}\n\n\
                     ## DOWHILE-TRUE\n\
                     {id}:e -> true_dummy_down_{id} [{} taillabel=\"true\" fontcolor=\"forestgreen\" labelangle=90]\n\
                     true_dummy_down_{id} -> true_dummy_up_{id} [{}]\n\
                     true_dummy_up_{id} -> {do_while_end}:e [{}]\n\n\
                     ## DOWHILE-FALSE\n\
                     {id}:s -> {next_id} [id=\"{id}@{block_id}\" {} taillabel=\"false\" fontcolor=\"red\" labeldistance=2 labelangle=-80]\n",
                    edge_attrs(&first),
                    edge_attrs(&format!("true_dummy_down_{id}")),
                    edge_attrs(&format!("true_dummy_up_{id}")),
                    edge_attrs(id),
                    edge_attrs(next_id),
                    body_edges = body_edges.join("\n"),
                    body_id = body.id,
                )
            }
            _other => format!(
                "{id}:s -> {next_id}:{next_dir} [id=\"{edge_id}\" {}]",
                edge_attrs(next_id)
            ),
        }
    }

    /// Edges inside one branch body; returns the DOT, the id the entry edge
    /// points at, and the id the merge edge leaves from.
    fn branch_edges(
        &mut self,
        stmts: &[Statement],
        block_id: &str,
        terminator: &str,
    ) -> (String, String, String) {
        let mut next_ids: Vec<String> = stmts.iter().skip(1).map(first_node_id).collect();
        next_ids.push(terminator.to_string());
        let mut out = Vec::new();
        for (prev, next) in stmts.iter().zip(next_ids.iter()) {
            out.push(self.edge(prev, block_id, next, "n"));
        }
        let first = stmts
            .first()
            .map(first_node_id)
            .unwrap_or_else(|| terminator.to_string());
        let last = stmts
            .last()
            .map(|s| s.id().to_string())
            .unwrap_or_else(|| terminator.to_string());
        (out.join("\n"), first, last)
    }

    fn choice_edges(
        &mut self,
        stmt: &Statement,
        block_id: &str,
        next_id: &str,
        next_dir: &str,
    ) -> String {
        if let Some(fork) = self.choice.fork(stmt) {
            let root = &fork.root;
            let rid = root.id();
            let mut parts = Vec::new();
            let sides = [
                (true, fork.true_lane.clone(), fork.root_true_block_id()),
                (false, fork.false_lane.clone(), fork.root_false_block_id()),
            ];
            for (on_true, lane, blk) in sides {
                let child = lane.conditions.first().map(|s| s.id()).unwrap_or_default();
                let (from, to) = if on_true { ("e", "w") } else { ("w", "e") };
                parts.push(format!(
                    "{rid}:{from} -> {child}:{to} [id=\"{rid}@{blk}\" {} taillabel=\"{on_true}\" fontcolor=\"{}\"]\n{}",
                    edge_attrs(child),
                    if on_true { "forestgreen" } else { "red" },
                    self.lane_edges(&lane, &blk, &format!("end_{rid}"), from, to),
                ));
            }
            parts.push(format!(
                "end_{rid}:s -> {next_id}:{next_dir} [id=\"end_{rid}@{block_id}\" {}]",
                edge_attrs(next_id)
            ));
            return parts.join("\n");
        }

        let lane = self
            .choice
            .lane(stmt)
            .expect("supports() implies fork or lane");
        self.lane_edges(&lane, block_id, next_id, next_dir, "s")
    }

    /// `next_dir`/`exit_dir` mirror the Scala parameters: the merge edge is
    /// `end_{head}:{exit_dir} -> {next_id}:{next_dir}` (CompactChoiceDotGenerator).
    fn lane_edges(
        &mut self,
        lane: &ChoiceLane,
        block_id: &str,
        next_id: &str,
        next_dir: &str,
        exit_dir: &str,
    ) -> String {
        let side = if lane.on_true { "e" } else { "w" };
        let entry = if lane.on_true { "w" } else { "e" };
        let mut out = Vec::new();
        for (i, s) in lane.conditions.iter().enumerate() {
            let sid = s.id();
            let outcome = lane.outcome(s);
            let continuation = lane.continuing(s);
            let end = format!("end_{sid}");
            let first = outcome
                .statements
                .first()
                .map(first_node_id)
                .unwrap_or_else(|| end.clone());
            out.push(format!(
                "{sid}:s -> {first}:n [id=\"{sid}@{outcome_id}\" {} taillabel=\"{neg}\" fontcolor=\"red\"]",
                edge_attrs(&first),
                outcome_id = outcome.id,
                neg = !lane.on_true,
            ));
            let (outcome_edges, _, _) = self.branch_edges(&outcome.statements, &outcome.id, &end);
            out.push(outcome_edges);
            match lane.conditions.get(i + 1) {
                Some(child) => {
                    let cid = child.id();
                    out.push(format!(
                        "{sid}:{side} -> {cid}:{entry} [id=\"{sid}@{cont_id}\" {} taillabel=\"{on_true}\" fontcolor=\"forestgreen\"]",
                        edge_attrs(cid),
                        cont_id = continuation.id,
                        on_true = lane.on_true,
                    ));
                    out.push(format!(
                        "end_{cid}:{entry} -> {end}:{side} [id=\"end_{cid}@{cont_id}\" {}]",
                        edge_attrs(&end),
                        cont_id = continuation.id,
                    ));
                }
                None => {
                    let up = format!("choice_dummy_up_{sid}");
                    let down = format!("choice_dummy_down_{sid}");
                    let first = continuation
                        .statements
                        .first()
                        .map(first_node_id)
                        .unwrap_or_else(|| down.clone());
                    let last = continuation
                        .statements
                        .last()
                        .map(|s| s.id().to_string())
                        .unwrap_or_else(|| sid.to_string());
                    out.push(format!(
                        "{sid}:{side} -> {up} [id=\"{sid}@{cont_id}\" {} taillabel=\"{on_true}\" fontcolor=\"forestgreen\"]",
                        edge_attrs(&up),
                        cont_id = continuation.id,
                        on_true = lane.on_true,
                    ));
                    out.push(format!(
                        "{up} -> {first}:n [id=\"{sid}@{cont_id}\" {}]",
                        edge_attrs(&first),
                        cont_id = continuation.id,
                    ));
                    let (cont_edges, _, _) =
                        self.branch_edges(&continuation.statements, &continuation.id, &down);
                    out.push(cont_edges);
                    out.push(format!(
                        "{down} -> {end} [id=\"{last}@{cont_id}\" {}]",
                        edge_attrs(&end),
                        cont_id = continuation.id,
                    ));
                }
            }
        }
        let head = lane.conditions.first().map(|s| s.id()).unwrap_or_default();
        out.push(format!(
            "end_{head}:{exit_dir} -> {next_id}:{next_dir} [id=\"end_{head}@{block_id}\" {}]",
            edge_attrs(next_id)
        ));
        out.join("\n")
    }
}

struct Body {
    dot: String,
    bottom: i32,
}

/// Collapse a multi-line template back to the single-line node statement DOT
/// expects (the Scala side does `replaceAll("\n", " ")`).
fn flat(s: &str) -> String {
    s.split('\n')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn declare_verbose(stmt: &Statement) -> String {
    match stmt {
        Statement::Declare {
            name,
            tpe,
            init_value,
            ..
        } => {
            let init = match init_value {
                Some(v) if !tpe.is_array() => format!(" = {v}"),
                _ => String::new(),
            };
            to_graphviz_lbl(&format!("{name}: {}{init}", tpe.as_str()))
        }
        _ => String::new(),
    }
}

fn verbose_function_label(function: &Function) -> String {
    let title = if function.is_main() {
        "main".to_string()
    } else {
        function.name.clone()
    };
    if function.is_main() {
        format!("{title}: Void")
    } else {
        let params = function
            .parameters
            .iter()
            .map(|p| format!("{}: {}", p.name, p.tpe.as_str()))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{title}({params}): {}", function.tpe.as_str())
    }
}

impl ChoiceFork {
    fn root_true_block_id(&self) -> String {
        match &self.root {
            Statement::If { true_block, .. } => true_block.id.clone(),
            _ => String::new(),
        }
    }

    fn root_false_block_id(&self) -> String {
        match &self.root {
            Statement::If { false_block, .. } => false_block.id.clone(),
            _ => String::new(),
        }
    }
}
