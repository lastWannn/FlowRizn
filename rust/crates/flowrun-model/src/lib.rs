//! The editor's document model: add/update/delete statements, function
//! management, and undo/redo. Port of `ProgramModel.scala` and `FunctionModel.scala`.
//!
//! The Scala version pushes changes into a `reactify.Channel`; here every
//! mutation returns the [`Event`] it would have emitted, so the UI layer decides
//! how to react and the model stays testable without a reactive runtime.

use std::collections::HashSet;

use flowrun_core::{Block, ExpressionType, FlowRunConfig, Function, Parameter, Program, Statement};

/// `ProgramModel.MainFunId`.
pub const MAIN_FUN_ID: &str = "fun-main";

/// Undo history is capped, like `past.take(100)` upstream.
const HISTORY_LIMIT: usize = 100;

/// What changed, mirroring `FlowRun.Event` members the model emits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    ProgramReplaced,
    FunctionUpdated,
    FunctionSelected,
    ConfigChanged,
    StmtAdded,
    StmtUpdated(String),
    StmtDeleted,
    Deselected,
}

/// Generates statement ids in the `.flowrun` style: `id_<32 hex>`.
///
/// Upstream draws a UUID; the port keeps a counter so runs are reproducible in
/// tests, seeding it from the caller. Ids only have to be unique inside one
/// document, and [`IdGen::unique`] enforces that against the live AST.
#[derive(Debug, Clone)]
pub struct IdGen {
    next: u64,
}

impl Default for IdGen {
    fn default() -> Self {
        IdGen { next: 1 }
    }
}

impl IdGen {
    pub fn new(seed: u64) -> Self {
        IdGen { next: seed.max(1) }
    }

    /// Next id in the `.flowrun` shape.
    pub fn fresh(&mut self) -> String {
        let n = self.next;
        self.next += 1;
        // 32 hex chars, like a dash-stripped UUID.
        format!("id_{n:016x}{:016x}", n.wrapping_mul(0x9E37_79B9_7F4A_7C15))
    }

    /// Next id that no statement in `program` already uses.
    pub fn unique(&mut self, program: &Program) -> String {
        let taken: HashSet<String> = collect_ids(program);
        loop {
            let id = self.fresh();
            if !taken.contains(&id) {
                return id;
            }
        }
    }
}

/// Every statement/block/function id used in a program.
pub fn collect_ids(program: &Program) -> HashSet<String> {
    let mut out = HashSet::new();
    for function in program.all_functions() {
        out.insert(function.raw_id.clone());
        for stmt in &function.statements {
            let _ = stmt.visit_ids(&mut |id| {
                out.insert(id.to_string());
                Ok(())
            });
        }
    }
    out
}

/// A copy of a statement with fresh ids throughout, like `Statement.duplicated`.
pub fn duplicate_statement(stmt: &Statement, ids: &mut IdGen) -> Statement {
    match stmt {
        Statement::Begin { .. } => Statement::Begin { id: ids.fresh() },
        Statement::Return { maybe_value, .. } => Statement::Return {
            id: ids.fresh(),
            maybe_value: maybe_value.clone(),
        },
        Statement::Declare {
            name,
            tpe,
            struct_name,
            init_value,
            length_value,
            length_value1,
            length_value2,
            ..
        } => Statement::Declare {
            id: ids.fresh(),
            name: name.clone(),
            tpe: *tpe,
            struct_name: struct_name.clone(),
            init_value: init_value.clone(),
            length_value: *length_value,
            length_value1: length_value1.clone(),
            length_value2: length_value2.clone(),
        },
        Statement::Assign { name, value, .. } => Statement::Assign {
            id: ids.fresh(),
            name: name.clone(),
            value: value.clone(),
        },
        Statement::Call { value, .. } => Statement::Call {
            id: ids.fresh(),
            value: value.clone(),
        },
        Statement::Input { name, prompt, .. } => Statement::Input {
            id: ids.fresh(),
            name: name.clone(),
            prompt: prompt.clone(),
        },
        Statement::Output { value, newline, .. } => Statement::Output {
            id: ids.fresh(),
            value: value.clone(),
            newline: *newline,
        },
        Statement::Comment { text, .. } => Statement::Comment {
            id: ids.fresh(),
            text: text.clone(),
        },
        Statement::Block { statements, .. } => Statement::Block {
            id: ids.fresh(),
            statements: statements
                .iter()
                .map(|s| duplicate_statement(s, ids))
                .collect(),
        },
        Statement::If {
            condition,
            true_block,
            false_block,
            ..
        } => Statement::If {
            id: ids.fresh(),
            condition: condition.clone(),
            true_block: duplicate_block(true_block, ids),
            false_block: duplicate_block(false_block, ids),
        },
        Statement::While {
            condition, body, ..
        } => Statement::While {
            id: ids.fresh(),
            condition: condition.clone(),
            body: duplicate_block(body, ids),
        },
        Statement::DoWhile {
            condition, body, ..
        } => Statement::DoWhile {
            id: ids.fresh(),
            condition: condition.clone(),
            body: duplicate_block(body, ids),
        },
        Statement::ForLoop {
            var_name,
            start,
            incr,
            end,
            body,
            ..
        } => Statement::ForLoop {
            id: ids.fresh(),
            var_name: var_name.clone(),
            start: start.clone(),
            incr: incr.clone(),
            end: end.clone(),
            body: duplicate_block(body, ids),
        },
    }
}

