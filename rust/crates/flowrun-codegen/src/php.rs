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

    fn field_get(&self, target: &str, field: &str) -> String {
        format!("{target}->{field}")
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
            Builtin::Clock => "(microtime(true) * 1000000.0)".to_string(),
            Builtin::ClocksPerSec => "1000000.0".to_string(),
            Builtin::Time => "time()".to_string(),
            Builtin::DiffTime => format!("({} - {})", arg(args, 0), arg(args, 1)),
            Builtin::NowMs => "(microtime(true) * 1000.0)".to_string(),
            Builtin::NowUs => "(microtime(true) * 1000000.0)".to_string(),
            Builtin::ElapsedMs => format!("((microtime(true) * 1000.0) - ({}))", arg(args, 0)),
            Builtin::ElapsedSec => format!(
                "(((microtime(true) * 1000000.0) - ({})) / 1000000.0)",
                arg(args, 0)
            ),
            Builtin::Round => format!("round({})", arg(args, 0)),
            Builtin::Trunc => format!("(float)intval({})", arg(args, 0)),
            Builtin::Cbrt => format!("pow({}, 1.0 / 3.0)", arg(args, 0)),
            Builtin::Exp => format!("exp({})", arg(args, 0)),
            Builtin::Hypot => format!("hypot({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Asin => format!("asin({})", arg(args, 0)),
            Builtin::Acos => format!("acos({})", arg(args, 0)),
            Builtin::Atan => format!("atan({})", arg(args, 0)),
            Builtin::Atan2 => format!("atan2({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Fmod => format!("fmod({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Min => format!("min({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Max => format!("max({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Clamp => format!(
                "max({}, min({}, {}))",
                arg(args, 1),
                arg(args, 0),
                arg(args, 2)
            ),
            Builtin::Gcd => format!("gcd({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Lcm => format!("lcm({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::RandomRange => format!("rand({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::RandomReal => "(mt_rand() / mt_getrandmax())".to_string(),
            Builtin::Substring => format!(
                "substr({0}, {1}, ({2}) - ({1}))",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::IndexOf => format!(
                "(($p = strpos({}, {})) === false ? -1 : $p)",
                arg(args, 0),
                arg(args, 1)
            ),
            Builtin::Contains => format!("str_contains({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::ToUpper => format!("strtoupper({})", arg(args, 0)),
            Builtin::ToLower => format!("strtolower({})", arg(args, 0)),
            Builtin::Trim => format!("trim({})", arg(args, 0)),
            Builtin::Replace => format!(
                "str_replace({}, {}, {})",
                arg(args, 1),
                arg(args, 2),
                arg(args, 0)
            ),
            Builtin::IntToReal => format!("floatval({})", arg(args, 0)),
            Builtin::IntToString => format!("strval({})", arg(args, 0)),
            Builtin::RealToString => format!("strval({})", arg(args, 0)),
            Builtin::StringToReal => format!("floatval({})", arg(args, 0)),
            Builtin::BoolToString => format!("(({}) ? \"true\" : \"false\")", arg(args, 0)),
            Builtin::Fixed => format!(
                "number_format({}, {}, \".\", \"\")",
                arg(args, 0),
                arg(args, 1)
            ),
            // <vector>
            Builtin::PushBack => format!("array_push({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::PopBack => format!("array_pop({})", arg(args, 0)),
            Builtin::VecInsert => format!(
                "array_splice({}, {}, 0, [{}])",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::VecErase => format!("array_splice({}, {}, 1)[0]", arg(args, 0), arg(args, 1)),
            Builtin::VecClear => format!("({} = [])", arg(args, 0)),
            Builtin::VecResize => format!(
                "({v} = array_pad(array_slice({v}, 0, {n}), {n}, 0))",
                v = arg(args, 0),
                n = arg(args, 1)
            ),
            Builtin::VecSize => format!("count({})", arg(args, 0)),
            Builtin::VecEmpty => format!("(count({}) === 0)", arg(args, 0)),
            Builtin::VecFront => format!("{}[0]", arg(args, 0)),
            Builtin::VecBack => format!("{v}[count({v}) - 1]", v = arg(args, 0)),
            Builtin::VecAt => format!("{}[{}]", arg(args, 0), arg(args, 1)),
            Builtin::VecSort => format!("sort({})", arg(args, 0)),
            Builtin::VecReverse => format!("({v} = array_reverse({v}))", v = arg(args, 0)),
            Builtin::VecFind => format!(
                "(($i = array_search({}, {}, true)) === false ? -1 : $i)",
                arg(args, 1),
                arg(args, 0)
            ),
            Builtin::VecContains => format!("in_array({}, {}, true)", arg(args, 1), arg(args, 0)),
            Builtin::VecSwap => format!(
                "vec_swap({}, {}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::VecSum => format!("array_sum({})", arg(args, 0)),
            Builtin::VecMin => format!("min({})", arg(args, 0)),
            Builtin::VecMax => format!("max({})", arg(args, 0)),
            Builtin::VecJoin => format!("implode({}, {})", arg(args, 1), arg(args, 0)),
            Builtin::VecSortDesc => format!("rsort({})", arg(args, 0)),
            Builtin::VecSortBy => format!("vec_sort_by({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecSortByDesc => {
                format!("vec_sort_by_desc({}, {})", arg(args, 0), arg(args, 1))
            }
            Builtin::VecFindBy => format!(
                "vec_find_by({}, {}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::VecAvg => format!("(array_sum({v}) / count({v}))", v = arg(args, 0)),
            Builtin::StackPush | Builtin::QueuePush => {
                format!("array_push({}, {})", arg(args, 0), arg(args, 1))
            }
            Builtin::StackPop => format!("array_pop({})", arg(args, 0)),
            Builtin::StackTop | Builtin::QueueBack => {
                format!("{v}[count({v}) - 1]", v = arg(args, 0))
            }
            Builtin::StackSize | Builtin::QueueSize => format!("count({})", arg(args, 0)),
            Builtin::StackEmpty | Builtin::QueueEmpty => format!("(count({}) === 0)", arg(args, 0)),
            Builtin::QueuePop => format!("array_shift({})", arg(args, 0)),
            Builtin::QueueFront => format!("{}[0]", arg(args, 0)),
            Builtin::MapSet => format!(
                "{}[(string)({})] = {}",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::MapGet => format!("{}[(string)({})]", arg(args, 0), arg(args, 1)),
            Builtin::MapGetOr => format!(
                "({m}[(string)({k})] ?? ({d}))",
                m = arg(args, 0),
                k = arg(args, 1),
                d = arg(args, 2)
            ),
            Builtin::MapHas => format!(
                "array_key_exists((string)({}), {})",
                arg(args, 1),
                arg(args, 0)
            ),
            Builtin::MapDel => format!("map_del({}, (string)({}))", arg(args, 0), arg(args, 1)),
            Builtin::MapClear => format!("({} = [])", arg(args, 0)),
            Builtin::MapSize => format!("count({})", arg(args, 0)),
            Builtin::MapKeys => format!("array_keys({})", arg(args, 0)),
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
        let php_target = name.replace('.', "->");
        format!("${} = {};", php_target, value)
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
        name: &str,
        tpe: ExpressionType,
        init_value: Option<&str>,
        len1: &str,
        len2: &str,
    ) -> Result<String, String> {
        let arr_elem = |elem_default: &str, g: &mut Gen<'_>| -> Result<String, String> {
            let n = self.parse_gen_expr(g, len1)?;
            Ok(format!("array_fill(0, {n}, {elem_default})"))
        };
        let mat_elem = |elem_default: &str, g: &mut Gen<'_>| -> Result<String, String> {
            let r = self.parse_gen_expr(g, len1)?;
            let c = self.parse_gen_expr(g, len2)?;
            Ok(format!(
                "array_fill(0, {r}, array_fill(0, {c}, {elem_default}))"
            ))
        };
        match tpe {
            ExpressionType::IntegerArray => arr_elem("0", g),
            ExpressionType::RealArray => arr_elem("0.0", g),
            ExpressionType::StringArray => arr_elem("\"\"", g),
            ExpressionType::BooleanArray => arr_elem("false", g),
            ExpressionType::IntegerMatrix => mat_elem("0", g),
            ExpressionType::RealMatrix => mat_elem("0.0", g),
            ExpressionType::StringMatrix => mat_elem("\"\"", g),
            ExpressionType::BooleanMatrix => mat_elem("false", g),
            ExpressionType::Void => self.parse_gen_expr(g, init_value.unwrap_or("")),
            ExpressionType::Boolean => self.parse_gen_expr(g, init_value.unwrap_or("false")),
            ExpressionType::Integer => self.parse_gen_expr(g, init_value.unwrap_or("0")),
            ExpressionType::Real => self.parse_gen_expr(g, init_value.unwrap_or("0.0")),
            ExpressionType::String => self.parse_gen_expr(g, init_value.unwrap_or("\"\"")),
            ExpressionType::Struct => {
                let sname = g.var_struct_name(name).unwrap_or_else(|| "stdClass".into());
                match init_value.filter(|s| !s.trim().is_empty()) {
                    Some(v) => self.parse_gen_expr(g, v),
                    None => Ok(format!("new {sname}()")),
                }
            }
            ExpressionType::StructArray => {
                let sname = g.var_struct_name(name).unwrap_or_else(|| "stdClass".into());
                let d1 = if len1.trim().is_empty() {
                    "0".to_string()
                } else {
                    self.parse_gen_expr(g, len1)?
                };
                Ok(format!("array_map(fn() => new {sname}(), range(1, {d1}))"))
            }
            ExpressionType::Map => Ok("[]".to_string()),
        }
    }

    fn emit_structs(&self, g: &mut Gen<'_>) {
        let structs = g.program.structs.clone();
        for s in &structs {
            g.add_empty_line();
            g.add_line(&format!("class {} {{", s.name));
            g.incr_indent();
            for f in &s.fields {
                let def_val = match f.tpe {
                    ExpressionType::Integer => "0",
                    ExpressionType::Real => "0.0",
                    ExpressionType::String => "\"\"",
                    ExpressionType::Boolean => "false",
                    _ => "null",
                };
                g.add_line(&format!("public ${} = {def_val};", f.name));
            }
            g.decr_indent();
            g.add_line("}");
        }
    }
}
