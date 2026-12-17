//! `codegen/JavascriptGenerator.scala`.

use crate::{CodeGen, Gen};
use flowrun_core::{Builtin, ExpressionType, Function, Statement};

pub struct Javascript;

impl CodeGen for Javascript {
    fn generate(&self, g: &mut Gen<'_>) -> Result<(), String> {
        let structs = g.program.structs.clone();
        for s in &structs {
            g.add_line(&format!("class {} {{", s.name));
            g.incr_indent();
            g.add_line("constructor() {");
            g.incr_indent();
            for f in &s.fields {
                let def_val = match f.tpe {
                    ExpressionType::Integer => "0".to_string(),
                    ExpressionType::Real => "0.0".to_string(),
                    ExpressionType::String => "\"\"".to_string(),
                    ExpressionType::Boolean => "false".to_string(),
                    ExpressionType::Struct => {
                        format!("new {}()", f.struct_name.as_deref().unwrap_or("Object"))
                    }
                    _ => "null".to_string(),
                };
                g.add_line(&format!("this.{} = {def_val};", f.name));
            }
            g.decr_indent();
            g.add_line("}");
            g.decr_indent();
            g.add_line("}");
            g.add_empty_line();
        }
        let program = g.program;
        let funcs: Vec<Function> = program.functions.clone();
        gen_main(self, g)?;
        for function in &funcs {
            gen_function(self, g, function)?;
        }
        Ok(())
    }