fn duplicate_block(block: &Block, ids: &mut IdGen) -> Block {
    Block {
        id: ids.fresh(),
        statements: block
            .statements
            .iter()
            .map(|s| duplicate_statement(s, ids))
            .collect(),
    }
}

/* ---------------------------------------------------------------- FunctionModel */

/// Per-function editing operations over a statement tree.
pub struct FunctionModel {
    pub ast: Function,
}

impl FunctionModel {
    pub fn new(ast: Function) -> Self {
        FunctionModel { ast }
    }

    /// Insert `stmt` into `block_id` right after `after_id`.
    ///
    /// A block id that does not exist anywhere leaves the function unchanged —
    /// upstream's `indexWhere` returns -1 and `patch(0, …)` silently prepends,
    /// which loses the insertion into the wrong place.
    pub fn add_stmt(&self, stmt: Statement, block_id: &str, after_id: &str) -> FunctionModel {
        let statements = insert(
            &self.ast.statements,
            &self.ast.id(),
            stmt,
            block_id,
            after_id,
        );
        FunctionModel {
            ast: Function {
                statements,
                ..self.ast.clone()
            },
        }
    }

    /// Replace a statement by id, requiring the same variant.
    pub fn update_stmt(&self, stmt: Statement) -> Result<FunctionModel, String> {
        let statements = update(&self.ast.statements, stmt.id(), &stmt)?;
        Ok(FunctionModel {
            ast: Function {
                statements,
                ..self.ast.clone()
            },
        })
    }

    pub fn delete(&self, id: &str) -> FunctionModel {
        FunctionModel {
            ast: Function {
                statements: delete(&self.ast.statements, id),
                ..self.ast.clone()
            },
        }
    }

    pub fn find(&self, id: &str) -> Option<&Statement> {
        find_in(&self.ast.statements, id)
    }
}

