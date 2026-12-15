//! Compact-choice detection: recognising a chain of `if`s that share one lane.
//!
//! Port of the `ChoiceLane`/`ChoiceFork` half of `formatgen/FlowchartLayout.scala`.
//! These decisions are still ordinary `If` statements in the AST; the layout only
//! stacks them horizontally instead of nesting a ladder downwards.

use crate::geometry::{label, node_width, Layout, PX_IN_INCH, X_INCREMENT};
use flowrun_core::{Block, Statement};

#[derive(Debug, Clone)]
pub struct ChoiceLane {
    /// Every decision in the chain, top to bottom.
    pub conditions: Vec<Statement>,
    /// `true` when the chain continues down the true branch.
    pub on_true: bool,
    /// Bodies entered by each decision's *outcome* branch, plus the tail that
    /// continues the chain.
    pub blocks: Vec<Block>,
    /// Horizontal offsets (in cells) of each condition from the lane's root.
    pub xs: Vec<i32>,
    pub left: i32,
    pub right: i32,
    pub left_extent: f64,
    pub right_extent: f64,
}

impl ChoiceLane {
    /// The block the next condition lives in.
    pub fn continuing(&self, s: &Statement) -> Block {
        match s {
            Statement::If {
                true_block,
                false_block,
                ..
            } => {
                if self.on_true {
                    true_block.clone()
                } else {
                    false_block.clone()
                }
            }
            other => Block {
                id: other.id().to_string(),
                statements: Vec::new(),
            },
        }
    }

