//! Statement interpreter, ported from `eval/Interpreter.scala`.
//!
//! The Scala version was asynchronous (`Future[RunVal]`) because the editor
//! needed to pause for input and for the step debugger. Here the pauses are
//! explicit: [`Interpreter::run`] executes until it finishes or needs input,
//! and [`RunOutcome::NeedsInput`] tells the caller which variable to feed back
//! through [`Interpreter::resume_with_input`].
//!
//! Execution is otherwise synchronous, so a whole program runs on one thread
//! and a Rust test can compare output against the Scala editor directly.

use crate::ast::{Block, ExpressionType, Function, Program, Statement};
use crate::errors::FlowRunError;
use crate::evaluator::{
    eval_expression_with_context, CollectingHost, EvalContext, EvalControl, Host, Rng,
};
use crate::expression::parse_expression;
use crate::symbol_table::SymbolTable;
use crate::value::{eval_error, StructValue, Value};

type EvalErr = EvalControl<RunOutcome>;

struct InterpreterContext<'a, H: Host> {
    interp: &'a mut Interpreter,
    host: &'a mut H,
}

impl<H: Host> EvalContext for InterpreterContext<'_, H> {
    type Stop = RunOutcome;

    fn symbols(&self) -> &SymbolTable {
        &self.interp.symbols
    }

    fn rng_mut(&mut self) -> &mut Rng {
        &mut self.interp.rng
    }

    fn call_user_function(
        &mut self,
        node_id: &str,
        name: &str,
        args: Vec<Value>,
    ) -> Result<Value, EvalControl<RunOutcome>> {
        self.interp
            .call_user_function(node_id, name, args, self.host)
    }

    fn read_input(
        &mut self,
        node_id: &str,
        prompt: Option<&str>,
    ) -> Result<Value, EvalControl<RunOutcome>> {
        let name = self
            .interp
            .current_input_target
            .clone()
            .unwrap_or_else(|| "value".to_string());
        self.interp
            .take_or_pause_input(node_id, &name, prompt.map(str::to_string))
    }

    fn clear_output(&mut self) -> Result<(), EvalControl<RunOutcome>> {
        if self.interp.suppress_output_until_cursor.is_none() {
            self.host.clear_output();
        }
        Ok(())
    }
}

/// What the interpreter produced this call.
#[derive(Debug, Clone, PartialEq)]
pub enum RunOutcome {
    /// The program ran to completion.
    Finished,
    /// Execution stopped before the statement with this id: a step-debugger
    /// boundary (`pause_before`) or a breakpoint was hit.
    Paused { node_id: String },
    /// Execution stopped because `readInput()` needs a value for `name`.
    NeedsInput {
        node_id: String,
        name: String,
        prompt: Option<String>,
    },
}

/// Progress notifications, for the editor's highlight and debug panels.
#[derive(Debug, Clone, PartialEq)]
pub enum StepEvent {
    FunctionStarted(String),
    FunctionFinished(String),
    BeforeStatement(String),
    AfterStatement(String),
    Output(String),
    Cleared,
}

/// Hard stop so a runaway `while` cannot hang the browser.
const MAX_STEPS: u64 = 5_000_000;

/// The statement tree walker.
pub struct Interpreter {
    symbols: SymbolTable,
    rng: Rng,
    /// Statement to resume at after `readInput()`.
    pending_input: Option<(String, String, Option<String>)>,
    /// Sequential answers already given for `Input` / `readInput()` prompts in
    /// execution order. Using a queue instead of a map by statement id allows
    /// an `Input` inside a loop (`for i = 0 to n-1 { Input a[i] }`) to receive
    /// a fresh value on every iteration.
    input_queue: Vec<(String, Value)>,
    /// Index of the next answer in `input_queue` to consume during replay.
    input_cursor: usize,
    /// While replaying `main` to rebuild state after an input answer, discard
    /// output that was already emitted before reaching this input cursor.
    suppress_output_until_cursor: Option<usize>,
    /// Variable target name of the enclosing `Declare`/`Assign`/`ForLoop`
    /// statement so `readInput()` inside an expression reports the right name.
    current_input_target: Option<String>,
    steps: u64,
    /// Program currently being executed, for user function calls from expressions.
    current_program: Option<Program>,
    pub events: Vec<StepEvent>,
    /// `main`'s return statement value, when it returns something.
    pub return_value: Option<Value>,
    /// Number of statement boundaries reached so far.
    boundaries: u64,
    /// Stop before entering this boundary (step debugger).
    pause_before: Option<u64>,
    /// Breakpoint statement ids; only consulted when `pause_on_breakpoints`.
    breakpoints: std::collections::BTreeSet<String>,
    pause_on_breakpoints: bool,
    /// Boundaries at or below this do not re-pause (continue from a breakpoint).
    ignore_breakpoints_until: u64,
}

impl Interpreter {
    pub fn new() -> Self {
        Self {
            symbols: SymbolTable::new(),
            rng: Rng::default(),
            pending_input: None,
            input_queue: Vec::new(),
            input_cursor: 0,
            suppress_output_until_cursor: None,
            current_input_target: None,
            steps: 0,
            current_program: None,
            events: Vec::new(),
            return_value: None,
            boundaries: 0,
            pause_before: None,
            breakpoints: std::collections::BTreeSet::new(),
            pause_on_breakpoints: false,
            ignore_breakpoints_until: 0,
        }
    }

    /// Replace the RNG seed, so recorded runs reproduce `randomInt` output.
    pub fn with_seed(seed: u64) -> Self {
        let mut interpreter = Self::new();
        interpreter.rng = Rng::new(seed);
        interpreter
    }

    /// Number of statement boundaries reached so far.
    pub fn boundaries(&self) -> u64 {
        self.boundaries
    }

    /// Stop before entering this statement boundary (step debugger).
    pub fn set_pause(&mut self, boundary: Option<u64>) {
        self.pause_before = boundary;
    }

    /// Enable breakpoint pausing; boundaries at or below `ignore_until` are
    /// skipped so continuing from a breakpoint does not re-pause there.
    pub fn set_breakpoints(
        &mut self,
        ids: std::collections::BTreeSet<String>,
        enabled: bool,
        ignore_until: u64,
    ) {
        self.breakpoints = ids;
        self.pause_on_breakpoints = enabled;
        self.ignore_breakpoints_until = ignore_until;
    }

    /// Pre-seed an answer for the next `Input` / `readInput()` hit (debug replay).
    pub fn preset_input(&mut self, node_id: String, value: Value) {
        self.input_queue.push((node_id, value));
    }

    pub fn symbols(&self) -> &SymbolTable {
        &self.symbols
    }