fn insert(
    statements: &[Statement],
    current_block_id: &str,
    new_statement: Statement,
    block_id: &str,
    after_id: &str,
) -> Vec<Statement> {
    if current_block_id == block_id {
        let after_idx = statements.iter().position(|s| s.id() == after_id);
        let mut out: Vec<Statement> = statements.to_vec();
        match after_idx {
            Some(idx) => out.insert(idx + 1, new_statement),
            // No anchor: keep the statement at the front rather than dropping it.
            None => out.insert(0, new_statement),
        }
        return out;
    }
    statements
        .iter()
        .map(|stmt| match stmt {
            Statement::If {
                id,
                condition,
                true_block,
                false_block,
            } => Statement::If {
                id: id.clone(),
                condition: condition.clone(),
                true_block: Block {
                    id: true_block.id.clone(),
                    statements: insert(
                        &true_block.statements,
                        &true_block.id,
                        new_statement.clone(),
                        block_id,
                        after_id,
                    ),
                },
                false_block: Block {
                    id: false_block.id.clone(),
                    statements: insert(
                        &false_block.statements,
                        &false_block.id,
                        new_statement.clone(),
                        block_id,
                        after_id,
                    ),
                },
            },
            Statement::While {
                id,
                condition,
                body,
            } => Statement::While {
                id: id.clone(),
                condition: condition.clone(),
                body: Block {
                    id: body.id.clone(),
                    statements: insert(
                        &body.statements,
                        &body.id,
                        new_statement.clone(),
                        block_id,
                        after_id,
                    ),
                },
            },
            Statement::DoWhile {
                id,
                condition,
                body,
            } => Statement::DoWhile {
                id: id.clone(),
                condition: condition.clone(),
                body: Block {
                    id: body.id.clone(),
                    statements: insert(
                        &body.statements,
                        &body.id,
                        new_statement.clone(),
                        block_id,
                        after_id,
                    ),
                },
            },
            Statement::ForLoop {
                id,
                var_name,
                start,
                incr,
                end,
                body,
            } => Statement::ForLoop {
                id: id.clone(),
                var_name: var_name.clone(),
                start: start.clone(),
                incr: incr.clone(),
                end: end.clone(),
                body: Block {
                    id: body.id.clone(),
                    statements: insert(
                        &body.statements,
                        &body.id,
                        new_statement.clone(),
                        block_id,
                        after_id,
                    ),
                },
            },
            other => other.clone(),
        })
        .collect()
}

fn update(
    statements: &[Statement],
    statement_id: &str,
    new_statement: &Statement,
) -> Result<Vec<Statement>, String> {
    if let Some(idx) = statements.iter().position(|s| s.id() == statement_id) {
        let existing = &statements[idx];
        if existing.type_name() != new_statement.type_name() {
            return Err(format!(
                "Statement type mismatch. Existing: {} New: {}",
                existing.type_name(),
                new_statement.type_name()
            ));
        }
        let mut out = statements.to_vec();
        out[idx] = new_statement.clone();
        return Ok(out);
    }
    statements
        .iter()
        .map(|stmt| match stmt {
            Statement::If {
                id,
                condition,
                true_block,
                false_block,
            } => Ok(Statement::If {
                id: id.clone(),
                condition: condition.clone(),
                true_block: Block {
                    id: true_block.id.clone(),
                    statements: update(&true_block.statements, statement_id, new_statement)?,
                },
                false_block: Block {
                    id: false_block.id.clone(),
                    statements: update(&false_block.statements, statement_id, new_statement)?,
                },
            }),
            Statement::While {
                id,
                condition,
                body,
            } => Ok(Statement::While {
                id: id.clone(),
                condition: condition.clone(),
                body: Block {
                    id: body.id.clone(),
                    statements: update(&body.statements, statement_id, new_statement)?,
                },
            }),
            Statement::DoWhile {
                id,
                condition,
                body,
            } => Ok(Statement::DoWhile {
                id: id.clone(),
                condition: condition.clone(),
                body: Block {
                    id: body.id.clone(),
                    statements: update(&body.statements, statement_id, new_statement)?,
                },
            }),
            Statement::ForLoop {
                id,
                var_name,
                start,
                incr,
                end,
                body,
            } => Ok(Statement::ForLoop {
                id: id.clone(),
                var_name: var_name.clone(),
                start: start.clone(),
                incr: incr.clone(),
                end: end.clone(),
                body: Block {
                    id: body.id.clone(),
                    statements: update(&body.statements, statement_id, new_statement)?,
                },
            }),
            other => Ok(other.clone()),
        })
        .collect()
}

