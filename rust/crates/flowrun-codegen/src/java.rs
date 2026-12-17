//! `codegen/JavaGenerator.scala`.

use crate::{CodeGen, Gen, ProgramExt};
use flowrun_core::{Builtin, ExpressionType, Function, Statement};

pub struct Java;

impl CodeGen for Java {
    fn generate(&self, g: &mut Gen<'_>) -> Result<(), String> {
        let has_inputs = ProgramExt::has_inputs(g.program);
        let uses_random = ProgramExt::uses_builtin(g.program, Builtin::RandomInteger);
        let main_id = g.program.main.id();
        if has_inputs || uses_random {
            g.add_line_for("import java.util.*;", &main_id);
            g.add_empty_line();
        }
        let class = crate::code_identifier(&g.program.name);
        g.add_line_for(&format!("public class {} {{", class), &main_id);
        g.incr_indent();
        if has_inputs {
            g.add_line("static Scanner scanner = new Scanner(System.in);");
        }
        if uses_random {
            g.add_line("static Random random = new Random();");
        }
        let structs = g.program.structs.clone();
        for s in &structs {
            g.add_empty_line();
            g.add_line(&format!("static class {} {{", s.name));
            g.incr_indent();
            for f in &s.fields {
                let ft = match f.tpe {
                    ExpressionType::Struct => {
                        f.struct_name.clone().unwrap_or_else(|| "Object".into())
                    }
                    other => gen_type(other),
                };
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
                g.add_line(&format!("{ft} {} = {def_val};", f.name));
            }
            g.decr_indent();
            g.add_line("}");
        }
        gen_main(self, g)?;
        let funcs: Vec<Function> = g.program.functions.clone();
        for function in &funcs {
            gen_function(self, g, function)?;
        }
        g.decr_indent();
        g.add_line_for("}", &main_id);
        Ok(())
    }