    /// Run `program` to completion, collecting output into `host`.
    ///
    /// Returns [`RunOutcome::NeedsInput`] when the program calls `readInput()`;
    /// call [`Self::resume_with_input`] with the answer to continue.
    pub fn run<H: Host>(
        &mut self,
        program: &Program,
        host: &mut H,
    ) -> Result<RunOutcome, FlowRunError> {
        self.steps = 0;
        self.boundaries = 0;
        self.input_cursor = 0;
        self.current_input_target = None;
        self.current_program = Some(program.clone());
        self.register_functions(program)?;
        // `main` has no parameters: an empty scope argument list.
        match self.exec_function(program, &program.main, Vec::new(), host) {
            Err(FlowRunError::Paused(node_id)) => Ok(RunOutcome::Paused { node_id }),
            other => other,
        }
    }

    /// Feed the value for the pending `readInput()` and keep going.
    ///
    /// The prescan in [`Self::run`] has already stopped at the `Input`
    /// statement; this appends the answer to the sequential stream and replays
    /// `main` from the top so state before the prompt is reproduced faithfully.
    pub fn resume_with_input<H: Host>(
        &mut self,
        program: &Program,
        value: Value,
        host: &mut H,
    ) -> Result<RunOutcome, FlowRunError> {
        let Some((node_id, _name, _prompt)) = self.pending_input.take() else {
            return Err(FlowRunError::Input(
                "resume_with_input called without a pending input".into(),
            ));
        };
        self.input_queue.push((node_id, value));
        self.suppress_output_until_cursor = Some(self.input_queue.len());
        self.input_cursor = 0;
        self.current_input_target = None;
        // Replay from the top, exactly like the Scala editor's memoised
        // `readInput()`: the recorded answers make the earlier statements
        // reproduce the same state, and the loop reaches the next `Input`.
        self.steps = 0;
        self.symbols = SymbolTable::new();
        self.events.clear();
        self.return_value = None;
        self.boundaries = 0;
        self.current_program = Some(program.clone());
        self.register_functions(program)?;
        match self.exec_function(program, &program.main, Vec::new(), host) {
            Err(FlowRunError::Paused(node_id)) => Ok(RunOutcome::Paused { node_id }),
            other => other,
        }
    }

    fn register_functions(&mut self, program: &Program) -> Result<(), FlowRunError> {
        for fun in program.all_functions() {
            if !self.symbols.is_declared_function(&fun.name) {
                let node = fun.id();
                self.symbols.add_function(&node, &fun.name, fun.tpe)?;
            }
        }
        Ok(())
    }