fn delete(statements: &[Statement], statement_id: &str) -> Vec<Statement> {
    let mut out = Vec::new();
    for stmt in statements {
        match stmt {
            // A bare Block contributes its children, not itself.
            Statement::Block {
                statements: block_stats,
                ..
            } => {
                out.extend(delete(block_stats, statement_id));
            }
            Statement::If {
                id,
                condition,
                true_block,
                false_block,
            } => {
                if id != statement_id {
                    out.push(Statement::If {
                        id: id.clone(),
                        condition: condition.clone(),
                        true_block: Block {
                            id: true_block.id.clone(),
                            statements: delete(&true_block.statements, statement_id),
                        },
                        false_block: Block {
                            id: false_block.id.clone(),
                            statements: delete(&false_block.statements, statement_id),
                        },
                    });
                }
            }
            Statement::While {
                id,
                condition,
                body,
            } => {
                if id != statement_id {
                    out.push(Statement::While {
                        id: id.clone(),
                        condition: condition.clone(),
                        body: Block {
                            id: body.id.clone(),
                            statements: delete(&body.statements, statement_id),
                        },
                    });
                }
            }
            Statement::DoWhile {
                id,
                condition,
                body,
            } => {
                if id != statement_id {
                    out.push(Statement::DoWhile {
                        id: id.clone(),
                        condition: condition.clone(),
                        body: Block {
                            id: body.id.clone(),
                            statements: delete(&body.statements, statement_id),
                        },
                    });
                }
            }
            Statement::ForLoop {
                id,
                var_name,
                start,
                incr,
                end,
                body,
            } => {
                if id != statement_id {
                    out.push(Statement::ForLoop {
                        id: id.clone(),
                        var_name: var_name.clone(),
                        start: start.clone(),
                        incr: incr.clone(),
                        end: end.clone(),
                        body: Block {
                            id: body.id.clone(),
                            statements: delete(&body.statements, statement_id),
                        },
                    });
                }
            }
            other => {
                if other.id() != statement_id {
                    out.push(other.clone());
                }
            }
        }
    }
    out
}

fn find_in<'a>(statements: &'a [Statement], id: &str) -> Option<&'a Statement> {
    for stmt in statements {
        if stmt.id() == id {
            return Some(stmt);
        }
        let nested = match stmt {
            Statement::Block { statements, .. } => find_in(statements, id),
            Statement::If {
                true_block,
                false_block,
                ..
            } => {
                find_in(&true_block.statements, id).or_else(|| find_in(&false_block.statements, id))
            }
            Statement::While { body, .. }
            | Statement::DoWhile { body, .. }
            | Statement::ForLoop { body, .. } => find_in(&body.statements, id),
            _ => None,
        };
        if nested.is_some() {
            return nested;
        }
    }
    None
}

/* ------------------------------------------------------------------ ProgramModel */

#[derive(Debug, Clone)]
struct Snapshot {
    program: Program,
    function_id: String,
    statement_id: Option<String>,
}

/// The whole document plus selection and undo history.
pub struct ProgramModel {
    ast: Program,
    pub current_selected_function_id: String,
    pub current_selected_statement_id: Option<String>,
    past: Vec<Snapshot>,
    future: Vec<Snapshot>,
    text_edit_pending: bool,
    text_group_recorded: bool,
    ids: IdGen,
}

impl ProgramModel {
    pub fn new(program: Program) -> Self {
        ProgramModel {
            ast: program,
            current_selected_function_id: MAIN_FUN_ID.to_string(),
            current_selected_statement_id: None,
            past: Vec::new(),
            future: Vec::new(),
            text_edit_pending: false,
            text_group_recorded: false,
            ids: IdGen::default(),
        }
    }

    pub fn with_ids(program: Program, ids: IdGen) -> Self {
        ProgramModel {
            ids,
            ..ProgramModel::new(program)
        }
    }

    pub fn ast(&self) -> &Program {
        &self.ast
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// Mark that the next commit comes from a text field, so consecutive
    /// keystrokes collapse into one undo step.
    pub fn record_text_edit(&mut self) {
        self.text_edit_pending = true;
    }

    pub fn end_edit_group(&mut self) {
        self.text_edit_pending = false;
        self.text_group_recorded = false;
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            program: self.ast.clone(),
            function_id: self.current_selected_function_id.clone(),
            statement_id: self.current_selected_statement_id.clone(),
        }
    }

