//! `codegen/PythonGenerator.scala`.

use crate::{CodeGen, Gen};
use flowrun_core::{
    Atom, Builtin, Expression, ExpressionType, Factor, Function, Statement, Term, Token, TokenType,
    Unary,
};

pub struct Python;

impl CodeGen for Python {
    fn gen_token(&self, token: &Token) -> String {
        match token.tpe {
            TokenType::True => "True".to_string(),
            TokenType::False => "False".to_string(),
            TokenType::Not => "not".to_string(),
            TokenType::And => "and".to_string(),
            TokenType::Or => "or".to_string(),
            _ => token.text.clone(),
        }
    }

    fn gen_term(&self, g: &mut Gen<'_>, term: &Term) -> String {
        let has_plus = term.factors.iter().any(|f| f.op.tpe == TokenType::Plus);
        let is_str_concat = has_plus
            && (is_string_factor(g, &term.factor)
                || term.factors.iter().any(|f| is_string_factor(g, &f.factor)));
        if !is_str_concat {
            let mut parts = vec![self.gen_factor(g, &term.factor)];
            for f in &term.factors {
                parts.push(format!("{} {}", f.op.text, self.gen_factor(g, &f.factor)));
            }
            return parts.join(" ");
        }
        let wrap = |code: String, is_str: bool| -> String {
            if is_str {
                code
            } else {
                format!("str({code})")
            }
        };
        let mut parts = vec![wrap(
            self.gen_factor(g, &term.factor),
            is_string_factor(g, &term.factor),
        )];
        for f in &term.factors {
            let rendered = wrap(
                self.gen_factor(g, &f.factor),
                is_string_factor(g, &f.factor),
            );
            parts.push(format!("{} {}", f.op.text, rendered));
        }
        parts.join(" ")
    }

    fn generate(&self, g: &mut Gen<'_>) -> Result<(), String> {
        g.add_line("import math");
        let uses_random = crate::ProgramExt::uses_builtin(g.program, Builtin::RandomInteger);
        if uses_random {
            g.add_line("from random import randrange");
        }
        if crate::ProgramExt::uses_any_builtin(
            g.program,
            &[Builtin::RandomRange, Builtin::RandomReal],
        ) {
            g.add_line("import random");
        }
        if crate::ProgramExt::uses_any_builtin(
            g.program,
            &[
                Builtin::Clock,
                Builtin::ClocksPerSec,
                Builtin::Time,
                Builtin::DiffTime,
                Builtin::NowMs,
                Builtin::NowUs,
                Builtin::ElapsedMs,
                Builtin::ElapsedSec,
            ],
        ) {
            g.add_line("import time");
        }
        if !g.program.structs.is_empty() {
            g.add_line("from dataclasses import dataclass, field");
            let structs = g.program.structs.clone();
            for s in &structs {
                g.add_empty_line();
                g.add_line("@dataclass");
                g.add_line(&format!("class {}:", s.name));
                g.incr_indent();
                if s.fields.is_empty() {
                    g.add_line("pass");
                } else {
                    for f in &s.fields {
                        let line = match f.tpe {
                            ExpressionType::Integer => format!("{}: int = 0", f.name),
                            ExpressionType::Real => format!("{}: float = 0.0", f.name),
                            ExpressionType::String => format!("{}: str = \"\"", f.name),
                            ExpressionType::Boolean => format!("{}: bool = False", f.name),
                            ExpressionType::Struct => {
                                let sn = f.struct_name.as_deref().unwrap_or("object");
                                format!("{}: {sn} = field(default_factory={sn})", f.name)
                            }
                            _ => format!("{} = None", f.name),
                        };
                        g.add_line(&line);
                    }
                }
                g.decr_indent();
            }
        }
        let funcs: Vec<Function> = g.program.functions.clone();
        for function in &funcs {
            gen_function(self, g, function)?;
        }
        g.add_empty_line();
        gen_main(self, g)?;
        Ok(())
    }

