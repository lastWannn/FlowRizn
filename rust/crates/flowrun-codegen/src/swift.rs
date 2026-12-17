//! `codegen/SwiftGenerator.scala`.

use crate::brace::{arg, generate_gen, Brace};
use crate::{CodeGen, Gen};
use flowrun_core::{Builtin, ExpressionType, Function};

pub struct Swift;

impl CodeGen for Swift {
    fn generate(&self, g: &mut Gen<'_>) -> Result<(), String> {
        generate_gen(self, g)
    }

    fn predef_fun(&self, builtin: Builtin, args: &[String]) -> String {
        match builtin {
            Builtin::Abs => format!("{}.abs", arg(args, 0)),
            Builtin::Floor => format!("{}.floor", arg(args, 0)),
            Builtin::Ceil => format!("{}.ceil", arg(args, 0)),
            Builtin::RandomInteger => format!("Int.random(in: 0..<{})", arg(args, 0)),
            Builtin::Sin => format!("Math.sin({})", arg(args, 0)),
            Builtin::Cos => format!("Math.cos({})", arg(args, 0)),
            Builtin::Tan => format!("Math.tan({})", arg(args, 0)),
            Builtin::Ln => format!("Math.log({})", arg(args, 0)),
            Builtin::Log10 => format!("Math.log10({})", arg(args, 0)),
            Builtin::Log2 => format!("Math.log10({})/Math.log10(2)", arg(args, 0)),
            Builtin::Sqrt => format!("sqrt({})", arg(args, 0)),
            Builtin::Pow => format!("pow({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Length => format!("{}.count", arg(args, 0)),
            Builtin::CharAt => format!("{}.charAt({})", arg(args, 0), arg(args, 1)),
            Builtin::RealToInteger => format!("{}.toInt", arg(args, 0)),
            Builtin::StringToInteger => format!(
                "try Int({})! catch {{\n  case _: NumberFormatException => 0\n}}",
                arg(args, 0)
            ),
            Builtin::ReadInput => "readLine()!".to_string(),
            Builtin::ClearOutput => "print(\"\\u{001B}[2J\")".to_string(),
            Builtin::NumRows => format!("{}.count", arg(args, 0)),
            Builtin::NumCols => format!("{}[0].count", arg(args, 0)),
            Builtin::Clock => "(Double(clock()))".to_string(),
            Builtin::ClocksPerSec => "(Double(CLOCKS_PER_SEC))".to_string(),
            Builtin::Time => "Date().timeIntervalSince1970".to_string(),
            Builtin::DiffTime => format!("({} - {})", arg(args, 0), arg(args, 1)),
            Builtin::NowMs => "(Date().timeIntervalSince1970 * 1000.0)".to_string(),
            Builtin::NowUs => "(Date().timeIntervalSince1970 * 1000000.0)".to_string(),
            Builtin::ElapsedMs => format!(
                "((Date().timeIntervalSince1970 * 1000.0) - ({}))",
                arg(args, 0)
            ),
            Builtin::ElapsedSec => format!(
                "((Double(clock()) - ({})) / Double(CLOCKS_PER_SEC))",
                arg(args, 0)
            ),
            Builtin::Round => format!("round(Double({}))", arg(args, 0)),
            Builtin::Trunc => format!("trunc(Double({}))", arg(args, 0)),
            Builtin::Cbrt => format!("cbrt(Double({}))", arg(args, 0)),
            Builtin::Exp => format!("exp(Double({}))", arg(args, 0)),
            Builtin::Hypot => format!("hypot(Double({}), Double({}))", arg(args, 0), arg(args, 1)),
            Builtin::Asin => format!("asin(Double({}))", arg(args, 0)),
            Builtin::Acos => format!("acos(Double({}))", arg(args, 0)),
            Builtin::Atan => format!("atan(Double({}))", arg(args, 0)),
            Builtin::Atan2 => format!("atan2(Double({}), Double({}))", arg(args, 0), arg(args, 1)),
            Builtin::Fmod => format!("fmod(Double({}), Double({}))", arg(args, 0), arg(args, 1)),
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
            Builtin::RandomRange => {
                format!("Int.random(in: ({})...({}))", arg(args, 0), arg(args, 1))
            }
            Builtin::RandomReal => "Double.random(in: 0.0..<1.0)".to_string(),
            Builtin::Substring => format!(
                "substring({}, {}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::IndexOf => format!("indexOf({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Contains => format!("{}.contains({})", arg(args, 0), arg(args, 1)),
            Builtin::ToUpper => format!("{}.uppercased()", arg(args, 0)),
            Builtin::ToLower => format!("{}.lowercased()", arg(args, 0)),
            Builtin::Trim => format!(
                "{}.trimmingCharacters(in: .whitespacesAndNewlines)",
                arg(args, 0)
            ),
            Builtin::Replace => format!(
                "{}.replacingOccurrences(of: {}, with: {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::IntToReal => format!("Double({})", arg(args, 0)),
            Builtin::IntToString => format!("String({})", arg(args, 0)),
            Builtin::RealToString => format!("String({})", arg(args, 0)),
            Builtin::StringToReal => format!("(Double({}) ?? 0.0)", arg(args, 0)),
            Builtin::BoolToString => format!("String({})", arg(args, 0)),
            Builtin::Fixed => format!(
                "String(format: \"%.*f\", {}, Double({}))",
                arg(args, 1),
                arg(args, 0)
            ),
            // <vector>
            Builtin::PushBack => format!("{}.append({})", arg(args, 0), arg(args, 1)),
            Builtin::PopBack => format!("{}.removeLast()", arg(args, 0)),
            Builtin::VecInsert => format!(
                "{}.insert({}, at: {})",
                arg(args, 0),
                arg(args, 2),
                arg(args, 1)
            ),
            Builtin::VecErase => format!("{}.remove(at: {})", arg(args, 0), arg(args, 1)),
            Builtin::VecClear => format!("{}.removeAll()", arg(args, 0)),
            Builtin::VecResize => format!("vecResize(&{}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecSize => format!("{}.count", arg(args, 0)),
            Builtin::VecEmpty => format!("{}.isEmpty", arg(args, 0)),
            Builtin::VecFront => format!("{}.first!", arg(args, 0)),
            Builtin::VecBack => format!("{}.last!", arg(args, 0)),
            Builtin::VecAt => format!("{}[{}]", arg(args, 0), arg(args, 1)),
            Builtin::VecSort => format!("{}.sort()", arg(args, 0)),
            Builtin::VecReverse => format!("{}.reverse()", arg(args, 0)),
            Builtin::VecFind => {
                format!("({}.firstIndex(of: {}) ?? -1)", arg(args, 0), arg(args, 1))
            }
            Builtin::VecContains => format!("{}.contains({})", arg(args, 0), arg(args, 1)),
            Builtin::VecSwap => format!(
                "{}.swapAt({}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::VecSum => format!("{}.reduce(0, +)", arg(args, 0)),
            Builtin::VecMin => format!("{}.min()!", arg(args, 0)),
            Builtin::VecMax => format!("{}.max()!", arg(args, 0)),
            Builtin::VecJoin => format!(
                "{}.map {{ String(describing: $0) }}.joined(separator: {})",
                arg(args, 0),
                arg(args, 1)
            ),
            Builtin::VecSortDesc => format!("{}.sort(by: >)", arg(args, 0)),
            Builtin::VecSortBy => format!("vecSortBy(&{}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecSortByDesc => format!("vecSortByDesc(&{}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecFindBy => format!(
                "vecFindBy({}, {}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::VecAvg => format!("vecAvg({})", arg(args, 0)),
            Builtin::StackPush | Builtin::QueuePush => {
                format!("{}.append({})", arg(args, 0), arg(args, 1))
            }
            Builtin::StackPop => format!("{}.removeLast()", arg(args, 0)),
            Builtin::StackTop | Builtin::QueueBack => format!("{}.last!", arg(args, 0)),
            Builtin::StackSize | Builtin::QueueSize => format!("{}.count", arg(args, 0)),
            Builtin::StackEmpty | Builtin::QueueEmpty => format!("{}.isEmpty", arg(args, 0)),
            Builtin::QueuePop => format!("{}.removeFirst()", arg(args, 0)),
            Builtin::QueueFront => format!("{}.first!", arg(args, 0)),
            Builtin::MapSet => format!(
                "{}[String(describing: {})] = {}",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::MapGet => format!("{}[String(describing: {})]!", arg(args, 0), arg(args, 1)),
            Builtin::MapGetOr => format!(
                "({}[String(describing: {})] ?? {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::MapHas => format!(
                "({}[String(describing: {})] != nil)",
                arg(args, 0),
                arg(args, 1)
            ),
            Builtin::MapDel => format!(
                "({}.removeValue(forKey: String(describing: {})) != nil)",
                arg(args, 0),
                arg(args, 1)
            ),
            Builtin::MapClear => format!("{}.removeAll()", arg(args, 0)),
            Builtin::MapSize => format!("{}.count", arg(args, 0)),
            Builtin::MapKeys => format!("Array({}.keys)", arg(args, 0)),
        }
    }

    fn fun_call(&self, name: &str, args: &[String]) -> String {
        let inout = args
            .iter()
            .map(|a| format!("&{}", a))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{}({})", name, inout)
    }
}

impl Brace for Swift {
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
            .map(|p| format!("_ {}: inout {}", p.name, gen_type(p.tpe)))
            .collect::<Vec<_>>()
            .join(", ");
        format!("func {}({}) -> {} {{", f.name, params, gen_type(f.tpe))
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
            format!("print({})", value)
        } else {
            format!("print({}, terminator: \"\")", value)
        }
    }

    fn comment_line(&self, text: &str) -> String {
        format!("/* {} */", text)
    }

    fn return_line(&self, value: &str) -> String {
        format!("return {value}")
    }

    fn if_header(&self, cond: &str) -> String {
        format!("if {} {{", cond)
    }

    fn while_header(&self, cond: &str) -> String {
        format!("while {} {{", cond)
    }

    fn do_header(&self) -> String {
        "repeat {".to_string()
    }

    fn do_footer(&self, cond: &str) -> String {
        format!("}} while {}", cond)
    }

    fn for_header(&self, var: &str, start: &str, end: &str, incr: &str) -> String {
        format!(
            "for {} in stride(from: {}, through: {}, by: {}) {{",
            var, start, end, incr
        )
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
            ExpressionType::IntegerArray => format!("Array(repeating: 0, count: {})", d1),
            ExpressionType::RealArray => format!("Array(repeating: 0.0, count: {})", d1),
            ExpressionType::StringArray => format!("Array(repeating: \"\", count: {})", d1),
            ExpressionType::BooleanArray => format!("Array(repeating: false, count: {})", d1),
            ExpressionType::IntegerMatrix => format!(
                "Array(repeating: Array(repeating: 0, count: {}), count: {})",
                d2, d1
            ),
            ExpressionType::RealMatrix => format!(
                "Array(repeating: Array(repeating: 0.0, count: {}), count: {})",
                d2, d1
            ),
            ExpressionType::StringMatrix => format!(
                "Array(repeating: Array(repeating: \"\", count: {}), count: {})",
                d2, d1
            ),
            ExpressionType::BooleanMatrix => format!(
                "Array(repeating: Array(repeating: false, count: {}), count: {})",
                d2, d1
            ),
            ExpressionType::Struct => {
                let sname = g.var_struct_name(name).unwrap_or_else(|| "Any".into());
                match init_value.filter(|s| !s.trim().is_empty()) {
                    Some(v) => self.parse_gen_expr(g, v)?,
                    None => format!("{sname}()"),
                }
            }
            ExpressionType::StructArray => {
                let sname = g.var_struct_name(name).unwrap_or_else(|| "Any".into());
                format!("Array(repeating: {sname}(), count: {d1})")
            }
            ExpressionType::Map => "[String: Any]()".to_string(),
        })
    }

    fn emit_structs(&self, g: &mut Gen<'_>) {
        let structs = g.program.structs.clone();
        for s in &structs {
            g.add_empty_line();
            g.add_line(&format!("struct {} {{", s.name));
            g.incr_indent();
            for f in &s.fields {
                let line = match f.tpe {
                    ExpressionType::Integer => format!("var {}: Int = 0", f.name),
                    ExpressionType::Real => format!("var {}: Double = 0.0", f.name),
                    ExpressionType::String => format!("var {}: String = \"\"", f.name),
                    ExpressionType::Boolean => format!("var {}: Bool = false", f.name),
                    ExpressionType::Struct => {
                        let sn = f.struct_name.as_deref().unwrap_or("Any");
                        format!("var {}: {sn} = {sn}()", f.name)
                    }
                    _ => format!("var {}: Any? = nil", f.name),
                };
                g.add_line(&line);
            }
            g.decr_indent();
            g.add_line("}");
        }
    }
}

fn gen_type(tpe: ExpressionType) -> String {
    match tpe {
        ExpressionType::Void => "Void",
        ExpressionType::Integer => "Int",
        ExpressionType::IntegerArray => "[Int]",
        ExpressionType::IntegerMatrix => "[[Int]]",
        ExpressionType::Real => "Double",
        ExpressionType::RealArray => "[Double]",
        ExpressionType::RealMatrix => "[[Double]]",
        ExpressionType::String => "String",
        ExpressionType::StringArray => "[String]",
        ExpressionType::StringMatrix => "[[String]]",
        ExpressionType::Boolean => "Bool",
        ExpressionType::BooleanArray => "[Bool]",
        ExpressionType::BooleanMatrix => "[[Bool]]",
        ExpressionType::Struct => "Any",
        ExpressionType::StructArray => "[Any]",
        ExpressionType::Map => "[String: Any]",
    }
    .to_string()
}

fn read_function(tpe: Option<ExpressionType>) -> String {
    match tpe {
        None => "readLine()!",
        Some(ExpressionType::Integer)
        | Some(ExpressionType::IntegerArray)
        | Some(ExpressionType::IntegerMatrix) => "Int(readLine()!)!",
        Some(ExpressionType::Real)
        | Some(ExpressionType::RealArray)
        | Some(ExpressionType::RealMatrix) => "Double(readLine()!)!",
        Some(ExpressionType::Boolean)
        | Some(ExpressionType::BooleanArray)
        | Some(ExpressionType::BooleanMatrix) => "Bool(readLine()!)!",
        _ => "readLine()!",
    }
    .to_string()
}
