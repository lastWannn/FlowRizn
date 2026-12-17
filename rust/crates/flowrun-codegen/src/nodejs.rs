//! `codegen/NodeJsGenerator.scala`.

use crate::brace::{arg, generate_gen, Brace};
use crate::{CodeGen, Gen, ProgramExt};
use flowrun_core::{Builtin, ExpressionType, Function};

pub struct NodeJs;

impl CodeGen for NodeJs {
    fn generate(&self, g: &mut Gen<'_>) -> Result<(), String> {
        generate_gen(self, g)
    }

    fn predef_fun(&self, builtin: Builtin, args: &[String]) -> String {
        match builtin {
            Builtin::Abs => format!("Math.abs({})", arg(args, 0)),
            Builtin::Floor => format!("Math.floor({})", arg(args, 0)),
            Builtin::Ceil => format!("Math.ceil({})", arg(args, 0)),
            Builtin::RandomInteger => format!("Math.floor(Math.random()*{})", arg(args, 0)),
            Builtin::Sin => format!("Math.sin({})", arg(args, 0)),
            Builtin::Cos => format!("Math.cos({})", arg(args, 0)),
            Builtin::Tan => format!("Math.tan({})", arg(args, 0)),
            Builtin::Ln => format!("Math.log({})", arg(args, 0)),
            Builtin::Log10 => format!("Math.log10({})", arg(args, 0)),
            Builtin::Log2 => format!("Math.log2({})", arg(args, 0)),
            Builtin::Sqrt => format!("Math.sqrt({})", arg(args, 0)),
            Builtin::Pow => format!("Math.pow({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Length => format!("{}.length", arg(args, 0)),
            Builtin::CharAt => format!("{}.charAt({})", arg(args, 0), arg(args, 1)),
            Builtin::RealToInteger => arg(args, 0),
            Builtin::StringToInteger => format!("parseInt({})", arg(args, 0)),
            Builtin::ReadInput => "line".to_string(),
            Builtin::ClearOutput => "process.stdout.write('\\x1Bc')".to_string(),
            Builtin::NumRows => format!("{}.length", arg(args, 0)),
            Builtin::NumCols => format!("{}[0].length", arg(args, 0)),
            Builtin::Clock => "(performance.now() * 1000)".to_string(),
            Builtin::ClocksPerSec => "1000000.0".to_string(),
            Builtin::Time => "Math.floor(Date.now() / 1000)".to_string(),
            Builtin::DiffTime => format!("({} - {})", arg(args, 0), arg(args, 1)),
            Builtin::NowMs => "performance.now()".to_string(),
            Builtin::NowUs => "(performance.now() * 1000)".to_string(),
            Builtin::ElapsedMs => format!("(performance.now() - ({}))", arg(args, 0)),
            Builtin::ElapsedSec => format!(
                "(((performance.now() * 1000) - ({})) / 1000000.0)",
                arg(args, 0)
            ),
            Builtin::Round => format!("Math.round({})", arg(args, 0)),
            Builtin::Trunc => format!("Math.trunc({})", arg(args, 0)),
            Builtin::Cbrt => format!("Math.cbrt({})", arg(args, 0)),
            Builtin::Exp => format!("Math.exp({})", arg(args, 0)),
            Builtin::Hypot => format!("Math.hypot({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Asin => format!("Math.asin({})", arg(args, 0)),
            Builtin::Acos => format!("Math.acos({})", arg(args, 0)),
            Builtin::Atan => format!("Math.atan({})", arg(args, 0)),
            Builtin::Atan2 => format!("Math.atan2({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Fmod => format!("(({}) % ({}))", arg(args, 0), arg(args, 1)),
            Builtin::Min => format!("Math.min({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Max => format!("Math.max({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Clamp => format!(
                "Math.max({}, Math.min({}, {}))",
                arg(args, 1),
                arg(args, 0),
                arg(args, 2)
            ),
            Builtin::Gcd => format!("gcd({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Lcm => format!("lcm({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::RandomRange => format!(
                "(Math.floor(Math.random() * (({1}) - ({0}) + 1)) + ({0}))",
                arg(args, 0),
                arg(args, 1)
            ),
            Builtin::RandomReal => "Math.random()".to_string(),
            Builtin::Substring => format!(
                "{}.substring({}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::IndexOf => format!("{}.indexOf({})", arg(args, 0), arg(args, 1)),
            Builtin::Contains => format!("{}.includes({})", arg(args, 0), arg(args, 1)),
            Builtin::ToUpper => format!("{}.toUpperCase()", arg(args, 0)),
            Builtin::ToLower => format!("{}.toLowerCase()", arg(args, 0)),
            Builtin::Trim => format!("{}.trim()", arg(args, 0)),
            Builtin::Replace => format!(
                "{}.replaceAll({}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::IntToReal => format!("Number({})", arg(args, 0)),
            Builtin::IntToString => format!("String({})", arg(args, 0)),
            Builtin::RealToString => format!("String({})", arg(args, 0)),
            Builtin::StringToReal => format!("parseFloat({})", arg(args, 0)),
            Builtin::BoolToString => format!("String({})", arg(args, 0)),
            Builtin::Fixed => format!("Number({}).toFixed({})", arg(args, 0), arg(args, 1)),
            // <vector>
            Builtin::PushBack => format!("{}.push({})", arg(args, 0), arg(args, 1)),
            Builtin::PopBack => format!("{}.pop()", arg(args, 0)),
            Builtin::VecInsert => format!(
                "{}.splice({}, 0, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::VecErase => format!("{}.splice({}, 1)[0]", arg(args, 0), arg(args, 1)),
            Builtin::VecClear => format!("({}.length = 0)", arg(args, 0)),
            Builtin::VecResize => format!("({}.length = {})", arg(args, 0), arg(args, 1)),
            Builtin::VecSize => format!("{}.length", arg(args, 0)),
            Builtin::VecEmpty => format!("({}.length === 0)", arg(args, 0)),
            Builtin::VecFront => format!("{}[0]", arg(args, 0)),
            Builtin::VecBack => format!("{v}[{v}.length - 1]", v = arg(args, 0)),
            Builtin::VecAt => format!("{}[{}]", arg(args, 0), arg(args, 1)),
            Builtin::VecSort => format!("{}.sort((a, b) => a - b)", arg(args, 0)),
            Builtin::VecReverse => format!("{}.reverse()", arg(args, 0)),
            Builtin::VecFind => format!("{}.indexOf({})", arg(args, 0), arg(args, 1)),
            Builtin::VecContains => format!("{}.includes({})", arg(args, 0), arg(args, 1)),
            Builtin::VecSwap => format!(
                "[{v}[{i}], {v}[{j}]] = [{v}[{j}], {v}[{i}]]",
                v = arg(args, 0),
                i = arg(args, 1),
                j = arg(args, 2)
            ),
            Builtin::VecSum => format!("{}.reduce((a, b) => a + b, 0)", arg(args, 0)),
            Builtin::VecMin => format!("Math.min(...{})", arg(args, 0)),
            Builtin::VecMax => format!("Math.max(...{})", arg(args, 0)),
            Builtin::VecJoin => format!("{}.join({})", arg(args, 0), arg(args, 1)),
            Builtin::VecSortDesc => format!("{}.sort((a, b) => b - a)", arg(args, 0)),
            Builtin::VecSortBy => format!(
                "{}.sort((a, b) => a[{f}] > b[{f}] ? 1 : -1)",
                arg(args, 0),
                f = arg(args, 1)
            ),
            Builtin::VecSortByDesc => format!(
                "{}.sort((a, b) => b[{f}] > a[{f}] ? 1 : -1)",
                arg(args, 0),
                f = arg(args, 1)
            ),
            Builtin::VecFindBy => format!(
                "{}.findIndex(_x => _x[{}] === {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::VecAvg => format!(
                "({v}.reduce((a, b) => a + b, 0) / {v}.length)",
                v = arg(args, 0)
            ),
            Builtin::StackPush | Builtin::QueuePush => {
                format!("{}.push({})", arg(args, 0), arg(args, 1))
            }
            Builtin::StackPop => format!("{}.pop()", arg(args, 0)),
            Builtin::StackTop | Builtin::QueueBack => {
                format!("{v}[{v}.length - 1]", v = arg(args, 0))
            }
            Builtin::StackSize | Builtin::QueueSize => format!("{}.length", arg(args, 0)),
            Builtin::StackEmpty | Builtin::QueueEmpty => format!("({}.length === 0)", arg(args, 0)),
            Builtin::QueuePop => format!("{}.shift()", arg(args, 0)),
            Builtin::QueueFront => format!("{}[0]", arg(args, 0)),
            Builtin::MapSet => format!(
                "{}.set(String({}), {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::MapGet => format!("{}.get(String({}))", arg(args, 0), arg(args, 1)),
            Builtin::MapGetOr => format!(
                "({m}.has(String({k})) ? {m}.get(String({k})) : {d})",
                m = arg(args, 0),
                k = arg(args, 1),
                d = arg(args, 2)
            ),
            Builtin::MapHas => format!("{}.has(String({}))", arg(args, 0), arg(args, 1)),
            Builtin::MapDel => format!("{}.delete(String({}))", arg(args, 0), arg(args, 1)),
            Builtin::MapClear => format!("{}.clear()", arg(args, 0)),
            Builtin::MapSize => format!("{}.size", arg(args, 0)),
            Builtin::MapKeys => format!("Array.from({}.keys())", arg(args, 0)),
        }
    }
}

impl Brace for NodeJs {
    fn prelude(&self, g: &mut Gen<'_>) -> Result<(), String> {
        if ProgramExt::has_inputs(g.program) {
            g.add_line("const readline = require('readline');");
        }
        Ok(())
    }

    fn main_header(&self) -> String {
        String::new()
    }

    fn emit_structs(&self, g: &mut Gen<'_>) {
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
    }

    /// Node emits `main`'s statements at the top level, with no function wrapper.
    fn main_wrapper(&self) -> bool {
        false
    }

    fn function_header(&self, _g: &Gen<'_>, f: &Function) -> String {
        let params = crate::param_names(f);
        format!("function {}({}) {{", f.name, params)
    }

    fn declare_line(&self, _g: &Gen<'_>, name: &str, _tpe: ExpressionType, init: &str) -> String {
        format!("let {} = {};", name, init)
    }

    fn assign_line(&self, name: &str, value: &str) -> String {
        format!("{} = {};", name, value)
    }

    fn call_line(&self, value: &str) -> String {
        format!("{};", value)
    }

    fn output_line(&self, value: &str, newline: bool) -> String {
        if newline {
            format!("console.log({});", value)
        } else {
            format!("process.stdout.write({});", value)
        }
    }

    fn comment_line(&self, text: &str) -> String {
        format!("/* {} */", text)
    }

    fn for_header(&self, var: &str, start: &str, end: &str, incr: &str) -> String {
        format!("for (let {var} = {start}; {var} <= {end}; {var} += {incr}) {{")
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
            out.push(format!("process.stdout.write(\"{}\");", p));
        }
        out.push(format!("{} = readline.line;", name));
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
            ExpressionType::IntegerArray | ExpressionType::RealArray => {
                format!("Array({}).fill(0)", d1)
            }
            ExpressionType::StringArray => format!("Array({}).fill('')", d1),
            ExpressionType::BooleanArray => format!("Array({}).fill(false)", d1),
            ExpressionType::IntegerMatrix | ExpressionType::RealMatrix => {
                format!("Array({}).fill(Array({}).fill(0))", d1, d2)
            }
            ExpressionType::StringMatrix => format!("Array({}).fill(Array({}).fill(''))", d1, d2),
            ExpressionType::BooleanMatrix => {
                format!("Array({}).fill(Array({}).fill(false))", d1, d2)
            }
            ExpressionType::Struct => {
                let sname = g.var_struct_name(name).unwrap_or_else(|| "Object".into());
                match init_value.filter(|s| !s.trim().is_empty()) {
                    Some(v) => self.parse_gen_expr(g, v)?,
                    None => format!("new {sname}()"),
                }
            }
            ExpressionType::StructArray => {
                let sname = g.var_struct_name(name).unwrap_or_else(|| "Object".into());
                format!("Array.from({{ length: {d1} }}, () => new {sname}())")
            }
            ExpressionType::Map => match init_value.filter(|s| !s.trim().is_empty()) {
                Some(v) => self.parse_gen_expr(g, v)?,
                None => "new Map()".to_string(),
            },
        })
    }
}