    fn predef_fun(&self, builtin: Builtin, args: &[String]) -> String {
        let a = |i: usize| args.get(i).cloned().unwrap_or_default();
        match builtin {
            Builtin::Abs => format!("Math.abs({})", a(0)),
            Builtin::Floor => format!("Math.floor({})", a(0)),
            Builtin::Ceil => format!("Math.ceil({})", a(0)),
            Builtin::RandomInteger => format!("random.nextInt({})", a(0)),
            Builtin::Sin => format!("Math.sin({})", a(0)),
            Builtin::Cos => format!("Math.cos({})", a(0)),
            Builtin::Tan => format!("Math.tan({})", a(0)),
            Builtin::Ln => format!("Math.log({})", a(0)),
            Builtin::Log10 => format!("Math.log10({})", a(0)),
            Builtin::Log2 => format!("Math.log10({})/Math.log10(2)", a(0)),
            Builtin::Sqrt => format!("Math.sqrt({})", a(0)),
            Builtin::Pow => format!("Math.pow({}, {})", a(0), a(1)),
            Builtin::Length => format!("{}.length", a(0)),
            Builtin::CharAt => format!("{}.charAt({})", a(0), a(1)),
            Builtin::RealToInteger => format!("(int){}", a(0)),
            Builtin::StringToInteger => format!("Integer.parseInt({})", a(0)),
            Builtin::ReadInput => "scanner.nextLine()".to_string(),
            Builtin::ClearOutput => {
                "System.out.print(\"\\u001b[H\\u001b[2J\");System.out.flush();".to_string()
            }
            Builtin::NumRows => format!("{}.length", a(0)),
            Builtin::NumCols => format!("{}[0].length", a(0)),
            // <ctime>
            Builtin::Clock => "(System.nanoTime() / 1000.0)".to_string(),
            Builtin::ClocksPerSec => "1000000.0".to_string(),
            Builtin::Time => "(System.currentTimeMillis() / 1000.0)".to_string(),
            Builtin::DiffTime => format!("({} - {})", a(0), a(1)),
            Builtin::NowMs => "(System.nanoTime() / 1000000.0)".to_string(),
            Builtin::NowUs => "(System.nanoTime() / 1000.0)".to_string(),
            Builtin::ElapsedMs => format!("((System.nanoTime() / 1000000.0) - ({}))", a(0)),
            Builtin::ElapsedSec => {
                format!("(((System.nanoTime() / 1000.0) - ({})) / 1000000.0)", a(0))
            }
            // <cmath>
            Builtin::Round => format!("(double)Math.round({})", a(0)),
            Builtin::Trunc => format!("(double)((long)({}))", a(0)),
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
            Builtin::RandomRange => {
                format!("({0} + random.nextInt(({1}) - ({0}) + 1))", a(0), a(1))
            }
            Builtin::RandomReal => "random.nextDouble()".to_string(),
            // <string>
            Builtin::Substring => format!("{}.substring({}, {})", a(0), a(1), a(2)),
            Builtin::IndexOf => format!("{}.indexOf({})", a(0), a(1)),
            Builtin::Contains => format!("{}.contains({})", a(0), a(1)),
            Builtin::ToUpper => format!("{}.toUpperCase()", a(0)),
            Builtin::ToLower => format!("{}.toLowerCase()", a(0)),
            Builtin::Trim => format!("{}.trim()", a(0)),
            Builtin::Replace => format!("{}.replace({}, {})", a(0), a(1), a(2)),
            // Konversi & <iomanip>
            Builtin::IntToReal => format!("((double)({}))", a(0)),
            Builtin::IntToString => format!("String.valueOf({})", a(0)),
            Builtin::RealToString => format!("String.valueOf({})", a(0)),
            Builtin::StringToReal => format!("Double.parseDouble({})", a(0)),
            Builtin::BoolToString => format!("String.valueOf({})", a(0)),
            Builtin::Fixed => format!(
                "String.format(\"%.\" + ({}) + \"f\", (double)({}))",
                a(1),
                a(0)
            ),
            // <vector>
            Builtin::PushBack => format!("{}.add({})", a(0), a(1)),
            Builtin::PopBack => format!("{v}.remove({v}.size() - 1)", v = a(0)),
            Builtin::VecInsert => format!("{}.add({}, {})", a(0), a(1), a(2)),
            Builtin::VecErase => format!("{}.remove((int)({}))", a(0), a(1)),
            Builtin::VecClear => format!("{}.clear()", a(0)),
            Builtin::VecResize => format!("vecResize({}, {})", a(0), a(1)),
            Builtin::VecSize => format!("{}.size()", a(0)),
            Builtin::VecEmpty => format!("{}.isEmpty()", a(0)),
            Builtin::VecFront => format!("{}.get(0)", a(0)),
            Builtin::VecBack => format!("{v}.get({v}.size() - 1)", v = a(0)),
            Builtin::VecAt => format!("{}.get({})", a(0), a(1)),
            Builtin::VecSort => format!("Collections.sort({})", a(0)),
            Builtin::VecReverse => format!("Collections.reverse({})", a(0)),
            Builtin::VecFind => format!("{}.indexOf({})", a(0), a(1)),
            Builtin::VecContains => format!("{}.contains({})", a(0), a(1)),
            Builtin::VecSwap => format!("Collections.swap({}, {}, {})", a(0), a(1), a(2)),
            Builtin::VecSum => format!("{}.stream().mapToDouble(Number::doubleValue).sum()", a(0)),
            Builtin::VecMin => format!("Collections.min({})", a(0)),
            Builtin::VecMax => format!("Collections.max({})", a(0)),
            Builtin::VecJoin => format!(
                "{}.stream().map(String::valueOf).collect(Collectors.joining({}))",
                a(0),
                a(1)
            ),
            Builtin::VecSortDesc => {
                format!("Collections.sort({}, Collections.reverseOrder())", a(0))
            }
            Builtin::VecSortBy => format!("vecSortBy({}, {})", a(0), a(1)),
            Builtin::VecSortByDesc => format!("vecSortByDesc({}, {})", a(0), a(1)),
            Builtin::VecFindBy => format!("vecFindBy({}, {}, {})", a(0), a(1), a(2)),
            Builtin::VecAvg => format!("vecAvg({})", a(0)),
            Builtin::StackPush | Builtin::QueuePush => format!("{}.add({})", a(0), a(1)),
            Builtin::StackPop => format!("{v}.remove({v}.size() - 1)", v = a(0)),
            Builtin::StackTop | Builtin::QueueBack => format!("{v}.get({v}.size() - 1)", v = a(0)),
            Builtin::StackSize | Builtin::QueueSize => format!("{}.size()", a(0)),
            Builtin::StackEmpty | Builtin::QueueEmpty => format!("{}.isEmpty()", a(0)),
            Builtin::QueuePop => format!("{}.remove(0)", a(0)),
            Builtin::QueueFront => format!("{}.get(0)", a(0)),
            Builtin::MapSet => format!("{}.put(String.valueOf({}), {})", a(0), a(1), a(2)),
            Builtin::MapGet => format!("{}.get(String.valueOf({}))", a(0), a(1)),
            Builtin::MapGetOr => {
                format!("{}.getOrDefault(String.valueOf({}), {})", a(0), a(1), a(2))
            }
            Builtin::MapHas => format!("{}.containsKey(String.valueOf({}))", a(0), a(1)),
            Builtin::MapDel => format!("({}.remove(String.valueOf({})) != null)", a(0), a(1)),
            Builtin::MapClear => format!("{}.clear()", a(0)),
            Builtin::MapSize => format!("{}.size()", a(0)),
            Builtin::MapKeys => format!("new ArrayList<>({}.keySet())", a(0)),
        }
    }
}