    fn predef_fun(&self, builtin: Builtin, args: &[String]) -> String {
        let a = |i: usize| args.get(i).cloned().unwrap_or_default();
        match builtin {
            Builtin::Abs => format!("math.fabs({})", a(0)),
            Builtin::Floor => format!("math.floor({})", a(0)),
            Builtin::Ceil => format!("math.ceil({})", a(0)),
            Builtin::RandomInteger => format!("randrange({})", a(0)),
            Builtin::Sin => format!("math.sin({})", a(0)),
            Builtin::Cos => format!("math.cos({})", a(0)),
            Builtin::Tan => format!("math.tan({})", a(0)),
            Builtin::Ln => format!("math.log({})", a(0)),
            Builtin::Log10 => format!("math.log10({})", a(0)),
            Builtin::Log2 => format!("math.log2({})", a(0)),
            Builtin::Sqrt => format!("sqrt({})", a(0)),
            Builtin::Pow => format!("pow({}, {})", a(0), a(1)),
            Builtin::Length => format!("len({})", a(0)),
            Builtin::CharAt => format!("{}[{}]", a(0), a(1)),
            Builtin::RealToInteger => format!("int({})", a(0)),
            Builtin::StringToInteger => format!("int({})", a(0)),
            Builtin::ReadInput => "input()".to_string(),
            Builtin::ClearOutput => "print(\"\\033[H\\033[J\", end=\"\")".to_string(),
            Builtin::NumRows => format!("len({})", a(0)),
            Builtin::NumCols => format!("len({}[0])", a(0)),
            // <ctime>
            Builtin::Clock => "(time.perf_counter() * 1000000.0)".to_string(),
            Builtin::ClocksPerSec => "1000000.0".to_string(),
            Builtin::Time => "time.time()".to_string(),
            Builtin::DiffTime => format!("({} - {})", a(0), a(1)),
            Builtin::NowMs => "(time.perf_counter() * 1000.0)".to_string(),
            Builtin::NowUs => "(time.perf_counter() * 1000000.0)".to_string(),
            Builtin::ElapsedMs => format!("((time.perf_counter() * 1000.0) - ({}))", a(0)),
            Builtin::ElapsedSec => {
                format!(
                    "(((time.perf_counter() * 1000000.0) - ({})) / 1000000.0)",
                    a(0)
                )
            }
            // <cmath>
            Builtin::Round => format!("round({})", a(0)),
            Builtin::Trunc => format!("math.trunc({})", a(0)),
            Builtin::Cbrt => format!("math.cbrt({})", a(0)),
            Builtin::Exp => format!("math.exp({})", a(0)),
            Builtin::Hypot => format!("math.hypot({}, {})", a(0), a(1)),
            Builtin::Asin => format!("math.asin({})", a(0)),
            Builtin::Acos => format!("math.acos({})", a(0)),
            Builtin::Atan => format!("math.atan({})", a(0)),
            Builtin::Atan2 => format!("math.atan2({}, {})", a(0), a(1)),
            Builtin::Fmod => format!("math.fmod({}, {})", a(0), a(1)),
            // <algorithm> & <numeric>
            Builtin::Min => format!("min({}, {})", a(0), a(1)),
            Builtin::Max => format!("max({}, {})", a(0), a(1)),
            Builtin::Clamp => format!("max({}, min({}, {}))", a(1), a(0), a(2)),
            Builtin::Gcd => format!("math.gcd({}, {})", a(0), a(1)),
            Builtin::Lcm => format!("math.lcm({}, {})", a(0), a(1)),
            // <cstdlib>
            Builtin::RandomRange => format!("random.randint({}, {})", a(0), a(1)),
            Builtin::RandomReal => "random.random()".to_string(),
            // <string>
            Builtin::Substring => format!("{}[{}:{}]", a(0), a(1), a(2)),
            Builtin::IndexOf => format!("{}.find({})", a(0), a(1)),
            Builtin::Contains => format!("({} in {})", a(1), a(0)),
            Builtin::ToUpper => format!("{}.upper()", a(0)),
            Builtin::ToLower => format!("{}.lower()", a(0)),
            Builtin::Trim => format!("{}.strip()", a(0)),
            Builtin::Replace => format!("{}.replace({}, {})", a(0), a(1), a(2)),
            // Konversi & <iomanip>
            Builtin::IntToReal => format!("float({})", a(0)),
            Builtin::IntToString => format!("str({})", a(0)),
            Builtin::RealToString => format!("str({})", a(0)),
            Builtin::StringToReal => format!("float({})", a(0)),
            Builtin::BoolToString => format!("str({}).lower()", a(0)),
            Builtin::Fixed => format!("f\"{{{}:.{{{}}}f}}\"", a(0), a(1)),
            // <vector>
            Builtin::PushBack => format!("{}.append({})", a(0), a(1)),
            Builtin::PopBack => format!("{}.pop()", a(0)),
            Builtin::VecInsert => format!("{}.insert({}, {})", a(0), a(1), a(2)),
            Builtin::VecErase => format!("{}.pop({})", a(0), a(1)),
            Builtin::VecClear => format!("{}.clear()", a(0)),
            Builtin::VecResize => format!(
                "{v}[:] = ({v} + [0] * max(0, ({n}) - len({v})))[:({n})]",
                v = a(0),
                n = a(1)
            ),
            Builtin::VecSize => format!("len({})", a(0)),
            Builtin::VecEmpty => format!("(len({}) == 0)", a(0)),
            Builtin::VecFront => format!("{}[0]", a(0)),
            Builtin::VecBack => format!("{}[-1]", a(0)),
            Builtin::VecAt => format!("{}[{}]", a(0), a(1)),
            Builtin::VecSort => format!("{}.sort()", a(0)),
            Builtin::VecReverse => format!("{}.reverse()", a(0)),
            Builtin::VecFind => {
                format!("({v}.index({x}) if {x} in {v} else -1)", v = a(0), x = a(1))
            }
            Builtin::VecContains => format!("({} in {})", a(1), a(0)),
            Builtin::VecSwap => format!(
                "{v}[{i}], {v}[{j}] = {v}[{j}], {v}[{i}]",
                v = a(0),
                i = a(1),
                j = a(2)
            ),
            Builtin::VecSum => format!("sum({})", a(0)),
            Builtin::VecMin => format!("min({})", a(0)),
            Builtin::VecMax => format!("max({})", a(0)),
            Builtin::VecJoin => format!("{}.join(map(str, {}))", a(1), a(0)),
            Builtin::VecSortDesc => format!("{}.sort(reverse=True)", a(0)),
            Builtin::VecSortBy => format!("{}.sort(key=lambda _x: getattr(_x, {}))", a(0), a(1)),
            Builtin::VecSortByDesc => format!(
                "{}.sort(key=lambda _x: getattr(_x, {}), reverse=True)",
                a(0),
                a(1)
            ),
            Builtin::VecFindBy => format!(
                "next((i for i, _x in enumerate({}) if getattr(_x, {}) == {}), -1)",
                a(0),
                a(1),
                a(2)
            ),
            Builtin::VecAvg => format!("(sum({v}) / len({v}))", v = a(0)),
            Builtin::StackPush | Builtin::QueuePush => format!("{}.append({})", a(0), a(1)),
            Builtin::StackPop => format!("{}.pop()", a(0)),
            Builtin::StackTop | Builtin::QueueBack => format!("{}[-1]", a(0)),
            Builtin::StackSize | Builtin::QueueSize => format!("len({})", a(0)),
            Builtin::StackEmpty | Builtin::QueueEmpty => format!("(len({}) == 0)", a(0)),
            Builtin::QueuePop => format!("{}.pop(0)", a(0)),
            Builtin::QueueFront => format!("{}[0]", a(0)),
            Builtin::MapSet => format!("{}.__setitem__(str({}), {})", a(0), a(1), a(2)),
            Builtin::MapGet => format!("{}[str({})]", a(0), a(1)),
            Builtin::MapGetOr => format!("{}.get(str({}), {})", a(0), a(1), a(2)),
            Builtin::MapHas => format!("(str({}) in {})", a(1), a(0)),
            Builtin::MapDel => format!("({}.pop(str({}), None) is not None)", a(0), a(1)),
            Builtin::MapClear => format!("{}.clear()", a(0)),
            Builtin::MapSize => format!("len({})", a(0)),
            Builtin::MapKeys => format!("list({}.keys())", a(0)),
        }
    }
}

