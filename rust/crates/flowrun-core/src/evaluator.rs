//! Expression evaluation and FlowRun's predefined functions.
//!
//! Ported from `eval/Interpreter.scala` (`evalExpr` … `evalPredefinedFunction`).
//! The Scala code returned `Future[RunVal]` purely because of its async input
//! channel; the arithmetic itself is synchronous, so this port returns plain
//! values and keeps the same promotion rules and error text.

use std::sync::RwLock;

use crate::ast::ExpressionType;
use crate::errors::FlowRunError;
use crate::expression::{
    Atom, BoolAndComparison, BoolOrComparison, Expression, Factor, NumComparison, Term, Unary,
};
use crate::lexer::TokenType;
use crate::symbol_table::SymbolTable;
use crate::value::{eval_error, Value};

/// Standard POSIX / g++ `<ctime>` `CLOCKS_PER_SEC` tick rate (1,000,000 ticks/sec).
pub const CLOCKS_PER_SEC: f64 = 1_000_000.0;

#[derive(Clone, Copy)]
struct ClockProvider {
    perf_ms: fn() -> f64,
    unix_ms: fn() -> f64,
}

static CLOCK_PROVIDER: RwLock<Option<ClockProvider>> = RwLock::new(None);

/// Register platform clock hooks (used by `flowrun-wasm` to bridge JS
/// `performance.now()` and `Date.now()` into `<ctime>` builtins).
pub fn set_clock_provider(perf_ms: fn() -> f64, unix_ms: fn() -> f64) {
    if let Ok(mut guard) = CLOCK_PROVIDER.write() {
        *guard = Some(ClockProvider { perf_ms, unix_ms });
    }
}

/// High-resolution monotonic time in milliseconds.
pub fn monotonic_ms() -> f64 {
    if let Ok(guard) = CLOCK_PROVIDER.read() {
        if let Some(p) = *guard {
            return (p.perf_ms)();
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::OnceLock;
        use std::time::Instant;
        static START: OnceLock<Instant> = OnceLock::new();
        let origin = START.get_or_init(Instant::now);
        origin.elapsed().as_secs_f64() * 1000.0
    }
    #[cfg(target_arch = "wasm32")]
    {
        use std::sync::atomic::{AtomicU64, Ordering};
        static FALLBACK: AtomicU64 = AtomicU64::new(0);
        FALLBACK.fetch_add(1, Ordering::Relaxed) as f64
    }
}

/// Wall-clock Unix timestamp in milliseconds since 1970-01-01T00:00:00Z.
pub fn unix_epoch_ms() -> f64 {
    if let Ok(guard) = CLOCK_PROVIDER.read() {
        if let Some(p) = *guard {
            return (p.unix_ms)();
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64() * 1000.0)
            .unwrap_or(0.0)
    }
    #[cfg(target_arch = "wasm32")]
    {
        0.0
    }
}

/// Small deterministic PRNG so `randomInt` runs are reproducible in tests.
///
/// The Scala version called `scala.util.Random.nextInt`; FlowRun never relied on
/// the distribution, so a seeded LCG keeps behaviour comparable while making
/// recorded runs repeatable.
#[derive(Debug, Clone)]
pub struct Rng {
    state: u64,
}

impl Default for Rng {
    fn default() -> Self {
        Self::new(0x2545_F491_4F6C_DD1D)
    }
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed | 1 }
    }

    fn step(&mut self) -> u64 {
        self.state = self
            .state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.state
    }

    /// `nextInt(bound)`: uniform in `[0, bound)`.
    fn next_int(&mut self, bound: i32) -> Result<i32, FlowRunError> {
        if bound <= 0 {
            return Err(FlowRunError::Type(format!(
                "randomInt() bound must be positive, got {bound}"
            )));
        }
        let raw = self.step();
        Ok(((raw >> 33) as i64 % bound as i64) as i32)
    }

    /// Uniform `f64` in `[0.0, 1.0)`.
    fn next_real(&mut self) -> f64 {
        let raw = self.step() >> 11; // 53 bits of precision
        (raw as f64) / ((1u64 << 53) as f64)
    }
}

/// Input/output side effects the interpreter needs from its host.
pub trait Host {
    /// Append program output (`EvalOutput`).
    fn output(&mut self, text: &str, newline: bool);
    /// Clear the output pane (`ClearOutput`).
    fn clear_output(&mut self);
    /// Ask the user for a value (`EvalInput`); the node id, variable name and
    /// optional prompt are passed through.
    fn input(
        &mut self,
        node_id: &str,
        name: &str,
        prompt: Option<&str>,
    ) -> Result<Value, FlowRunError>;
}

/// Host that collects output and never provides input.
#[derive(Debug, Default)]
pub struct CollectingHost {
    pub output: Vec<String>,
}

impl Host for CollectingHost {
    fn output(&mut self, text: &str, newline: bool) {
        if newline {
            self.output.push(format!("{text}\n"));
        } else {
            self.output.push(text.to_string());
        }
    }

    fn clear_output(&mut self) {
        self.output.clear();
    }

    fn input(
        &mut self,
        _node_id: &str,
        _name: &str,
        _prompt: Option<&str>,
    ) -> Result<Value, FlowRunError> {
        Err(FlowRunError::Input(
            "readInput() did not get any input".into(),
        ))
    }
}

impl CollectingHost {
    pub fn text(&self) -> String {
        self.output.concat()
    }
}

/// Control outcome returned by [`eval_expression_with_context`].
pub enum EvalControl<S> {
    Error(FlowRunError),
    Stop(S),
}

impl<S> From<FlowRunError> for EvalControl<S> {
    fn from(err: FlowRunError) -> Self {
        EvalControl::Error(err)
    }
}

/// Evaluation environment threaded through recursive expression evaluation.
///
/// Implementing this trait lets the interpreter resolve user function calls,
/// `readInput()`, and `clearOutput()` anywhere inside an expression (including
/// inside parentheses, array/matrix indices, builtin arguments, and
/// short-circuited `&&` / `||` branches).
pub trait EvalContext {
    type Stop;

    fn symbols(&self) -> &SymbolTable;
    fn rng_mut(&mut self) -> &mut Rng;

    fn call_user_function(
        &mut self,
        node_id: &str,
        name: &str,
        args: Vec<Value>,
    ) -> Result<Value, EvalControl<Self::Stop>>;

    fn read_input(
        &mut self,
        node_id: &str,
        prompt: Option<&str>,
    ) -> Result<Value, EvalControl<Self::Stop>>;

    fn clear_output(&mut self) -> Result<(), EvalControl<Self::Stop>>;
}

struct PureContext<'a> {
    symbols: &'a SymbolTable,
    rng: &'a mut Rng,
}

impl EvalContext for PureContext<'_> {
    type Stop = std::convert::Infallible;

    fn symbols(&self) -> &SymbolTable {
        self.symbols
    }

    fn rng_mut(&mut self) -> &mut Rng {
        self.rng
    }

    fn call_user_function(
        &mut self,
        node_id: &str,
        name: &str,
        _args: Vec<Value>,
    ) -> Result<Value, EvalControl<Self::Stop>> {
        Err(eval_error(
            node_id,
            format!("Function '{name}' must be called from a statement"),
        )
        .into())
    }

    fn read_input(
        &mut self,
        node_id: &str,
        _prompt: Option<&str>,
    ) -> Result<Value, EvalControl<Self::Stop>> {
        Err(eval_error(node_id, "readInput() must be called from a statement").into())
    }

    fn clear_output(&mut self) -> Result<(), EvalControl<Self::Stop>> {
        Err(FlowRunError::Type("clearOutput() must be called from a statement".into()).into())
    }
}

/// Evaluate an expression to a value without interpreter hooks.
pub fn eval_expression(
    node_id: &str,
    expr: &Expression,
    symbols: &SymbolTable,
    rng: &mut Rng,
) -> Result<Value, FlowRunError> {
    let mut ctx = PureContext { symbols, rng };
    match eval_expression_with_context(node_id, expr, &mut ctx) {
        Ok(v) => Ok(v),
        Err(EvalControl::Error(e)) => Err(e),
        Err(EvalControl::Stop(never)) => match never {},
    }
}

/// Evaluate an expression with full interpreter context (user calls, `readInput`,
/// `clearOutput`, and true short-circuiting for `&&` / `||`).
pub fn eval_expression_with_context<C: EvalContext>(
    node_id: &str,
    expr: &Expression,
    ctx: &mut C,
) -> Result<Value, EvalControl<C::Stop>> {
    let mut current = eval_bool_or_comparison(node_id, &expr.bool_or_comparison, ctx)?;
    for next in &expr.bool_or_comparisons {
        if truthy_operand(node_id, &current)? {
            return Ok(Value::Boolean(true));
        }
        let rhs = eval_bool_or_comparison(node_id, next, ctx)?;
        current = Value::Boolean(truthy_operand(node_id, &rhs)?);
    }
    Ok(current)
}

fn truthy_operand(node_id: &str, v: &Value) -> Result<bool, FlowRunError> {
    v.as_bool().ok_or_else(|| {
        eval_error(
            node_id,
            format!("Expected Boolean but got '{}'", v.value_and_type_string()),
        )
    })
}

fn eval_bool_or_comparison<C: EvalContext>(
    node_id: &str,
    e: &BoolOrComparison,
    ctx: &mut C,
) -> Result<Value, EvalControl<C::Stop>> {
    let mut current = eval_bool_and_comparison(node_id, &e.bool_and_comparison, ctx)?;
    for next in &e.bool_and_comparisons {
        if !truthy_operand(node_id, &current)? {
            return Ok(Value::Boolean(false));
        }
        let rhs = eval_bool_and_comparison(node_id, next, ctx)?;
        current = Value::Boolean(truthy_operand(node_id, &rhs)?);
    }
    Ok(current)
}

fn eval_bool_and_comparison<C: EvalContext>(
    node_id: &str,
    e: &BoolAndComparison,
    ctx: &mut C,
) -> Result<Value, EvalControl<C::Stop>> {
    // `a == b` compares the *values*, not their truthiness: the Scala
    // `evalBoolAndComparison` matches on the full value pairs (Integer/Real
    // with promotion, String, Boolean, and arrays). Returning the first operand
    // unchanged when it is not a Boolean is also what the original does, so
    // `if (x)` where x is already Boolean works and `if (3)` fails later.
    let first = eval_num_comparison(node_id, &e.num_comparison, ctx)?;
    if e.num_comparisons.is_empty() {
        return Ok(first);
    }
    let mut acc = first;
    for opt in &e.num_comparisons {
        let rhs = eval_num_comparison(node_id, &opt.num_comparison, ctx)?;
        let is_equals = opt.op.tpe == TokenType::EqualsEquals;
        acc = Value::Boolean(compare_values(node_id, &acc, &rhs, is_equals)?);
    }
    Ok(acc)
}