    fn predef_fun(&self, builtin: Builtin, args: &[String]) -> String {
        let a = |i: usize| args.get(i).cloned().unwrap_or_default();
        match builtin {
            Builtin::Abs => format!("Math.abs({})", a(0)),
            Builtin::Floor => format!("Math.floor({})", a(0)),
            Builtin::Ceil => format!("Math.ceil({})", a(0)),
            Builtin::RandomInteger => format!("Math.floor(Math.random()*{})", a(0)),
            Builtin::Sin => format!("Math.sin({})", a(0)),
            Builtin::Cos => format!("Math.cos({})", a(0)),
            Builtin::Tan => format!("Math.tan({})", a(0)),
            Builtin::Ln => format!("Math.log({})", a(0)),
            Builtin::Log10 => format!("Math.log10({})", a(0)),
            Builtin::Log2 => format!("Math.log2({})", a(0)),
            Builtin::Sqrt => format!("Math.sqrt({})", a(0)),
            Builtin::Pow => format!("Math.pow({}, {})", a(0), a(1)),
            Builtin::Length => format!("{}.length", a(0)),
            Builtin::CharAt => format!("{}.charAt({})", a(0), a(1)),
            Builtin::RealToInteger => a(0),
            Builtin::StringToInteger => format!("parseInt({})", a(0)),
            Builtin::ReadInput => "prompt()".to_string(),
            Builtin::ClearOutput => "console.clear()".to_string(),
            Builtin::NumRows => format!("{}.length", a(0)),
            Builtin::NumCols => format!("{}[0].length", a(0)),
            // <ctime>
            Builtin::Clock => "(performance.now() * 1000)".to_string(),
            Builtin::ClocksPerSec => "1000000.0".to_string(),
            Builtin::Time => "Math.floor(Date.now() / 1000)".to_string(),
            Builtin::DiffTime => format!("({} - {})", a(0), a(1)),
            Builtin::NowMs => "performance.now()".to_string(),
            Builtin::NowUs => "(performance.now() * 1000)".to_string(),
            Builtin::ElapsedMs => format!("(performance.now() - ({}))", a(0)),
            Builtin::ElapsedSec => {
                format!("(((performance.now() * 1000) - ({})) / 1000000.0)", a(0))
            }
            // <cmath>
            Builtin::Round => format!("Math.round({})", a(0)),
            Builtin::Trunc => format!("Math.trunc({})", a(0)),
            Builtin::Cbrt => format!("Math.cbrt({})", a(0)),
            Builtin::Exp => format!("Math.exp({})", a(0)),
            Builtin::Hypot => format!("Math.hypot({}, {})", a(0), a(1)),
            Builtin::Asin => format!("Math.asin({})", a(0)),
            Builtin::Acos => format!("Math.acos({})", a(0)),
            Builtin::Atan => format!("Math.atan({})", a(0)),
            Builtin::Atan2 => format!("Math.atan2({}, {})", a(0), a(1)),
            Builtin::Fmod => format!("(({}) % ({}))", a(0), a(1)),
            // <algorithm> & <numeric>
            Builtin::Min => format!("Math.min({}, {})", a(0), a(1)),
            Builtin::Max => format!("Math.max({}, {})", a(0), a(1)),
            Builtin::Clamp => format!("Math.max({}, Math.min({}, {}))", a(1), a(0), a(2)),
            Builtin::Gcd => format!("gcd({}, {})", a(0), a(1)),
            Builtin::Lcm => format!("lcm({}, {})", a(0), a(1)),
            // <cstdlib>
            Builtin::RandomRange => format!(
                "(Math.floor(Math.random() * (({1}) - ({0}) + 1)) + ({0}))",
                a(0),
                a(1)
            ),
            Builtin::RandomReal => "Math.random()".to_string(),
            // <string>
            Builtin::Substring => format!("{}.substring({}, {})", a(0), a(1), a(2)),
            Builtin::IndexOf => format!("{}.indexOf({})", a(0), a(1)),
            Builtin::Contains => format!("{}.includes({})", a(0), a(1)),
            Builtin::ToUpper => format!("{}.toUpperCase()", a(0)),
            Builtin::ToLower => format!("{}.toLowerCase()", a(0)),
            Builtin::Trim => format!("{}.trim()", a(0)),
            Builtin::Replace => format!("{}.replaceAll({}, {})", a(0), a(1), a(2)),
            // Konversi & <iomanip>
            Builtin::IntToReal => format!("Number({})", a(0)),
            Builtin::IntToString => format!("String({})", a(0)),
            Builtin::RealToString => format!("String({})", a(0)),
            Builtin::StringToReal => format!("parseFloat({})", a(0)),
            Builtin::BoolToString => format!("String({})", a(0)),
            Builtin::Fixed => format!("Number({}).toFixed({})", a(0), a(1)),
            // <vector>
            Builtin::PushBack => format!("{}.push({})", a(0), a(1)),
            Builtin::PopBack => format!("{}.pop()", a(0)),
            Builtin::VecInsert => format!("{}.splice({}, 0, {})", a(0), a(1), a(2)),
            Builtin::VecErase => format!("{}.splice({}, 1)[0]", a(0), a(1)),
            Builtin::VecClear => format!("({}.length = 0)", a(0)),
            Builtin::VecResize => format!("({}.length = {})", a(0), a(1)),
            Builtin::VecSize => format!("{}.length", a(0)),
            Builtin::VecEmpty => format!("({}.length === 0)", a(0)),
            Builtin::VecFront => format!("{}[0]", a(0)),
            Builtin::VecBack => format!("{v}[{v}.length - 1]", v = a(0)),
            Builtin::VecAt => format!("{}[{}]", a(0), a(1)),
            Builtin::VecSort => format!("{}.sort((a, b) => a - b)", a(0)),
            Builtin::VecReverse => format!("{}.reverse()", a(0)),
            Builtin::VecFind => format!("{}.indexOf({})", a(0), a(1)),
            Builtin::VecContains => format!("{}.includes({})", a(0), a(1)),
            Builtin::VecSwap => format!(
                "[{v}[{i}], {v}[{j}]] = [{v}[{j}], {v}[{i}]]",
                v = a(0),
                i = a(1),
                j = a(2)
            ),
            Builtin::VecSum => format!("{}.reduce((a, b) => a + b, 0)", a(0)),
            Builtin::VecMin => format!("Math.min(...{})", a(0)),
            Builtin::VecMax => format!("Math.max(...{})", a(0)),
            Builtin::VecJoin => format!("{}.join({})", a(0), a(1)),
            Builtin::VecSortDesc => format!("{}.sort((a, b) => b - a)", a(0)),
            Builtin::VecSortBy => format!(
                "{}.sort((a, b) => a[{f}] > b[{f}] ? 1 : -1)",
                a(0),
                f = a(1)
            ),
            Builtin::VecSortByDesc => format!(
                "{}.sort((a, b) => b[{f}] > a[{f}] ? 1 : -1)",
                a(0),
                f = a(1)
            ),
            Builtin::VecFindBy => format!("{}.findIndex(_x => _x[{}] === {})", a(0), a(1), a(2)),
            Builtin::VecAvg => format!("({v}.reduce((a, b) => a + b, 0) / {v}.length)", v = a(0)),
            Builtin::StackPush | Builtin::QueuePush => format!("{}.push({})", a(0), a(1)),
            Builtin::StackPop => format!("{}.pop()", a(0)),
            Builtin::StackTop | Builtin::QueueBack => format!("{v}[{v}.length - 1]", v = a(0)),
            Builtin::StackSize | Builtin::QueueSize => format!("{}.length", a(0)),
            Builtin::StackEmpty | Builtin::QueueEmpty => format!("({}.length === 0)", a(0)),
            Builtin::QueuePop => format!("{}.shift()", a(0)),
            Builtin::QueueFront => format!("{}[0]", a(0)),
            Builtin::MapSet => format!("{}.set(String({}), {})", a(0), a(1), a(2)),
            Builtin::MapGet => format!("{}.get(String({}))", a(0), a(1)),
            Builtin::MapGetOr => format!(
                "({m}.has(String({k})) ? {m}.get(String({k})) : {d})",
                m = a(0),
                k = a(1),
                d = a(2)
            ),
            Builtin::MapHas => format!("{}.has(String({}))", a(0), a(1)),
            Builtin::MapDel => format!("{}.delete(String({}))", a(0), a(1)),
            Builtin::MapClear => format!("{}.clear()", a(0)),
            Builtin::MapSize => format!("{}.size", a(0)),
            Builtin::MapKeys => format!("Array.from({}.keys())", a(0)),
        }
    }
}