fn gen_main(gen: &Python, g: &mut Gen<'_>) -> Result<(), String> {
    let function = g.program.main.clone();
    g.enter_scope(&function.id(), &function.name);
    for stmt in &function.statements {
        gen_statement(gen, g, stmt)?;
    }
    g.exit_scope();
    Ok(())
}

fn gen_function(gen: &Python, g: &mut Gen<'_>, function: &Function) -> Result<(), String> {
    g.enter_scope(&function.id(), &function.name);
    for p in &function.parameters {
        g.declare_struct(&p.id, &p.name, p.tpe, p.struct_name.clone());
    }
    let params = crate::param_names(function);
    let header = format!("def {}({}):", function.name, params);
    let first = crate::first_id(&function.statements);
    g.add_empty_line();
    g.add_line_for(&header, &first);
    g.incr_indent();
    for stmt in &function.statements {
        gen_statement(gen, g, stmt)?;
    }
    if function.statements.len() == 2 && function.tpe == ExpressionType::Void {
        g.add_line_for("pass", &first);
    }
    g.decr_indent();
    g.exit_scope();
    Ok(())
}

fn gen_statement(gen: &Python, g: &mut Gen<'_>, stmt: &Statement) -> Result<(), String> {
    match stmt {
        Statement::Begin { .. } => {}
        Statement::Declare {
            id,
            name,
            tpe,
            struct_name,
            init_value,
            length_value1,
            length_value2,
            ..
        } => {
            g.declare_struct(id, name, *tpe, struct_name.clone());
            let init = decl_init(
                gen,
                g,
                name,
                *tpe,
                init_value.as_deref(),
                length_value1,
                length_value2,
            )?;
            g.add_line_for(&format!("{} = {}", name, init), id);
        }
        Statement::Assign { id, name, value } => {
            let gen_name = gen.parse_gen_expr(g, name)?;
            let gen_value = gen.parse_gen_expr(g, value)?;
            g.add_line_for(&format!("{} = {}", gen_name, gen_value), id);
        }
        Statement::Call { id, value } => {
            let gen_value = gen.parse_gen_expr(g, value)?;
            g.add_line_for(&gen_value, id);
        }
        Statement::Input { id, name, prompt } => {
            let prompt = prompt.clone().or_else(|| {
                g.program
                    .config
                    .use_input_prompt
                    .then(|| format!("Please enter {}: ", name))
            });
            let raw_input = match prompt {
                Some(p) => format!("input(\"{}\")", p),
                None => "input()".to_string(),
            };
            let target_tpe =
                g.var_type(name)
                    .map(|t| if name.ends_with(']') { t.element() } else { t });
            let rhs = match target_tpe {
                Some(ExpressionType::Integer) => format!("int({raw_input})"),
                Some(ExpressionType::Real) => format!("float({raw_input})"),
                Some(ExpressionType::Boolean) => {
                    format!("{raw_input}.strip().lower() in (\"true\", \"1\", \"ya\", \"benar\")")
                }
                _ => raw_input,
            };
            g.add_line_for(&format!("{name} = {rhs}"), id);
        }
        Statement::Output { id, value, newline } => {
            let gen_value = gen.parse_gen_expr(g, value)?;
            let text = if *newline {
                format!("print({})", gen_value)
            } else {
                format!("print({}, end = '')", gen_value)
            };
            g.add_line_for(&text, id);
        }
        Statement::Block { statements, .. } => {
            g.incr_indent();
            for child in statements {
                gen_statement(gen, g, child)?;
            }
            g.decr_indent();
        }
        Statement::Return { id, maybe_value } => {
            if let Some(value) = maybe_value {
                let gen_value = gen.parse_gen_expr(g, value)?;
                g.add_line_for(&format!("return {}", gen_value), id);
            }
        }
        Statement::If {
            id,
            condition,
            true_block,
            false_block,
        } => {
            let cond = gen.parse_gen_expr(g, condition)?;
            g.add_line_for(&format!("if {}:", cond), id);
            gen_body(gen, g, &true_block.statements)?;
            if true_block.statements.is_empty() {
                g.add_line_for("  pass", id);
            }
            g.add_line_for("else:", id);
            gen_body(gen, g, &false_block.statements)?;
            if false_block.statements.is_empty() {
                g.add_line_for("  pass", id);
            }
        }
        Statement::While {
            id,
            condition,
            body,
        } => {
            let cond = gen.parse_gen_expr(g, condition)?;
            g.add_line_for(&format!("while {}:", cond), id);
            gen_body(gen, g, &body.statements)?;
            if body.statements.is_empty() {
                g.add_line_for("  pass", id);
            }
        }
        Statement::DoWhile {
            id,
            condition,
            body,
        } => {
            let cond = gen.parse_gen_expr(g, condition)?;
            g.add_line_for("while True:", id);
            gen_body(gen, g, &body.statements)?;
            if body.statements.is_empty() {
                g.add_line_for("  pass", id);
            }
            g.add_line_for(&format!("  if not {}:", cond), id);
            g.add_line_for("    break", id);
        }
        Statement::ForLoop {
            id,
            var_name,
            start,
            incr,
            end,
            body,
        } => {
            let gen_start = gen.parse_gen_expr(g, start)?;
            let gen_incr = gen.parse_gen_expr(g, incr)?;
            let gen_end = gen.parse_gen_expr(g, end)?;
            g.add_line_for(
                &format!(
                    "for {} in range({}, {}+1, {}):",
                    var_name, gen_start, gen_end, gen_incr
                ),
                id,
            );
            gen_body(gen, g, &body.statements)?;
            if body.statements.is_empty() {
                g.add_line_for("  pass", id);
            }
        }
        Statement::Comment { id, text } => {
            g.add_line_for(&format!("# {}", text), id);
        }
    }
    Ok(())
}