/// Equality/inequality between two runtime values, with Integer→Real promotion
/// exactly where the Scala matcher allowed it.
fn compare_values(
    node_id: &str,
    left: &Value,
    right: &Value,
    is_equals: bool,
) -> Result<bool, FlowRunError> {
    let equal = match (left, right) {
        (Value::Integer(a), Value::Integer(b)) => a == b,
        (Value::Real(a), Value::Real(b)) => a == b,
        (Value::Real(a), Value::Integer(b)) => *a == *b as f64,
        (Value::Integer(a), Value::Real(b)) => *a as f64 == *b,
        (Value::String(a), Value::String(b)) => a == b,
        (Value::Boolean(a), Value::Boolean(b)) => a == b,
        (Value::IntegerArray(a), Value::IntegerArray(b)) => a == b,
        (Value::RealArray(a), Value::RealArray(b)) => a == b,
        (Value::StringArray(a), Value::StringArray(b)) => a == b,
        (Value::BooleanArray(a), Value::BooleanArray(b)) => a == b,
        (Value::Struct(a), Value::Struct(b)) => *a.borrow() == *b.borrow(),
        (
            Value::StructArray {
                type_name: ta,
                items: ia,
            },
            Value::StructArray {
                type_name: tb,
                items: ib,
            },
        ) => ta == tb && *ia.borrow() == *ib.borrow(),
        (a, b) => {
            return Err(eval_error(
                node_id,
                format!(
                    "Values '{}' and '{}' are not comparable.",
                    a.value_and_type_string(),
                    b.value_and_type_string()
                ),
            ))
        }
    };
    Ok(if is_equals { equal } else { !equal })
}

fn eval_num_comparison<C: EvalContext>(
    node_id: &str,
    e: &NumComparison,
    ctx: &mut C,
) -> Result<Value, EvalControl<C::Stop>> {
    let left = eval_term(node_id, &e.term, ctx)?;
    let Some(opt) = &e.terms else {
        return Ok(left);
    };
    let right = eval_term(node_id, &opt.term, ctx)?;
    // The original promotes both sides to Real and compares as doubles.
    let v1 = as_real(node_id, &left)?;
    let v2 = as_real(node_id, &right)?;
    Ok(Value::Boolean(match opt.op.tpe {
        TokenType::Lt => v1 < v2,
        TokenType::LtEq => v1 <= v2,
        TokenType::Gt => v1 > v2,
        _ => v1 >= v2,
    }))
}

fn as_real(node_id: &str, v: &Value) -> Result<f64, FlowRunError> {
    match v {
        Value::Integer(i) => Ok(*i as f64),
        Value::Real(r) => Ok(*r),
        other => Err(eval_error(
            node_id,
            format!(
                "Expected a number but got '{}'",
                other.value_and_type_string()
            ),
        )),
    }
}

fn eval_term<C: EvalContext>(
    node_id: &str,
    term: &Term,
    ctx: &mut C,
) -> Result<Value, EvalControl<C::Stop>> {
    let mut acc = eval_factor(node_id, &term.factor, ctx)?;
    for opt in &term.factors {
        let next = eval_factor(node_id, &opt.factor, ctx)?;
        let is_plus = opt.op.tpe == TokenType::Plus;
        acc = add_or_sub(node_id, &acc, &next, is_plus)?;
    }
    Ok(acc)
}

fn add_or_sub(
    node_id: &str,
    left: &Value,
    right: &Value,
    is_plus: bool,
) -> Result<Value, FlowRunError> {
    match (left, right) {
        (Value::Integer(a), Value::Integer(b)) => Ok(Value::Integer(if is_plus {
            a.wrapping_add(*b)
        } else {
            a.wrapping_sub(*b)
        })),
        (Value::Real(a), Value::Real(b)) => Ok(Value::Real(if is_plus { a + b } else { a - b })),
        (Value::Real(a), Value::Integer(b)) => {
            let b = *b as f64;
            Ok(Value::Real(if is_plus { a + b } else { a - b }))
        }
        (Value::Integer(a), Value::Real(b)) => {
            let a = *a as f64;
            Ok(Value::Real(if is_plus { a + b } else { a - b }))
        }
        // String concatenation: `"a" + b` renders b and appends it.
        (Value::String(s), other) if is_plus => {
            Ok(Value::String(format!("{}{}", s, other.value_string())))
        }
        (Value::String(_), _) => Err(eval_error(node_id, "Cannot subtract Strings")),
        (a, b) => {
            let op = if is_plus { "sum" } else { "deduct" };
            Err(eval_error(
                node_id,
                format!(
                    "Cannot {op} '{}' and '{}'",
                    a.value_and_type_string(),
                    b.value_and_type_string()
                ),
            ))
        }
    }
}

fn eval_factor<C: EvalContext>(
    node_id: &str,
    factor: &Factor,
    ctx: &mut C,
) -> Result<Value, EvalControl<C::Stop>> {
    let mut acc = eval_unary(node_id, &factor.unary, ctx)?;
    for opt in &factor.unaries {
        let next = eval_unary(node_id, &opt.unary, ctx)?;
        let op = opt.op.tpe;
        acc = mul_div_mod(node_id, &acc, &next, op)?;
    }
    Ok(acc)
}

fn mul_div_mod(
    node_id: &str,
    left: &Value,
    right: &Value,
    op: TokenType,
) -> Result<Value, FlowRunError> {
    let int_op = |a: i32, b: i32| -> Result<i32, FlowRunError> {
        match op {
            TokenType::Times => Ok(a.wrapping_mul(b)),
            _ => {
                if b == 0 {
                    return Err(eval_error(node_id, format!("Division by zero {a} / {b}")));
                }
                Ok(if op == TokenType::Div {
                    a.wrapping_div(b)
                } else {
                    a.wrapping_rem(b)
                })
            }
        }
    };
    let real_op = |a: f64, b: f64| -> f64 {
        match op {
            TokenType::Times => a * b,
            TokenType::Div => a / b,
            _ => a % b,
        }
    };
    match (left, right) {
        (Value::Integer(a), Value::Integer(b)) => Ok(Value::Integer(int_op(*a, *b)?)),
        (Value::Real(a), Value::Real(b)) => Ok(Value::Real(real_op(*a, *b))),
        (Value::Real(a), Value::Integer(b)) => Ok(Value::Real(real_op(*a, *b as f64))),
        (Value::Integer(a), Value::Real(b)) => Ok(Value::Real(real_op(*a as f64, *b))),
        (a, b) => {
            let name = match op {
                TokenType::Times => "multiply",
                TokenType::Div => "divide",
                _ => "mod",
            };
            Err(eval_error(
                node_id,
                format!(
                    "Cannot {name} '{}' and '{}'",
                    a.value_and_type_string(),
                    b.value_and_type_string()
                ),
            ))
        }
    }
}

fn eval_unary<C: EvalContext>(
    node_id: &str,
    unary: &Unary,
    ctx: &mut C,
) -> Result<Value, EvalControl<C::Stop>> {
    match unary {
        Unary::Prefixed { op, unary } => {
            let inner = eval_unary(node_id, unary, ctx)?;
            if op.tpe == TokenType::Minus {
                match inner {
                    Value::Integer(v) => Ok(Value::Integer(v.wrapping_neg())),
                    Value::Real(v) => Ok(Value::Real(-v)),
                    other => Err(eval_error(
                        node_id,
                        format!("Cant negate '{}'", other.value_and_type_string()),
                    )
                    .into()),
                }
            } else {
                match inner {
                    Value::Boolean(b) => Ok(Value::Boolean(!b)),
                    other => Err(eval_error(
                        node_id,
                        format!("Cannot apply '!' to '{}'", other.value_and_type_string()),
                    )
                    .into()),
                }
            }
        }
        Unary::Simple(atom) => eval_atom(node_id, atom, ctx),
    }
}

/// Result of an atom that needs the interpreter (a user function call).
pub enum AtomOutcome {
    Value(Value),
    Call { name: String, arguments: Vec<Value> },
}

fn eval_atom<C: EvalContext>(
    node_id: &str,
    atom: &Atom,
    ctx: &mut C,
) -> Result<Value, EvalControl<C::Stop>> {
    match atom {
        Atom::IntegerLit(v) => Ok(Value::Integer(*v as i32)),
        Atom::RealLit(v) => Ok(Value::Real(*v)),
        Atom::StringLit(v) => Ok(Value::String(v.clone())),
        Atom::TrueLit => Ok(Value::Boolean(true)),
        Atom::FalseLit => Ok(Value::Boolean(false)),
        Atom::Identifier(name) => Ok(ctx.symbols().get_value(node_id, name)?),
        Atom::Parens(inner) => eval_expression_with_context(node_id, inner, ctx),
        Atom::ArrayIndexAccess { name, index_expr } => {
            let index_value = eval_expression_with_context(node_id, index_expr, ctx)?;
            let index = index_value.as_integer().ok_or_else(|| {
                eval_error(
                    node_id,
                    format!(
                        "Array index has to be an Integer but got: '{}'",
                        index_value.value_and_type_string()
                    ),
                )
            })?;
            let array = ctx.symbols().get_value(node_id, name)?;
            Ok(index_array(node_id, name, &array, index)?)
        }
        Atom::MatrixIndexAccess {
            name,
            index_expr1,
            index_expr2,
        } => {
            let row_value = eval_expression_with_context(node_id, index_expr1, ctx)?;
            let row = row_value.as_integer().ok_or_else(|| {
                eval_error(
                    node_id,
                    format!(
                        "Matrix row index has to be an Integer but got: '{}'",
                        row_value.value_and_type_string()
                    ),
                )
            })?;
            let col_value = eval_expression_with_context(node_id, index_expr2, ctx)?;
            let col = col_value.as_integer().ok_or_else(|| {
                eval_error(
                    node_id,
                    format!(
                        "Matrix column index has to be an Integer but got: '{}'",
                        col_value.value_and_type_string()
                    ),
                )
            })?;
            let matrix = ctx.symbols().get_value(node_id, name)?;
            Ok(index_matrix(node_id, name, &matrix, row, col)?)
        }
        Atom::FunctionCall { name, arguments } => {
            let mut args = Vec::with_capacity(arguments.len());
            for arg in arguments {
                args.push(eval_expression_with_context(node_id, arg, ctx)?);
            }
            if let Some(builtin) = crate::builtins::lookup(name) {
                match builtin {
                    crate::builtins::Builtin::ReadInput => {
                        let prompt = match args.first() {
                            Some(Value::String(s)) => Some(s.as_str()),
                            _ => None,
                        };
                        ctx.read_input(node_id, prompt)
                    }
                    crate::builtins::Builtin::ClearOutput => {
                        if !args.is_empty() {
                            return Err(eval_error(
                                node_id,
                                format!(
                                    "Wrong number of arguments in function {name}, expected 0 but got {}",
                                    args.len()
                                ),
                            )
                            .into());
                        }
                        ctx.clear_output()?;
                        Ok(Value::None)
                    }
                    _ => Ok(call_builtin(node_id, name, &args, ctx.rng_mut())?),
                }
            } else {
                ctx.call_user_function(node_id, name, args)
            }
        }
        Atom::FieldAccess { target, field } => {
            let receiver = eval_atom(node_id, target, ctx)?;
            match receiver {
                Value::Struct(sv) => {
                    let borrowed = sv.borrow();
                    borrowed
                        .fields
                        .iter()
                        .find(|(k, _)| k == field)
                        .map(|(_, v)| v.clone())
                        .ok_or_else(|| {
                            eval_error(
                                node_id,
                                format!("Struct '{}' has no field '{field}'", borrowed.type_name),
                            )
                            .into()
                        })
                }
                other => Err(eval_error(
                    node_id,
                    format!(
                        "Cannot access field '.{field}' on non-struct '{}'",
                        other.value_and_type_string()
                    ),
                )
                .into()),
            }
        }
        Atom::IndexExpr { target, index_expr } => {
            let receiver = eval_atom(node_id, target, ctx)?;
            let idx_val = eval_expression_with_context(node_id, index_expr, ctx)?;
            let idx = idx_val.as_integer().ok_or_else(|| {
                eval_error(
                    node_id,
                    format!(
                        "Unsupported array index value: '{}'. Expected Integer",
                        idx_val.value_and_type_string()
                    ),
                )
            })?;
            Ok(index_array(node_id, "expr", &receiver, idx)?)
        }
    }
}

