//! `codegen/CPlusPlusGenerator.scala`.

use crate::brace::{arg, generate_gen, Brace};
use crate::{CodeGen, Gen};
use flowrun_core::{Builtin, ExpressionType, Function};

pub struct CPlusPlus;

impl CodeGen for CPlusPlus {
    fn generate(&self, g: &mut Gen<'_>) -> Result<(), String> {
        generate_gen(self, g)
    }

    fn predef_fun(&self, builtin: Builtin, args: &[String]) -> String {
        match builtin {
            Builtin::Abs => format!("abs({})", arg(args, 0)),
            Builtin::Floor => format!("floor({})", arg(args, 0)),
            Builtin::Ceil => format!("ceil({})", arg(args, 0)),
            Builtin::RandomInteger => format!("(rand() % {})", arg(args, 0)),
            Builtin::Sin => format!("sin({})", arg(args, 0)),
            Builtin::Cos => format!("cos({})", arg(args, 0)),
            Builtin::Tan => format!("tan({})", arg(args, 0)),
            Builtin::Ln => format!("log({})", arg(args, 0)),
            Builtin::Log10 => format!("log10({})", arg(args, 0)),
            Builtin::Log2 => format!("log10({})/log10(2)", arg(args, 0)),
            Builtin::Sqrt => format!("Math.sqrt({})", arg(args, 0)),
            Builtin::Pow => format!("Math.pow({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Length => format!("{}.length()", arg(args, 0)),
            Builtin::CharAt => format!("{}.charAt({})", arg(args, 0), arg(args, 1)),
            Builtin::RealToInteger => format!("(int){}", arg(args, 0)),
            Builtin::StringToInteger => format!("atoi({})", arg(args, 0)),
            Builtin::ReadInput => format!("scanf(\"%s\", {})", arg(args, 0)),
            Builtin::ClearOutput => "printf(\"\\e[1;1H\\e[2J\")".to_string(),
            Builtin::NumRows => {
                let a = arg(args, 0);
                format!("sizeof({a}) / sizeof({a}[0])")
            }
            Builtin::NumCols => {
                let a = arg(args, 0);
                format!("(sizeof({a})/sizeof({a}[0][0])) / (sizeof({a})/sizeof({a}[0]))")
            }
        }
    }
}

impl Brace for CPlusPlus {
    fn prelude(&self, g: &mut Gen<'_>) -> Result<(), String> {
        g.add_line("using namespace std;");
        g.add_line("#include <stdbool.h>");
        g.add_line("#include <cmath>");
        g.add_line("#include <iostream>");
        Ok(())
    }

    fn main_header(&self) -> String {
        "int main() {".to_string()
    }

    fn main_footer(&self) -> Vec<String> {
        vec!["return 0;".to_string()]
    }

    fn function_header(&self, _g: &Gen<'_>, f: &Function) -> String {
        let params = f
            .parameters
            .iter()
            .map(|p| format!("{} {}", gen_type(p.tpe), p.name))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{} {}({}) {{", gen_type(f.tpe), f.name, params)
    }

    fn declare_line(&self, _g: &Gen<'_>, name: &str, tpe: ExpressionType, init: &str) -> String {
        match tpe {
            ExpressionType::Integer => format!("int {} = {};", name, init),
            ExpressionType::Real => format!("double {} = {};", name, init),
            ExpressionType::String => format!("char {}[] = {};", name, init),
            ExpressionType::Boolean => format!("bool {} = {};", name, init),
            // Arrays/matrices arrive from `decl_init` as a full multi-line chunk.
            _ => init.to_string(),
        }
    }

    fn assign_line(&self, name: &str, value: &str) -> String {
        format!("{} = {};", name, value)
    }

    fn call_line(&self, value: &str) -> String {
        format!("{};", value)
    }

    fn output_line(&self, value: &str, newline: bool) -> String {
        if newline {
            format!("cout << {} << endl;", value)
        } else {
            format!("cout << {};", value)
        }
    }

    fn output_line_typed(&self, _g: &Gen<'_>, value: &str, newline: bool) -> String {
        self.output_line(value, newline)
    }

    fn comment_line(&self, text: &str) -> String {
        format!("/* {} */", text)
    }

    fn for_header(&self, var: &str, start: &str, end: &str, incr: &str) -> String {
        format!("for (int {var} = {start}; {var} <= {end}; {var} += {incr}) {{")
    }

    fn input_lines(
        &self,
        g: &mut Gen<'_>,
        name: &str,
        prompt: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let _ = g;
        let mut out = Vec::new();
        if let Some(p) = prompt {
            out.push(format!("cout << \"{}\";", p));
        }
        out.push(format!("cin >> {};", name));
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
            ExpressionType::IntegerArray => format!(
                "int {name}[{d1}];\nfor (int i = 0; i < {d1}; i++) {{\n  {name}[i] = 0;\n}}\n"
            ),
            ExpressionType::RealArray => format!(
                "double {name}[{d1}];\nfor (int i = 0; i < {d1}; i++) {{\n  {name}[i] = 0.0;\n}}\n"
            ),
            ExpressionType::StringArray => format!(
                "char {name}[{d1}][100];\nfor (int i = 0; i < {d1}; i++) {{\n  strcpy({name}[i], \"\");\n}}\n"
            ),
            ExpressionType::BooleanArray => format!(
                "bool {name}[{d1}];\nfor (int i = 0; i < {d1}; i++) {{\n  {name}[i] = false;\n}}\n"
            ),
            ExpressionType::IntegerMatrix => format!(
                "int {name}[{d1}];\nfor (int i = 0; i < {d1}; i++) {{\n  for (int j = 0; j < {d2}; j++) {{\n    {name}[i][j] = 0;\n  }}\n}}\n"
            ),
            ExpressionType::RealMatrix => format!(
                "double {name}[{d1}];\nfor (int i = 0; i < {d1}; i++) {{\n  for (int j = 0; j < {d2}; j++) {{\n    {name}[i][j] = 0.0;\n  }}\n}}\n"
            ),
            ExpressionType::StringMatrix => format!(
                "char {name}[{d1}][100];\nfor (int i = 0; i < {d1}; i++) {{\n  for (int j = 0; j < {d2}; j++) {{\n    strcpy({name}[i][j], \"\");\n  }}\n}}\n"
            ),
            ExpressionType::BooleanMatrix => format!(
                "bool {name}[{d1}];\nfor (int i = 0; i < {d1}; i++) {{\n  for (int j = 0; j < {d2}; j++) {{\n    {name}[i][j] = false;\n  }}\n}}\n"
            ),
        })
    }
}

fn gen_type(tpe: ExpressionType) -> String {
    match tpe {
        ExpressionType::Void => "void",
        ExpressionType::Integer => "int",
        ExpressionType::IntegerArray => "int*",
        ExpressionType::IntegerMatrix => "int**",
        ExpressionType::Real => "double",
        ExpressionType::RealArray | ExpressionType::RealMatrix => "double",
        ExpressionType::String => "char",
        ExpressionType::StringArray | ExpressionType::StringMatrix => "char",
        ExpressionType::Boolean => "bool",
        ExpressionType::BooleanArray | ExpressionType::BooleanMatrix => "bool",
    }
    .to_string()
}