fn gen_body(gen: &Python, g: &mut Gen<'_>, statements: &[Statement]) -> Result<(), String> {
    g.incr_indent();
    for child in statements {
        gen_statement(gen, g, child)?;
    }
    g.decr_indent();
    Ok(())
}

fn decl_init(
    gen: &Python,
    g: &mut Gen<'_>,
    name: &str,
    tpe: ExpressionType,
    init_value: Option<&str>,
    length_value1: &str,
    length_value2: &str,
) -> Result<String, String> {
    // A scalar declaration carries empty length expressions; only array and
    // matrix declarations parse them.
    let dim1 = if length_value1.trim().is_empty() {
        if tpe.is_array() || tpe.is_matrix() {
            "0".to_string()
        } else {
            String::new()
        }
    } else {
        gen.parse_gen_expr(g, length_value1)?
    };
    let dim2 = if length_value2.trim().is_empty() {
        if tpe.is_matrix() {
            "0".to_string()
        } else {
            String::new()
        }
    } else {
        gen.parse_gen_expr(g, length_value2)?
    };
    let scalar =
        |g: &mut Gen<'_>, default: &str| gen.parse_gen_expr(g, init_value.unwrap_or(default));
    Ok(match tpe {
        ExpressionType::Void => init_value
            .map(|v| gen.parse_gen_expr(g, v))
            .transpose()?
            .unwrap_or_else(|| "{}".to_string()),
        ExpressionType::Integer => scalar(g, "0")?,
        ExpressionType::Real => scalar(g, "0.0")?,
        ExpressionType::String => scalar(g, "\"\"")?,
        ExpressionType::Boolean => scalar(g, "false")?,
        ExpressionType::IntegerArray => {
            if dim1 == "0" {
                "[]".to_string()
            } else {
                format!("[0] * {}", dim1)
            }
        }
        ExpressionType::RealArray => {
            if dim1 == "0" {
                "[]".to_string()
            } else {
                format!("[0.0] * {}", dim1)
            }
        }
        ExpressionType::StringArray => {
            if dim1 == "0" {
                "[]".to_string()
            } else {
                format!("[''] * {}", dim1)
            }
        }
        ExpressionType::BooleanArray => {
            if dim1 == "0" {
                "[]".to_string()
            } else {
                format!("[False] * {}", dim1)
            }
        }
        ExpressionType::IntegerMatrix => format!("[ [0] * {} ] * {}", dim2, dim1),
        ExpressionType::RealMatrix => format!("[ [0.0] * {} ] * {}", dim2, dim1),
        ExpressionType::StringMatrix => format!("[ [''] * {} ] * {}", dim2, dim1),
        ExpressionType::BooleanMatrix => format!("[ [False] * {} ] * {}", dim2, dim1),
        ExpressionType::Struct => {
            let sname = g.var_struct_name(name).unwrap_or_else(|| "dict".into());
            match init_value.filter(|s| !s.trim().is_empty()) {
                Some(v) => gen.parse_gen_expr(g, v)?,
                None => format!("{sname}()"),
            }
        }
        ExpressionType::StructArray => {
            let sname = g.var_struct_name(name).unwrap_or_else(|| "dict".into());
            format!("[{sname}() for _ in range({dim1})]")
        }
        ExpressionType::Map => match init_value.filter(|s| !s.trim().is_empty()) {
            Some(v) => gen.parse_gen_expr(g, v)?,
            None => "{}".to_string(),
        },
    })
}