    /// The block this decision escapes to when its condition is false (true-lane)
    /// or true (false-lane).
    pub fn outcome(&self, s: &Statement) -> Block {
        match s {
            Statement::If {
                true_block,
                false_block,
                ..
            } => {
                if self.on_true {
                    false_block.clone()
                } else {
                    true_block.clone()
                }
            }
            other => Block {
                id: other.id().to_string(),
                statements: Vec::new(),
            },
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChoiceFork {
    pub root: Statement,
    pub true_lane: ChoiceLane,
    pub false_lane: ChoiceLane,
    pub true_x: i32,
    pub false_x: i32,
    pub left: i32,
    pub right: i32,
}

/// Layout queries over one function, shared by the width reservation and the
/// compact-choice detector.
pub struct Choice<'a> {
    pub layout: Layout<'a>,
    /// Sorted ids of every decision inside an alternating chain; computed once
    /// per function because the test walks the whole statement tree.
    alternating: Vec<String>,
}

impl<'a> Choice<'a> {
    pub fn new(layout: Layout<'a>) -> Self {
        let mut alternating = Vec::new();
        for stmt in &layout.function.statements {
            visit_alternating(stmt, &mut alternating);
        }
        alternating.sort();
        alternating.dedup();
        Choice {
            layout,
            alternating,
        }
    }

    fn radius(&self, stmt: &Statement, condition: bool) -> f64 {
        node_width(&label(self.layout.function, stmt), condition) * PX_IN_INCH
            / (2.0 * f64::from(X_INCREMENT))
    }

    fn extent(&self, stmt: &Statement, left: bool) -> f64 {
        match stmt {
            Statement::If { .. }
            | Statement::While { .. }
            | Statement::DoWhile { .. }
            | Statement::ForLoop { .. } => {
                if left {
                    f64::from(self.layout.width_false(stmt, 1)) + 1.0
                } else {
                    f64::from(self.layout.width_true(stmt, 1)) + 1.0
                }
            }
            other => self.radius(other, false),
        }
    }

    fn lane_of(&self, conditions: Vec<Statement>, on_true: bool) -> ChoiceLane {
        let mut blocks: Vec<Block> = conditions
            .iter()
            .map(|c| {
                // placeholder, replaced below
                Block {
                    id: c.id().to_string(),
                    statements: Vec::new(),
                }
            })
            .collect();
        if let Some(last) = conditions.last() {
            blocks = conditions
                .iter()
                .map(|c| match c {
                    Statement::If {
                        true_block,
                        false_block,
                        ..
                    } => {
                        if on_true {
                            false_block.clone()
                        } else {
                            true_block.clone()
                        }
                    }
                    other => Block {
                        id: other.id().to_string(),
                        statements: Vec::new(),
                    },
                })
                .collect();
            let tail = match last {
                Statement::If {
                    true_block,
                    false_block,
                    ..
                } => {
                    if on_true {
                        true_block.clone()
                    } else {
                        false_block.clone()
                    }
                }
                other => Block {
                    id: other.id().to_string(),
                    statements: Vec::new(),
                },
            };
            blocks.push(tail);
        }

        let extents: Vec<(f64, f64)> = blocks
            .iter()
            .enumerate()
            .map(|(i, block)| {
                let condition_width = conditions
                    .get(i)
                    .map(|c| self.radius(c, true))
                    .unwrap_or(0.4);
                let left = block
                    .statements
                    .iter()
                    .map(|s| self.extent(s, true))
                    .fold(0.0_f64, f64::max);
                let right = block
                    .statements
                    .iter()
                    .map(|s| self.extent(s, false))
                    .fold(0.0_f64, f64::max);
                (left.max(condition_width), right.max(condition_width))
            })
            .collect();

        let mut xs: Vec<i32> = vec![0];
        for pair in extents.windows(2) {
            let (prev, next) = (pair[0], pair[1]);
            let gap = if on_true {
                prev.1 + next.0
            } else {
                prev.0 + next.1
            };
            let distance = (gap + 0.15).ceil() as i32;
            let last = *xs.last().expect("seeded with 0");
            xs.push(if on_true {
                last + distance
            } else {
                last - distance
            });
        }

        let left_extent = xs
            .iter()
            .zip(extents.iter())
            .map(|(x, e)| e.0 - f64::from(*x))
            .fold(f64::NEG_INFINITY, f64::max);
        let right_extent = xs
            .iter()
            .zip(extents.iter())
            .map(|(x, e)| f64::from(*x) + e.1)
            .fold(f64::NEG_INFINITY, f64::max);
        let left_extent = if left_extent.is_finite() {
            left_extent
        } else {
            0.0
        };
        let right_extent = if right_extent.is_finite() {
            right_extent
        } else {
            0.0
        };

        ChoiceLane {
            conditions,
            on_true,
            blocks,
            xs,
            left: left_extent.ceil() as i32,
            right: right_extent.ceil() as i32,
            left_extent,
            right_extent,
        }
    }

    pub fn lane(&self, root: &Statement) -> Option<ChoiceLane> {
        if self.is_alternating(root) {
            return None;
        }
        let (t, f) = match root {
            Statement::If {
                true_block,
                false_block,
                ..
            } => (nested_choice(true_block), nested_choice(false_block)),
            _ => (None, None),
        };
        match (t, f) {
            (Some(_), None) => self.collect(root, true).map(|c| self.lane_of(c, true)),
            (None, Some(_)) => self.collect(root, false).map(|c| self.lane_of(c, false)),
            _ => None,
        }
    }

    pub fn fork(&self, root: &Statement) -> Option<ChoiceFork> {
        let (t, f) = match root {
            Statement::If {
                true_block,
                false_block,
                ..
            } => (nested_choice(true_block), nested_choice(false_block)),
            _ => (None, None),
        };
        match (t, f) {
            (Some(yes), Some(no)) => {
                let true_lane = match self.lane(&yes) {
                    Some(l) if l.on_true => l,
                    _ => self.lane_of(vec![yes], true),
                };
                let false_lane = match self.lane(&no) {
                    Some(l) if !l.on_true => l,
                    _ => self.lane_of(vec![no], false),
                };
                let radius = node_width(&label(self.layout.function, root), true) * PX_IN_INCH
                    / (2.0 * f64::from(X_INCREMENT));
                let true_x = (radius + true_lane.left_extent + 0.15).ceil() as i32;
                let false_x = -((radius + false_lane.right_extent + 0.15).ceil() as i32);
                Some(ChoiceFork {
                    left: (false_lane.left_extent - f64::from(false_x)).ceil() as i32,
                    right: (true_lane.right_extent + f64::from(true_x)).ceil() as i32,
                    root: root.clone(),
                    true_x,
                    false_x,
                    true_lane,
                    false_lane,
                })
            }
            _ => None,
        }
    }

    pub fn supports(&self, root: &Statement) -> bool {
        self.fork(root).is_some() || self.lane(root).is_some()
    }

    fn collect(&self, s: &Statement, on_true: bool) -> Option<Vec<Statement>> {
        let (next, opposite) = match s {
            Statement::If {
                true_block,
                false_block,
                ..
            } => {
                if on_true {
                    (nested_choice(true_block), nested_choice(false_block))
                } else {
                    (nested_choice(false_block), nested_choice(true_block))
                }
            }
            _ => (None, None),
        };
        if opposite.is_some() {
            return None;
        }
        match next {
            Some(child) => {
                let mut rest = self.collect(&child, on_true)?;
                let mut all = vec![s.clone()];
                all.append(&mut rest);
                Some(all)
            }
            None => Some(vec![s.clone()]),
        }
    }

    fn is_alternating(&self, root: &Statement) -> bool {
        self.alternating
            .binary_search(&root.id().to_string())
            .is_ok()
    }
}

fn nested_choice(block: &Block) -> Option<Statement> {
    match block.statements.as_slice() {
        [Statement::If { .. }] => Some(block.statements[0].clone()),
        _ => None,
    }
}

fn visit_block(block: &Block, out: &mut Vec<String>) {
    for stmt in &block.statements {
        visit_alternating(stmt, out);
    }
}

fn path(s: &Statement) -> Vec<(Statement, bool)> {
    let mut out = Vec::new();
    let mut current = Some(s.clone());
    while let Some(c) = current {
        let (t, f) = match &c {
            Statement::If {
                true_block,
                false_block,
                ..
            } => (nested_choice(true_block), nested_choice(false_block)),
            _ => (None, None),
        };
        match (t, f) {
            (Some(child), None) => {
                out.push((c.clone(), true));
                current = Some(child);
            }
            (None, Some(child)) => {
                out.push((c.clone(), false));
                current = Some(child);
            }
            _ => current = None,
        }
    }
    out
}

fn visit_alternating(stmt: &Statement, out: &mut Vec<String>) {
    match stmt {
        Statement::If {
            true_block,
            false_block,
            ..
        } => {
            let steps = path(stmt);
            let directions: Vec<bool> = steps.iter().map(|(_, d)| *d).collect();
            let distinct: Vec<bool> = {
                let mut d = directions.clone();
                d.sort_unstable();
                d.dedup();
                d
            };
            if distinct.len() > 1 {
                for (s, _) in &steps {
                    out.push(s.id().to_string());
                }
                if let Some((last, on_true)) = steps.last() {
                    let next = match last {
                        Statement::If {
                            true_block,
                            false_block,
                            ..
                        } => {
                            if *on_true {
                                nested_choice(true_block)
                            } else {
                                nested_choice(false_block)
                            }
                        }
                        _ => None,
                    };
                    if let Some(n) = next {
                        out.push(n.id().to_string());
                    }
                }
            }
            visit_block(true_block, out);
            visit_block(false_block, out);
        }
        Statement::Block { statements, .. } => {
            for s in statements {
                visit_alternating(s, out);
            }
        }
        Statement::While { body, .. }
        | Statement::DoWhile { body, .. }
        | Statement::ForLoop { body, .. } => {
            for s in &body.statements {
                visit_alternating(s, out);
            }
        }
        _ => {}
    }
}