    fn commit(
        &mut self,
        next: Program,
        event: Event,
        select: Option<(String, Option<String>)>,
    ) -> Event {
        let typing = self.text_edit_pending;
        self.text_edit_pending = false;
        if next != self.ast {
            if !typing || !self.text_group_recorded {
                self.past.insert(0, self.snapshot());
                self.past.truncate(HISTORY_LIMIT);
            }
            self.future.clear();
            self.text_group_recorded = typing;
            let revision = std::cmp::max(self.ast.revision, next.revision) + 1;
            self.ast = Program { revision, ..next };
            if let Some((function_id, statement_id)) = select {
                self.current_selected_function_id = function_id;
                self.current_selected_statement_id = statement_id;
            }
        }
        event
    }

    pub fn replace_program(&mut self, program: Program) -> Event {
        self.end_edit_group();
        self.commit(
            program,
            Event::ProgramReplaced,
            Some((MAIN_FUN_ID.to_string(), None)),
        )
    }

    pub fn undo(&mut self) -> Option<Event> {
        if self.past.is_empty() {
            return None;
        }
        let previous = self.past.remove(0);
        self.future.insert(0, self.snapshot());
        Some(self.restore(previous))
    }

    pub fn redo(&mut self) -> Option<Event> {
        if self.future.is_empty() {
            return None;
        }
        let next = self.future.remove(0);
        self.past.insert(0, self.snapshot());
        self.past.truncate(HISTORY_LIMIT);
        Some(self.restore(next))
    }

    fn restore(&mut self, saved: Snapshot) -> Event {
        self.end_edit_group();
        let revision = self.ast.revision + 1;
        self.ast = Program {
            revision,
            ..saved.program
        };
        self.current_selected_function_id = saved.function_id;
        if !self
            .ast
            .all_functions()
            .iter()
            .any(|f| f.id() == self.current_selected_function_id)
        {
            self.current_selected_function_id = MAIN_FUN_ID.to_string();
        }
        self.current_selected_statement_id = saved.statement_id.filter(|id| {
            FunctionModel::new(self.current_function())
                .find(id)
                .is_some()
        });
        Event::ProgramReplaced
    }

    pub fn set_name(&mut self, name: &str) -> Event {
        let next = Program {
            name: name.to_string(),
            ..self.ast.clone()
        };
        self.commit(next, Event::FunctionUpdated, None)
    }

    pub fn set_config(&mut self, config: FlowRunConfig) -> Event {
        let next = Program {
            config,
            ..self.ast.clone()
        };
        self.commit(next, Event::ConfigChanged, None)
    }

    /// The function the editor is showing. Falls back to `main` when the
    /// selection is stale, where upstream would panic on `.get`.
    pub fn current_function(&self) -> Function {
        if self.current_selected_function_id == MAIN_FUN_ID {
            return self.ast.main.clone();
        }
        self.ast
            .functions
            .iter()
            .find(|f| f.id() == self.current_selected_function_id)
            .cloned()
            .unwrap_or_else(|| self.ast.main.clone())
    }

    pub fn add_function(&mut self, function: Function) -> Event {
        let mut functions = self.ast.functions.clone();
        functions.push(function.clone());
        let next = Program {
            functions,
            ..self.ast.clone()
        };
        self.commit(next, Event::FunctionUpdated, Some((function.id(), None)))
    }

    /// Copy a user function, including its body, with fresh ids everywhere.
    pub fn duplicate_function(&mut self, id: &str) -> Result<Event, String> {
        let source = self
            .ast
            .functions
            .iter()
            .find(|f| f.id() == id)
            .cloned()
            .ok_or_else(|| format!("Cannot duplicate function {id}"))?;
        let names: HashSet<String> = self
            .ast
            .all_functions()
            .iter()
            .map(|f| f.name.clone())
            .collect();
        let base = format!("{}Copy", source.name);
        let mut n = 1;
        let name = loop {
            let candidate = if n == 1 {
                base.clone()
            } else {
                format!("{base}{n}")
            };
            if !names.contains(&candidate) {
                break candidate;
            }
            n += 1;
        };
        let parameters: Vec<Parameter> = source
            .parameters
            .iter()
            .map(|p| Parameter {
                id: self.ids.fresh(),
                name: p.name.clone(),
                tpe: p.tpe,
                struct_name: p.struct_name.clone(),
            })
            .collect();
        let statements: Vec<Statement> = source
            .statements
            .iter()
            .map(|s| duplicate_statement(s, &mut self.ids))
            .collect();
        let raw_id = self.ids.fresh();
        Ok(self.add_function(Function {
            raw_id,
            name,
            parameters,
            tpe: source.tpe,
            return_struct_name: source.return_struct_name.clone(),
            statements,
        }))
    }

