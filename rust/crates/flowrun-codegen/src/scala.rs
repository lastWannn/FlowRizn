//! `codegen/ScalaGenerator.scala`.

use crate::brace::{arg, generate_gen, Brace};
use crate::{CodeGen, Gen, ProgramExt};
use flowrun_core::{Builtin, ExpressionType, Function};

pub struct Scala;

impl CodeGen for Scala {
    fn generate(&self, g: &mut Gen<'_>) -> Result<(), String> {
        generate_gen(self, g)
    }

    fn array_get(&self, name: &str, index: &str) -> String {
        format!("{}({})", name, index)
    }

    fn matrix_get(&self, name: &str, i1: &str, i2: &str) -> String {
        format!("{}({i1})({i2})", name)
    }

    fn predef_fun(&self, builtin: Builtin, args: &[String]) -> String {
        match builtin {
            Builtin::Abs => format!("{}.abs", arg(args, 0)),
            Builtin::Floor => format!("{}.floor", arg(args, 0)),
            Builtin::Ceil => format!("{}.ceil", arg(args, 0)),
            Builtin::RandomInteger => format!("scala.util.Random.nextInt({})", arg(args, 0)),
            Builtin::Sin => format!("Math.sin({})", arg(args, 0)),
            Builtin::Cos => format!("Math.cos({})", arg(args, 0)),
            Builtin::Tan => format!("Math.tan({})", arg(args, 0)),
            Builtin::Ln => format!("Math.log({})", arg(args, 0)),
            Builtin::Log10 => format!("Math.log10({})", arg(args, 0)),
            Builtin::Log2 => format!("Math.log10({})/Math.log10(2)", arg(args, 0)),
            Builtin::Sqrt => format!("scala.math.sqrt({})", arg(args, 0)),
            Builtin::Pow => format!("scala.math.pow({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Length => format!("{}.length", arg(args, 0)),
            Builtin::CharAt => format!("{}.charAt({})", arg(args, 0), arg(args, 1)),
            Builtin::RealToInteger => format!("{}.toInt", arg(args, 0)),
            Builtin::StringToInteger => format!("{}.toInt", arg(args, 0)),
            Builtin::ReadInput => "StdIn.readLine()".to_string(),
            Builtin::ClearOutput => "print(\"\\u001b[H\\u001b[2J\")".to_string(),
            Builtin::NumRows => format!("{}.length", arg(args, 0)),
            Builtin::NumCols => format!("{}(0).length", arg(args, 0)),
            Builtin::Clock => "(System.nanoTime() / 1000.0)".to_string(),
            Builtin::ClocksPerSec => "1000000.0".to_string(),
            Builtin::Time => "(System.currentTimeMillis() / 1000.0)".to_string(),
            Builtin::DiffTime => format!("({} - {})", arg(args, 0), arg(args, 1)),
            Builtin::NowMs => "(System.nanoTime() / 1000000.0)".to_string(),
            Builtin::NowUs => "(System.nanoTime() / 1000.0)".to_string(),
            Builtin::ElapsedMs => format!("((System.nanoTime() / 1000000.0) - ({}))", arg(args, 0)),
            Builtin::ElapsedSec => format!(
                "(((System.nanoTime() / 1000.0) - ({})) / 1000000.0)",
                arg(args, 0)
            ),
            Builtin::Round => format!("math.round(({}).toDouble).toDouble", arg(args, 0)),
            Builtin::Trunc => format!("({}).toLong.toDouble", arg(args, 0)),
            Builtin::Cbrt => format!("math.cbrt({})", arg(args, 0)),
            Builtin::Exp => format!("math.exp({})", arg(args, 0)),
            Builtin::Hypot => format!("math.hypot({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Asin => format!("math.asin({})", arg(args, 0)),
            Builtin::Acos => format!("math.acos({})", arg(args, 0)),
            Builtin::Atan => format!("math.atan({})", arg(args, 0)),
            Builtin::Atan2 => format!("math.atan2({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Fmod => format!("(({}) % ({}))", arg(args, 0), arg(args, 1)),
            Builtin::Min => format!("math.min({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Max => format!("math.max({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Clamp => format!(
                "math.max({}, math.min({}, {}))",
                arg(args, 1),
                arg(args, 0),
                arg(args, 2)
            ),
            Builtin::Gcd => format!("gcd({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Lcm => format!("lcm({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::RandomRange => format!(
                "({0} + Random.nextInt(({1}) - ({0}) + 1))",
                arg(args, 0),
                arg(args, 1)
            ),
            Builtin::RandomReal => "Random.nextDouble()".to_string(),
            Builtin::Substring => format!(
                "{}.substring({}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::IndexOf => format!("{}.indexOf({})", arg(args, 0), arg(args, 1)),
            Builtin::Contains => format!("{}.contains({})", arg(args, 0), arg(args, 1)),
            Builtin::ToUpper => format!("{}.toUpperCase", arg(args, 0)),
            Builtin::ToLower => format!("{}.toLowerCase", arg(args, 0)),
            Builtin::Trim => format!("{}.trim", arg(args, 0)),
            Builtin::Replace => format!(
                "{}.replace({}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::IntToReal => format!("({}).toDouble", arg(args, 0)),
            Builtin::IntToString => format!("({}).toString", arg(args, 0)),
            Builtin::RealToString => format!("({}).toString", arg(args, 0)),
            Builtin::StringToReal => format!("({}).toDouble", arg(args, 0)),
            Builtin::BoolToString => format!("({}).toString", arg(args, 0)),
            Builtin::Fixed => format!(
                "String.format(s\"%.${{{}}}f\", ({}).toDouble.asInstanceOf[AnyRef])",
                arg(args, 1),
                arg(args, 0)
            ),
            // <vector>
            Builtin::PushBack => format!("{}.append({})", arg(args, 0), arg(args, 1)),
            Builtin::PopBack => format!("{v}.remove({v}.length - 1)", v = arg(args, 0)),
            Builtin::VecInsert => format!(
                "{}.insert({}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::VecErase => format!("{}.remove({})", arg(args, 0), arg(args, 1)),
            Builtin::VecClear => format!("{}.clear()", arg(args, 0)),
            Builtin::VecResize => format!("vecResize({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecSize => format!("{}.length", arg(args, 0)),
            Builtin::VecEmpty => format!("{}.isEmpty", arg(args, 0)),
            Builtin::VecFront => format!("{}.head", arg(args, 0)),
            Builtin::VecBack => format!("{}.last", arg(args, 0)),
            Builtin::VecAt => format!("{}({})", arg(args, 0), arg(args, 1)),
            Builtin::VecSort => format!("{}.sortInPlace()", arg(args, 0)),
            Builtin::VecReverse => format!("{}.reverseInPlace()", arg(args, 0)),
            Builtin::VecFind => format!("{}.indexOf({})", arg(args, 0), arg(args, 1)),
            Builtin::VecContains => format!("{}.contains({})", arg(args, 0), arg(args, 1)),
            Builtin::VecSwap => format!(
                "vecSwap({}, {}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::VecSum => format!("{}.sum", arg(args, 0)),
            Builtin::VecMin => format!("{}.min", arg(args, 0)),
            Builtin::VecMax => format!("{}.max", arg(args, 0)),
            Builtin::VecJoin => format!("{}.mkString({})", arg(args, 0), arg(args, 1)),
            Builtin::VecSortDesc => format!("{}.sortInPlace()(Ordering.reverse)", arg(args, 0)),
            Builtin::VecSortBy => format!("vecSortBy({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecSortByDesc => format!("vecSortByDesc({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecFindBy => format!(
                "vecFindBy({}, {}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::VecAvg => format!("({v}.sum.toDouble / {v}.length)", v = arg(args, 0)),
            Builtin::StackPush | Builtin::QueuePush => {
                format!("{}.append({})", arg(args, 0), arg(args, 1))
            }
            Builtin::StackPop => format!("{v}.remove({v}.length - 1)", v = arg(args, 0)),
            Builtin::StackTop | Builtin::QueueBack => format!("{}.last", arg(args, 0)),
            Builtin::StackSize | Builtin::QueueSize => format!("{}.length", arg(args, 0)),
            Builtin::StackEmpty | Builtin::QueueEmpty => format!("{}.isEmpty", arg(args, 0)),
            Builtin::QueuePop => format!("{}.remove(0)", arg(args, 0)),
            Builtin::QueueFront => format!("{}.head", arg(args, 0)),
            Builtin::MapSet => format!(
                "{}.update(String.valueOf({}), {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::MapGet => format!("{}(String.valueOf({}))", arg(args, 0), arg(args, 1)),
            Builtin::MapGetOr => format!(
                "{}.getOrElse(String.valueOf({}), {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::MapHas => format!(
                "{}.contains(String.valueOf({}))",
                arg(args, 0),
                arg(args, 1)
            ),
            Builtin::MapDel => format!(
                "{}.remove(String.valueOf({})).isDefined",
                arg(args, 0),
                arg(args, 1)
            ),
            Builtin::MapClear => format!("{}.clear()", arg(args, 0)),
            Builtin::MapSize => format!("{}.size", arg(args, 0)),
            Builtin::MapKeys => format!("{}.keys.toArray", arg(args, 0)),
        }
    }
}

impl Brace for Scala {
    fn prelude(&self, g: &mut Gen<'_>) -> Result<(), String> {
        if ProgramExt::has_inputs(g.program) {
            let main_id = g.program.main.id();
            g.add_line_for("import scala.io.StdIn", &main_id);
            g.add_empty_line();
        }
        Ok(())
    }

    fn root_open(&self, g: &mut Gen<'_>) -> Option<String> {
        Some(format!(
            "object {} {{",
            crate::code_identifier(&g.program.name)
        ))
    }

    fn root_close(&self) -> Option<String> {
        Some("}".to_string())
    }

    fn main_header(&self) -> String {
        "def main(args: Array[String]): Unit = {".to_string()
    }

    fn function_header(&self, _g: &Gen<'_>, f: &Function) -> String {
        let params = f
            .parameters
            .iter()
            .map(|p| format!("{}: {}", p.name, gen_type(p.tpe)))
            .collect::<Vec<_>>()
            .join(", ");
        format!("def {}({}): {} = {{", f.name, params, gen_type(f.tpe))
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

    /// Upstream Scala functions return their last expression: no `return` keyword.
    fn return_line(&self, value: &str) -> String {
        value.to_string()
    }

    fn do_footer(&self, cond: &str) -> String {
        format!("}} while ({})", cond)
    }

    fn for_header(&self, var: &str, start: &str, end: &str, incr: &str) -> String {
        format!("for ({} <- {} to {} by {}) {{", var, start, end, incr)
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
            ExpressionType::IntegerArray => format!("Array.ofDim[Int]({})", d1),
            ExpressionType::RealArray => format!("Array.ofDim[Double]({})", d1),
            ExpressionType::StringArray => format!("Array.ofDim[String]({})", d1),
            ExpressionType::BooleanArray => format!("Array.ofDim[Boolean]({})", d1),
            ExpressionType::IntegerMatrix => format!("Array.ofDim[Int]({}, {})", d1, d2),
            ExpressionType::RealMatrix => format!("Array.ofDim[Double]({}, {})", d1, d2),
            ExpressionType::StringMatrix => format!("Array.ofDim[String]({}, {})", d1, d2),
            ExpressionType::BooleanMatrix => format!("Array.ofDim[Boolean]({}, {})", d1, d2),
            ExpressionType::Struct => {
                let sname = g.var_struct_name(name).unwrap_or_else(|| "AnyRef".into());
                match init_value.filter(|s| !s.trim().is_empty()) {
                    Some(v) => self.parse_gen_expr(g, v)?,
                    None => format!("new {sname}()"),
                }
            }
            ExpressionType::StructArray => {
                let sname = g.var_struct_name(name).unwrap_or_else(|| "AnyRef".into());
                format!("Array.fill({d1})(new {sname}())")
            }
            ExpressionType::Map => {
                "scala.collection.mutable.LinkedHashMap[String, Any]()".to_string()
            }
        })
    }

    fn emit_structs(&self, g: &mut Gen<'_>) {
        let structs = g.program.structs.clone();
        for s in &structs {
            g.add_empty_line();
            let fields = s
                .fields
                .iter()
                .map(|f| match f.tpe {
                    ExpressionType::Integer => format!("var {}: Int = 0", f.name),
                    ExpressionType::Real => format!("var {}: Double = 0.0", f.name),
                    ExpressionType::String => format!("var {}: String = \"\"", f.name),
                    ExpressionType::Boolean => format!("var {}: Boolean = false", f.name),
                    ExpressionType::Struct => {
                        let sn = f.struct_name.as_deref().unwrap_or("AnyRef");
                        format!("var {}: {sn} = new {sn}()", f.name)
                    }
                    _ => format!("var {}: Any = null", f.name),
                })
                .collect::<Vec<_>>()
                .join(", ");
            g.add_line(&format!("case class {}({fields})", s.name));
        }
    }
}

fn gen_type(tpe: ExpressionType) -> String {
    match tpe {
        ExpressionType::Void => "Unit",
        ExpressionType::Integer => "Int",
        ExpressionType::IntegerArray => "Array[Int]",
        ExpressionType::IntegerMatrix => "Array[Array[Int]]",
        ExpressionType::Real => "Double",
        ExpressionType::RealArray => "Array[Double]",
        ExpressionType::RealMatrix => "Array[Array[Double]]",
        ExpressionType::String => "String",
        ExpressionType::StringArray => "Array[String]",
        ExpressionType::StringMatrix => "Array[Array[String]]",
        ExpressionType::Boolean => "Boolean",
        ExpressionType::BooleanArray => "Array[Boolean]",
        ExpressionType::BooleanMatrix => "Array[Array[Boolean]]",
        ExpressionType::Struct => "AnyRef",
        ExpressionType::StructArray => "Array[AnyRef]",
        ExpressionType::Map => "scala.collection.mutable.Map[String, Any]",
    }
    .to_string()
}

fn read_function(tpe: Option<ExpressionType>) -> String {
    match tpe {
        None => "StdIn.readLine()",
        Some(ExpressionType::Integer)
        | Some(ExpressionType::IntegerArray)
        | Some(ExpressionType::IntegerMatrix) => "StdIn.readInt()",
        Some(ExpressionType::Real)
        | Some(ExpressionType::RealArray)
        | Some(ExpressionType::RealMatrix) => "StdIn.readDouble()",
        Some(ExpressionType::Boolean)
        | Some(ExpressionType::BooleanArray)
        | Some(ExpressionType::BooleanMatrix) => "StdIn.readBoolean()",
        _ => "StdIn.readLine()",
    }
    .to_string()
}