fn gen_main(gen: &Javascript, g: &mut Gen<'_>) -> Result<(), String> {
    let function = g.program.main.clone();
    g.enter_scope(&function.id(), &function.name);
    for stmt in &function.statements {
        gen_statement(gen, g, stmt)?;
    }
    g.exit_scope();
    Ok(())
}

fn gen_function(gen: &Javascript, g: &mut Gen<'_>, function: &Function) -> Result<(), String> {
    g.enter_scope(&function.id(), &function.name);
    let params = crate::param_names(function);
    let header = format!("function {}({}) {{", function.name, params);
    let first = crate::first_id(&function.statements);
    g.add_empty_line();
    g.add_line_for(&header, &first);
    g.incr_indent();
    for stmt in &function.statements {
        gen_statement(gen, g, stmt)?;
    }
    g.decr_indent();
    g.add_line_for("}", &function.id());
    g.exit_scope();
    Ok(())
}

fn gen_statement(gen: &Javascript, g: &mut Gen<'_>, stmt: &Statement) -> Result<(), String> {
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
            g.add_line_for(&format!("let {} = {};", name, init), id);
        }
        Statement::Assign { id, name, value } => {
            let gen_name = gen.parse_gen_expr(g, name)?;
            let gen_value = gen.parse_gen_expr(g, value)?;
            g.add_line_for(&format!("{} = {};", gen_name, gen_value), id);
        }
        Statement::Call { id, value } => {
            let gen_value = gen.parse_gen_expr(g, value)?;
            g.add_line_for(&format!("{};", gen_value), id);
        }
        Statement::Input { id, name, prompt } => {
            let prompt = prompt.clone().or_else(|| {
                g.program
                    .config
                    .use_input_prompt
                    .then(|| format!("Please enter {}: ", name))
            });
            let text = match prompt {
                Some(p) => format!("{} = prompt(\"{}\");", name, p),
                None => format!("{} = prompt();", name),
            };
            g.add_line_for(&text, id);
        }
        Statement::Output { id, value, .. } => {
            let gen_value = gen.parse_gen_expr(g, value)?;
            g.add_line_for(&format!("console.log({});", gen_value), id);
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
                g.add_line_for(&format!("return {};", gen_value), id);
            }
        }
        Statement::If {
            id,
            condition,
            true_block,
            false_block,
        } => {
            let cond = gen.parse_gen_expr(g, condition)?;
            g.add_line_for(&format!("if ({}) {{", cond), id);
            gen_statement(
                gen,
                g,
                &Statement::Block {
                    id: true_block.id.clone(),
                    statements: true_block.statements.clone(),
                },
            )?;
            g.add_line_for("} else {", id);
            gen_statement(
                gen,
                g,
                &Statement::Block {
                    id: false_block.id.clone(),
                    statements: false_block.statements.clone(),
                },
            )?;
            g.add_line_for("}", id);
        }
        Statement::While {
            id,
            condition,
            body,
        } => {
            let cond = gen.parse_gen_expr(g, condition)?;
            g.add_line_for(&format!("while ({}) {{", cond), id);
            gen_statement(
                gen,
                g,
                &Statement::Block {
                    id: body.id.clone(),
                    statements: body.statements.clone(),
                },
            )?;
            g.add_line_for("}", id);
        }
        Statement::DoWhile {
            id,
            condition,
            body,
        } => {
            let cond = gen.parse_gen_expr(g, condition)?;
            g.add_line_for("do {", id);
            gen_statement(
                gen,
                g,
                &Statement::Block {
                    id: body.id.clone(),
                    statements: body.statements.clone(),
                },
            )?;
            g.add_line_for(&format!("}} while ({});", cond), id);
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
                    "for (let {} = {}; {} <= {}; {} += {}) {{",
                    var_name, gen_start, var_name, gen_end, var_name, gen_incr
                ),
                id,
            );
            gen_statement(
                gen,
                g,
                &Statement::Block {
                    id: body.id.clone(),
                    statements: body.statements.clone(),
                },
            )?;
            g.add_line_for("}", id);
        }
        Statement::Comment { id, text } => {
            g.add_line_for(&format!("/* {} */", text), id);
        }
    }
    Ok(())
}

