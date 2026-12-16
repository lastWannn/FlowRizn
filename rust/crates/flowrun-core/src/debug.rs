//! Step debugger for the browser editor, mirroring the Scala `ExecMode`
//! (`STEP_BY_STEP` and `DEBUG`) semantics.
//!
//! Pausing is implemented by replay: every step starts a fresh interpreter from
//! the top, executes the statements up to the pause boundary and stops before
//! the next one. Replay is deterministic (fixed RNG seed, memoised input
//! answers), so a step costs O(n) instead of needing coroutines in the core.
//! Upstream pauses *before* executing a statement and highlights it, and a
//! breakpoint re-arms on every loop visit; [`DebugSession`] keeps both rules.
//!
//! Ported semantics from `eval/Interpreter.scala` (`waitForContinue`,
//! `pauseBeforeNext`, `ExecMode`) and `eval/BreakpointTests.scala`.

use std::collections::BTreeSet;

use crate::ast::Program;
use crate::errors::FlowRunError;
use crate::evaluator::CollectingHost;
use crate::interpreter::{Interpreter, RunOutcome};
use crate::value::Value;

/// What a step/continue call produced.
#[derive(Debug, Clone, PartialEq)]
pub enum DebugStatus {
    /// Stopped before the statement with this id.
    Paused { node_id: String },
    /// The next statement is an `Input` that needs a value.
    NeedsInput {
        node_id: String,
        name: String,
        prompt: Option<String>,
    },
    /// The program ran to completion.
    Finished,
}

/// One debug session: program, breakpoints, and how far execution has advanced.
pub struct DebugSession {
    program: Program,
    seed: u64,
    /// Sequential answers for `Input` / `readInput()` prompts in execution order.
    answers: Vec<(String, Value)>,
    breakpoints: BTreeSet<String>,
    /// Statement boundaries already executed.
    executed: u64,
    output: String,
    current: Option<String>,
    variables: Vec<(String, String)>,
    finished: bool,
}

impl DebugSession {
    pub fn new(program: Program) -> Self {
        Self::with_seed(program, 0)
    }

    pub fn with_seed(program: Program, seed: u64) -> Self {
        Self {
            program,
            seed,
            answers: Vec::new(),
            breakpoints: BTreeSet::new(),
            executed: 0,
            output: String::new(),
            current: None,
            variables: Vec::new(),
            finished: false,
        }
    }

    pub fn breakpoints(&self) -> &BTreeSet<String> {
        &self.breakpoints
    }

    /// Toggle a breakpoint; returns the new state.
    pub fn toggle_breakpoint(&mut self, node_id: &str) -> bool {
        if self.breakpoints.insert(node_id.to_string()) {
            true
        } else {
            self.breakpoints.remove(node_id);
            false
        }
    }

    pub fn clear_breakpoints(&mut self) {
        self.breakpoints.clear();
    }

    /// Everything printed so far.
    pub fn output(&self) -> &str {
        &self.output
    }

    /// Statement the session is paused before, if any.
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Variables visible at the current pause point (`DebugArea.scala`).
    pub fn variables(&self) -> &[(String, String)] {
        &self.variables
    }

    pub fn finished(&self) -> bool {
        self.finished
    }

    /// Number of statement boundaries executed so far.
    pub fn executed(&self) -> u64 {
        self.executed
    }

    /// Record the value for a pending `Input` statement.
    pub fn answer(&mut self, node_id: &str, value: Value) {
        self.answers.push((node_id.to_string(), value));
    }

    /// Execute exactly one statement, then pause before the next one.
    pub fn step(&mut self) -> Result<DebugStatus, FlowRunError> {
        if self.finished {
            return Ok(DebugStatus::Finished);
        }
        // Pause before boundary (executed + 2): boundary `executed + 1` runs,
        // and the statement after it becomes the new pause point.
        self.run_to(Some(self.executed + 2), false)
    }

    /// Run until the next breakpoint (or the end), re-arming after each pause.
    ///
    /// Breakpoints at or below `executed + 1` are skipped: continuing from a
    /// breakpoint executes that statement and runs on, while a replay from the
    /// top never re-pauses on territory already covered.
    pub fn continue_run(&mut self) -> Result<DebugStatus, FlowRunError> {
        if self.finished {
            return Ok(DebugStatus::Finished);
        }
        self.run_to(None, true)
    }

    fn run_to(
        &mut self,
        pause_at: Option<u64>,
        breakpoints: bool,
    ) -> Result<DebugStatus, FlowRunError> {
        let mut interpreter = Interpreter::with_seed(self.seed);
        for (id, value) in &self.answers {
            interpreter.preset_input(id.clone(), value.clone());
        }
        interpreter.set_pause(pause_at);
        interpreter.set_breakpoints(self.breakpoints.clone(), breakpoints, self.executed + 1);

        let mut host = CollectingHost::default();
        let outcome = interpreter.run(&self.program, &mut host);
        let boundaries = interpreter.boundaries();
        self.output = host.text();

        match outcome {
            Ok(RunOutcome::Paused { node_id }) => {
                self.executed = boundaries.saturating_sub(1);
                self.current = Some(node_id.clone());
                self.variables = interpreter
                    .symbols()
                    .visible_variables()
                    .into_iter()
                    .map(|s| {
                        (
                            s.name,
                            s.value.map(|v| v.value_string()).unwrap_or_default(),
                        )
                    })
                    .collect();
                Ok(DebugStatus::Paused { node_id })
            }
            Ok(RunOutcome::NeedsInput {
                node_id,
                name,
                prompt,
            }) => {
                self.executed = boundaries.saturating_sub(1);
                self.current = Some(node_id.clone());
                self.variables = interpreter
                    .symbols()
                    .visible_variables()
                    .into_iter()
                    .map(|s| {
                        (
                            s.name,
                            s.value.map(|v| v.value_string()).unwrap_or_default(),
                        )
                    })
                    .collect();
                Ok(DebugStatus::NeedsInput {
                    node_id,
                    name,
                    prompt,
                })
            }
            Ok(RunOutcome::Finished) => {
                self.executed = boundaries;
                self.current = None;
                self.variables.clear();
                self.finished = true;
                Ok(DebugStatus::Finished)
            }
            Err(e) => Err(e),
        }
    }
}