/// Java's `Length` depends on the variable's type (`length` vs `length()`).
fn length_for(g: &Gen<'_>, name: &str) -> String {
    match g.var_type(name) {
        Some(ExpressionType::String) => format!("{}.length()", name),
        Some(ExpressionType::IntegerArray)
        | Some(ExpressionType::RealArray)
        | Some(ExpressionType::StringArray)
        | Some(ExpressionType::BooleanArray) => format!("{}.length", name),
        _ => format!("{}.length", name),
    }
}

fn gen_main(gen: &Java, g: &mut Gen<'_>) -> Result<(), String> {
    let function = g.program.main.clone();
    g.enter_scope(&function.id(), &function.name);
    let first = crate::first_id(&function.statements);
    g.add_empty_line();
    g.add_line_for("public static void main(String args[]) {", &first);
    g.incr_indent();
    for stmt in &function.statements {
        gen_statement(gen, g, stmt)?;
    }
    g.decr_indent();
    let last = function
        .statements
        .last()
        .map(|s| s.id().to_string())
        .unwrap_or_default();
    g.add_line_for("}", &last);
    g.exit_scope();
    Ok(())
}

fn gen_function(gen: &Java, g: &mut Gen<'_>, function: &Function) -> Result<(), String> {
    g.enter_scope(&function.id(), &function.name);
    for p in &function.parameters {
        let _ = g.sym.add_var(&function.id(), &p.name, p.tpe, None);
    }
    let params = function
        .parameters
        .iter()
        .map(|p| format!("{} {}", gen_type(p.tpe), p.name))
        .collect::<Vec<_>>()
        .join(", ");
    let header = format!(
        "public static {} {}({}) {{",
        gen_type(function.tpe),
        function.name,
        params
    );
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

fn gen_statement(gen: &Java, g: &mut Gen<'_>, stmt: &Statement) -> Result<(), String> {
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
            let ty = match tpe {
                ExpressionType::Struct => struct_name.clone().unwrap_or_else(|| "Object".into()),
                ExpressionType::StructArray => {
                    format!("{}[]", struct_name.as_deref().unwrap_or("Object"))
                }
                _ => gen_type(*tpe),
            };
            g.add_line_for(&format!("{ty} {name} = {init};"), id);
        }
        Statement::Assign { id, name, value } => {
            let gen_value = gen.parse_gen_expr(g, value)?;
            g.add_line_for(&format!("{} = {};", name, gen_value), id);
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
            if let Some(p) = prompt {
                g.add_line_for(&format!("System.out.print(\"{}\");", p), id);
            }
            let base = name.split('[').next().unwrap_or(name);
            let sym_tpe = g.var_type(base);
            let read = read_function(sym_tpe);
            g.add_line_for(&format!("{} = {};", name, read), id);
        }
        Statement::Output { id, value, newline } => {
            let gen_value = gen.parse_gen_expr(g, value)?;
            let text = if *newline {
                format!("System.out.println({});", gen_value)
            } else {
                format!("System.out.print({});", gen_value)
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
            block(gen, g, &true_block.statements)?;
            g.add_line_for("} else {", id);
            block(gen, g, &false_block.statements)?;
            g.add_line_for("}", id);
        }
        Statement::While {
            id,
            condition,
            body,
        } => {
            let cond = gen.parse_gen_expr(g, condition)?;
            g.add_line_for(&format!("while ({}) {{", cond), id);
            block(gen, g, &body.statements)?;
            g.add_line_for("}", id);
        }
        Statement::DoWhile {
            id,
            condition,
            body,
        } => {
            let cond = gen.parse_gen_expr(g, condition)?;
            g.add_line_for("do {", id);
            block(gen, g, &body.statements)?;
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
                    "for (int {} = {}; {} <= {}; {} += {}) {{",
                    var_name, gen_start, var_name, gen_end, var_name, gen_incr
                ),
                id,
            );
            block(gen, g, &body.statements)?;
            g.add_line_for("}", id);
        }
        Statement::Comment { id, text } => {
            g.add_line_for(&format!("/* {} */", text), id);
        }
    }
    Ok(())
}

