//! `codegen/PhpGenerator.scala`.

use crate::brace::{arg, generate_gen, Brace};
use crate::{CodeGen, Gen};
use flowrun_core::{Builtin, ExpressionType, Function};

pub struct Php;

impl CodeGen for Php {
    fn generate(&self, g: &mut Gen<'_>) -> Result<(), String> {
        generate_gen(self, g)
    }

    fn ident_prefix(&self) -> &str {
        "$"
    }

    /// FlowRun statements carry bare names (`n = 10`), so PHP needs the `$`
    /// added on both sides: in expressions and in statement targets.
    fn var_name(&self, name: &str) -> String {
        name.to_string()
    }

    fn array_get(&self, name: &str, index: &str) -> String {
        format!("${name}[{index}]")
    }

    fn matrix_get(&self, name: &str, i1: &str, i2: &str) -> String {
        format!("${name}[{i1}][{i2}]")
    }

    fn predef_fun(&self, builtin: Builtin, args: &[String]) -> String {
        match builtin {
            Builtin::Abs => format!("abs({})", arg(args, 0)),
            Builtin::Floor => format!("floor({})", arg(args, 0)),
            Builtin::Ceil => format!("ceil({})", arg(args, 0)),
            Builtin::RandomInteger => format!("rand(0,{})", arg(args, 0)),
            Builtin::Sin => format!("sin({})", arg(args, 0)),
            Builtin::Cos => format!("cos({})", arg(args, 0)),
            Builtin::Tan => format!("tan({})", arg(args, 0)),
            Builtin::Ln => format!("log({})", arg(args, 0)),
            Builtin::Log10 => format!("log10({})", arg(args, 0)),
            Builtin::Log2 => format!("log2({})", arg(args, 0)),
            Builtin::Sqrt => format!("sqrt({})", arg(args, 0)),
            Builtin::Pow => format!("pow({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Length => format!("strlen({})", arg(args, 0)),
            Builtin::CharAt => format!("{}[{}]", arg(args, 0), arg(args, 1)),
            Builtin::RealToInteger => arg(args, 0),
            Builtin::StringToInteger => format!("intval({})", arg(args, 0)),
            Builtin::ReadInput => "readline()".to_string(),
            Builtin::ClearOutput => "echo chr(27).chr(91).'H'.chr(27).chr(91).'J';".to_string(),
            Builtin::NumRows => format!("count({})", arg(args, 0)),
            Builtin::NumCols => format!("count({}[0])", arg(args, 0)),
        }
    }
}

impl Brace for Php {
    fn prelude(&self, g: &mut Gen<'_>) -> Result<(), String> {
        g.add_line("<?php");
        Ok(())
    }

    fn root_close(&self) -> Option<String> {
        Some("?>".to_string())
    }

    fn main_header(&self) -> String {
        String::new()
    }

    fn main_wrapper(&self) -> bool {
        false
    }

    fn function_header(&self, _g: &Gen<'_>, f: &Function) -> String {
        let params = f
            .parameters
            .iter()
            .map(|p| format!("${}", p.name))
            .collect::<Vec<_>>()
            .join(", ");
        format!("function {}({}) {{", f.name, params)
    }

    fn declare_line(&self, _g: &Gen<'_>, name: &str, tpe: ExpressionType, init: &str) -> String {
        let _ = tpe;
        format!("${} = {};", name, init)
    }

    fn assign_line(&self, name: &str, value: &str) -> String {
        format!("${} = {};", name, value)
    }

    fn call_line(&self, value: &str) -> String {
        format!("{};", value)
    }

    fn output_line(&self, value: &str, newline: bool) -> String {
        // Upstream drops `newline` here too; PHP_EOL keeps the output readable.
        if newline {
            format!("print({} . PHP_EOL);", value)
        } else {
            format!("print({});", value)
        }
    }

    fn comment_line(&self, text: &str) -> String {
        format!("/* {} */", text)
    }

    fn do_footer(&self, cond: &str) -> String {
        format!("}} while ({});", cond)
    }

    fn for_header(&self, var: &str, start: &str, end: &str, incr: &str) -> String {
        format!("for (${var} = {start}; ${var} <= {end}; ${var} += {incr}) {{")
    }

    fn input_lines(
        &self,
        _g: &mut Gen<'_>,
        name: &str,
        prompt: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let line = match prompt {
            Some(p) => format!("${} = readline(\"{}\");", name, p),
            None => format!("${} = readline();", name),
        };
        Ok(vec![line])
    }

    fn decl_init(
        &self,
        g: &mut Gen<'_>,
        _name: &str,
        tpe: ExpressionType,
        init_value: Option<&str>,
        _len1: &str,
        _len2: &str,
    ) -> Result<String, String> {
        let default = match tpe {
            ExpressionType::Void => "",
            ExpressionType::Boolean => "false",
            ExpressionType::Integer => "0",
            ExpressionType::Real => "0.0",
            ExpressionType::String => "\"\"",
            _ => return Err("No default value for array or matrix".to_string()),
        };
        self.parse_gen_expr(g, init_value.unwrap_or(default))
    }
}
