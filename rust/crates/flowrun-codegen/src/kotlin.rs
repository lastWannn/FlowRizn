//! `codegen/KotlinGenerator.scala`.

use crate::brace::{arg, generate_gen, Brace};
use crate::{CodeGen, Gen};
use flowrun_core::{Builtin, ExpressionType, Function};

pub struct Kotlin;

impl CodeGen for Kotlin {
    fn generate(&self, g: &mut Gen<'_>) -> Result<(), String> {
        generate_gen(self, g)
    }

    fn predef_fun(&self, builtin: Builtin, args: &[String]) -> String {
        match builtin {
            Builtin::Abs => format!("abs({})", arg(args, 0)),
            Builtin::Floor => format!("floor({})", arg(args, 0)),
            Builtin::Ceil => format!("ceil({})", arg(args, 0)),
            Builtin::RandomInteger => format!("(0 until {}).random()", arg(args, 0)),
            Builtin::Sin => format!("sin({})", arg(args, 0)),
            Builtin::Cos => format!("cos({})", arg(args, 0)),
            Builtin::Tan => format!("tan({})", arg(args, 0)),
            Builtin::Ln => format!("log({})", arg(args, 0)),
            Builtin::Log10 => format!("log10({})", arg(args, 0)),
            Builtin::Log2 => format!("log10({})/log10(2)", arg(args, 0)),
            Builtin::Sqrt => format!("sqrt({})", arg(args, 0)),
            Builtin::Pow => format!("pow({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Length => format!("{}.length()", arg(args, 0)),
            Builtin::CharAt => format!("{}.charAt({})", arg(args, 0), arg(args, 1)),
            Builtin::RealToInteger => format!("(int){}", arg(args, 0)),
            Builtin::StringToInteger => format!(
                "try {{ Integer.parseInt({}) }} catch (NumberFormatException e) {{ 0 }}",
                arg(args, 0)
            ),
            Builtin::ReadInput => "readLine()".to_string(),
            Builtin::ClearOutput => "print(\"\\u001b[H\\u001b[2J\")".to_string(),
            Builtin::NumRows => format!("{}.size", arg(args, 0)),
            Builtin::NumCols => format!("{}(1).size", arg(args, 0)),
        }
    }
}

impl Brace for Kotlin {
    fn prelude(&self, g: &mut Gen<'_>) -> Result<(), String> {
        g.add_line("import kotlin.math.*");
        Ok(())
    }

    fn main_header(&self) -> String {
        "fun main() {".to_string()
    }

    fn function_header(&self, _g: &Gen<'_>, f: &Function) -> String {
        let params = f
            .parameters
            .iter()
            .map(|p| format!("{}: {}", p.name, gen_type(p.tpe)))
            .collect::<Vec<_>>()
            .join(", ");
        format!("fun {}({}): {} {{", f.name, params, gen_type(f.tpe))
    }

    fn declare_line(&self, _g: &Gen<'_>, name: &str, tpe: ExpressionType, init: &str) -> String {
        format!("var {}: {} = {}", name, gen_type(tpe), init)
    }

    fn assign_line(&self, name: &str, value: &str) -> String {
        format!("{} = {}", name, value)
    }

    fn call_line(&self, value: &str) -> String {
        value.to_string()
    }

    fn output_line(&self, value: &str, newline: bool) -> String {
        if newline {
            format!("println({})", value)
        } else {
            format!("print({})", value)
        }
    }

    fn comment_line(&self, text: &str) -> String {
        format!("/* {} */", text)
    }

    fn return_line(&self, value: &str) -> String {
        format!("return {value}")
    }

    fn do_footer(&self, cond: &str) -> String {
        format!("}} while ({})", cond)
    }

    fn for_header(&self, var: &str, start: &str, end: &str, incr: &str) -> String {
        format!("for ({} in {}..{} step {}) {{", var, start, end, incr)
    }

    fn input_lines(
        &self,
        g: &mut Gen<'_>,
        name: &str,
        prompt: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        if let Some(p) = prompt {
            out.push(format!("print(\"{}\")", p));
        }
        let base = name.split('[').next().unwrap_or(name);
        let read = read_function(g.var_type(base));
        let gen_name = self.parse_gen_expr(g, name)?;
        out.push(format!("{} = {}", gen_name, read));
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
            ExpressionType::IntegerArray => format!("Array<Int>({}) {{ 0 }}", d1),
            ExpressionType::RealArray => format!("Array<Double>({}) {{ 0.0 }}", d1),
            ExpressionType::StringArray => format!("Array<String>({}) {{ \"\" }}", d1),
            ExpressionType::BooleanArray => format!("Array<Boolean>({}) {{ false }}", d1),
            ExpressionType::IntegerMatrix => {
                format!("Array({}) {{ Array<Int>({}) {{ 0 }} }}", d1, d2)
            }
            ExpressionType::RealMatrix => {
                format!("Array({}) {{ Array<Double>({}) {{ 0.0 }} }}", d1, d2)
            }
            ExpressionType::StringMatrix => {
                format!("Array({}) {{ Array<String>({}) {{ \"\" }} }}", d1, d2)
            }
            ExpressionType::BooleanMatrix => {
                format!("Array({}) {{ Array<Boolean>({}) {{ false }} }}", d1, d2)
            }
        })
    }
}

fn gen_type(tpe: ExpressionType) -> String {
    match tpe {
        ExpressionType::Void => "Unit",
        ExpressionType::Integer => "Int",
        ExpressionType::IntegerArray => "Int[]",
        ExpressionType::IntegerMatrix => "Int[][]",
        ExpressionType::Real => "Double",
        ExpressionType::RealArray => "Double[]",
        ExpressionType::RealMatrix => "Double[][]",
        ExpressionType::String => "String",
        ExpressionType::StringArray => "String[]",
        ExpressionType::StringMatrix => "String[][]",
        ExpressionType::Boolean => "Boolean",
        ExpressionType::BooleanArray => "Boolean[]",
        ExpressionType::BooleanMatrix => "Boolean[][]",
    }
    .to_string()
}

fn read_function(tpe: Option<ExpressionType>) -> String {
    match tpe {
        None => "readLine()",
        Some(ExpressionType::Integer)
        | Some(ExpressionType::IntegerArray)
        | Some(ExpressionType::IntegerMatrix) => "readLine()!!.toInt()",
        Some(ExpressionType::Real)
        | Some(ExpressionType::RealArray)
        | Some(ExpressionType::RealMatrix) => "readLine()!!.toDouble()",
        Some(ExpressionType::Boolean)
        | Some(ExpressionType::BooleanArray)
        | Some(ExpressionType::BooleanMatrix) => "readLine()!!.toBoolean()",
        _ => "readLine()",
    }
    .to_string()
}