pub fn eval_atom_with_calls(
    node_id: &str,
    atom: &Atom,
    symbols: &SymbolTable,
    rng: &mut Rng,
) -> Result<AtomOutcome, FlowRunError> {
    if let Atom::FunctionCall { name, arguments } = atom {
        if crate::builtins::lookup(name).is_none() {
            let mut args = Vec::with_capacity(arguments.len());
            for arg in arguments {
                args.push(eval_expression(node_id, arg, symbols, rng)?);
            }
            return Ok(AtomOutcome::Call {
                name: name.clone(),
                arguments: args,
            });
        }
    }
    let mut ctx = PureContext { symbols, rng };
    match eval_atom(node_id, atom, &mut ctx) {
        Ok(v) => Ok(AtomOutcome::Value(v)),
        Err(EvalControl::Error(e)) => Err(e),
        Err(EvalControl::Stop(never)) => match never {},
    }
}

fn index_array(
    node_id: &str,
    name: &str,
    array: &Value,
    index: i32,
) -> Result<Value, FlowRunError> {
    let oob = |len: usize| {
        eval_error(
            node_id,
            format!(
                "Array index out of bounds: '{}' (0..{})",
                index,
                len as i64 - 1
            ),
        )
    };
    let bad = |value: &Value| {
        eval_error(
            node_id,
            format!(
                "Cannot index into '{value}' because it is not an array {}",
                name
            ),
        )
    };
    let idx = index as usize;
    match array {
        Value::IntegerArray(v) => {
            let v = v.borrow();
            v.get(idx)
                .map(|x| Value::Integer(*x))
                .ok_or_else(|| oob(v.len()))
        }
        Value::RealArray(v) => {
            let v = v.borrow();
            v.get(idx)
                .map(|x| Value::Real(*x))
                .ok_or_else(|| oob(v.len()))
        }
        Value::StringArray(v) => {
            let v = v.borrow();
            v.get(idx)
                .map(|x| Value::String(x.clone()))
                .ok_or_else(|| oob(v.len()))
        }
        Value::BooleanArray(v) => {
            let v = v.borrow();
            v.get(idx)
                .map(|x| Value::Boolean(*x))
                .ok_or_else(|| oob(v.len()))
        }
        Value::StructArray { items, .. } => {
            let items = items.borrow();
            items
                .get(idx)
                .map(|x| Value::Struct(std::rc::Rc::clone(x)))
                .ok_or_else(|| oob(items.len()))
        }
        other => Err(bad(other)),
    }
}

fn index_matrix(
    node_id: &str,
    _name: &str,
    matrix: &Value,
    row: i32,
    col: i32,
) -> Result<Value, FlowRunError> {
    let check = |rows: usize, cols: usize| -> Result<(usize, usize), FlowRunError> {
        if row < 0 || row as usize >= rows {
            return Err(eval_error(
                node_id,
                format!(
                    "Matrix row index out of bounds: '{}' (0..{})",
                    row,
                    rows as i64 - 1
                ),
            ));
        }
        if col < 0 || col as usize >= cols {
            return Err(eval_error(
                node_id,
                format!(
                    "Matrix column index out of bounds: '{}' (0..{})",
                    col,
                    cols as i64 - 1
                ),
            ));
        }
        Ok((row as usize, col as usize))
    };
    match matrix {
        Value::IntegerMatrix(m) => {
            let m = m.borrow();
            let (r, c) = check(m.len(), m.first().map_or(0, |r| r.len()))?;
            Ok(Value::Integer(m[r][c]))
        }
        Value::RealMatrix(m) => {
            let m = m.borrow();
            let (r, c) = check(m.len(), m.first().map_or(0, |r| r.len()))?;
            Ok(Value::Real(m[r][c]))
        }
        Value::StringMatrix(m) => {
            let m = m.borrow();
            let (r, c) = check(m.len(), m.first().map_or(0, |r| r.len()))?;
            Ok(Value::String(m[r][c].clone()))
        }
        Value::BooleanMatrix(m) => {
            let m = m.borrow();
            let (r, c) = check(m.len(), m.first().map_or(0, |r| r.len()))?;
            Ok(Value::Boolean(m[r][c]))
        }
        other => Err(eval_error(
            node_id,
            format!(
                "Cannot index into '{}' because it is not an array",
                other.value_and_type_string()
            ),
        )),
    }
}