fn decl_init(
    gen: &Javascript,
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
        ExpressionType::IntegerArray | ExpressionType::RealArray => {
            format!("Array({}).fill(0)", dim1)
        }
        ExpressionType::StringArray => format!("Array({}).fill('')", dim1),
        ExpressionType::BooleanArray => format!("Array({}).fill(false)", dim1),
        ExpressionType::IntegerMatrix | ExpressionType::RealMatrix => {
            format!("Array({}).fill(Array({}).fill(0))", dim1, dim2)
        }
        ExpressionType::StringMatrix => {
            format!("Array({}).fill(Array({}).fill(''))", dim1, dim2)
        }
        ExpressionType::BooleanMatrix => {
            format!("Array({}).fill(Array({}).fill(false))", dim1, dim2)
        }
        ExpressionType::Struct => {
            let sname = g.var_struct_name(name).unwrap_or_else(|| "Object".into());
            match init_value.filter(|s| !s.trim().is_empty()) {
                Some(v) => gen.parse_gen_expr(g, v)?,
                None => format!("new {sname}()"),
            }
        }
        ExpressionType::StructArray => {
            let sname = g.var_struct_name(name).unwrap_or_else(|| "Object".into());
            format!("Array.from({{ length: {dim1} }}, () => new {sname}())")
        }
        ExpressionType::Map => match init_value.filter(|s| !s.trim().is_empty()) {
            Some(v) => gen.parse_gen_expr(g, v)?,
            None => "new Map()".to_string(),
        },
    })
}