fn block(gen: &Java, g: &mut Gen<'_>, statements: &[Statement]) -> Result<(), String> {
    g.incr_indent();
    for child in statements {
        gen_statement(gen, g, child)?;
    }
    g.decr_indent();
    Ok(())
}

fn decl_init(
    gen: &Java,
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
        ExpressionType::IntegerArray => format!("new int[{}]", dim1),
        ExpressionType::RealArray => format!("new double[{}]", dim1),
        ExpressionType::StringArray => format!("new String[{}]", dim1),
        ExpressionType::BooleanArray => format!("new boolean[{}]", dim1),
        ExpressionType::IntegerMatrix => format!("new int[{}][{}]", dim1, dim2),
        ExpressionType::RealMatrix => format!("new double[{}][{}]", dim1, dim2),
        ExpressionType::StringMatrix => format!("new String[{}][{}]", dim1, dim2),
        ExpressionType::BooleanMatrix => format!("new boolean[{}][{}]", dim1, dim2),
        ExpressionType::Struct => {
            let sname = g.var_struct_name(name).unwrap_or_else(|| "Object".into());
            match init_value.filter(|s| !s.trim().is_empty()) {
                Some(v) => gen.parse_gen_expr(g, v)?,
                None => format!("new {sname}()"),
            }
        }
        ExpressionType::StructArray => {
            let sname = g.var_struct_name(name).unwrap_or_else(|| "Object".into());
            format!("new {sname}[{dim1}]")
        }
        ExpressionType::Map => match init_value.filter(|s| !s.trim().is_empty()) {
            Some(v) => gen.parse_gen_expr(g, v)?,
            None => "new java.util.LinkedHashMap<>()".to_string(),
        },
    })
}

fn gen_type(tpe: ExpressionType) -> String {
    match tpe {
        ExpressionType::Void => "void",
        ExpressionType::Integer => "int",
        ExpressionType::IntegerArray => "int[]",
        ExpressionType::IntegerMatrix => "int[][]",
        ExpressionType::Real => "double",
        ExpressionType::RealArray => "double[]",
        ExpressionType::RealMatrix => "double[][]",
        ExpressionType::String => "String",
        ExpressionType::StringArray => "String[]",
        ExpressionType::StringMatrix => "String[][]",
        ExpressionType::Boolean => "boolean",
        ExpressionType::BooleanArray => "boolean[]",
        ExpressionType::BooleanMatrix => "boolean[][]",
        ExpressionType::Struct => "Object",
        ExpressionType::StructArray => "Object[]",
        ExpressionType::Map => "java.util.Map<String, Object>",
    }
    .to_string()
}

fn read_function(tpe: Option<ExpressionType>) -> String {
    match tpe {
        None => "scanner.nextLine()",
        Some(ExpressionType::Integer)
        | Some(ExpressionType::IntegerArray)
        | Some(ExpressionType::IntegerMatrix) => "scanner.nextInt()",
        Some(ExpressionType::Real)
        | Some(ExpressionType::RealArray)
        | Some(ExpressionType::RealMatrix) => "scanner.nextDouble()",
        Some(ExpressionType::Boolean)
        | Some(ExpressionType::BooleanArray)
        | Some(ExpressionType::BooleanMatrix) => "scanner.nextBoolean()",
        _ => "scanner.nextLine()",
    }
    .to_string()
}

#[allow(dead_code)]
fn unused(g: &Gen<'_>) -> String {
    length_for(g, "")
}
