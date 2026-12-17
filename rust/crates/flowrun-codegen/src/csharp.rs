//! `codegen/CSharpGenerator.scala`.

use crate::brace::{arg, generate_gen, program_uses, Brace};
use crate::{CodeGen, Gen};
use flowrun_core::{Builtin, ExpressionType, Function};

pub struct CSharp;

impl CodeGen for CSharp {
    fn generate(&self, g: &mut Gen<'_>) -> Result<(), String> {
        generate_gen(self, g)
    }

    fn predef_fun(&self, builtin: Builtin, args: &[String]) -> String {
        match builtin {
            Builtin::Abs => format!("Math.abs({})", arg(args, 0)),
            Builtin::Floor => format!("Math.floor({})", arg(args, 0)),
            Builtin::Ceil => format!("Math.ceil({})", arg(args, 0)),
            Builtin::RandomInteger => format!("random.Next({})", arg(args, 0)),
            Builtin::Sin => format!("Math.sin({})", arg(args, 0)),
            Builtin::Cos => format!("Math.cos({})", arg(args, 0)),
            Builtin::Tan => format!("Math.tan({})", arg(args, 0)),
            Builtin::Ln => format!("Math.log({})", arg(args, 0)),
            Builtin::Log10 => format!("Math.log10({})", arg(args, 0)),
            Builtin::Log2 => format!("Math.log10({})/Math.log10(2)", arg(args, 0)),
            Builtin::Sqrt => format!("Math.sqrt({})", arg(args, 0)),
            Builtin::Pow => format!("Math.pow({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Length => format!("{}.length()", arg(args, 0)),
            Builtin::CharAt => format!("{}.charAt({})", arg(args, 0), arg(args, 1)),
            Builtin::RealToInteger => format!("(int){}", arg(args, 0)),
            Builtin::StringToInteger => format!("Convert.ToInt32({})", arg(args, 0)),
            Builtin::ReadInput => "Console.ReadLine()".to_string(),
            Builtin::ClearOutput => "Console.Clear()".to_string(),
            Builtin::NumRows => format!("{}.GetLength(0)", arg(args, 0)),
            Builtin::NumCols => format!("{}.GetLength(1)", arg(args, 0)),
            Builtin::Clock => "(System.Diagnostics.Stopwatch.GetTimestamp() * 1000000.0 / System.Diagnostics.Stopwatch.Frequency)".to_string(),
            Builtin::ClocksPerSec => "1000000.0".to_string(),
            Builtin::Time => "DateTimeOffset.UtcNow.ToUnixTimeSeconds()".to_string(),
            Builtin::DiffTime => format!("({} - {})", arg(args, 0), arg(args, 1)),
            Builtin::NowMs => "(System.Diagnostics.Stopwatch.GetTimestamp() * 1000.0 / System.Diagnostics.Stopwatch.Frequency)".to_string(),
            Builtin::NowUs => "(System.Diagnostics.Stopwatch.GetTimestamp() * 1000000.0 / System.Diagnostics.Stopwatch.Frequency)".to_string(),
            Builtin::ElapsedMs => format!("((System.Diagnostics.Stopwatch.GetTimestamp() * 1000.0 / System.Diagnostics.Stopwatch.Frequency) - ({}))", arg(args, 0)),
            Builtin::ElapsedSec => format!("(((System.Diagnostics.Stopwatch.GetTimestamp() * 1000000.0 / System.Diagnostics.Stopwatch.Frequency) - ({})) / 1000000.0)", arg(args, 0)),
            Builtin::Round => format!("Math.Round((double)({}))", arg(args, 0)),
            Builtin::Trunc => format!("Math.Truncate((double)({}))", arg(args, 0)),
            Builtin::Cbrt => format!("Math.Cbrt({})", arg(args, 0)),
            Builtin::Exp => format!("Math.Exp({})", arg(args, 0)),
            Builtin::Hypot => format!("Math.Sqrt(Math.Pow({0}, 2) + Math.Pow({1}, 2))", arg(args, 0), arg(args, 1)),
            Builtin::Asin => format!("Math.Asin({})", arg(args, 0)),
            Builtin::Acos => format!("Math.Acos({})", arg(args, 0)),
            Builtin::Atan => format!("Math.Atan({})", arg(args, 0)),
            Builtin::Atan2 => format!("Math.Atan2({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Fmod => format!("(({}) % ({}))", arg(args, 0), arg(args, 1)),
            Builtin::Min => format!("Math.Min({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Max => format!("Math.Max({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Clamp => format!("Math.Clamp({}, {}, {})", arg(args, 0), arg(args, 1), arg(args, 2)),
            Builtin::Gcd => format!("Gcd({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Lcm => format!("Lcm({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::RandomRange => format!("random.Next({}, ({}) + 1)", arg(args, 0), arg(args, 1)),
            Builtin::RandomReal => "random.NextDouble()".to_string(),
            Builtin::Substring => format!("{0}.Substring({1}, ({2}) - ({1}))", arg(args, 0), arg(args, 1), arg(args, 2)),
            Builtin::IndexOf => format!("{}.IndexOf({})", arg(args, 0), arg(args, 1)),
            Builtin::Contains => format!("{}.Contains({})", arg(args, 0), arg(args, 1)),
            Builtin::ToUpper => format!("{}.ToUpper()", arg(args, 0)),
            Builtin::ToLower => format!("{}.ToLower()", arg(args, 0)),
            Builtin::Trim => format!("{}.Trim()", arg(args, 0)),
            Builtin::Replace => format!("{}.Replace({}, {})", arg(args, 0), arg(args, 1), arg(args, 2)),
            Builtin::IntToReal => format!("((double)({}))", arg(args, 0)),
            Builtin::IntToString => format!("({}).ToString()", arg(args, 0)),
            Builtin::RealToString => format!("({}).ToString()", arg(args, 0)),
            Builtin::StringToReal => format!("Convert.ToDouble({})", arg(args, 0)),
            Builtin::BoolToString => format!("({}).ToString().ToLower()", arg(args, 0)),
            Builtin::Fixed => format!("((double)({})).ToString(\"F\" + ({}))", arg(args, 0), arg(args, 1)),
            // <vector>
            Builtin::PushBack => format!("{}.Add({})", arg(args, 0), arg(args, 1)),
            Builtin::PopBack => format!("{v}[{v}.Count - 1]; {v}.RemoveAt({v}.Count - 1)", v=arg(args, 0)),
            Builtin::VecInsert => format!("{}.Insert({}, {})", arg(args, 0), arg(args, 1), arg(args, 2)),
            Builtin::VecErase => format!("{}.RemoveAt({})", arg(args, 0), arg(args, 1)),
            Builtin::VecClear => format!("{}.Clear()", arg(args, 0)),
            Builtin::VecResize => format!("VecResize({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecSize => format!("{}.Count", arg(args, 0)),
            Builtin::VecEmpty => format!("({}.Count == 0)", arg(args, 0)),
            Builtin::VecFront => format!("{}[0]", arg(args, 0)),
            Builtin::VecBack => format!("{v}[{v}.Count - 1]", v=arg(args, 0)),
            Builtin::VecAt => format!("{}[{}]", arg(args, 0), arg(args, 1)),
            Builtin::VecSort => format!("{}.Sort()", arg(args, 0)),
            Builtin::VecReverse => format!("{}.Reverse()", arg(args, 0)),
            Builtin::VecFind => format!("{}.IndexOf({})", arg(args, 0), arg(args, 1)),
            Builtin::VecContains => format!("{}.Contains({})", arg(args, 0), arg(args, 1)),
            Builtin::VecSwap => format!("({v}[{i}], {v}[{j}]) = ({v}[{j}], {v}[{i}])", v=arg(args, 0), i=arg(args, 1), j=arg(args, 2)),
            Builtin::VecSum => format!("{}.Sum()", arg(args, 0)),
            Builtin::VecMin => format!("{}.Min()", arg(args, 0)),
            Builtin::VecMax => format!("{}.Max()", arg(args, 0)),
            Builtin::VecJoin => format!("string.Join({}, {})", arg(args, 1), arg(args, 0)),
            Builtin::VecSortDesc => format!("{v}.Sort(); {v}.Reverse()", v=arg(args, 0)),
            Builtin::VecSortBy => format!("VecSortBy({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecSortByDesc => format!("VecSortByDesc({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecFindBy => format!("VecFindBy({}, {}, {})", arg(args, 0), arg(args, 1), arg(args, 2)),
            Builtin::VecAvg => format!("{}.Average()", arg(args, 0)),
            Builtin::StackPush | Builtin::QueuePush => format!("{}.Add({})", arg(args, 0), arg(args, 1)),
            Builtin::StackPop => format!("PopBack({})", arg(args, 0)),
            Builtin::StackTop | Builtin::QueueBack => format!("{v}[{v}.Count - 1]", v=arg(args, 0)),
            Builtin::StackSize | Builtin::QueueSize => format!("{}.Count", arg(args, 0)),
            Builtin::StackEmpty | Builtin::QueueEmpty => format!("({}.Count == 0)", arg(args, 0)),
            Builtin::QueuePop => format!("PopFront({})", arg(args, 0)),
            Builtin::QueueFront => format!("{}[0]", arg(args, 0)),
            Builtin::MapSet => format!("{}[({}).ToString()] = {}", arg(args, 0), arg(args, 1), arg(args, 2)),
            Builtin::MapGet => format!("{}[({}).ToString()]", arg(args, 0), arg(args, 1)),
            Builtin::MapGetOr => format!("{}.GetValueOrDefault(({}).ToString(), {})", arg(args, 0), arg(args, 1), arg(args, 2)),
            Builtin::MapHas => format!("{}.ContainsKey(({}).ToString())", arg(args, 0), arg(args, 1)),
            Builtin::MapDel => format!("{}.Remove(({}).ToString())", arg(args, 0), arg(args, 1)),
            Builtin::MapClear => format!("{}.Clear()", arg(args, 0)),
            Builtin::MapSize => format!("{}.Count", arg(args, 0)),
            Builtin::MapKeys => format!("{}.Keys.ToList()", arg(args, 0)),
        }
    }

    fn matrix_get(&self, name: &str, i1: &str, i2: &str) -> String {
        format!("{name}[{i1}, {i2}]")
    }
}

impl Brace for CSharp {
    fn prelude(&self, g: &mut Gen<'_>) -> Result<(), String> {
        g.add_line("using System;");
        Ok(())
    }

    fn root_open(&self, g: &mut Gen<'_>) -> Option<String> {
        Some(format!(
            "class {} {{",
            crate::code_identifier(&g.program.name)
        ))
    }

    fn emit_structs(&self, g: &mut Gen<'_>) {
        let structs = g.program.structs.clone();
        for s in &structs {
            g.add_empty_line();
            g.add_line(&format!("class {} {{", s.name));
            g.incr_indent();
            for f in &s.fields {
                let ft = match f.tpe {
                    ExpressionType::Struct => {
                        f.struct_name.clone().unwrap_or_else(|| "object".into())
                    }
                    other => gen_type(other),
                };
                let def_val = match f.tpe {
                    ExpressionType::Integer => "0".to_string(),
                    ExpressionType::Real => "0.0".to_string(),
                    ExpressionType::String => "\"\"".to_string(),
                    ExpressionType::Boolean => "false".to_string(),
                    ExpressionType::Struct => {
                        format!("new {}()", f.struct_name.as_deref().unwrap_or("object"))
                    }
                    _ => "default".to_string(),
                };
                g.add_line(&format!("public {ft} {} = {def_val};", f.name));
            }
            g.decr_indent();
            g.add_line("}");
        }
    }

    fn root_close(&self) -> Option<String> {
        Some("}".to_string())
    }

    fn main_header(&self) -> String {
        "static void Main() {".to_string()
    }

    fn function_header(&self, _g: &Gen<'_>, f: &Function) -> String {
        let params = f
            .parameters
            .iter()
            .map(|p| format!("{} {}", gen_type(p.tpe), p.name))
            .collect::<Vec<_>>()
            .join(", ");
        format!("static {} {}({}) {{", gen_type(f.tpe), f.name, params)
    }

    fn declare_line(&self, _g: &Gen<'_>, name: &str, tpe: ExpressionType, init: &str) -> String {
        format!("{} {} = {};", gen_type(tpe), name, init)
    }

    fn assign_line(&self, name: &str, value: &str) -> String {
        format!("{} = {};", name, value)
    }

    fn call_line(&self, value: &str) -> String {
        format!("{};", value)
    }

    fn output_line(&self, value: &str, newline: bool) -> String {
        if newline {
            format!("Console.WriteLine({});", value)
        } else {
            format!("Console.Write({});", value)
        }
    }

    fn comment_line(&self, text: &str) -> String {
        format!("/* {} */", text)
    }

    fn input_lines(
        &self,
        g: &mut Gen<'_>,
        name: &str,
        prompt: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        if let Some(p) = prompt {
            out.push(format!("Console.Write(\"{}\");", p));
        }
        let base = name.split('[').next().unwrap_or(name);
        out.push(format!("{} = {};", name, read_function(g.var_type(base))));
        Ok(out)
    }

    fn decl_init(
        &self,
        g: &mut Gen<'_>,
        name: &str,
        tpe: ExpressionType,
        init_value: Option<&str>,
        len1: &str,
        len2: &str,
    ) -> Result<String, String> {
        // Scalars carry empty length expressions; only arrays/matrices parse them.
        let d1 = if len1.trim().is_empty() {
            String::new()
        } else {
            self.parse_gen_expr(g, len1)?
        };
        let d2 = if len2.trim().is_empty() {
            String::new()
        } else {
            self.parse_gen_expr(g, len2)?
        };

        let init = |g: &mut Gen<'_>, d: &str| self.parse_gen_expr(g, init_value.unwrap_or(d));
        Ok(match tpe {
            ExpressionType::Void => init_value
                .map(|v| self.parse_gen_expr(g, v))
                .transpose()?
                .unwrap_or_else(|| "{}".to_string()),
            ExpressionType::Integer => init(g, "0")?,
            ExpressionType::Real => init(g, "0.0")?,
            ExpressionType::String => init(g, "\"\"")?,
            ExpressionType::Boolean => init(g, "false")?,
            ExpressionType::IntegerArray => format!("new int[{}]", d1),
            ExpressionType::RealArray => format!("new double[{}]", d1),
            ExpressionType::StringArray => format!("new string[{}]", d1),
            ExpressionType::BooleanArray => format!("new bool[{}]", d1),
            ExpressionType::IntegerMatrix => format!("new int[{}, {}]", d1, d2),
            ExpressionType::RealMatrix => format!("new double[{}, {}]", d1, d2),
            ExpressionType::StringMatrix => format!("new string[{}, {}]", d1, d2),
            ExpressionType::BooleanMatrix => format!("new bool[{}, {}]", d1, d2),
            ExpressionType::Struct => {
                let sname = g.var_struct_name(name).unwrap_or_else(|| "object".into());
                match init_value.filter(|s| !s.trim().is_empty()) {
                    Some(v) => self.parse_gen_expr(g, v)?,
                    None => format!("new {sname}()"),
                }
            }
            ExpressionType::StructArray => {
                let sname = g.var_struct_name(name).unwrap_or_else(|| "object".into());
                format!("new {sname}[{d1}]")
            }
            ExpressionType::Map => "new Dictionary<string, object>()".to_string(),
        })
    }
}

fn gen_type(tpe: ExpressionType) -> String {
    match tpe {
        ExpressionType::Void => "void",
        ExpressionType::Integer => "int",
        ExpressionType::IntegerArray => "int[]",
        ExpressionType::IntegerMatrix => "int[,]",
        ExpressionType::Real => "double",
        ExpressionType::RealArray => "double[]",
        ExpressionType::RealMatrix => "double[,]",
        ExpressionType::String => "string",
        ExpressionType::StringArray => "string[]",
        ExpressionType::StringMatrix => "string[,]",
        ExpressionType::Boolean => "bool",
        ExpressionType::BooleanArray => "bool[]",
        ExpressionType::BooleanMatrix => "bool[,]",
        ExpressionType::Struct => "object",
        ExpressionType::StructArray => "object[]",
        ExpressionType::Map => "Dictionary<string, object>",
    }
    .to_string()
}

fn read_function(tpe: Option<ExpressionType>) -> String {
    match tpe {
        None => "Console.ReadLine()",
        Some(ExpressionType::Integer)
        | Some(ExpressionType::IntegerArray)
        | Some(ExpressionType::IntegerMatrix) => "Convert.ToInt32(Console.ReadLine())",
        Some(ExpressionType::Real)
        | Some(ExpressionType::RealArray)
        | Some(ExpressionType::RealMatrix) => "Convert.ToDouble(Console.ReadLine())",
        Some(ExpressionType::Boolean)
        | Some(ExpressionType::BooleanArray)
        | Some(ExpressionType::BooleanMatrix) => "Convert.ToBoolean(Console.ReadLine())",
        _ => "Console.ReadLine()",
    }
    .to_string()
}

#[allow(dead_code)]
fn random_field(g: &Gen<'_>) -> Option<String> {
    program_uses(g.program, Builtin::RandomInteger)
        .then(|| "static Random random = new Random();".to_string())
}
