//! `codegen/GolangGenerator.scala`.
//!
//! Upstream keeps Go out of the editor's language list (`//case golang`) and
//! leaves several builtins with `TODO` bodies; the port keeps that behaviour so
//! the "not finished upstream" status is visible rather than silently improved.

use crate::brace::{arg, generate_gen, Brace};
use crate::{CodeGen, Gen};
use flowrun_core::{Builtin, ExpressionType, Function};

pub struct Golang;

impl CodeGen for Golang {
    fn generate(&self, g: &mut Gen<'_>) -> Result<(), String> {
        generate_gen(self, g)
    }

    fn predef_fun(&self, builtin: Builtin, args: &[String]) -> String {
        match builtin {
            Builtin::Abs => format!("math.Abs({})", arg(args, 0)),
            Builtin::Floor => format!("math.Floor({})", arg(args, 0)),
            Builtin::Ceil => format!("math.Ceil({})", arg(args, 0)),
            Builtin::RandomInteger => format!("rand.Intn({})", arg(args, 0)),
            Builtin::Sin => format!("math.Sin({})", arg(args, 0)),
            Builtin::Cos => format!("math.Cos({})", arg(args, 0)),
            Builtin::Tan => format!("math.Tan({})", arg(args, 0)),
            Builtin::Ln => format!("math.Log({})", arg(args, 0)),
            Builtin::Log10 => format!("math.Log10({})", arg(args, 0)),
            Builtin::Log2 => format!("math.Log10({})/math.Log10(2)", arg(args, 0)),
            Builtin::Sqrt => format!("math.Sqrt({})", arg(args, 0)),
            Builtin::Pow => format!("math.Pow({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Length => format!("len({})", arg(args, 0)),
            Builtin::CharAt => format!("string([]rune({})[{}])", arg(args, 0), arg(args, 1)),
            Builtin::RealToInteger => format!("int({})", arg(args, 0)),
            Builtin::StringToInteger => format!(
                "func() int {{ n, _ := strconv.Atoi({}); return n }}()",
                arg(args, 0)
            ),
            Builtin::ReadInput => "readLine()".to_string(),
            Builtin::ClearOutput => "fmt.Print(\"\\x1b[H\\x1b[2J\")".to_string(),
            Builtin::NumRows => format!("len({})", arg(args, 0)),
            Builtin::NumCols => format!("len({}[0])", arg(args, 0)),
            Builtin::Clock => "float64(time.Now().UnixMicro())".to_string(),
            Builtin::ClocksPerSec => "1000000.0".to_string(),
            Builtin::Time => "float64(time.Now().Unix())".to_string(),
            Builtin::DiffTime => format!("({} - {})", arg(args, 0), arg(args, 1)),
            Builtin::NowMs => "(float64(time.Now().UnixNano()) / 1e6)".to_string(),
            Builtin::NowUs => "float64(time.Now().UnixMicro())".to_string(),
            Builtin::ElapsedMs => format!(
                "((float64(time.Now().UnixNano()) / 1e6) - ({}))",
                arg(args, 0)
            ),
            Builtin::ElapsedSec => format!(
                "((float64(time.Now().UnixMicro()) - ({})) / 1000000.0)",
                arg(args, 0)
            ),
            Builtin::Round => format!("math.Round(float64({}))", arg(args, 0)),
            Builtin::Trunc => format!("math.Trunc(float64({}))", arg(args, 0)),
            Builtin::Cbrt => format!("math.Cbrt(float64({}))", arg(args, 0)),
            Builtin::Exp => format!("math.Exp(float64({}))", arg(args, 0)),
            Builtin::Hypot => format!(
                "math.Hypot(float64({}), float64({}))",
                arg(args, 0),
                arg(args, 1)
            ),
            Builtin::Asin => format!("math.Asin(float64({}))", arg(args, 0)),
            Builtin::Acos => format!("math.Acos(float64({}))", arg(args, 0)),
            Builtin::Atan => format!("math.Atan(float64({}))", arg(args, 0)),
            Builtin::Atan2 => format!(
                "math.Atan2(float64({}), float64({}))",
                arg(args, 0),
                arg(args, 1)
            ),
            Builtin::Fmod => format!(
                "math.Mod(float64({}), float64({}))",
                arg(args, 0),
                arg(args, 1)
            ),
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
            Builtin::RandomRange => format!(
                "({0} + rand.Intn(({1}) - ({0}) + 1))",
                arg(args, 0),
                arg(args, 1)
            ),
            Builtin::RandomReal => "rand.Float64()".to_string(),
            Builtin::Substring => format!("{}[{}:{}]", arg(args, 0), arg(args, 1), arg(args, 2)),
            Builtin::IndexOf => format!("strings.Index({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Contains => format!("strings.Contains({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::ToUpper => format!("strings.ToUpper({})", arg(args, 0)),
            Builtin::ToLower => format!("strings.ToLower({})", arg(args, 0)),
            Builtin::Trim => format!("strings.TrimSpace({})", arg(args, 0)),
            Builtin::Replace => format!(
                "strings.ReplaceAll({}, {}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::IntToReal => format!("float64({})", arg(args, 0)),
            Builtin::IntToString => format!("strconv.Itoa({})", arg(args, 0)),
            Builtin::RealToString => format!("fmt.Sprintf(\"%g\", {})", arg(args, 0)),
            Builtin::StringToReal => format!("parseFloat({})", arg(args, 0)),
            Builtin::BoolToString => format!("strconv.FormatBool({})", arg(args, 0)),
            Builtin::Fixed => format!(
                "fmt.Sprintf(\"%.*f\", {}, float64({}))",
                arg(args, 1),
                arg(args, 0)
            ),
            // <vector>
            Builtin::PushBack => {
                format!("{v} = append({v}, {x})", v = arg(args, 0), x = arg(args, 1))
            }
            Builtin::PopBack => format!("{v} = {v}[:len({v})-1]", v = arg(args, 0)),
            Builtin::VecInsert => format!(
                "{v} = slices.Insert({v}, {i}, {x})",
                v = arg(args, 0),
                i = arg(args, 1),
                x = arg(args, 2)
            ),
            Builtin::VecErase => format!(
                "{v} = slices.Delete({v}, {i}, {i}+1)",
                v = arg(args, 0),
                i = arg(args, 1)
            ),
            Builtin::VecClear => format!("{v} = {v}[:0]", v = arg(args, 0)),
            Builtin::VecResize => format!("vecResize(&{}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecSize => format!("len({})", arg(args, 0)),
            Builtin::VecEmpty => format!("(len({}) == 0)", arg(args, 0)),
            Builtin::VecFront => format!("{}[0]", arg(args, 0)),
            Builtin::VecBack => format!("{v}[len({v})-1]", v = arg(args, 0)),
            Builtin::VecAt => format!("{}[{}]", arg(args, 0), arg(args, 1)),
            Builtin::VecSort => format!("slices.Sort({})", arg(args, 0)),
            Builtin::VecReverse => format!("slices.Reverse({})", arg(args, 0)),
            Builtin::VecFind => format!("slices.Index({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecContains => format!("slices.Contains({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecSwap => format!(
                "{v}[{i}], {v}[{j}] = {v}[{j}], {v}[{i}]",
                v = arg(args, 0),
                i = arg(args, 1),
                j = arg(args, 2)
            ),
            Builtin::VecSum => format!("vecSum({})", arg(args, 0)),
            Builtin::VecMin => format!("slices.Min({})", arg(args, 0)),
            Builtin::VecMax => format!("slices.Max({})", arg(args, 0)),
            Builtin::VecJoin => format!("vecJoin({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecSortDesc => format!("vecSortDesc({})", arg(args, 0)),
            Builtin::VecSortBy => format!("vecSortBy({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecSortByDesc => format!("vecSortByDesc({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecFindBy => format!(
                "vecFindBy({}, {}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::VecAvg => format!("vecAvg({})", arg(args, 0)),
            Builtin::StackPush | Builtin::QueuePush => {
                format!("{v} = append({v}, {x})", v = arg(args, 0), x = arg(args, 1))
            }
            Builtin::StackPop => format!("stackPop(&{})", arg(args, 0)),
            Builtin::StackTop | Builtin::QueueBack => format!("{v}[len({v})-1]", v = arg(args, 0)),
            Builtin::StackSize | Builtin::QueueSize => format!("len({})", arg(args, 0)),
            Builtin::StackEmpty | Builtin::QueueEmpty => format!("(len({}) == 0)", arg(args, 0)),
            Builtin::QueuePop => format!("queuePop(&{})", arg(args, 0)),
            Builtin::QueueFront => format!("{}[0]", arg(args, 0)),
            Builtin::MapSet => format!(
                "{}[fmt.Sprint({})] = {}",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::MapGet => format!("{}[fmt.Sprint({})]", arg(args, 0), arg(args, 1)),
            Builtin::MapGetOr => format!(
                "mapGetOr({}, fmt.Sprint({}), {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::MapHas => format!("mapHas({}, fmt.Sprint({}))", arg(args, 0), arg(args, 1)),
            Builtin::MapDel => format!("delete({}, fmt.Sprint({}))", arg(args, 0), arg(args, 1)),
            Builtin::MapClear => format!("clear({})", arg(args, 0)),
            Builtin::MapSize => format!("len({})", arg(args, 0)),
            Builtin::MapKeys => format!("mapKeys({})", arg(args, 0)),
        }
    }

    fn struct_construct(&self, name: &str, args: &[String]) -> String {
        format!("{name}{{{}}}", args.join(", "))
    }
}

impl Brace for Golang {
    fn prelude(&self, g: &mut Gen<'_>) -> Result<(), String> {
        use crate::ProgramExt;
        g.add_line("package main");
        g.add_empty_line();
        let mut imports = vec!["\"fmt\""];
        if ProgramExt::has_inputs(g.program) {
            imports.push("\"bufio\"");
            imports.push("\"os\"");
        }
        let uses_math = g.program.functions.iter().any(|_| false);
        let _ = uses_math;
        if program_needs_math(g.program) {
            imports.push("\"math\"");
        }
        if ProgramExt::uses_any_builtin(
            g.program,
            &[
                Builtin::RandomInteger,
                Builtin::RandomRange,
                Builtin::RandomReal,
            ],
        ) {
            imports.push("\"math/rand\"");
        }
        if ProgramExt::has_inputs(g.program)
            || ProgramExt::uses_any_builtin(
                g.program,
                &[
                    Builtin::StringToInteger,
                    Builtin::IntToString,
                    Builtin::BoolToString,
                ],
            )
        {
            imports.push("\"strconv\"");
        }
        if ProgramExt::uses_any_builtin(
            g.program,
            &[
                Builtin::Clock,
                Builtin::Time,
                Builtin::NowMs,
                Builtin::NowUs,
                Builtin::ElapsedMs,
                Builtin::ElapsedSec,
            ],
        ) {
            imports.push("\"time\"");
        }
        if ProgramExt::uses_any_builtin(
            g.program,
            &[
                Builtin::IndexOf,
                Builtin::Contains,
                Builtin::ToUpper,
                Builtin::ToLower,
                Builtin::Trim,
                Builtin::Replace,
            ],
        ) {
            imports.push("\"strings\"");
        }
        if ProgramExt::uses_any_builtin(
            g.program,
            &[
                Builtin::VecInsert,
                Builtin::VecErase,
                Builtin::VecSort,
                Builtin::VecReverse,
                Builtin::VecFind,
                Builtin::VecContains,
                Builtin::VecMin,
                Builtin::VecMax,
            ],
        ) {
            imports.push("\"slices\"");
        }
        g.add_line(&format!(
            "import (
	{}
)",
            imports.join(
                "
	"
            )
        ));
        if ProgramExt::has_inputs(g.program) {
            g.add_empty_line();
            g.add_line("var reader = bufio.NewReader(os.Stdin)");
            g.add_line(
                "func readLine() string { s, _ := reader.ReadString('\n'); return s[:len(s)-1] }",
            );
        }
        Ok(())
    }

    fn main_header(&self) -> String {
        "func main() {".to_string()
    }

    fn function_header(&self, _g: &Gen<'_>, f: &Function) -> String {
        let params = f
            .parameters
            .iter()
            .map(|p| {
                format!(
                    "{} {}",
                    p.name,
                    gen_type_named(p.tpe, p.struct_name.as_deref())
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let ret = gen_type_named(f.tpe, f.return_struct_name.as_deref());
        if ret.is_empty() {
            format!("func {}({}) {{", f.name, params)
        } else {
            format!("func {}({}) {} {{", f.name, params, ret)
        }
    }

    fn declare_line(&self, g: &Gen<'_>, name: &str, tpe: ExpressionType, init: &str) -> String {
        let sname = g.var_struct_name(name);
        format!(
            "var {} {} = {}",
            name,
            gen_type_named(tpe, sname.as_deref()),
            init
        )
    }

    fn assign_line(&self, name: &str, value: &str) -> String {
        format!("{} = {}", name, value)
    }

    fn call_line(&self, value: &str) -> String {
        value.to_string()
    }

    fn output_line(&self, value: &str, newline: bool) -> String {
        if newline {
            format!("fmt.Println({})", value)
        } else {
            format!("fmt.Print({})", value)
        }
    }

    fn comment_line(&self, text: &str) -> String {
        format!("/* {} */", text)
    }

    fn while_header(&self, cond: &str) -> String {
        format!("for {} {{", cond)
    }

    /// Go repeats a `do` block as `for { body; if !cond { break } }`.
    fn do_header(&self) -> String {
        "for {".to_string()
    }

    fn do_footer(&self, cond: &str) -> String {
        format!("\tif !({}) {{\n\t\tbreak\n\t}}\n}}", cond)
    }

    fn for_header(&self, var: &str, start: &str, end: &str, incr: &str) -> String {
        format!("for {var} := {start}; {var} <= {end}; {var} += {incr} {{")
    }

    fn input_lines(
        &self,
        g: &mut Gen<'_>,
        name: &str,
        prompt: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        if let Some(p) = prompt {
            out.push(format!("fmt.Print(\"{}\")", p));
        }
        out.push(format!("{} = {}", name, read_function(g.var_type(name))));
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
        match tpe {
            ExpressionType::Void => Err("No default value for Void".to_string()),
            ExpressionType::Boolean => self.parse_gen_expr(g, init_value.unwrap_or("false")),
            ExpressionType::Integer => self.parse_gen_expr(g, init_value.unwrap_or("0")),
            ExpressionType::Real => self.parse_gen_expr(g, init_value.unwrap_or("0.0")),
            ExpressionType::String => self.parse_gen_expr(g, init_value.unwrap_or("\"\"")),
            ExpressionType::Struct => {
                let sname = g.var_struct_name(name).unwrap_or_else(|| "struct{}".into());
                match init_value.filter(|s| !s.trim().is_empty()) {
                    Some(v) => self.parse_gen_expr(g, v),
                    None => Ok(format!("{sname}{{}}")),
                }
            }
            ExpressionType::StructArray => {
                let sname = g.var_struct_name(name).unwrap_or_else(|| "struct{}".into());
                let d1 = if len1.trim().is_empty() {
                    "0".to_string()
                } else {
                    self.parse_gen_expr(g, len1)?
                };
                Ok(format!("make([]{sname}, {d1})"))
            }
            ExpressionType::Map => Ok("make(map[string]any)".to_string()),
            ExpressionType::IntegerArray
            | ExpressionType::RealArray
            | ExpressionType::StringArray
            | ExpressionType::BooleanArray => {
                let d1 = if len1.trim().is_empty() {
                    "0".to_string()
                } else {
                    self.parse_gen_expr(g, len1)?
                };
                let elem = match tpe {
                    ExpressionType::IntegerArray => "int",
                    ExpressionType::RealArray => "float64",
                    ExpressionType::StringArray => "string",
                    ExpressionType::BooleanArray => "bool",
                    _ => "any",
                };
                Ok(format!("make([]{elem}, {d1})"))
            }
            ExpressionType::IntegerMatrix
            | ExpressionType::RealMatrix
            | ExpressionType::StringMatrix
            | ExpressionType::BooleanMatrix => {
                let d1 = if len1.trim().is_empty() {
                    "0".to_string()
                } else {
                    self.parse_gen_expr(g, len1)?
                };
                let d2 = if len2.trim().is_empty() {
                    "0".to_string()
                } else {
                    self.parse_gen_expr(g, len2)?
                };
                let elem = match tpe {
                    ExpressionType::IntegerMatrix => "int",
                    ExpressionType::RealMatrix => "float64",
                    ExpressionType::StringMatrix => "string",
                    ExpressionType::BooleanMatrix => "bool",
                    _ => "any",
                };
                Ok(format!(
                    "func() [][]{elem} {{ m := make([][]{elem}, {d1}); for i := range m {{ m[i] = make([]{elem}, {d2}) }}; return m }}()"
                ))
            }
        }
    }

    fn emit_structs(&self, g: &mut Gen<'_>) {
        let structs = g.program.structs.clone();
        for s in &structs {
            g.add_empty_line();
            g.add_line(&format!("type {} struct {{", s.name));
            g.incr_indent();
            for f in &s.fields {
                let ft = gen_type_named(f.tpe, f.struct_name.as_deref());
                g.add_line(&format!("{} {ft}", f.name));
            }
            g.decr_indent();
            g.add_line("}");
        }
    }
}

fn gen_type_named(tpe: ExpressionType, sname: Option<&str>) -> String {
    match tpe {
        ExpressionType::Void => String::new(),
        ExpressionType::Integer => "int".to_string(),
        ExpressionType::Real => "float64".to_string(),
        ExpressionType::String => "string".to_string(),
        ExpressionType::Boolean => "bool".to_string(),
        ExpressionType::IntegerArray => "[]int".to_string(),
        ExpressionType::RealArray => "[]float64".to_string(),
        ExpressionType::StringArray => "[]string".to_string(),
        ExpressionType::BooleanArray => "[]bool".to_string(),
        ExpressionType::IntegerMatrix => "[][]int".to_string(),
        ExpressionType::RealMatrix => "[][]float64".to_string(),
        ExpressionType::StringMatrix => "[][]string".to_string(),
        ExpressionType::BooleanMatrix => "[][]bool".to_string(),
        ExpressionType::Struct => sname.unwrap_or("any").to_string(),
        ExpressionType::StructArray => format!("[]{}", sname.unwrap_or("any")),
        ExpressionType::Map => "map[string]any".to_string(),
    }
}

fn read_function(tpe: Option<ExpressionType>) -> String {
    match tpe {
        None => "readLine()".to_string(),
        Some(ExpressionType::Integer) => {
            "func() int { n, _ := strconv.Atoi(readLine()); return n }()".to_string()
        }
        Some(ExpressionType::Real) => {
            "func() float64 { f, _ := strconv.ParseFloat(readLine(), 64); return f }()".to_string()
        }
        Some(ExpressionType::Boolean) => {
            "func() bool { b, _ := strconv.ParseBool(readLine()); return b }()".to_string()
        }
        _ => "readLine()".to_string(),
    }
}

/// Does any expression in the program call a math builtin?
fn program_needs_math(program: &flowrun_core::Program) -> bool {
    [
        Builtin::Abs,
        Builtin::Floor,
        Builtin::Ceil,
        Builtin::Sin,
        Builtin::Cos,
        Builtin::Tan,
        Builtin::Ln,
        Builtin::Log10,
        Builtin::Log2,
        Builtin::Sqrt,
        Builtin::Pow,
    ]
    .iter()
    .any(|b| crate::ProgramExt::uses_builtin(program, *b))
}