fn is_string_expr(g: &Gen<'_>, expr: &Expression) -> bool {
    if !expr.bool_or_comparisons.is_empty() {
        return false;
    }
    let boc = &expr.bool_or_comparison;
    if !boc.bool_and_comparisons.is_empty() {
        return false;
    }
    let bac = &boc.bool_and_comparison;
    if !bac.num_comparisons.is_empty() {
        return false;
    }
    let nc = &bac.num_comparison;
    if nc.terms.is_some() {
        return false;
    }
    let term = &nc.term;
    is_string_factor(g, &term.factor) || term.factors.iter().any(|f| is_string_factor(g, &f.factor))
}

fn is_string_factor(g: &Gen<'_>, factor: &Factor) -> bool {
    factor.unaries.is_empty() && is_string_unary(g, &factor.unary)
}

fn is_string_unary(g: &Gen<'_>, unary: &Unary) -> bool {
    match unary {
        Unary::Simple(atom) => is_string_atom(g, atom),
        Unary::Prefixed { .. } => false,
    }
}

fn resolve_atom_type(g: &Gen<'_>, atom: &Atom) -> Option<(ExpressionType, Option<String>)> {
    match atom {
        Atom::StringLit(_) => Some((ExpressionType::String, None)),
        Atom::IntegerLit(_) => Some((ExpressionType::Integer, None)),
        Atom::RealLit(_) => Some((ExpressionType::Real, None)),
        Atom::TrueLit | Atom::FalseLit => Some((ExpressionType::Boolean, None)),
        Atom::Identifier(name) => Some((g.var_type(name)?, g.var_struct_name(name))),
        Atom::ArrayIndexAccess { name, .. } => {
            Some((g.var_type(name)?.element(), g.var_struct_name(name)))
        }
        Atom::MatrixIndexAccess { name, .. } => Some((g.var_type(name)?.element(), None)),
        Atom::IndexExpr { target, .. } => {
            let (tpe, sname) = resolve_atom_type(g, target)?;
            Some((tpe.element(), sname))
        }
        Atom::FieldAccess { target, field } => {
            let (_, sname) = resolve_atom_type(g, target)?;
            let def = g.program.struct_def(sname.as_deref()?)?;
            let fdef = def.fields.iter().find(|f| f.name == *field)?;
            Some((fdef.tpe, fdef.struct_name.clone()))
        }
        Atom::Parens(inner) => {
            if is_string_expr(g, inner) {
                Some((ExpressionType::String, None))
            } else {
                None
            }
        }
        Atom::FunctionCall { name, .. } => {
            if let Some(b) = flowrun_core::builtins::lookup(name) {
                if matches!(
                    b,
                    Builtin::CharAt
                        | Builtin::Substring
                        | Builtin::ToUpper
                        | Builtin::ToLower
                        | Builtin::Trim
                        | Builtin::Replace
                        | Builtin::IntToString
                        | Builtin::RealToString
                        | Builtin::BoolToString
                        | Builtin::Fixed
                        | Builtin::VecJoin
                        | Builtin::ReadInput
                ) {
                    return Some((ExpressionType::String, None));
                }
                return None;
            }
            if let Some(f) = g
                .program
                .all_functions()
                .into_iter()
                .find(|f| f.name == *name)
            {
                return Some((f.tpe, f.return_struct_name.clone()));
            }
            None
        }
    }
}

fn is_string_atom(g: &Gen<'_>, atom: &Atom) -> bool {
    matches!(
        resolve_atom_type(g, atom),
        Some((ExpressionType::String, _))
    )
}