/// Dispatch a predefined function.
///
/// Mirrors `evalPredefinedFunction`, including its argument-count and type
/// error wording. `readInput`/`clearOutput` need the host, so they are handled
/// by the interpreter and rejected here.
pub fn call_builtin(
    node_id: &str,
    name: &str,
    args: &[Value],
    rng: &mut Rng,
) -> Result<Value, FlowRunError> {
    use crate::builtins::{self, Builtin};

    let Some(builtin) = builtins::lookup(name) else {
        return Err(eval_error(node_id, format!("Unknown function '{name}'")));
    };

    let arity = builtins::arity(builtin);
    if let Some(expected) = arity {
        if args.len() != expected {
            return Err(eval_error(
                node_id,
                format!(
                    "Wrong number of arguments in function {name}, expected {expected} but got {}",
                    args.len()
                ),
            ));
        }
    }

    let number_arg = |v: &Value| -> Result<f64, FlowRunError> {
        match v {
            Value::Integer(i) => Ok(*i as f64),
            Value::Real(r) => Ok(*r),
            _ => Err(eval_error(
                node_id,
                format!("Expected a number argument in function {name}"),
            )),
        }
    };

    match builtin {
        Builtin::Abs => match &args[0] {
            Value::Integer(v) => Ok(Value::Integer(v.wrapping_abs())),
            Value::Real(v) => Ok(Value::Real(v.abs())),
            _ => Err(eval_error(
                node_id,
                format!("Expected a number argument in function {name}"),
            )),
        },
        Builtin::Floor | Builtin::Ceil => match &args[0] {
            Value::Real(v) => Ok(Value::Real(if builtin == Builtin::Floor {
                v.floor()
            } else {
                v.ceil()
            })),
            _ => Err(eval_error(
                node_id,
                format!("Expected a Real argument in function {name}"),
            )),
        },
        Builtin::Sqrt => Ok(Value::Real(number_arg(&args[0])?.sqrt())),
        Builtin::Sin => Ok(Value::Real(number_arg(&args[0])?.sin())),
        Builtin::Cos => Ok(Value::Real(number_arg(&args[0])?.cos())),
        Builtin::Tan => Ok(Value::Real(number_arg(&args[0])?.tan())),
        Builtin::Ln => Ok(Value::Real(number_arg(&args[0])?.ln())),
        Builtin::Log10 => Ok(Value::Real(number_arg(&args[0])?.log10())),
        Builtin::Log2 => Ok(Value::Real(number_arg(&args[0])?.log2())),
        Builtin::RandomInteger => match &args[0] {
            Value::Integer(bound) => Ok(Value::Integer(rng.next_int(*bound)?)),
            _ => Err(eval_error(
                node_id,
                format!("Expected a number argument in function {name}"),
            )),
        },
        Builtin::Pow => {
            let base = number_arg(&args[0])?;
            let power = number_arg(&args[1])?;
            let result = base.powf(power);
            // The original kept an Integer result when both arguments were Integers.
            if matches!(args[0], Value::Integer(_)) && matches!(args[1], Value::Integer(_)) {
                Ok(Value::Integer(result as i32))
            } else {
                Ok(Value::Real(result))
            }
        }
        Builtin::Length => {
            let len = args[0].len().ok_or_else(|| {
                eval_error(
                    node_id,
                    format!("Expected String or Array argument in function {name}"),
                )
            })?;
            Ok(Value::Integer(len as i32))
        }
        Builtin::CharAt => match (&args[0], &args[1]) {
            (Value::String(s), Value::Integer(i)) => {
                let chars: Vec<char> = s.chars().collect();
                let idx = *i;
                if idx < 0 || idx as usize >= chars.len() {
                    return Err(eval_error(
                        node_id,
                        format!(
                            "String index out of bounds: '{}' (0..{})",
                            idx,
                            chars.len() as i64 - 1
                        ),
                    ));
                }
                Ok(Value::String(chars[idx as usize].to_string()))
            }
            _ => Err(eval_error(
                node_id,
                format!("Expected (String, Integer) arguments in function {name}"),
            )),
        },
        Builtin::NumRows => match &args[0] {
            Value::IntegerMatrix(m) => Ok(Value::Integer(m.borrow().len() as i32)),
            Value::RealMatrix(m) => Ok(Value::Integer(m.borrow().len() as i32)),
            Value::StringMatrix(m) => Ok(Value::Integer(m.borrow().len() as i32)),
            Value::BooleanMatrix(m) => Ok(Value::Integer(m.borrow().len() as i32)),
            _ => Err(eval_error(
                node_id,
                format!("Expected Matrix argument in function {name}"),
            )),
        },
        Builtin::NumCols => {
            let cols = match &args[0] {
                Value::IntegerMatrix(m) => Some(m.borrow().first().map_or(0, |r| r.len())),
                Value::RealMatrix(m) => Some(m.borrow().first().map_or(0, |r| r.len())),
                Value::StringMatrix(m) => Some(m.borrow().first().map_or(0, |r| r.len())),
                Value::BooleanMatrix(m) => Some(m.borrow().first().map_or(0, |r| r.len())),
                _ => None,
            };
            cols.map(|c| Value::Integer(c as i32)).ok_or_else(|| {
                eval_error(
                    node_id,
                    format!("Expected Matrix argument in function {name}"),
                )
            })
        }
        Builtin::RealToInteger => match &args[0] {
            Value::Integer(v) => Ok(Value::Integer(*v)),
            Value::Real(v) => Ok(Value::Integer(*v as i32)),
            _ => Err(eval_error(
                node_id,
                format!("Expected a Real argument in function {name}"),
            )),
        },
        Builtin::StringToInteger => match &args[0] {
            Value::String(s) => s.parse::<i32>().map(Value::Integer).map_err(|_| {
                eval_error(
                    node_id,
                    format!("Cannot convert '{s}' to Integer in function {name}"),
                )
            }),
            _ => Err(eval_error(
                node_id,
                format!("Expected a String argument in function {name}"),
            )),
        },
        Builtin::ReadInput | Builtin::ClearOutput => Err(eval_error(
            node_id,
            format!("{name}() must be called from a statement"),
        )),

        // --- <ctime> — waktu & pengukuran eksekusi ---
        Builtin::Clock => Ok(Value::Real((monotonic_ms() * 1000.0).round())),
        Builtin::ClocksPerSec => Ok(Value::Real(CLOCKS_PER_SEC)),
        Builtin::Time => Ok(Value::Real((unix_epoch_ms() / 1000.0).floor())),
        Builtin::DiffTime => {
            let t2 = number_arg(&args[0])?;
            let t1 = number_arg(&args[1])?;
            Ok(Value::Real(t2 - t1))
        }
        Builtin::NowMs => Ok(Value::Real(monotonic_ms())),
        Builtin::NowUs => Ok(Value::Real(monotonic_ms() * 1000.0)),
        Builtin::ElapsedMs => {
            let start = number_arg(&args[0])?;
            Ok(Value::Real((monotonic_ms() - start).max(0.0)))
        }
        Builtin::ElapsedSec => {
            let start_clock = number_arg(&args[0])?;
            let now_clock = monotonic_ms() * 1000.0;
            Ok(Value::Real(
                ((now_clock - start_clock) / CLOCKS_PER_SEC).max(0.0),
            ))
        }

        // --- <cmath> — matematika lanjutan ---
        Builtin::Round => Ok(Value::Real(number_arg(&args[0])?.round())),
        Builtin::Trunc => Ok(Value::Real(number_arg(&args[0])?.trunc())),
        Builtin::Cbrt => Ok(Value::Real(number_arg(&args[0])?.cbrt())),
        Builtin::Exp => Ok(Value::Real(number_arg(&args[0])?.exp())),
        Builtin::Hypot => {
            let a = number_arg(&args[0])?;
            let b = number_arg(&args[1])?;
            Ok(Value::Real(a.hypot(b)))
        }
        Builtin::Asin => Ok(Value::Real(number_arg(&args[0])?.asin())),
        Builtin::Acos => Ok(Value::Real(number_arg(&args[0])?.acos())),
        Builtin::Atan => Ok(Value::Real(number_arg(&args[0])?.atan())),
        Builtin::Atan2 => {
            let y = number_arg(&args[0])?;
            let x = number_arg(&args[1])?;
            Ok(Value::Real(y.atan2(x)))
        }
        Builtin::Fmod => {
            let a = number_arg(&args[0])?;
            let b = number_arg(&args[1])?;
            if b == 0.0 {
                return Err(eval_error(node_id, "Division by zero in fmod()"));
            }
            Ok(Value::Real(a % b))
        }

        // --- <algorithm> & <numeric> ---
        Builtin::Min => match (&args[0], &args[1]) {
            (Value::Integer(a), Value::Integer(b)) => Ok(Value::Integer((*a).min(*b))),
            _ => {
                let a = number_arg(&args[0])?;
                let b = number_arg(&args[1])?;
                Ok(Value::Real(a.min(b)))
            }
        },
        Builtin::Max => match (&args[0], &args[1]) {
            (Value::Integer(a), Value::Integer(b)) => Ok(Value::Integer((*a).max(*b))),
            _ => {
                let a = number_arg(&args[0])?;
                let b = number_arg(&args[1])?;
                Ok(Value::Real(a.max(b)))
            }
        },
        Builtin::Clamp => match (&args[0], &args[1], &args[2]) {
            (Value::Integer(x), Value::Integer(lo), Value::Integer(hi)) => {
                if lo > hi {
                    return Err(eval_error(
                        node_id,
                        format!("clamp() lower bound ({lo}) cannot exceed upper bound ({hi})"),
                    ));
                }
                Ok(Value::Integer((*x).clamp(*lo, *hi)))
            }
            _ => {
                let x = number_arg(&args[0])?;
                let lo = number_arg(&args[1])?;
                let hi = number_arg(&args[2])?;
                if lo > hi {
                    return Err(eval_error(
                        node_id,
                        format!("clamp() lower bound ({lo}) cannot exceed upper bound ({hi})"),
                    ));
                }
                Ok(Value::Real(x.clamp(lo, hi)))
            }
        },
        Builtin::Gcd => match (&args[0], &args[1]) {
            (Value::Integer(a), Value::Integer(b)) => {
                let mut x = (*a as i64).abs();
                let mut y = (*b as i64).abs();
                while y != 0 {
                    let t = x % y;
                    x = y;
                    y = t;
                }
                Ok(Value::Integer(x as i32))
            }
            _ => Err(eval_error(
                node_id,
                format!("Expected (Integer, Integer) arguments in function {name}"),
            )),
        },
        Builtin::Lcm => match (&args[0], &args[1]) {
            (Value::Integer(a), Value::Integer(b)) => {
                let a64 = (*a as i64).abs();
                let b64 = (*b as i64).abs();
                if a64 == 0 || b64 == 0 {
                    return Ok(Value::Integer(0));
                }
                let mut x = a64;
                let mut y = b64;
                while y != 0 {
                    let t = x % y;
                    x = y;
                    y = t;
                }
                let l = (a64 / x).wrapping_mul(b64);
                Ok(Value::Integer(l as i32))
            }
            _ => Err(eval_error(
                node_id,
                format!("Expected (Integer, Integer) arguments in function {name}"),
            )),
        },

        // --- <cstdlib> ---
        Builtin::RandomRange => match (&args[0], &args[1]) {
            (Value::Integer(lo), Value::Integer(hi)) => {
                if lo > hi {
                    return Err(eval_error(
                        node_id,
                        format!(
                            "randomRange() lower bound ({lo}) cannot exceed upper bound ({hi})"
                        ),
                    ));
                }
                let span = (*hi as i64 - *lo as i64 + 1) as i32;
                let offset = if span <= 0 { 0 } else { rng.next_int(span)? };
                Ok(Value::Integer(lo.wrapping_add(offset)))
            }
            _ => Err(eval_error(
                node_id,
                format!("Expected (Integer, Integer) arguments in function {name}"),
            )),
        },
        Builtin::RandomReal => Ok(Value::Real(rng.next_real())),

        // --- <string> ---
        Builtin::Substring => match (&args[0], &args[1], &args[2]) {
            (Value::String(s), Value::Integer(start), Value::Integer(end)) => {
                let chars: Vec<char> = s.chars().collect();
                let len = chars.len() as i32;
                if *start < 0 || *end < *start || *end > len {
                    return Err(eval_error(
                        node_id,
                        format!(
                            "substring() range ({start}..{end}) out of bounds for length {len}"
                        ),
                    ));
                }
                let slice: String = chars[*start as usize..*end as usize].iter().collect();
                Ok(Value::String(slice))
            }
            _ => Err(eval_error(
                node_id,
                format!("Expected (String, Integer, Integer) arguments in function {name}"),
            )),
        },
        Builtin::IndexOf => match (&args[0], &args[1]) {
            (Value::String(s), Value::String(sub)) => {
                let idx = s
                    .find(sub.as_str())
                    .map(|byte_pos| s[..byte_pos].chars().count() as i32)
                    .unwrap_or(-1);
                Ok(Value::Integer(idx))
            }
            _ => Err(eval_error(
                node_id,
                format!("Expected (String, String) arguments in function {name}"),
            )),
        },
        Builtin::Contains => match (&args[0], &args[1]) {
            (Value::String(s), Value::String(sub)) => Ok(Value::Boolean(s.contains(sub.as_str()))),
            _ => Err(eval_error(
                node_id,
                format!("Expected (String, String) arguments in function {name}"),
            )),
        },
        Builtin::ToUpper => match &args[0] {
            Value::String(s) => Ok(Value::String(s.to_uppercase())),
            _ => Err(eval_error(
                node_id,
                format!("Expected a String argument in function {name}"),
            )),
        },
        Builtin::ToLower => match &args[0] {
            Value::String(s) => Ok(Value::String(s.to_lowercase())),
            _ => Err(eval_error(
                node_id,
                format!("Expected a String argument in function {name}"),
            )),
        },
        Builtin::Trim => match &args[0] {
            Value::String(s) => Ok(Value::String(s.trim().to_string())),
            _ => Err(eval_error(
                node_id,
                format!("Expected a String argument in function {name}"),
            )),
        },
        Builtin::Replace => match (&args[0], &args[1], &args[2]) {
            (Value::String(s), Value::String(from), Value::String(to)) => {
                Ok(Value::String(s.replace(from.as_str(), to.as_str())))
            }
            _ => Err(eval_error(
                node_id,
                format!("Expected (String, String, String) arguments in function {name}"),
            )),
        },

        // --- Konversi & <iomanip> ---
        Builtin::IntToReal => match &args[0] {
            Value::Integer(v) => Ok(Value::Real(*v as f64)),
            Value::Real(v) => Ok(Value::Real(*v)),
            _ => Err(eval_error(
                node_id,
                format!("Expected a number argument in function {name}"),
            )),
        },
        Builtin::IntToString => match &args[0] {
            Value::Integer(v) => Ok(Value::String(v.to_string())),
            _ => Err(eval_error(
                node_id,
                format!("Expected an Integer argument in function {name}"),
            )),
        },
        Builtin::RealToString => match &args[0] {
            Value::Real(v) => Ok(Value::String(v.to_string())),
            Value::Integer(v) => Ok(Value::String((*v as f64).to_string())),
            _ => Err(eval_error(
                node_id,
                format!("Expected a number argument in function {name}"),
            )),
        },
        Builtin::StringToReal => match &args[0] {
            Value::String(s) => s.trim().parse::<f64>().map(Value::Real).map_err(|_| {
                eval_error(
                    node_id,
                    format!("Cannot convert '{s}' to Real in function {name}"),
                )
            }),
            _ => Err(eval_error(
                node_id,
                format!("Expected a String argument in function {name}"),
            )),
        },
        Builtin::BoolToString => match &args[0] {
            Value::Boolean(b) => Ok(Value::String(b.to_string())),
            _ => Err(eval_error(
                node_id,
                format!("Expected a Boolean argument in function {name}"),
            )),
        },
        Builtin::Fixed => {
            let num = number_arg(&args[0])?;
            let Value::Integer(digits) = args[1] else {
                return Err(eval_error(
                    node_id,
                    format!("Expected (Number, Integer) arguments in function {name}"),
                ));
            };
            if !(0..=15).contains(&digits) {
                return Err(eval_error(
                    node_id,
                    format!("fixed() precision must be in 0..15, got {digits}"),
                ));
            }
            Ok(Value::String(format!("{:.*}", digits as usize, num)))
        }
        // --- <vector> — dynamic array operations (in-place via Rc<RefCell<Vec<...>>>) ---
        Builtin::PushBack => {
            let elem = &args[1];
            match &args[0] {
                Value::IntegerArray(v) => {
                    let Value::Integer(x) = *elem else {
                        return Err(eval_error(
                            node_id,
                            format!(
                                "pushBack: expected Integer, got '{}'",
                                elem.value_and_type_string()
                            ),
                        ));
                    };
                    let mut b = v.borrow_mut();
                    b.push(x);
                    Ok(Value::Integer(b.len() as i32))
                }
                Value::RealArray(v) => {
                    let x = match *elem {
                        Value::Real(r) => r,
                        Value::Integer(i) => i as f64,
                        _ => {
                            return Err(eval_error(
                                node_id,
                                format!(
                                    "pushBack: expected Real/Integer, got '{}'",
                                    elem.value_and_type_string()
                                ),
                            ))
                        }
                    };
                    let mut b = v.borrow_mut();
                    b.push(x);
                    Ok(Value::Integer(b.len() as i32))
                }
                Value::StringArray(v) => {
                    let Value::String(s) = elem else {
                        return Err(eval_error(
                            node_id,
                            format!(
                                "pushBack: expected String, got '{}'",
                                elem.value_and_type_string()
                            ),
                        ));
                    };
                    let mut b = v.borrow_mut();
                    b.push(s.clone());
                    Ok(Value::Integer(b.len() as i32))
                }
                Value::BooleanArray(v) => {
                    let Value::Boolean(x) = *elem else {
                        return Err(eval_error(
                            node_id,
                            format!(
                                "pushBack: expected Boolean, got '{}'",
                                elem.value_and_type_string()
                            ),
                        ));
                    };
                    let mut b = v.borrow_mut();
                    b.push(x);
                    Ok(Value::Integer(b.len() as i32))
                }
                Value::StructArray { type_name, items } => {
                    let Value::Struct(sv) = elem else {
                        return Err(eval_error(
                            node_id,
                            format!(
                                "pushBack: expected Struct '{type_name}', got '{}'",
                                elem.value_and_type_string()
                            ),
                        ));
                    };
                    if sv.borrow().type_name != *type_name {
                        return Err(eval_error(
                            node_id,
                            format!(
                                "pushBack: expected Struct '{type_name}', got '{}'",
                                sv.borrow().type_name
                            ),
                        ));
                    }
                    let mut b = items.borrow_mut();
                    b.push(std::rc::Rc::new(std::cell::RefCell::new(
                        sv.borrow().deep_clone(),
                    )));
                    Ok(Value::Integer(b.len() as i32))
                }
                other => Err(eval_error(
                    node_id,
                    format!(
                        "pushBack: first argument must be an array/vector, got '{}'",
                        other.value_and_type_string()
                    ),
                )),
            }
        }
        Builtin::PopBack => match &args[0] {
            Value::IntegerArray(v) => v
                .borrow_mut()
                .pop()
                .map(Value::Integer)
                .ok_or_else(|| eval_error(node_id, "popBack: vector is empty")),
            Value::RealArray(v) => v
                .borrow_mut()
                .pop()
                .map(Value::Real)
                .ok_or_else(|| eval_error(node_id, "popBack: vector is empty")),
            Value::StringArray(v) => v
                .borrow_mut()
                .pop()
                .map(Value::String)
                .ok_or_else(|| eval_error(node_id, "popBack: vector is empty")),
            Value::BooleanArray(v) => v
                .borrow_mut()
                .pop()
                .map(Value::Boolean)
                .ok_or_else(|| eval_error(node_id, "popBack: vector is empty")),
            Value::StructArray { items, .. } => items
                .borrow_mut()
                .pop()
                .map(Value::Struct)
                .ok_or_else(|| eval_error(node_id, "popBack: vector is empty")),
            other => Err(eval_error(
                node_id,
                format!(
                    "popBack: argument must be an array/vector, got '{}'",
                    other.value_and_type_string()
                ),
            )),
        },
        Builtin::VecInsert => {
            let Value::Integer(idx) = args[1] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "vecInsert: index must be Integer, got '{}'",
                        args[1].value_and_type_string()
                    ),
                ));
            };
            let elem = &args[2];
            let check_idx = |len: usize| -> Result<usize, FlowRunError> {
                if idx < 0 || (idx as usize) > len {
                    Err(eval_error(
                        node_id,
                        format!("vecInsert: index {idx} out of bounds (0..={len})"),
                    ))
                } else {
                    Ok(idx as usize)
                }
            };
            match &args[0] {
                Value::IntegerArray(v) => {
                    let Value::Integer(x) = *elem else {
                        return Err(eval_error(
                            node_id,
                            format!(
                                "vecInsert: expected Integer, got '{}'",
                                elem.value_and_type_string()
                            ),
                        ));
                    };
                    let mut b = v.borrow_mut();
                    let pos = check_idx(b.len())?;
                    b.insert(pos, x);
                    Ok(Value::Integer(b.len() as i32))
                }
                Value::RealArray(v) => {
                    let x = match *elem {
                        Value::Real(r) => r,
                        Value::Integer(i) => i as f64,
                        _ => {
                            return Err(eval_error(
                                node_id,
                                format!(
                                    "vecInsert: expected Real/Integer, got '{}'",
                                    elem.value_and_type_string()
                                ),
                            ))
                        }
                    };
                    let mut b = v.borrow_mut();
                    let pos = check_idx(b.len())?;
                    b.insert(pos, x);
                    Ok(Value::Integer(b.len() as i32))
                }
                Value::StringArray(v) => {
                    let Value::String(s) = elem else {
                        return Err(eval_error(
                            node_id,
                            format!(
                                "vecInsert: expected String, got '{}'",
                                elem.value_and_type_string()
                            ),
                        ));
                    };
                    let mut b = v.borrow_mut();
                    let pos = check_idx(b.len())?;
                    b.insert(pos, s.clone());
                    Ok(Value::Integer(b.len() as i32))
                }
                Value::BooleanArray(v) => {
                    let Value::Boolean(x) = *elem else {
                        return Err(eval_error(
                            node_id,
                            format!(
                                "vecInsert: expected Boolean, got '{}'",
                                elem.value_and_type_string()
                            ),
                        ));
                    };
                    let mut b = v.borrow_mut();
                    let pos = check_idx(b.len())?;
                    b.insert(pos, x);
                    Ok(Value::Integer(b.len() as i32))
                }
                Value::StructArray { type_name, items } => {
                    let Value::Struct(sv) = elem else {
                        return Err(eval_error(
                            node_id,
                            format!(
                                "vecInsert: expected Struct '{type_name}', got '{}'",
                                elem.value_and_type_string()
                            ),
                        ));
                    };
                    if sv.borrow().type_name != *type_name {
                        return Err(eval_error(
                            node_id,
                            format!(
                                "vecInsert: expected Struct '{type_name}', got '{}'",
                                sv.borrow().type_name
                            ),
                        ));
                    }
                    let mut b = items.borrow_mut();
                    let pos = check_idx(b.len())?;
                    b.insert(
                        pos,
                        std::rc::Rc::new(std::cell::RefCell::new(sv.borrow().deep_clone())),
                    );
                    Ok(Value::Integer(b.len() as i32))
                }
                other => Err(eval_error(
                    node_id,
                    format!(
                        "vecInsert: first argument must be an array/vector, got '{}'",
                        other.value_and_type_string()
                    ),
                )),
            }
        }
        Builtin::VecErase => {
            let Value::Integer(idx) = args[1] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "vecErase: index must be Integer, got '{}'",
                        args[1].value_and_type_string()
                    ),
                ));
            };
            let check_idx = |len: usize| -> Result<usize, FlowRunError> {
                if idx < 0 || (idx as usize) >= len {
                    Err(eval_error(
                        node_id,
                        format!("vecErase: index {idx} out of bounds (0..{len})"),
                    ))
                } else {
                    Ok(idx as usize)
                }
            };
            match &args[0] {
                Value::IntegerArray(v) => {
                    let mut b = v.borrow_mut();
                    let p = check_idx(b.len())?;
                    Ok(Value::Integer(b.remove(p)))
                }
                Value::RealArray(v) => {
                    let mut b = v.borrow_mut();
                    let p = check_idx(b.len())?;
                    Ok(Value::Real(b.remove(p)))
                }
                Value::StringArray(v) => {
                    let mut b = v.borrow_mut();
                    let p = check_idx(b.len())?;
                    Ok(Value::String(b.remove(p)))
                }
                Value::BooleanArray(v) => {
                    let mut b = v.borrow_mut();
                    let p = check_idx(b.len())?;
                    Ok(Value::Boolean(b.remove(p)))
                }
                Value::StructArray { items, .. } => {
                    let mut b = items.borrow_mut();
                    let p = check_idx(b.len())?;
                    Ok(Value::Struct(b.remove(p)))
                }
                other => Err(eval_error(
                    node_id,
                    format!(
                        "vecErase: first argument must be an array/vector, got '{}'",
                        other.value_and_type_string()
                    ),
                )),
            }
        }
        Builtin::VecClear => {
            match &args[0] {
                Value::IntegerArray(v) => v.borrow_mut().clear(),
                Value::RealArray(v) => v.borrow_mut().clear(),
                Value::StringArray(v) => v.borrow_mut().clear(),
                Value::BooleanArray(v) => v.borrow_mut().clear(),
                Value::StructArray { items, .. } => items.borrow_mut().clear(),
                other => {
                    return Err(eval_error(
                        node_id,
                        format!(
                            "vecClear: argument must be an array/vector, got '{}'",
                            other.value_and_type_string()
                        ),
                    ))
                }
            }
            Ok(Value::Integer(0))
        }
        Builtin::VecResize => {
            let Value::Integer(n) = args[1] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "vecResize: size must be Integer, got '{}'",
                        args[1].value_and_type_string()
                    ),
                ));
            };
            if n < 0 {
                return Err(eval_error(
                    node_id,
                    format!("vecResize: size cannot be negative ({n})"),
                ));
            }
            let target = n as usize;
            match &args[0] {
                Value::IntegerArray(v) => v.borrow_mut().resize(target, 0),
                Value::RealArray(v) => v.borrow_mut().resize(target, 0.0),
                Value::StringArray(v) => v.borrow_mut().resize(target, String::new()),
                Value::BooleanArray(v) => v.borrow_mut().resize(target, false),
                Value::StructArray { type_name, items } => {
                    let mut b = items.borrow_mut();
                    if target <= b.len() {
                        b.truncate(target);
                    } else if let Some(template) = b.first().cloned() {
                        while b.len() < target {
                            b.push(std::rc::Rc::new(std::cell::RefCell::new(
                                template.borrow().deep_clone(),
                            )));
                        }
                    } else {
                        return Err(eval_error(
                            node_id,
                            format!("vecResize: cannot grow empty Struct '{type_name}' vector without template; use pushBack()"),
                        ));
                    }
                }
                other => {
                    return Err(eval_error(
                        node_id,
                        format!(
                            "vecResize: first argument must be an array/vector, got '{}'",
                            other.value_and_type_string()
                        ),
                    ))
                }
            }
            Ok(Value::Integer(n))
        }
        Builtin::VecSize => match &args[0] {
            Value::IntegerArray(v) => Ok(Value::Integer(v.borrow().len() as i32)),
            Value::RealArray(v) => Ok(Value::Integer(v.borrow().len() as i32)),
            Value::StringArray(v) => Ok(Value::Integer(v.borrow().len() as i32)),
            Value::BooleanArray(v) => Ok(Value::Integer(v.borrow().len() as i32)),
            Value::StructArray { items, .. } => Ok(Value::Integer(items.borrow().len() as i32)),
            other => Err(eval_error(
                node_id,
                format!(
                    "vecSize: argument must be an array/vector, got '{}'",
                    other.value_and_type_string()
                ),
            )),
        },
        Builtin::VecEmpty => match &args[0] {
            Value::IntegerArray(v) => Ok(Value::Boolean(v.borrow().is_empty())),
            Value::RealArray(v) => Ok(Value::Boolean(v.borrow().is_empty())),
            Value::StringArray(v) => Ok(Value::Boolean(v.borrow().is_empty())),
            Value::BooleanArray(v) => Ok(Value::Boolean(v.borrow().is_empty())),
            Value::StructArray { items, .. } => Ok(Value::Boolean(items.borrow().is_empty())),
            other => Err(eval_error(
                node_id,
                format!(
                    "vecEmpty: argument must be an array/vector, got '{}'",
                    other.value_and_type_string()
                ),
            )),
        },
        Builtin::VecFront => match &args[0] {
            Value::IntegerArray(v) => v
                .borrow()
                .first()
                .copied()
                .map(Value::Integer)
                .ok_or_else(|| eval_error(node_id, "vecFront: vector is empty")),
            Value::RealArray(v) => v
                .borrow()
                .first()
                .copied()
                .map(Value::Real)
                .ok_or_else(|| eval_error(node_id, "vecFront: vector is empty")),
            Value::StringArray(v) => v
                .borrow()
                .first()
                .cloned()
                .map(Value::String)
                .ok_or_else(|| eval_error(node_id, "vecFront: vector is empty")),
            Value::BooleanArray(v) => v
                .borrow()
                .first()
                .copied()
                .map(Value::Boolean)
                .ok_or_else(|| eval_error(node_id, "vecFront: vector is empty")),
            Value::StructArray { items, .. } => items
                .borrow()
                .first()
                .cloned()
                .map(Value::Struct)
                .ok_or_else(|| eval_error(node_id, "vecFront: vector is empty")),
            other => Err(eval_error(
                node_id,
                format!(
                    "vecFront: argument must be an array/vector, got '{}'",
                    other.value_and_type_string()
                ),
            )),
        },
        Builtin::VecBack => match &args[0] {
            Value::IntegerArray(v) => v
                .borrow()
                .last()
                .copied()
                .map(Value::Integer)
                .ok_or_else(|| eval_error(node_id, "vecBack: vector is empty")),
            Value::RealArray(v) => v
                .borrow()
                .last()
                .copied()
                .map(Value::Real)
                .ok_or_else(|| eval_error(node_id, "vecBack: vector is empty")),
            Value::StringArray(v) => v
                .borrow()
                .last()
                .cloned()
                .map(Value::String)
                .ok_or_else(|| eval_error(node_id, "vecBack: vector is empty")),
            Value::BooleanArray(v) => v
                .borrow()
                .last()
                .copied()
                .map(Value::Boolean)
                .ok_or_else(|| eval_error(node_id, "vecBack: vector is empty")),
            Value::StructArray { items, .. } => items
                .borrow()
                .last()
                .cloned()
                .map(Value::Struct)
                .ok_or_else(|| eval_error(node_id, "vecBack: vector is empty")),
            other => Err(eval_error(
                node_id,
                format!(
                    "vecBack: argument must be an array/vector, got '{}'",
                    other.value_and_type_string()
                ),
            )),
        },
        Builtin::VecAt => {
            let Value::Integer(idx) = args[1] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "vecAt: index must be Integer, got '{}'",
                        args[1].value_and_type_string()
                    ),
                ));
            };
            let check = |len: usize| -> Result<usize, FlowRunError> {
                if idx < 0 || (idx as usize) >= len {
                    Err(eval_error(
                        node_id,
                        format!("vecAt: index {idx} out of bounds (0..{len})"),
                    ))
                } else {
                    Ok(idx as usize)
                }
            };
            match &args[0] {
                Value::IntegerArray(v) => {
                    let b = v.borrow();
                    let i = check(b.len())?;
                    Ok(Value::Integer(b[i]))
                }
                Value::RealArray(v) => {
                    let b = v.borrow();
                    let i = check(b.len())?;
                    Ok(Value::Real(b[i]))
                }
                Value::StringArray(v) => {
                    let b = v.borrow();
                    let i = check(b.len())?;
                    Ok(Value::String(b[i].clone()))
                }
                Value::BooleanArray(v) => {
                    let b = v.borrow();
                    let i = check(b.len())?;
                    Ok(Value::Boolean(b[i]))
                }
                Value::StructArray { items, .. } => {
                    let b = items.borrow();
                    let i = check(b.len())?;
                    Ok(Value::Struct(b[i].clone()))
                }
                other => Err(eval_error(
                    node_id,
                    format!(
                        "vecAt: first argument must be an array/vector, got '{}'",
                        other.value_and_type_string()
                    ),
                )),
            }
        }
        Builtin::VecSort => match &args[0] {
            Value::IntegerArray(v) => {
                let mut b = v.borrow_mut();
                b.sort();
                Ok(Value::Integer(b.len() as i32))
            }
            Value::RealArray(v) => {
                let mut b = v.borrow_mut();
                b.sort_by(|a, c| a.total_cmp(c));
                Ok(Value::Integer(b.len() as i32))
            }
            Value::StringArray(v) => {
                let mut b = v.borrow_mut();
                b.sort();
                Ok(Value::Integer(b.len() as i32))
            }
            Value::BooleanArray(v) => {
                let mut b = v.borrow_mut();
                b.sort();
                Ok(Value::Integer(b.len() as i32))
            }
            other => Err(eval_error(
                node_id,
                format!(
                    "vecSort: unsupported type '{}'",
                    other.value_and_type_string()
                ),
            )),
        },
        Builtin::VecReverse => match &args[0] {
            Value::IntegerArray(v) => {
                let mut b = v.borrow_mut();
                b.reverse();
                Ok(Value::Integer(b.len() as i32))
            }
            Value::RealArray(v) => {
                let mut b = v.borrow_mut();
                b.reverse();
                Ok(Value::Integer(b.len() as i32))
            }
            Value::StringArray(v) => {
                let mut b = v.borrow_mut();
                b.reverse();
                Ok(Value::Integer(b.len() as i32))
            }
            Value::BooleanArray(v) => {
                let mut b = v.borrow_mut();
                b.reverse();
                Ok(Value::Integer(b.len() as i32))
            }
            Value::StructArray { items, .. } => {
                let mut b = items.borrow_mut();
                b.reverse();
                Ok(Value::Integer(b.len() as i32))
            }
            other => Err(eval_error(
                node_id,
                format!(
                    "vecReverse: argument must be an array/vector, got '{}'",
                    other.value_and_type_string()
                ),
            )),
        },
        Builtin::VecFind | Builtin::VecContains => {
            let needle = &args[1];
            let found: Option<usize> = match &args[0] {
                Value::IntegerArray(v) => match *needle {
                    Value::Integer(x) => v.borrow().iter().position(|&e| e == x),
                    _ => None,
                },
                Value::RealArray(v) => match *needle {
                    Value::Real(x) => v.borrow().iter().position(|&e| (e - x).abs() < 1e-12),
                    Value::Integer(x) => v
                        .borrow()
                        .iter()
                        .position(|&e| (e - (x as f64)).abs() < 1e-12),
                    _ => None,
                },
                Value::StringArray(v) => match needle {
                    Value::String(s) => v.borrow().iter().position(|e| e == s),
                    _ => None,
                },
                Value::BooleanArray(v) => match *needle {
                    Value::Boolean(x) => v.borrow().iter().position(|&e| e == x),
                    _ => None,
                },
                other => {
                    return Err(eval_error(
                        node_id,
                        format!(
                            "{name}: unsupported array/vector '{}'",
                            other.value_and_type_string()
                        ),
                    ))
                }
            };
            if builtin == Builtin::VecContains {
                Ok(Value::Boolean(found.is_some()))
            } else {
                Ok(Value::Integer(found.map(|i| i as i32).unwrap_or(-1)))
            }
        }
        Builtin::VecSwap => {
            let (Value::Integer(i), Value::Integer(j)) = (&args[1], &args[2]) else {
                return Err(eval_error(node_id, "vecSwap: indices must be Integer"));
            };
            let check = |len: usize| -> Result<(usize, usize), FlowRunError> {
                if *i < 0 || (*i as usize) >= len || *j < 0 || (*j as usize) >= len {
                    Err(eval_error(
                        node_id,
                        format!("vecSwap: index ({i}, {j}) out of bounds (0..{len})"),
                    ))
                } else {
                    Ok((*i as usize, *j as usize))
                }
            };
            match &args[0] {
                Value::IntegerArray(v) => {
                    let mut b = v.borrow_mut();
                    let (a, c) = check(b.len())?;
                    b.swap(a, c);
                    Ok(Value::Integer(b.len() as i32))
                }
                Value::RealArray(v) => {
                    let mut b = v.borrow_mut();
                    let (a, c) = check(b.len())?;
                    b.swap(a, c);
                    Ok(Value::Integer(b.len() as i32))
                }
                Value::StringArray(v) => {
                    let mut b = v.borrow_mut();
                    let (a, c) = check(b.len())?;
                    b.swap(a, c);
                    Ok(Value::Integer(b.len() as i32))
                }
                Value::BooleanArray(v) => {
                    let mut b = v.borrow_mut();
                    let (a, c) = check(b.len())?;
                    b.swap(a, c);
                    Ok(Value::Integer(b.len() as i32))
                }
                Value::StructArray { items, .. } => {
                    let mut b = items.borrow_mut();
                    let (a, c) = check(b.len())?;
                    b.swap(a, c);
                    Ok(Value::Integer(b.len() as i32))
                }
                other => Err(eval_error(
                    node_id,
                    format!(
                        "vecSwap: first argument must be an array/vector, got '{}'",
                        other.value_and_type_string()
                    ),
                )),
            }
        }
        Builtin::VecSum => match &args[0] {
            Value::IntegerArray(v) => Ok(Value::Integer(
                v.borrow().iter().copied().fold(0i32, i32::wrapping_add),
            )),
            Value::RealArray(v) => Ok(Value::Real(v.borrow().iter().copied().sum())),
            other => Err(eval_error(
                node_id,
                format!(
                    "vecSum: expected numeric vector, got '{}'",
                    other.value_and_type_string()
                ),
            )),
        },
        Builtin::VecMin => match &args[0] {
            Value::IntegerArray(v) => v
                .borrow()
                .iter()
                .copied()
                .min()
                .map(Value::Integer)
                .ok_or_else(|| eval_error(node_id, "vecMin: vector is empty")),
            Value::RealArray(v) => v
                .borrow()
                .iter()
                .copied()
                .min_by(|a, b| a.total_cmp(b))
                .map(Value::Real)
                .ok_or_else(|| eval_error(node_id, "vecMin: vector is empty")),
            Value::StringArray(v) => v
                .borrow()
                .iter()
                .min()
                .cloned()
                .map(Value::String)
                .ok_or_else(|| eval_error(node_id, "vecMin: vector is empty")),
            other => Err(eval_error(
                node_id,
                format!(
                    "vecMin: unsupported type '{}'",
                    other.value_and_type_string()
                ),
            )),
        },
        Builtin::VecMax => match &args[0] {
            Value::IntegerArray(v) => v
                .borrow()
                .iter()
                .copied()
                .max()
                .map(Value::Integer)
                .ok_or_else(|| eval_error(node_id, "vecMax: vector is empty")),
            Value::RealArray(v) => v
                .borrow()
                .iter()
                .copied()
                .max_by(|a, b| a.total_cmp(b))
                .map(Value::Real)
                .ok_or_else(|| eval_error(node_id, "vecMax: vector is empty")),
            Value::StringArray(v) => v
                .borrow()
                .iter()
                .max()
                .cloned()
                .map(Value::String)
                .ok_or_else(|| eval_error(node_id, "vecMax: vector is empty")),
            other => Err(eval_error(
                node_id,
                format!(
                    "vecMax: unsupported type '{}'",
                    other.value_and_type_string()
                ),
            )),
        },
        Builtin::VecJoin => {
            let Value::String(sep) = &args[1] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "vecJoin: separator must be String, got '{}'",
                        args[1].value_and_type_string()
                    ),
                ));
            };
            let joined = match &args[0] {
                Value::IntegerArray(v) => v
                    .borrow()
                    .iter()
                    .map(|x| x.to_string())
                    .collect::<Vec<_>>()
                    .join(sep),
                Value::RealArray(v) => v
                    .borrow()
                    .iter()
                    .map(|x| x.to_string())
                    .collect::<Vec<_>>()
                    .join(sep),
                Value::StringArray(v) => v.borrow().join(sep),
                Value::BooleanArray(v) => v
                    .borrow()
                    .iter()
                    .map(|x| x.to_string())
                    .collect::<Vec<_>>()
                    .join(sep),
                Value::StructArray { items, .. } => items
                    .borrow()
                    .iter()
                    .map(|sv| Value::Struct(sv.clone()).value_string())
                    .collect::<Vec<_>>()
                    .join(sep),
                other => {
                    return Err(eval_error(
                        node_id,
                        format!(
                            "vecJoin: first argument must be an array/vector, got '{}'",
                            other.value_and_type_string()
                        ),
                    ))
                }
            };
            Ok(Value::String(joined))
        }
        Builtin::VecSortDesc => match &args[0] {
            Value::IntegerArray(v) => {
                let mut b = v.borrow_mut();
                b.sort_by(|a, c| c.cmp(a));
                Ok(Value::Integer(b.len() as i32))
            }
            Value::RealArray(v) => {
                let mut b = v.borrow_mut();
                b.sort_by(|a, c| c.total_cmp(a));
                Ok(Value::Integer(b.len() as i32))
            }
            Value::StringArray(v) => {
                let mut b = v.borrow_mut();
                b.sort_by(|a, c| c.cmp(a));
                Ok(Value::Integer(b.len() as i32))
            }
            Value::BooleanArray(v) => {
                let mut b = v.borrow_mut();
                b.sort_by(|a, c| c.cmp(a));
                Ok(Value::Integer(b.len() as i32))
            }
            other => Err(eval_error(
                node_id,
                format!(
                    "vecSortDesc: unsupported type '{}'",
                    other.value_and_type_string()
                ),
            )),
        },
        Builtin::VecSortBy | Builtin::VecSortByDesc => {
            let desc = builtin == Builtin::VecSortByDesc;
            let Value::String(field_name) = &args[1] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "{name}: field name must be String, got '{}'",
                        args[1].value_and_type_string()
                    ),
                ));
            };
            let Value::StructArray { type_name, items } = &args[0] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "{name}: first argument must be Struct[], got '{}'",
                        args[0].value_and_type_string()
                    ),
                ));
            };
            let mut b = items.borrow_mut();
            if let Some(first) = b.first() {
                if !first.borrow().fields.iter().any(|(k, _)| k == field_name) {
                    return Err(eval_error(
                        node_id,
                        format!("{name}: Struct '{type_name}' has no field '{field_name}'"),
                    ));
                }
            }
            b.sort_by(|ra, rb| {
                let fa = ra
                    .borrow()
                    .fields
                    .iter()
                    .find(|(k, _)| k == field_name)
                    .map(|(_, v)| v.clone());
                let fb = rb
                    .borrow()
                    .fields
                    .iter()
                    .find(|(k, _)| k == field_name)
                    .map(|(_, v)| v.clone());
                let ord = match (fa, fb) {
                    (Some(Value::Integer(a)), Some(Value::Integer(c))) => a.cmp(&c),
                    (Some(Value::Real(a)), Some(Value::Real(c))) => a.total_cmp(&c),
                    (Some(Value::String(a)), Some(Value::String(c))) => a.cmp(&c),
                    (Some(Value::Boolean(a)), Some(Value::Boolean(c))) => a.cmp(&c),
                    _ => std::cmp::Ordering::Equal,
                };
                if desc {
                    ord.reverse()
                } else {
                    ord
                }
            });
            Ok(Value::Integer(b.len() as i32))
        }
        Builtin::VecFindBy => {
            let Value::String(field_name) = &args[1] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "vecFindBy: field name must be String, got '{}'",
                        args[1].value_and_type_string()
                    ),
                ));
            };
            let needle = &args[2];
            let Value::StructArray { type_name, items } = &args[0] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "vecFindBy: first argument must be Struct[], got '{}'",
                        args[0].value_and_type_string()
                    ),
                ));
            };
            let b = items.borrow();
            if let Some(first) = b.first() {
                if !first.borrow().fields.iter().any(|(k, _)| k == field_name) {
                    return Err(eval_error(
                        node_id,
                        format!("vecFindBy: Struct '{type_name}' has no field '{field_name}'"),
                    ));
                }
            }
            let pos = b.iter().position(|sv| {
                sv.borrow()
                    .fields
                    .iter()
                    .find(|(k, _)| k == field_name)
                    .map(|(_, v)| match (v, needle) {
                        (Value::Real(a), Value::Integer(c)) => (a - (*c as f64)).abs() < 1e-12,
                        (Value::Integer(a), Value::Real(c)) => ((*a as f64) - c).abs() < 1e-12,
                        (Value::Real(a), Value::Real(c)) => (a - c).abs() < 1e-12,
                        _ => v == needle,
                    })
                    .unwrap_or(false)
            });
            Ok(Value::Integer(pos.map(|i| i as i32).unwrap_or(-1)))
        }
        Builtin::VecAvg => match &args[0] {
            Value::IntegerArray(v) => {
                let b = v.borrow();
                if b.is_empty() {
                    return Err(eval_error(node_id, "vecAvg: vector is empty"));
                }
                let sum: f64 = b.iter().map(|&x| x as f64).sum();
                Ok(Value::Real(sum / (b.len() as f64)))
            }
            Value::RealArray(v) => {
                let b = v.borrow();
                if b.is_empty() {
                    return Err(eval_error(node_id, "vecAvg: vector is empty"));
                }
                let sum: f64 = b.iter().copied().sum();
                Ok(Value::Real(sum / (b.len() as f64)))
            }
            other => Err(eval_error(
                node_id,
                format!(
                    "vecAvg: expected numeric vector, got '{}'",
                    other.value_and_type_string()
                ),
            )),
        },
        // --- <stack> (LIFO) & <queue> (FIFO) ---
        Builtin::StackPush | Builtin::QueuePush => call_builtin(node_id, "pushBack", args, rng),
        Builtin::StackPop => call_builtin(node_id, "popBack", args, rng)
            .map_err(|_| eval_error(node_id, "stackPop: stack is empty or invalid")),
        Builtin::StackTop => call_builtin(node_id, "vecBack", args, rng)
            .map_err(|_| eval_error(node_id, "stackTop: stack is empty or invalid")),
        Builtin::StackSize | Builtin::QueueSize => call_builtin(node_id, "vecSize", args, rng),
        Builtin::StackEmpty | Builtin::QueueEmpty => call_builtin(node_id, "vecEmpty", args, rng),
        Builtin::QueuePop => {
            let zero = Value::Integer(0);
            call_builtin(node_id, "vecErase", &[args[0].clone(), zero], rng)
                .map_err(|_| eval_error(node_id, "queuePop: queue is empty or invalid"))
        }
        Builtin::QueueFront => call_builtin(node_id, "vecFront", args, rng)
            .map_err(|_| eval_error(node_id, "queueFront: queue is empty or invalid")),
        Builtin::QueueBack => call_builtin(node_id, "vecBack", args, rng)
            .map_err(|_| eval_error(node_id, "queueBack: queue is empty or invalid")),
        // --- <map> (Dictionary: key -> Value) ---
        Builtin::MapSet => {
            let Value::Map(entries) = &args[0] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "mapSet: first argument must be Map, got '{}'",
                        args[0].value_and_type_string()
                    ),
                ));
            };
            let key = args[1].value_string();
            let val = args[2].deep_clone_struct();
            let mut b = entries.borrow_mut();
            if let Some((_, slot)) = b.iter_mut().find(|(k, _)| k == &key) {
                *slot = val;
            } else {
                b.push((key, val));
            }
            Ok(Value::Integer(b.len() as i32))
        }
        Builtin::MapGet => {
            let Value::Map(entries) = &args[0] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "mapGet: first argument must be Map, got '{}'",
                        args[0].value_and_type_string()
                    ),
                ));
            };
            let key = args[1].value_string();
            entries
                .borrow()
                .iter()
                .find(|(k, _)| k == &key)
                .map(|(_, v)| v.clone())
                .ok_or_else(|| eval_error(node_id, format!("mapGet: key '{key}' not found in Map")))
        }
        Builtin::MapGetOr => {
            let Value::Map(entries) = &args[0] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "mapGetOr: first argument must be Map, got '{}'",
                        args[0].value_and_type_string()
                    ),
                ));
            };
            let key = args[1].value_string();
            let val = entries
                .borrow()
                .iter()
                .find(|(k, _)| k == &key)
                .map(|(_, v)| v.clone())
                .unwrap_or_else(|| args[2].clone());
            Ok(val)
        }
        Builtin::MapHas => {
            let Value::Map(entries) = &args[0] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "mapHas: first argument must be Map, got '{}'",
                        args[0].value_and_type_string()
                    ),
                ));
            };
            let key = args[1].value_string();
            Ok(Value::Boolean(
                entries.borrow().iter().any(|(k, _)| k == &key),
            ))
        }
        Builtin::MapDel => {
            let Value::Map(entries) = &args[0] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "mapDel: first argument must be Map, got '{}'",
                        args[0].value_and_type_string()
                    ),
                ));
            };
            let key = args[1].value_string();
            let mut b = entries.borrow_mut();
            if let Some(pos) = b.iter().position(|(k, _)| k == &key) {
                b.remove(pos);
                Ok(Value::Boolean(true))
            } else {
                Ok(Value::Boolean(false))
            }
        }
        Builtin::MapClear => {
            let Value::Map(entries) = &args[0] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "mapClear: argument must be Map, got '{}'",
                        args[0].value_and_type_string()
                    ),
                ));
            };
            entries.borrow_mut().clear();
            Ok(Value::Integer(0))
        }
        Builtin::MapSize => {
            let Value::Map(entries) = &args[0] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "mapSize: argument must be Map, got '{}'",
                        args[0].value_and_type_string()
                    ),
                ));
            };
            Ok(Value::Integer(entries.borrow().len() as i32))
        }
        Builtin::MapKeys => {
            let Value::Map(entries) = &args[0] else {
                return Err(eval_error(
                    node_id,
                    format!(
                        "mapKeys: argument must be Map, got '{}'",
                        args[0].value_and_type_string()
                    ),
                ));
            };
            let keys: Vec<String> = entries.borrow().iter().map(|(k, _)| k.clone()).collect();
            Ok(Value::string_array(keys))
        }
    }
}

