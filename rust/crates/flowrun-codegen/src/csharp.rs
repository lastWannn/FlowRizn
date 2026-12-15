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
        _name: &str,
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