    fn tick(&mut self) -> Result<(), FlowRunError> {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            return Err(FlowRunError::Type(format!(
                "Program exceeded {MAX_STEPS} steps (infinite loop?)"
            )));
        }
        Ok(())
    }

    /// `interpretFunction`: enter a scope, bind parameters, run the body.
    fn exec_function<H: Host>(
        &mut self,
        program: &Program,
        fun: &Function,
        arguments: Vec<(String, ExpressionType, Option<String>, Value)>,
        host: &mut H,
    ) -> Result<RunOutcome, FlowRunError> {
        let fun_id = fun.id();
        self.symbols.enter_scope(&fun_id, &fun.name);
        self.events.push(StepEvent::FunctionStarted(fun_id.clone()));

        let outcome = (|| -> Result<RunOutcome, FlowRunError> {
            for (name, tpe, struct_name, value) in arguments {
                self.symbols
                    .add_struct_var(&fun_id, &name, tpe, struct_name, Some(value))?;
            }
            for statement in &fun.statements {
                if let Some(outcome) = self.exec_statement(program, statement, host)? {
                    return Ok(outcome);
                }
                if self.return_value.is_some() {
                    return Ok(RunOutcome::Finished);
                }
            }
            Ok(RunOutcome::Finished)
        })();

        // A paused function keeps its scope so DebugArea can inspect live
        // local variables (both when waiting for input and at a debug pause).
        if !matches!(
            outcome,
            Ok(RunOutcome::NeedsInput { .. }) | Err(FlowRunError::Paused(_))
        ) {
            self.symbols.exit_scope();
            self.events.push(StepEvent::FunctionFinished(fun_id));
        }
        outcome
    }

    /// Stop at this boundary when the debugger asks for it.
    fn check_pause(&self, node_id: &str) -> Result<(), FlowRunError> {
        if self.pause_before == Some(self.boundaries) {
            return Err(FlowRunError::Paused(node_id.to_string()));
        }
        if self.pause_on_breakpoints
            && self.boundaries > self.ignore_breakpoints_until
            && self.breakpoints.contains(node_id)
        {
            return Err(FlowRunError::Paused(node_id.to_string()));
        }
        Ok(())
    }

    /// Loop headers are boundaries on every iteration, the way the Scala
    /// interpreter calls `waitForContinue` inside `While`/`DoWhile`/`ForLoop`
    /// evaluation, so stepping through a loop shows the header each round.
    fn iteration_boundary(&mut self, node_id: &str) -> Result<(), FlowRunError> {
        self.tick()?;
        self.boundaries += 1;
        self.check_pause(node_id)
    }

    /// Execute one statement. `Ok(Some(outcome))` means execution must stop.
    fn exec_statement<H: Host>(
        &mut self,
        program: &Program,
        stmt: &Statement,
        host: &mut H,
    ) -> Result<Option<RunOutcome>, FlowRunError> {
        if matches!(stmt, Statement::Comment { .. }) {
            return Ok(None);
        }

        let node_id = statement_id(stmt);
        self.tick()?;
        self.events
            .push(StepEvent::BeforeStatement(node_id.clone()));
        self.boundaries += 1;
        self.check_pause(&node_id)?;
        let stop = self.exec_statement_body(program, stmt, host)?;
        if stop.is_none() {
            self.events.push(StepEvent::AfterStatement(node_id));
        }
        Ok(stop)
    }

    fn exec_statement_body<H: Host>(
        &mut self,
        program: &Program,
        stmt: &Statement,
        host: &mut H,
    ) -> Result<Option<RunOutcome>, FlowRunError> {
        match self.exec_statement_body_inner(program, stmt, host) {
            Ok(stop) => Ok(stop),
            Err(EvalErr::Stop(stop)) => Ok(Some(stop)),
            Err(EvalErr::Error(e)) => Err(e),
        }
    }

    fn exec_statement_body_inner<H: Host>(
        &mut self,
        program: &Program,
        stmt: &Statement,
        host: &mut H,
    ) -> Result<Option<RunOutcome>, EvalErr> {
        match stmt {
            Statement::Begin { .. } | Statement::Comment { .. } => Ok(None),

            Statement::Declare {
                id,
                name,
                tpe,
                struct_name,
                init_value,
                length_value,
                length_value1,
                length_value2,
            } => {
                self.declare(
                    id,
                    name,
                    *tpe,
                    struct_name.as_deref(),
                    init_value.as_deref(),
                    &length1(*length_value, length_value1),
                    length_value2,
                    host,
                )?;
                Ok(None)
            }

            Statement::Assign { id, name, value } => {
                self.assign(id, name, value, host)?;
                Ok(None)
            }

            Statement::Call { id, value } => {
                self.eval_text(id, value, host)?;
                Ok(None)
            }

            Statement::Input { id, name, prompt } => {
                let base = target_root_ident(name);
                if !self.symbols.is_declared_var(base) {
                    return Err(
                        eval_error(id, format!("Variable '{name}' is not declared.")).into(),
                    );
                }
                let answer = self.take_or_pause_input(id, name, prompt.clone())?;
                self.assign_value_to_target(id, name, answer, host)?;
                Ok(None)
            }

            Statement::Output { id, value, newline } => {
                let result = self.eval_text(id, value, host)?;
                let text = result.value_string();
                if self.suppress_output_until_cursor.is_none() {
                    host.output(&text, *newline);
                    self.events.push(StepEvent::Output(text));
                }
                Ok(None)
            }

            Statement::Block { statements, .. } => Ok(self.exec_block(program, statements, host)?),

            Statement::If {
                id,
                condition,
                true_block,
                false_block,
            } => {
                let cond = self.eval_condition(id, condition, host)?;
                let block = if cond { true_block } else { false_block };
                Ok(self.exec_block(program, &block.statements, host)?)
            }

            Statement::While {
                id,
                condition,
                body,
            } => {
                while self.eval_condition(id, condition, host)? {
                    self.iteration_boundary(id)?;
                    if let Some(stop) = self.exec_block(program, &body.statements, host)? {
                        return Ok(Some(stop));
                    }
                    if self.return_value.is_some() {
                        break;
                    }
                }
                Ok(None)
            }

            Statement::DoWhile {
                id,
                condition,
                body,
            } => {
                loop {
                    self.iteration_boundary(id)?;
                    if let Some(stop) = self.exec_block(program, &body.statements, host)? {
                        return Ok(Some(stop));
                    }
                    if self.return_value.is_some() {
                        break;
                    }
                    if !self.eval_condition(id, condition, host)? {
                        break;
                    }
                }
                Ok(None)
            }

            Statement::ForLoop {
                id,
                var_name,
                start,
                incr,
                end,
                body,
            } => self.exec_for(id, var_name, start, incr, end, body, program, host),

            Statement::Return { id, maybe_value } => {
                let value = match maybe_value {
                    None => Value::None,
                    Some(expr) => self.eval_text(id, expr, host)?,
                };
                let current_scope = self.symbols.current_scope_id().to_string();
                let fun = program
                    .all_functions()
                    .into_iter()
                    .find(|f| f.id() == current_scope)
                    .ok_or_else(|| {
                        eval_error(id, format!("Function '{current_scope}' is not declared."))
                    })?;
                if value.tpe() != fun.tpe {
                    return Err(eval_error(
                        id,
                        format!(
                            "Expected function '{}' to return '{}' but got '{}'",
                            fun.name,
                            fun.tpe.as_str(),
                            value.value_and_type_string()
                        ),
                    )
                    .into());
                }
                self.return_value = Some(value);
                Ok(Some(RunOutcome::Finished))
            }
        }
    }

    fn exec_block<H: Host>(
        &mut self,
        program: &Program,
        statements: &[Statement],
        host: &mut H,
    ) -> Result<Option<RunOutcome>, FlowRunError> {
        for statement in statements {
            if let Some(stop) = self.exec_statement(program, statement, host)? {
                return Ok(Some(stop));
            }
            if self.return_value.is_some() {
                return Ok(Some(RunOutcome::Finished));
            }
        }
        Ok(None)
    }

    #[allow(clippy::too_many_arguments)]
    fn exec_for<H: Host>(
        &mut self,
        id: &str,
        var_name: &str,
        start: &str,
        incr: &str,
        end: &str,
        body: &Block,
        program: &Program,
        host: &mut H,
    ) -> Result<Option<RunOutcome>, EvalErr> {
        let start_value = self.eval_text(id, start, host)?;
        let incr_value = self.eval_text(id, incr, host)?;
        let end_value = self.eval_text(id, end, host)?;

        let start_int = start_value
            .as_integer()
            .ok_or_else(|| eval_error(id, "Loop start must be an Integer"))?;
        let incr_int = incr_value
            .as_integer()
            .ok_or_else(|| eval_error(id, "Loop increment must be an Integer"))?;
        let end_int = end_value
            .as_integer()
            .ok_or_else(|| eval_error(id, "Loop end must be an Integer"))?;

        if self.symbols.is_declared_var(var_name) {
            self.symbols
                .set_value(id, var_name, Value::Integer(start_int))?;
        } else {
            self.symbols.add_var(
                id,
                var_name,
                ExpressionType::Integer,
                Some(Value::Integer(start_int)),
            )?;
        }

        let compare = if incr_int >= 0 { "<=" } else { ">=" };
        let condition = format!("{var_name} {compare} {end_int}");

        loop {
            if !self.eval_condition(id, &condition, host)? {
                break;
            }
            self.iteration_boundary(id)?;
            if let Some(stop) = self.exec_block(program, &body.statements, host)? {
                return Ok(Some(stop));
            }
            if self.return_value.is_some() {
                break;
            }
            let current = self.symbols.get_value(id, var_name)?;
            let Value::Integer(current_int) = current else {
                return Err(eval_error(
                    id,
                    format!("Loop variable '{var_name}' is not an Integer"),
                )
                .into());
            };
            self.symbols.set_value(
                id,
                var_name,
                Value::Integer(current_int.wrapping_add(incr_int)),
            )?;
        }
        Ok(None)
    }

    fn take_or_pause_input(
        &mut self,
        node_id: &str,
        name: &str,
        prompt: Option<String>,
    ) -> Result<Value, EvalErr> {
        if self.input_cursor < self.input_queue.len() {
            let answer = self.input_queue[self.input_cursor].1.clone();
            self.input_cursor += 1;
            if self.suppress_output_until_cursor == Some(self.input_cursor) {
                self.suppress_output_until_cursor = None;
            }
            return Ok(answer);
        }
        self.pending_input = Some((node_id.to_string(), name.to_string(), prompt.clone()));
        self.events
            .push(StepEvent::BeforeStatement(node_id.to_string()));
        Err(EvalControl::Stop(RunOutcome::NeedsInput {
            node_id: node_id.to_string(),
            name: name.to_string(),
            prompt,
        }))
    }

    fn eval_text<H: Host>(
        &mut self,
        node_id: &str,
        text: &str,
        host: &mut H,
    ) -> Result<Value, EvalErr> {
        let expr = parse_expression(node_id, text)?;
        self.eval_parsed(node_id, &expr, host)
    }

    fn eval_parsed<H: Host>(
        &mut self,
        node_id: &str,
        expr: &crate::expression::Expression,
        host: &mut H,
    ) -> Result<Value, EvalErr> {
        let mut ctx = InterpreterContext { interp: self, host };
        eval_expression_with_context(node_id, expr, &mut ctx)
    }

    fn call_user_function<H: Host>(
        &mut self,
        node_id: &str,
        name: &str,
        args: Vec<Value>,
        host: &mut H,
    ) -> Result<Value, EvalErr> {
        let program = self
            .current_program
            .clone()
            .ok_or_else(|| eval_error(node_id, "No program is loaded for a user function call"))?;
        let fun = match program.all_functions().into_iter().find(|f| f.name == name) {
            Some(f) => f.clone(),
            None => {
                if program.struct_def(name).is_some() {
                    return Ok(self.construct_struct_value(node_id, name, &args)?);
                }
                return Err(
                    eval_error(node_id, format!("Function '{name}' is not declared.")).into(),
                );
            }
        };
        if !self.symbols.is_declared_function(name) {
            return Err(eval_error(node_id, format!("Function '{name}' is not declared.")).into());
        }
        if args.len() != fun.parameters.len() {
            return Err(eval_error(
                node_id,
                format!(
                    "Wrong number of arguments in function {}, expected {} but got {}",
                    fun.name,
                    fun.parameters.len(),
                    args.len()
                ),
            )
            .into());
        }
        let mut bindings = Vec::with_capacity(args.len());
        for (idx, (param, value)) in fun.parameters.iter().zip(args.iter()).enumerate() {
            if value.tpe() != param.tpe {
                return Err(eval_error(
                    node_id,
                    format!(
                        "Expected: '{}' at index {idx}, got value '{}'",
                        param.tpe.display_name(param.struct_name.as_deref()),
                        value.value_and_type_string()
                    ),
                )
                .into());
            }
            if let Some(expected_sn) = param.struct_name.as_deref() {
                if value.struct_type_name().as_deref() != Some(expected_sn) {
                    return Err(eval_error(
                        node_id,
                        format!(
                            "Expected: '{}' at index {idx}, got value '{}'",
                            param.tpe.display_name(Some(expected_sn)),
                            value.value_and_type_string()
                        ),
                    )
                    .into());
                }
            }
            // Scalar struct parameters pass by value (copy), while struct arrays pass by reference.
            let bound_val = if param.tpe == ExpressionType::Struct {
                value.deep_clone_struct()
            } else {
                value.clone()
            };
            bindings.push((
                param.name.clone(),
                param.tpe,
                param.struct_name.clone(),
                bound_val,
            ));
        }
        self.return_value = None;
        let outcome = self.exec_function(&program, &fun, bindings, host)?;
        if matches!(
            outcome,
            RunOutcome::NeedsInput { .. } | RunOutcome::Paused { .. }
        ) {
            return Err(EvalErr::Stop(outcome));
        }
        Ok(self.return_value.take().unwrap_or(Value::None))
    }

    fn eval_condition<H: Host>(
        &mut self,
        node_id: &str,
        text: &str,
        host: &mut H,
    ) -> Result<bool, EvalErr> {
        let value = self.eval_text(node_id, text, host)?;
        Ok(value.as_bool().ok_or_else(|| {
            eval_error(
                node_id,
                format!("Not a valid condition: '{}'", value.value_string()),
            )
        })?)
    }

    #[allow(clippy::too_many_arguments)]
    fn declare<H: Host>(
        &mut self,
        id: &str,
        name: &str,
        tpe: ExpressionType,
        struct_name: Option<&str>,
        init_value: Option<&str>,
        length1_expr: &str,
        length2_expr: &str,
        host: &mut H,
    ) -> Result<(), EvalErr> {
        if tpe == ExpressionType::Struct {
            let sname = struct_name.filter(|s| !s.is_empty()).ok_or_else(|| {
                eval_error(
                    id,
                    format!("Struct declaration '{name}' is missing struct type name"),
                )
            })?;
            let val = match init_value.filter(|s| !s.trim().is_empty()) {
                None => self.default_struct_value(id, sname, 0)?,
                Some(text) => {
                    let prev_target = self.current_input_target.replace(name.to_string());
                    let res = self.eval_text(id, text, host);
                    self.current_input_target = prev_target;
                    let evaluated = res?;
                    if evaluated.tpe() != ExpressionType::Struct
                        || evaluated.struct_type_name().as_deref() != Some(sname)
                    {
                        return Err(eval_error(
                            id,
                            format!(
                                "Expected '{name}: {sname}' but got '{}'",
                                evaluated.value_and_type_string()
                            ),
                        )
                        .into());
                    }
                    evaluated.deep_clone_struct()
                }
            };
            self.symbols
                .add_struct_var(id, name, tpe, Some(sname.to_string()), Some(val))?;
            return Ok(());
        }
        if tpe == ExpressionType::Map {
            let val = match init_value.filter(|s| !s.trim().is_empty()) {
                None => Value::map_empty(),
                Some(text) => {
                    let prev_target = self.current_input_target.replace(name.to_string());
                    let res = self.eval_text(id, text, host);
                    self.current_input_target = prev_target;
                    let evaluated = res?;
                    if evaluated.tpe() != ExpressionType::Map {
                        return Err(eval_error(
                            id,
                            format!(
                                "Expected '{name}: Map' but got '{}'",
                                evaluated.value_and_type_string()
                            ),
                        )
                        .into());
                    }
                    evaluated
                }
            };
            self.symbols.add_var(id, name, tpe, Some(val))?;
            return Ok(());
        }
        if tpe.is_array() {
            let len = if length1_expr.trim().is_empty() {
                0
            } else {
                let length = self.eval_text(id, length1_expr, host)?;
                length.as_integer().ok_or_else(|| {
                    eval_error(
                        id,
                        format!(
                            "Unsupported array length value: '{}'. Expected Integer",
                            length.value_and_type_string()
                        ),
                    )
                })?
            };
            if len < 0 {
                return Err(
                    eval_error(id, format!("Array length can not be negative: '{len}'")).into(),
                );
            }
            Ok(self.create_array(id, name, tpe, struct_name, len as usize)?)
        } else if tpe.is_matrix() {
            let rows_value = if length1_expr.trim().is_empty() {
                Value::Integer(0)
            } else {
                self.eval_text(id, length1_expr, host)?
            };
            let cols_value = if length2_expr.trim().is_empty() {
                Value::Integer(0)
            } else {
                self.eval_text(id, length2_expr, host)?
            };
            let (rows, cols) = match (rows_value.as_integer(), cols_value.as_integer()) {
                (Some(r), Some(c)) => (r, c),
                _ => {
                    return Err(eval_error(
                        id,
                        format!(
                            "Unsupported matrix length values: '{}' and '{}'. Expected Integers",
                            rows_value.value_and_type_string(),
                            cols_value.value_and_type_string()
                        ),
                    )
                    .into())
                }
            };
            if rows < 0 {
                return Err(eval_error(
                    id,
                    format!("Matrix rows length can not be negative: '{rows}'"),
                )
                .into());
            }
            if cols < 0 {
                return Err(eval_error(
                    id,
                    format!("Matrix columns length can not be negative: '{cols}'"),
                )
                .into());
            }
            Ok(self.create_matrix(id, name, tpe, rows as usize, cols as usize)?)
        } else {
            match init_value {
                None => {
                    self.symbols.add_var(id, name, tpe, None)?;
                    Ok(())
                }
                Some(text) => {
                    let prev_target = self.current_input_target.replace(name.to_string());
                    let res = self.eval_text(id, text, host);
                    self.current_input_target = prev_target;
                    let value = res?;
                    let promoted = value.promote(id, name, tpe)?;
                    self.symbols.add_var(id, name, tpe, Some(promoted))?;
                    Ok(())
                }
            }
        }
    }

    fn default_struct_value(
        &self,
        id: &str,
        struct_name: &str,
        depth: usize,
    ) -> Result<Value, FlowRunError> {
        if depth > 16 {
            return Err(eval_error(
                id,
                format!("Recursive struct definition detected for '{struct_name}'"),
            ));
        }
        let program = self
            .current_program
            .as_ref()
            .ok_or_else(|| eval_error(id, "No program is loaded"))?;
        let def = program
            .struct_def(struct_name)
            .ok_or_else(|| eval_error(id, format!("Struct '{struct_name}' is not defined.")))?;
        let mut fields = Vec::with_capacity(def.fields.len());
        for f in &def.fields {
            let val = match f.tpe {
                ExpressionType::Integer => Value::Integer(0),
                ExpressionType::Real => Value::Real(0.0),
                ExpressionType::String => Value::String(String::new()),
                ExpressionType::Boolean => Value::Boolean(false),
                ExpressionType::IntegerArray => Value::int_array(Vec::new()),
                ExpressionType::RealArray => Value::real_array(Vec::new()),
                ExpressionType::StringArray => Value::string_array(Vec::new()),
                ExpressionType::BooleanArray => Value::bool_array(Vec::new()),
                ExpressionType::Map => Value::map_empty(),
                ExpressionType::Struct => {
                    let nested = f.struct_name.as_deref().ok_or_else(|| {
                        eval_error(
                            id,
                            format!(
                                "Field '{}.{}' is missing struct type name",
                                def.name, f.name
                            ),
                        )
                    })?;
                    self.default_struct_value(id, nested, depth + 1)?
                }
                ExpressionType::StructArray => {
                    let nested = f.struct_name.as_deref().ok_or_else(|| {
                        eval_error(
                            id,
                            format!(
                                "Field '{}.{}' is missing struct type name",
                                def.name, f.name
                            ),
                        )
                    })?;
                    Value::struct_array(nested.to_string(), Vec::new())
                }
                other => {
                    return Err(eval_error(
                        id,
                        format!(
                            "Unsupported field type '{}' in struct '{}'",
                            other.as_str(),
                            def.name
                        ),
                    ))
                }
            };
            fields.push((f.name.clone(), val));
        }
        Ok(Value::struct_val(StructValue {
            type_name: def.name.clone(),
            fields,
        }))
    }

    /// Construct a struct via constructor syntax `Mahasiswa("230101", "Budi", 90)`
    /// or `Mahasiswa()`. Trailing array/map/struct fields may be omitted and are
    /// initialized to their default empty values (matching C++ aggregate init).
    fn construct_struct_value(
        &self,
        id: &str,
        struct_name: &str,
        args: &[Value],
    ) -> Result<Value, FlowRunError> {
        let default_val = self.default_struct_value(id, struct_name, 0)?;
        if args.is_empty() {
            return Ok(default_val);
        }
        let program = self
            .current_program
            .as_ref()
            .ok_or_else(|| eval_error(id, "No program is loaded"))?;
        let def = program
            .struct_def(struct_name)
            .ok_or_else(|| eval_error(id, format!("Struct '{struct_name}' is not defined.")))?;
        if args.len() > def.fields.len() {
            return Err(eval_error(
                id,
                format!(
                    "Too many arguments for struct '{struct_name}': expected at most {}, got {}",
                    def.fields.len(),
                    args.len()
                ),
            ));
        }
        // Any omitted trailing fields must be container/defaultable or we allow partial aggregate init like C++!
        let Value::Struct(sv_rc) = default_val else {
            unreachable!()
        };
        {
            let mut sv = sv_rc.borrow_mut();
            for (idx, arg) in args.iter().enumerate() {
                let fdef = &def.fields[idx];
                let slot = &mut sv.fields[idx].1;
                if fdef.tpe == ExpressionType::Struct {
                    if arg.tpe() != ExpressionType::Struct
                        || arg.struct_type_name() != fdef.struct_name
                    {
                        return Err(eval_error(
                            id,
                            format!(
                                "Struct '{struct_name}' field '{}' expects '{}', got '{}'",
                                fdef.name,
                                fdef.tpe.display_name(fdef.struct_name.as_deref()),
                                arg.value_and_type_string()
                            ),
                        ));
                    }
                    *slot = arg.deep_clone_field();
                } else if fdef.tpe == ExpressionType::StructArray {
                    if arg.tpe() != ExpressionType::StructArray
                        || arg.struct_type_name() != fdef.struct_name
                    {
                        return Err(eval_error(
                            id,
                            format!(
                                "Struct '{struct_name}' field '{}' expects '{}', got '{}'",
                                fdef.name,
                                fdef.tpe.display_name(fdef.struct_name.as_deref()),
                                arg.value_and_type_string()
                            ),
                        ));
                    }
                    *slot = arg.deep_clone_field();
                } else {
                    let label = format!("{struct_name}.{}", fdef.name);
                    let promoted = arg.promote(id, &label, fdef.tpe)?;
                    *slot = promoted.deep_clone_field();
                }
            }
        }
        Ok(Value::Struct(sv_rc))
    }

    fn create_array(
        &mut self,
        id: &str,
        name: &str,
        tpe: ExpressionType,
        struct_name: Option<&str>,
        len: usize,
    ) -> Result<(), FlowRunError> {
        let value = match tpe {
            ExpressionType::IntegerArray => Value::int_array(vec![0; len]),
            ExpressionType::RealArray => Value::real_array(vec![0.0; len]),
            ExpressionType::StringArray => Value::string_array(vec![String::new(); len]),
            ExpressionType::BooleanArray => Value::bool_array(vec![false; len]),
            ExpressionType::StructArray => {
                let sname = struct_name.filter(|s| !s.is_empty()).ok_or_else(|| {
                    eval_error(
                        id,
                        format!("Struct array declaration '{name}' is missing struct type name"),
                    )
                })?;
                let mut items = Vec::with_capacity(len);
                for _ in 0..len {
                    let Value::Struct(sv) = self.default_struct_value(id, sname, 0)? else {
                        unreachable!()
                    };
                    items.push(sv.borrow().clone());
                }
                Value::struct_array(sname.to_string(), items)
            }
            other => {
                return Err(eval_error(
                    id,
                    format!("'{}' is not an array type", other.as_str()),
                ))
            }
        };
        self.symbols
            .add_struct_var(id, name, tpe, struct_name.map(str::to_string), Some(value))?;
        Ok(())
    }

    fn create_matrix(
        &mut self,
        id: &str,
        name: &str,
        tpe: ExpressionType,
        rows: usize,
        cols: usize,
    ) -> Result<(), FlowRunError> {
        let value = match tpe {
            ExpressionType::IntegerMatrix => Value::int_matrix(vec![vec![0; cols]; rows]),
            ExpressionType::RealMatrix => Value::real_matrix(vec![vec![0.0; cols]; rows]),
            ExpressionType::StringMatrix => {
                Value::string_matrix(vec![vec![String::new(); cols]; rows])
            }
            ExpressionType::BooleanMatrix => Value::bool_matrix(vec![vec![false; cols]; rows]),
            other => {
                return Err(eval_error(
                    id,
                    format!("'{}' is not a matrix type", other.as_str()),
                ))
            }
        };
        self.symbols.add_var(id, name, tpe, Some(value))?;
        Ok(())
    }

    /// `assignExpr`: plain assignment, struct field, array element, or matrix element.
    fn assign<H: Host>(
        &mut self,
        id: &str,
        name: &str,
        expr: &str,
        host: &mut H,
    ) -> Result<(), EvalErr> {
        let base = target_root_ident(name);
        if !self.symbols.is_declared_var(base) {
            return Err(eval_error(id, format!("Variable '{base}' is not declared.")).into());
        }
        let prev_target = self.current_input_target.replace(name.to_string());
        let res = self.eval_text(id, expr, host);
        self.current_input_target = prev_target;
        let value = res?;
        self.assign_value_to_target(id, name, value, host)
    }

    /// Write an already-evaluated value into a scalar variable, struct field
    /// (`m.nama`, `mhs[i].nilai`, `m.alamat.kota`), array element (`a[i]`), or
    /// matrix element (`m[r][c]`). Shared by `Assign` and `Input`.
    fn assign_value_to_target<H: Host>(
        &mut self,
        id: &str,
        name: &str,
        value: Value,
        host: &mut H,
    ) -> Result<(), EvalErr> {
        // Indexed array field inside struct, e.g. `m.nilaiTugas[0] = 95` or `daftar[i].nilaiTugas[0] = 95`.
        if let Some((target_expr, index_expr)) = split_trailing_field_index(name) {
            return self.assign_indexed_expr_value(id, target_expr, index_expr, value, host);
        }
        if let Some((receiver_expr, fields)) = split_field_target(name) {
            return self.assign_field_value(id, receiver_expr, &fields, value, host);
        }
        if let Some((matrix_name, row_expr, col_expr)) = parse_matrix_target(name) {
            return self.assign_matrix_value(id, matrix_name, row_expr, col_expr, value, host);
        }
        if let Some((array_name, index_expr)) = parse_array_target(name) {
            return self.assign_array_value(id, array_name, index_expr, value, host);
        }
        if !self.symbols.is_declared_var(name) {
            return Err(eval_error(id, format!("Variable '{name}' is not declared.")).into());
        }
        let sym = self.symbols.get_symbol(id, name)?;
        if sym.tpe == ExpressionType::Struct {
            if value.tpe() != ExpressionType::Struct
                || sym.struct_name.as_deref() != value.struct_type_name().as_deref()
            {
                return Err(eval_error(
                    id,
                    format!(
                        "Expected '{}' but got '{}'",
                        sym.as_var(),
                        value.value_and_type_string()
                    ),
                )
                .into());
            }
            self.symbols
                .set_value(id, name, value.deep_clone_struct())?;
            return Ok(());
        }
        let promoted = value.promote(id, name, sym.tpe)?;
        self.symbols.set_value(id, name, promoted)?;
        Ok(())
    }

    fn assign_indexed_expr_value<H: Host>(
        &mut self,
        id: &str,
        target_expr: &str,
        index_expr: &str,
        value: Value,
        host: &mut H,
    ) -> Result<(), EvalErr> {
        let array = self.eval_text(id, target_expr, host)?;
        let index_val = self.eval_text(id, index_expr, host)?;
        let Some(index) = index_val.as_integer() else {
            return Err(eval_error(
                id,
                format!(
                    "Unsupported array index value: '{}'. Expected Integer",
                    index_val.value_and_type_string()
                ),
            )
            .into());
        };
        let len = match &array {
            Value::IntegerArray(v) => v.borrow().len(),
            Value::RealArray(v) => v.borrow().len(),
            Value::StringArray(v) => v.borrow().len(),
            Value::BooleanArray(v) => v.borrow().len(),
            Value::StructArray { items, .. } => items.borrow().len(),
            other => {
                return Err(eval_error(
                    id,
                    format!(
                        "Cannot index non-array '{}' in '{target_expr}[{index_expr}]'",
                        other.value_and_type_string()
                    ),
                )
                .into())
            }
        };
        if index < 0 || (index as usize) >= len {
            return Err(eval_error(
                id,
                format!(
                    "Array index out of bounds: '{index}' (0..{})",
                    len as i64 - 1
                ),
            )
            .into());
        }
        let idx = index as usize;
        match &array {
            Value::IntegerArray(v) => {
                let Value::Integer(x) = value else {
                    return Err(eval_error(
                        id,
                        format!(
                            "Expected Integer for '{target_expr}[{index}]', got '{}'",
                            value.value_and_type_string()
                        ),
                    )
                    .into());
                };
                v.borrow_mut()[idx] = x;
            }
            Value::RealArray(v) => {
                let x = match value {
                    Value::Real(r) => r,
                    Value::Integer(i) => i as f64,
                    _ => {
                        return Err(eval_error(
                            id,
                            format!(
                                "Expected Real for '{target_expr}[{index}]', got '{}'",
                                value.value_and_type_string()
                            ),
                        )
                        .into())
                    }
                };
                v.borrow_mut()[idx] = x;
            }
            Value::StringArray(v) => {
                let Value::String(s) = value else {
                    return Err(eval_error(
                        id,
                        format!(
                            "Expected String for '{target_expr}[{index}]', got '{}'",
                            value.value_and_type_string()
                        ),
                    )
                    .into());
                };
                v.borrow_mut()[idx] = s;
            }
            Value::BooleanArray(v) => {
                let Value::Boolean(b) = value else {
                    return Err(eval_error(
                        id,
                        format!(
                            "Expected Boolean for '{target_expr}[{index}]', got '{}'",
                            value.value_and_type_string()
                        ),
                    )
                    .into());
                };
                v.borrow_mut()[idx] = b;
            }
            Value::StructArray { type_name, items } => {
                let Value::Struct(sv) = &value else {
                    return Err(eval_error(
                        id,
                        format!(
                            "Expected Struct '{type_name}', got '{}'",
                            value.value_and_type_string()
                        ),
                    )
                    .into());
                };
                if sv.borrow().type_name != *type_name {
                    return Err(eval_error(
                        id,
                        format!(
                            "Expected Struct '{type_name}', got '{}'",
                            sv.borrow().type_name
                        ),
                    )
                    .into());
                }
                items.borrow_mut()[idx] =
                    std::rc::Rc::new(std::cell::RefCell::new(sv.borrow().deep_clone()));
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    fn assign_field_value<H: Host>(
        &mut self,
        id: &str,
        receiver_expr: &str,
        fields: &[&str],
        value: Value,
        host: &mut H,
    ) -> Result<(), EvalErr> {
        let mut current = self.eval_text(id, receiver_expr, host)?;
        for intermediate in &fields[..fields.len() - 1] {
            let next = match &current {
                Value::Struct(sv) => {
                    let borrowed = sv.borrow();
                    borrowed
                        .fields
                        .iter()
                        .find(|(k, _)| k == intermediate)
                        .map(|(_, v)| v.clone())
                        .ok_or_else(|| {
                            eval_error(
                                id,
                                format!(
                                    "Struct '{}' has no field '{intermediate}'",
                                    borrowed.type_name
                                ),
                            )
                        })?
                }
                other => {
                    return Err(eval_error(
                        id,
                        format!(
                            "Cannot access field '.{intermediate}' on non-struct '{}'",
                            other.value_and_type_string()
                        ),
                    )
                    .into())
                }
            };
            current = next;
        }
        let last_field = *fields.last().unwrap();
        let Value::Struct(sv) = current else {
            return Err(eval_error(
                id,
                format!(
                    "Cannot assign to field '.{last_field}' on non-struct '{}'",
                    current.value_and_type_string()
                ),
            )
            .into());
        };
        let mut borrowed = sv.borrow_mut();
        let type_name = borrowed.type_name.clone();
        let Some((_, slot)) = borrowed.fields.iter_mut().find(|(k, _)| k == last_field) else {
            return Err(eval_error(
                id,
                format!("Struct '{type_name}' has no field '{last_field}'"),
            )
            .into());
        };
        if slot.tpe() == ExpressionType::Struct {
            if value.tpe() != ExpressionType::Struct
                || slot.struct_type_name() != value.struct_type_name()
            {
                return Err(eval_error(
                    id,
                    format!(
                        "Cannot assign '{}' to field '{}.{}' of type '{}'",
                        value.value_and_type_string(),
                        type_name,
                        last_field,
                        slot.struct_type_name().unwrap_or_else(|| "Struct".into())
                    ),
                )
                .into());
            }
            *slot = value.deep_clone_struct();
        } else {
            let field_label = format!("{type_name}.{last_field}");
            let promoted = value.promote(id, &field_label, slot.tpe())?;
            *slot = promoted;
        }
        Ok(())
    }

    fn assign_array_value<H: Host>(
        &mut self,
        id: &str,
        name: &str,
        index_expr: &str,
        value: Value,
        host: &mut H,
    ) -> Result<(), EvalErr> {
        if !self.symbols.is_declared_var(name) {
            return Err(eval_error(id, format!("Variable '{name}' is not declared.")).into());
        }
        let index_value = self.eval_text(id, index_expr, host)?;
        let index = index_value.as_integer().ok_or_else(|| {
            eval_error(
                id,
                format!(
                    "Array index has to be an Integer but got: '{}'",
                    index_value.value_and_type_string()
                ),
            )
        })?;
        let array = self.symbols.get_value(id, name)?;
        let sym = self.symbols.get_symbol(id, name)?;
        let oob = |len: usize| {
            eval_error(
                id,
                format!(
                    "Array index out of bounds: '{}' (0..{})",
                    index,
                    len as i64 - 1
                ),
            )
        };
        if index < 0 {
            let len = array.len().unwrap_or(0);
            return Err(oob(len).into());
        }
        let idx = index as usize;
        let mismatch = |v: &Value| {
            eval_error(
                id,
                format!(
                    "Cannot assign '{}' to an item of '{}'",
                    v.value_and_type_string(),
                    sym.as_var()
                ),
            )
        };
        // Bounds are checked before mutating so the error can quote the length.
        let len = array.len().unwrap_or(0);
        if idx >= len {
            return Err(oob(len).into());
        }
        match &array {
            Value::IntegerArray(values) => {
                let Value::Integer(new_value) = value else {
                    return Err(mismatch(&value).into());
                };
                values.borrow_mut()[idx] = new_value;
            }
            Value::RealArray(values) => match value {
                Value::Real(new_value) => values.borrow_mut()[idx] = new_value,
                Value::Integer(new_value) => values.borrow_mut()[idx] = new_value as f64,
                other => return Err(mismatch(&other).into()),
            },
            Value::StringArray(values) => {
                let Value::String(new_value) = value else {
                    return Err(mismatch(&value).into());
                };
                values.borrow_mut()[idx] = new_value;
            }
            Value::BooleanArray(values) => {
                let Value::Boolean(new_value) = value else {
                    return Err(mismatch(&value).into());
                };
                values.borrow_mut()[idx] = new_value;
            }
            Value::StructArray { type_name, items } => {
                let Value::Struct(sv) = &value else {
                    return Err(mismatch(&value).into());
                };
                if sv.borrow().type_name != *type_name {
                    return Err(mismatch(&value).into());
                }
                let cloned = sv.borrow().deep_clone();
                items.borrow_mut()[idx] = std::rc::Rc::new(std::cell::RefCell::new(cloned));
            }
            other => {
                return Err(eval_error(
                    id,
                    format!(
                        "Cannot assign '{}' to '{}[{}]' since '{}' is not an array",
                        value.value_and_type_string(),
                        name,
                        index,
                        other.tpe().as_str()
                    ),
                )
                .into())
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn assign_matrix_value<H: Host>(
        &mut self,
        id: &str,
        name: &str,
        row_expr: &str,
        col_expr: &str,
        value: Value,
        host: &mut H,
    ) -> Result<(), EvalErr> {
        if !self.symbols.is_declared_var(name) {
            return Err(eval_error(id, format!("Variable '{name}' is not declared.")).into());
        }
        let row_value = self.eval_text(id, row_expr, host)?;
        let col_value = self.eval_text(id, col_expr, host)?;
        let row = row_value.as_integer().ok_or_else(|| {
            eval_error(
                id,
                format!(
                    "Matrix row index has to be an Integer but got: '{}'",
                    row_value.value_and_type_string()
                ),
            )
        })?;
        let col = col_value.as_integer().ok_or_else(|| {
            eval_error(
                id,
                format!(
                    "Matrix column index has to be an Integer but got: '{}'",
                    col_value.value_and_type_string()
                ),
            )
        })?;
        let matrix = self.symbols.get_value(id, name)?;
        let sym = self.symbols.get_symbol(id, name)?;
        let bounds = |rows: usize, cols: usize| -> Result<(usize, usize), FlowRunError> {
            if row < 0 || row as usize >= rows {
                return Err(eval_error(
                    id,
                    format!(
                        "Row index out of bounds: '{}' (0..{})",
                        row,
                        rows as i64 - 1
                    ),
                ));
            }
            if col < 0 || col as usize >= cols {
                return Err(eval_error(
                    id,
                    format!(
                        "Column index out of bounds: '{}' (0..{})",
                        col,
                        cols as i64 - 1
                    ),
                ));
            }
            Ok((row as usize, col as usize))
        };
        let mismatch = |v: &Value| {
            eval_error(
                id,
                format!(
                    "Cannot assign '{}' to an item of '{}'",
                    v.value_and_type_string(),
                    sym.as_var()
                ),
            )
        };
        match &matrix {
            Value::IntegerMatrix(m) => {
                let mut m = m.borrow_mut();
                let (r, c) = bounds(m.len(), m.first().map_or(0, |x| x.len()))?;
                let Value::Integer(v) = value else {
                    return Err(mismatch(&value).into());
                };
                m[r][c] = v;
            }
            Value::RealMatrix(m) => {
                let mut m = m.borrow_mut();
                let (r, c) = bounds(m.len(), m.first().map_or(0, |x| x.len()))?;
                match value {
                    Value::Real(v) => m[r][c] = v,
                    Value::Integer(v) => m[r][c] = v as f64,
                    other => return Err(mismatch(&other).into()),
                }
            }
            Value::StringMatrix(m) => {
                let mut m = m.borrow_mut();
                let (r, c) = bounds(m.len(), m.first().map_or(0, |x| x.len()))?;
                let Value::String(v) = value else {
                    return Err(mismatch(&value).into());
                };
                m[r][c] = v;
            }
            Value::BooleanMatrix(m) => {
                let mut m = m.borrow_mut();
                let (r, c) = bounds(m.len(), m.first().map_or(0, |x| x.len()))?;
                let Value::Boolean(v) = value else {
                    return Err(mismatch(&value).into());
                };
                m[r][c] = v;
            }
            other => {
                return Err(eval_error(
                    id,
                    format!(
                        "Cannot assign '{}' to '{}[{}][{}]' since '{}' is not a matrix",
                        value.value_and_type_string(),
                        name,
                        row,
                        col,
                        other.tpe().as_str()
                    ),
                )
                .into())
            }
        }
        Ok(())
    }
}

impl Default for Interpreter {
    fn default() -> Self {
        Self::new()
    }
}

/// `Declare.getLength1`: prefer the modern field, fall back to the legacy int.
fn length1(length_value: i32, length_value1: &str) -> String {
    if length_value1.is_empty() && length_value != -1 {
        length_value.to_string()
    } else {
        length_value1.to_string()
    }
}

fn statement_id(stmt: &Statement) -> String {
    match stmt {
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
        | Statement::Comment { id, .. } => id.clone(),
    }
}

/// Extract the leading variable identifier before any `[` or `.`.
pub fn target_root_ident(name: &str) -> &str {
    let trimmed = name.trim();
    let end = trimmed.find(['[', '.']).unwrap_or(trimmed.len());
    trimmed[..end].trim()
}

/// Split a target ending with `[index]` that ALSO accesses a struct field
/// (e.g. `m.nilaiTugas[0]` or `daftar[i].nilaiTugas[j]`) into `(target_expr, index_expr)`.
pub fn split_trailing_field_index(name: &str) -> Option<(&str, &str)> {
    let s = name.trim();
    if !s.ends_with(']') || !s.contains('.') {
        return None;
    }
    let mut depth = 0usize;
    let mut open_pos = None;
    for (i, ch) in s.char_indices().rev() {
        match ch {
            ']' => depth += 1,
            '[' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    open_pos = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let open = open_pos?;
    let before = s[..open].trim();
    if !before.contains('.') {
        return None;
    }
    let idx = s[open + 1..s.len() - 1].trim();
    if idx.is_empty() {
        return None;
    }
    Some((before, idx))
}

/// Split a dotted assignment/input target (`m.nama`, `mhs[i].nilai`,
/// `mhs[i].alamat.kota`) into `(receiver_expr, vec![field1, field2, ...])`.
/// Dots inside `[...]` are ignored so `a[0]` returns `None`.
pub fn split_field_target(name: &str) -> Option<(&str, Vec<&str>)> {
    let s = name.trim();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut dot_positions = Vec::new();
    for (i, ch) in s.char_indices() {
        if ch == '"' {
            in_str = !in_str;
            continue;
        }
        if in_str {
            continue;
        }
        match ch {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = depth.saturating_sub(1),
            '.' if depth == 0 => dot_positions.push(i),
            _ => {}
        }
    }
    if dot_positions.is_empty() {
        return None;
    }
    let receiver = s[..dot_positions[0]].trim();
    let mut fields = Vec::with_capacity(dot_positions.len());
    for idx in 0..dot_positions.len() {
        let start = dot_positions[idx] + 1;
        let end = dot_positions.get(idx + 1).copied().unwrap_or(s.len());
        let f = s[start..end].trim();
        if f.is_empty() {
            return None;
        }
        fields.push(f);
    }
    Some((receiver, fields))
}

/// Find the index of the `]` matching the `[` at byte offset `open`.
fn find_matching_bracket(s: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_str = false;
    for (i, ch) in s[open..].char_indices() {
        if ch == '"' {
            in_str = !in_str;
            continue;
        }
        if in_str {
            continue;
        }
        match ch {
            '[' => depth += 1,
            ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(open + i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Split `a[i]` (including nested indices like `a[b[i]]`) into `("a", "i")`.
pub fn parse_array_target(name: &str) -> Option<(&str, &str)> {
    let open = name.find('[')?;
    let close = find_matching_bracket(name, open)?;
    if close != name.len() - 1 {
        return None;
    }
    Some((&name[..open], &name[open + 1..close]))
}

/// Split `m[i][j]` (including nested indices like `m[r[i]][c[j]]`) into `("m", "i", "j")`.
pub fn parse_matrix_target(name: &str) -> Option<(&str, &str, &str)> {
    let first_open = name.find('[')?;
    let first_close = find_matching_bracket(name, first_open)?;
    let second_open = first_close + 1;
    if name.as_bytes().get(second_open) != Some(&b'[') {
        return None;
    }
    let second_close = find_matching_bracket(name, second_open)?;
    if second_close != name.len() - 1 {
        return None;
    }
    Some((
        &name[..first_open],
        &name[first_open + 1..first_close],
        &name[second_open + 1..second_close],
    ))
}

/// Convenience: run a whole program with a collecting host and no input.
pub fn run_program(program: &Program) -> Result<(String, SymbolTable), FlowRunError> {
    let mut interpreter = Interpreter::new();
    let mut host = CollectingHost::default();
    match interpreter.run(program, &mut host)? {
        RunOutcome::Finished => Ok((host.text(), interpreter.symbols)),
        RunOutcome::NeedsInput { name, .. } => Err(FlowRunError::Input(format!(
            "Program needs input for '{name}'"
        ))),
        RunOutcome::Paused { node_id } => Err(FlowRunError::Paused(node_id)),
    }
}