    /// `fun<N+1>` where N is the highest existing suffix.
    pub fn add_empty_function(&mut self) -> Event {
        let last = self
            .ast
            .functions
            .iter()
            .filter_map(|f| f.name.strip_prefix("fun"))
            .filter_map(|n| n.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        let name = format!("fun{}", last + 1);
        let begin = self.ids.fresh();
        let ret = self.ids.fresh();
        let function = Function {
            raw_id: self.ids.fresh(),
            name,
            parameters: Vec::new(),
            tpe: ExpressionType::Void,
            return_struct_name: None,
            statements: vec![
                Statement::Begin { id: begin },
                Statement::Return {
                    id: ret,
                    maybe_value: None,
                },
            ],
        };
        self.add_function(function)
    }

    pub fn delete_function(&mut self, id: &str) -> Event {
        let functions: Vec<Function> = self
            .ast
            .functions
            .iter()
            .filter(|f| f.id() != id)
            .cloned()
            .collect();
        let next = Program {
            functions,
            ..self.ast.clone()
        };
        self.commit(
            next,
            Event::FunctionUpdated,
            Some((MAIN_FUN_ID.to_string(), None)),
        )
    }

    pub fn update_function(
        &mut self,
        id: &str,
        name: Option<&str>,
        tpe: Option<ExpressionType>,
        parameters: Option<Vec<Parameter>>,
    ) -> Event {
        let functions: Vec<Function> = self
            .ast
            .functions
            .iter()
            .map(|f| {
                if f.id() != id {
                    return f.clone();
                }
                Function {
                    name: name.map(str::to_string).unwrap_or_else(|| f.name.clone()),
                    tpe: tpe.unwrap_or(f.tpe),
                    parameters: parameters.clone().unwrap_or_else(|| f.parameters.clone()),
                    ..f.clone()
                }
            })
            .collect();
        let next = Program {
            functions,
            ..self.ast.clone()
        };
        self.commit(next, Event::FunctionUpdated, None)
    }

    /* per-function edits */

    pub fn add_stmt(&mut self, stmt: Statement, block_id: &str, after_id: &str) -> Event {
        let updated =
            FunctionModel::new(self.current_function()).add_stmt(stmt, block_id, after_id);
        self.apply_with(updated, Event::StmtAdded)
    }

    pub fn update_stmt(&mut self, stmt: Statement) -> Result<Event, String> {
        let id = stmt.id().to_string();
        let updated = FunctionModel::new(self.current_function()).update_stmt(stmt)?;
        Ok(self.apply_with(updated, Event::StmtUpdated(id)))
    }

    pub fn delete_stmt(&mut self, id: &str) -> Event {
        let updated = FunctionModel::new(self.current_function()).delete(id);
        self.apply(updated)
    }

    pub fn find_statement(&self, id: &str) -> Option<Statement> {
        FunctionModel::new(self.current_function())
            .find(id)
            .cloned()
    }

    fn apply(&mut self, model: FunctionModel) -> Event {
        let id = model.ast.statements.first().map(|s| s.id().to_string());
        let evt = match id {
            Some(id) => Event::StmtUpdated(id),
            None => Event::StmtDeleted,
        };
        self.apply_with(model, evt)
    }

    fn apply_with(&mut self, model: FunctionModel, event: Event) -> Event {
        let next = if self.current_function().is_main() {
            Program {
                main: model.ast,
                ..self.ast.clone()
            }
        } else {
            let functions: Vec<Function> = self
                .ast
                .functions
                .iter()
                .map(|f| {
                    if f.id() == self.current_selected_function_id {
                        model.ast.clone()
                    } else {
                        f.clone()
                    }
                })
                .collect();
            Program {
                functions,
                ..self.ast.clone()
            }
        };
        self.commit(next, event, None)
    }

    /// Id generator, exposed so the UI numbers new statements from one place.
    pub fn ids(&mut self) -> &mut IdGen {
        &mut self.ids
    }
}