/// Element type of an array or matrix value, used when declaring from input.
pub fn element_type(value: &Value) -> ExpressionType {
    value.tpe().element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expression::parse_expression;

    fn setup() -> (SymbolTable, Rng) {
        let mut symbols = SymbolTable::new();
        symbols
            .add_var("n", "a", ExpressionType::Integer, Some(Value::Integer(7)))
            .unwrap();
        symbols
            .add_var("n", "b", ExpressionType::Integer, Some(Value::Integer(2)))
            .unwrap();
        symbols
            .add_var("n", "r", ExpressionType::Real, Some(Value::Real(1.5)))
            .unwrap();
        symbols
            .add_var(
                "n",
                "s",
                ExpressionType::String,
                Some(Value::String("hi".into())),
            )
            .unwrap();
        symbols
            .add_var(
                "n",
                "arr",
                ExpressionType::IntegerArray,
                Some(Value::int_array(vec![10, 20, 30])),
            )
            .unwrap();
        (symbols, Rng::new(42))
    }

    fn eval(src: &str, symbols: &SymbolTable, rng: &mut Rng) -> Result<Value, FlowRunError> {
        let expr = parse_expression("n1", src)?;
        eval_expression("n1", &expr, symbols, rng)
    }

    #[test]
    fn evaluates_arithmetic_with_integer_semantics() {
        let (symbols, mut rng) = setup();
        assert_eq!(
            eval("a + b * 3", &symbols, &mut rng).unwrap(),
            Value::Integer(13)
        );
        assert_eq!(
            eval("(a + b) * 3", &symbols, &mut rng).unwrap(),
            Value::Integer(27)
        );
        assert_eq!(
            eval("a / b", &symbols, &mut rng).unwrap(),
            Value::Integer(3)
        );
        assert_eq!(
            eval("a % b", &symbols, &mut rng).unwrap(),
            Value::Integer(1)
        );
        assert_eq!(eval("-a", &symbols, &mut rng).unwrap(), Value::Integer(-7));
    }

    #[test]
    fn promotes_integer_to_real_in_mixed_arithmetic() {
        let (symbols, mut rng) = setup();
        assert_eq!(eval("r + 1", &symbols, &mut rng).unwrap(), Value::Real(2.5));
        assert_eq!(
            eval("r * a", &symbols, &mut rng).unwrap(),
            Value::Real(10.5)
        );
        // A comparison always compares as Real.
        assert_eq!(
            eval("a > r", &symbols, &mut rng).unwrap(),
            Value::Boolean(true)
        );
    }

    #[test]
    fn concatenates_strings_with_plus() {
        let (symbols, mut rng) = setup();
        assert_eq!(
            eval(r#"s + "!" + a"#, &symbols, &mut rng).unwrap(),
            Value::String("hi!7".into())
        );
    }

    #[test]
    fn rejects_string_subtraction() {
        let (symbols, mut rng) = setup();
        let err = eval(r#"s - "x""#, &symbols, &mut rng).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Type error: Cannot subtract Strings (node n1)"
        );
    }

    #[test]
    fn rejects_integer_division_by_zero() {
        let (symbols, mut rng) = setup();
        let err = eval("a / 0", &symbols, &mut rng).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Type error: Division by zero 7 / 0 (node n1)"
        );
        // Real division by zero is IEEE infinity, as in Scala Double.
        let real = eval("r / 0.0", &symbols, &mut rng).unwrap();
        assert!(matches!(real, Value::Real(v) if v.is_infinite()));
    }

    #[test]
    fn evaluates_boolean_operators() {
        let (symbols, mut rng) = setup();
        assert_eq!(
            eval("a > 5 && b < 3", &symbols, &mut rng).unwrap(),
            Value::Boolean(true)
        );
        assert_eq!(
            eval("a < 5 || b < 3", &symbols, &mut rng).unwrap(),
            Value::Boolean(true)
        );
        assert_eq!(
            eval("!(a > 5)", &symbols, &mut rng).unwrap(),
            Value::Boolean(false)
        );
    }

    #[test]
    fn indexes_arrays_and_reports_bounds() {
        let (symbols, mut rng) = setup();
        assert_eq!(
            eval("arr[1]", &symbols, &mut rng).unwrap(),
            Value::Integer(20)
        );
        let err = eval("arr[3]", &symbols, &mut rng).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Type error: Array index out of bounds: '3' (0..2) (node n1)"
        );
    }

    #[test]
    fn calls_math_builtins() {
        let (symbols, mut rng) = setup();
        assert_eq!(
            eval("abs(-3)", &symbols, &mut rng).unwrap(),
            Value::Integer(3)
        );
        assert_eq!(
            eval("sqrt(9)", &symbols, &mut rng).unwrap(),
            Value::Real(3.0)
        );
        assert_eq!(
            eval("pow(2, 10)", &symbols, &mut rng).unwrap(),
            Value::Integer(1024)
        );
        assert_eq!(
            eval("floor(2.9)", &symbols, &mut rng).unwrap(),
            Value::Real(2.0)
        );
        assert_eq!(
            eval("ceil(2.1)", &symbols, &mut rng).unwrap(),
            Value::Real(3.0)
        );
        assert_eq!(
            eval("real2int(2.9)", &symbols, &mut rng).unwrap(),
            Value::Integer(2)
        );
    }

    #[test]
    fn calls_string_and_array_builtins() {
        let (symbols, mut rng) = setup();
        assert_eq!(
            eval("length(s)", &symbols, &mut rng).unwrap(),
            Value::Integer(2)
        );
        assert_eq!(
            eval("length(arr)", &symbols, &mut rng).unwrap(),
            Value::Integer(3)
        );
        assert_eq!(
            eval("charAt(s, 1)", &symbols, &mut rng).unwrap(),
            Value::String("i".into())
        );
        assert_eq!(
            eval(r#"string2int("123")"#, &symbols, &mut rng).unwrap(),
            Value::Integer(123)
        );
    }

    #[test]
    fn reports_wrong_argument_counts_like_the_original() {
        let (symbols, mut rng) = setup();
        let err = eval("sqrt(1, 2)", &symbols, &mut rng).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Type error: Wrong number of arguments in function sqrt, expected 1 but got 2 (node n1)"
        );
    }

    #[test]
    fn random_int_stays_in_range_and_is_reproducible() {
        let (symbols, _) = setup();
        let mut rng1 = Rng::new(7);
        let mut rng2 = Rng::new(7);
        for _ in 0..50 {
            let a = eval("randomInt(10)", &symbols, &mut rng1).unwrap();
            let b = eval("randomInt(10)", &symbols, &mut rng2).unwrap();
            assert_eq!(a, b);
            let Value::Integer(v) = a else {
                panic!("not an integer")
            };
            assert!((0..10).contains(&v));
        }
    }

    #[test]
    fn evaluates_and_and_or_with_short_circuiting() {
        let (symbols, mut rng) = setup();
        assert_eq!(
            eval("(a > 5) && (b < 5)", &symbols, &mut rng).unwrap(),
            Value::Boolean(true)
        );
        assert_eq!(
            eval("(a > 5) && (b > 5)", &symbols, &mut rng).unwrap(),
            Value::Boolean(false)
        );
        assert_eq!(
            eval("(a < 5) && (b < 5)", &symbols, &mut rng).unwrap(),
            Value::Boolean(false)
        );
        // Short-circuit: RHS division by zero must NOT be evaluated.
        assert_eq!(
            eval("(a < 5) && (1 / 0 == 0)", &symbols, &mut rng).unwrap(),
            Value::Boolean(false)
        );
        assert_eq!(
            eval("(a > 5) || (1 / 0 == 0)", &symbols, &mut rng).unwrap(),
            Value::Boolean(true)
        );
    }

    #[test]
    fn evaluates_ctime_and_extended_cpp_stdlib_builtins() {
        let (symbols, mut rng) = setup();
        // <ctime>
        let Value::Real(c1) = eval("clock()", &symbols, &mut rng).unwrap() else {
            panic!("clock() should return Real");
        };
        let Value::Real(cps) = eval("clocksPerSec()", &symbols, &mut rng).unwrap() else {
            panic!("clocksPerSec() should return Real");
        };
        assert_eq!(cps, CLOCKS_PER_SEC);
        assert!(c1 >= 0.0);
        let Value::Real(ts) = eval("time()", &symbols, &mut rng).unwrap() else {
            panic!("time() should return Real");
        };
        assert!(ts > 1_700_000_000.0);
        assert_eq!(
            eval("difftime(10.5, 4.0)", &symbols, &mut rng).unwrap(),
            Value::Real(6.5)
        );
        let Value::Real(ms) = eval("nowMs()", &symbols, &mut rng).unwrap() else {
            panic!("nowMs() should return Real");
        };
        assert!(ms >= 0.0);
        let Value::Real(us) = eval("nowUs()", &symbols, &mut rng).unwrap() else {
            panic!("nowUs() should return Real");
        };
        assert!(us >= 0.0);
        assert!(matches!(
            eval("elapsedMs(0)", &symbols, &mut rng).unwrap(),
            Value::Real(v) if v >= 0.0
        ));
        assert!(matches!(
            eval("elapsedSec(0)", &symbols, &mut rng).unwrap(),
            Value::Real(v) if v >= 0.0
        ));

        // <cmath>
        assert_eq!(
            eval("round(2.6)", &symbols, &mut rng).unwrap(),
            Value::Real(3.0)
        );
        assert_eq!(
            eval("trunc(-2.9)", &symbols, &mut rng).unwrap(),
            Value::Real(-2.0)
        );
        assert_eq!(
            eval("cbrt(27)", &symbols, &mut rng).unwrap(),
            Value::Real(3.0)
        );
        assert_eq!(
            eval("hypot(3, 4)", &symbols, &mut rng).unwrap(),
            Value::Real(5.0)
        );
        assert_eq!(
            eval("fmod(5.5, 2.0)", &symbols, &mut rng).unwrap(),
            Value::Real(1.5)
        );

        // <algorithm> & <numeric>
        assert_eq!(
            eval("min(10, 4)", &symbols, &mut rng).unwrap(),
            Value::Integer(4)
        );
        assert_eq!(
            eval("max(10, 4)", &symbols, &mut rng).unwrap(),
            Value::Integer(10)
        );
        assert_eq!(
            eval("clamp(150, 0, 100)", &symbols, &mut rng).unwrap(),
            Value::Integer(100)
        );
        assert_eq!(
            eval("gcd(48, 18)", &symbols, &mut rng).unwrap(),
            Value::Integer(6)
        );
        assert_eq!(
            eval("lcm(12, 18)", &symbols, &mut rng).unwrap(),
            Value::Integer(36)
        );

        // <cstdlib>
        let Value::Integer(rr) = eval("randomRange(5, 10)", &symbols, &mut rng).unwrap() else {
            panic!("randomRange should return Integer");
        };
        assert!((5..=10).contains(&rr));
        let Value::Real(rf) = eval("randomReal()", &symbols, &mut rng).unwrap() else {
            panic!("randomReal should return Real");
        };
        assert!((0.0..1.0).contains(&rf));

        // <string>
        assert_eq!(
            eval(r#"substring("FlowRun", 0, 4)"#, &symbols, &mut rng).unwrap(),
            Value::String("Flow".into())
        );
        assert_eq!(
            eval(r#"indexOf("algoritma", "rit")"#, &symbols, &mut rng).unwrap(),
            Value::Integer(4)
        );
        assert_eq!(
            eval(r#"contains("Merge Sort", "Sort")"#, &symbols, &mut rng).unwrap(),
            Value::Boolean(true)
        );
        assert_eq!(
            eval(r#"toUpper("abc")"#, &symbols, &mut rng).unwrap(),
            Value::String("ABC".into())
        );
        assert_eq!(
            eval(r#"toLower("ABC")"#, &symbols, &mut rng).unwrap(),
            Value::String("abc".into())
        );
        assert_eq!(
            eval(r#"trim("  hi  ")"#, &symbols, &mut rng).unwrap(),
            Value::String("hi".into())
        );
        assert_eq!(
            eval(r#"replace("a-b-c", "-", ", ")"#, &symbols, &mut rng).unwrap(),
            Value::String("a, b, c".into())
        );

        // Konversi & <iomanip>
        assert_eq!(
            eval("int2real(5)", &symbols, &mut rng).unwrap(),
            Value::Real(5.0)
        );
        assert_eq!(
            eval("int2string(42)", &symbols, &mut rng).unwrap(),
            Value::String("42".into())
        );
        assert_eq!(
            eval("real2string(3.5)", &symbols, &mut rng).unwrap(),
            Value::String("3.5".into())
        );
        assert_eq!(
            eval(r#"string2real("2.75")"#, &symbols, &mut rng).unwrap(),
            Value::Real(2.75)
        );
        assert_eq!(
            eval("bool2string(true)", &symbols, &mut rng).unwrap(),
            Value::String("true".into())
        );
        assert_eq!(
            eval("fixed(3.1415926, 4)", &symbols, &mut rng).unwrap(),
            Value::String("3.1416".into())
        );
    }
}
