//! `codegen/RubyGenerator.scala`.

use crate::brace::{arg, generate_gen, Brace};
use crate::{CodeGen, Gen};
use flowrun_core::{Builtin, ExpressionType, Function};

pub struct Ruby;

impl CodeGen for Ruby {
    fn array_get(&self, name: &str, index: &str) -> String {
        format!("{}[{}]", self.var_name(name), index)
    }

    fn matrix_get(&self, name: &str, i1: &str, i2: &str) -> String {
        format!("{}[{i1}][{i2}]", self.var_name(name))
    }

    /// `next` is a Ruby keyword; FlowRun allows it as a variable name.
    fn var_name(&self, name: &str) -> String {
        if RUBY_KEYWORDS.contains(&name) {
            format!("{name}_")
        } else {
            name.to_string()
        }
    }

    fn generate(&self, g: &mut Gen<'_>) -> Result<(), String> {
        // Upstream RubyGenerator starts its output with an empty line.
        g.add_empty_line();
        generate_gen(self, g)
    }

    fn predef_fun(&self, builtin: Builtin, args: &[String]) -> String {
        match builtin {
            Builtin::Abs => format!("{}.abs", arg(args, 0)),
            Builtin::Floor => format!("{}.floor", arg(args, 0)),
            Builtin::Ceil => format!("{}.ceil", arg(args, 0)),
            Builtin::RandomInteger => format!("rand({})", arg(args, 0)),
            Builtin::Sin => format!("Math.sin({})", arg(args, 0)),
            Builtin::Cos => format!("Math.cos({})", arg(args, 0)),
            Builtin::Tan => format!("Math.tan({})", arg(args, 0)),
            Builtin::Ln => format!("Math.log({})", arg(args, 0)),
            Builtin::Log10 => format!("Math.log10({})", arg(args, 0)),
            Builtin::Log2 => format!("Math.log10({})/Math.log10(2)", arg(args, 0)),
            Builtin::Sqrt => format!("Math.sqrt({})", arg(args, 0)),
            Builtin::Pow => format!("Math.pow({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Length => format!("{}.length", arg(args, 0)),
            Builtin::CharAt => format!("{}.charAt({})", arg(args, 0), arg(args, 1)),
            Builtin::RealToInteger => format!("{}.toInt", arg(args, 0)),
            Builtin::StringToInteger => format!("{}.to_i", arg(args, 0)),
            Builtin::ReadInput => "$stdin.read".to_string(),
            Builtin::ClearOutput => "system \"clear\" || system \"cls\"".to_string(),
            Builtin::NumRows => format!("{}.length", arg(args, 0)),
            Builtin::NumCols => format!("{}[0].length", arg(args, 0)),
            Builtin::Clock => "(Process.clock_gettime(Process::CLOCK_MONOTONIC) * 1000000.0)".to_string(),
            Builtin::ClocksPerSec => "1000000.0".to_string(),
            Builtin::Time => "Time.now.to_f".to_string(),
            Builtin::DiffTime => format!("({} - {})", arg(args, 0), arg(args, 1)),
            Builtin::NowMs => "(Process.clock_gettime(Process::CLOCK_MONOTONIC) * 1000.0)".to_string(),
            Builtin::NowUs => "(Process.clock_gettime(Process::CLOCK_MONOTONIC) * 1000000.0)".to_string(),
            Builtin::ElapsedMs => format!("((Process.clock_gettime(Process::CLOCK_MONOTONIC) * 1000.0) - ({}))", arg(args, 0)),
            Builtin::ElapsedSec => format!("(((Process.clock_gettime(Process::CLOCK_MONOTONIC) * 1000000.0) - ({})) / 1000000.0)", arg(args, 0)),
            Builtin::Round => format!("({}).round.to_f", arg(args, 0)),
            Builtin::Trunc => format!("({}).truncate.to_f", arg(args, 0)),
            Builtin::Cbrt => format!("Math.cbrt({})", arg(args, 0)),
            Builtin::Exp => format!("Math.exp({})", arg(args, 0)),
            Builtin::Hypot => format!("Math.hypot({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Asin => format!("Math.asin({})", arg(args, 0)),
            Builtin::Acos => format!("Math.acos({})", arg(args, 0)),
            Builtin::Atan => format!("Math.atan({})", arg(args, 0)),
            Builtin::Atan2 => format!("Math.atan2({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Fmod => format!("(({}) % ({}))", arg(args, 0), arg(args, 1)),
            Builtin::Min => format!("[{}, {}].min", arg(args, 0), arg(args, 1)),
            Builtin::Max => format!("[{}, {}].max", arg(args, 0), arg(args, 1)),
            Builtin::Clamp => format!("({}).clamp({}, {})", arg(args, 0), arg(args, 1), arg(args, 2)),
            Builtin::Gcd => format!("({}).gcd({})", arg(args, 0), arg(args, 1)),
            Builtin::Lcm => format!("({}).lcm({})", arg(args, 0), arg(args, 1)),
            Builtin::RandomRange => format!("rand(({})..({}))", arg(args, 0), arg(args, 1)),
            Builtin::RandomReal => "rand".to_string(),
            Builtin::Substring => format!("{}[({})...({})]", arg(args, 0), arg(args, 1), arg(args, 2)),
            Builtin::IndexOf => format!("({}.index({}) || -1)", arg(args, 0), arg(args, 1)),
            Builtin::Contains => format!("{}.include?({})", arg(args, 0), arg(args, 1)),
            Builtin::ToUpper => format!("{}.upcase", arg(args, 0)),
            Builtin::ToLower => format!("{}.downcase", arg(args, 0)),
            Builtin::Trim => format!("{}.strip", arg(args, 0)),
            Builtin::Replace => format!("{}.gsub({}, {})", arg(args, 0), arg(args, 1), arg(args, 2)),
            Builtin::IntToReal => format!("({}).to_f", arg(args, 0)),
            Builtin::IntToString => format!("({}).to_s", arg(args, 0)),
            Builtin::RealToString => format!("({}).to_s", arg(args, 0)),
            Builtin::StringToReal => format!("({}).to_f", arg(args, 0)),
            Builtin::BoolToString => format!("({}).to_s", arg(args, 0)),
            Builtin::Fixed => format!("format(\"%.*f\", {}, {})", arg(args, 1), arg(args, 0)),
            // <vector>
            Builtin::PushBack => format!("{}.push({})", arg(args, 0), arg(args, 1)),
            Builtin::PopBack => format!("{}.pop", arg(args, 0)),
            Builtin::VecInsert => format!("{}.insert({}, {})", arg(args, 0), arg(args, 1), arg(args, 2)),
            Builtin::VecErase => format!("{}.delete_at({})", arg(args, 0), arg(args, 1)),
            Builtin::VecClear => format!("{}.clear", arg(args, 0)),
            Builtin::VecResize => format!("vec_resize({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecSize => format!("{}.length", arg(args, 0)),
            Builtin::VecEmpty => format!("{}.empty?", arg(args, 0)),
            Builtin::VecFront => format!("{}.first", arg(args, 0)),
            Builtin::VecBack => format!("{}.last", arg(args, 0)),
            Builtin::VecAt => format!("{}[{}]", arg(args, 0), arg(args, 1)),
            Builtin::VecSort => format!("{}.sort!", arg(args, 0)),
            Builtin::VecReverse => format!("{}.reverse!", arg(args, 0)),
            Builtin::VecFind => format!("({}.index({}) || -1)", arg(args, 0), arg(args, 1)),
            Builtin::VecContains => format!("{}.include?({})", arg(args, 0), arg(args, 1)),
            Builtin::VecSwap => format!("{v}[{i}], {v}[{j}] = {v}[{j}], {v}[{i}]", v=arg(args, 0), i=arg(args, 1), j=arg(args, 2)),
            Builtin::VecSum => format!("{}.sum", arg(args, 0)),
            Builtin::VecMin => format!("{}.min", arg(args, 0)),
            Builtin::VecMax => format!("{}.max", arg(args, 0)),
            Builtin::VecJoin => format!("{}.join({})", arg(args, 0), arg(args, 1)),
            Builtin::VecSortDesc => format!("{}.sort! {{ |a, b| b <=> a }}", arg(args, 0)),
            Builtin::VecSortBy => format!("{}.sort_by! {{ |x| x[{}] }}", arg(args, 0), arg(args, 1)),
            Builtin::VecSortByDesc => format!("{}.sort_by! {{ |x| x[{}] }}.reverse!", arg(args, 0), arg(args, 1)),
            Builtin::VecFindBy => format!("({}.index {{ |x| x[{}] == {} }} || -1)", arg(args, 0), arg(args, 1), arg(args, 2)),
            Builtin::VecAvg => format!("({v}.sum.to_f / {v}.length)", v=arg(args, 0)),
            Builtin::StackPush | Builtin::QueuePush => format!("{}.push({})", arg(args, 0), arg(args, 1)),
            Builtin::StackPop => format!("{}.pop", arg(args, 0)),
            Builtin::StackTop | Builtin::QueueBack => format!("{}.last", arg(args, 0)),
            Builtin::StackSize | Builtin::QueueSize => format!("{}.length", arg(args, 0)),
            Builtin::StackEmpty | Builtin::QueueEmpty => format!("{}.empty?", arg(args, 0)),
            Builtin::QueuePop => format!("{}.shift", arg(args, 0)),
            Builtin::QueueFront => format!("{}.first", arg(args, 0)),
            Builtin::MapSet => format!("{}[({}).to_s] = {}", arg(args, 0), arg(args, 1), arg(args, 2)),
            Builtin::MapGet => format!("{}[({}).to_s]", arg(args, 0), arg(args, 1)),
            Builtin::MapGetOr => format!("{}.fetch(({}).to_s, {})", arg(args, 0), arg(args, 1), arg(args, 2)),
            Builtin::MapHas => format!("{}.key?(({}).to_s)", arg(args, 0), arg(args, 1)),
            Builtin::MapDel => format!("!{}.delete(({}).to_s).nil?", arg(args, 0), arg(args, 1)),
            Builtin::MapClear => format!("{}.clear", arg(args, 0)),
            Builtin::MapSize => format!("{}.size", arg(args, 0)),
            Builtin::MapKeys => format!("{}.keys", arg(args, 0)),
        }
    }
}

impl Brace for Ruby {
    fn main_header(&self) -> String {
        String::new()
    }

    fn main_wrapper(&self) -> bool {
        false
    }

    fn function_header(&self, _g: &Gen<'_>, f: &Function) -> String {
        let params = crate::param_names(f);
        format!("def {}({})", f.name, params)
    }

    fn declare_line(&self, _g: &Gen<'_>, name: &str, tpe: ExpressionType, init: &str) -> String {
        let _ = tpe;
        format!("{} = {}", name, init)
    }

    fn assign_line(&self, name: &str, value: &str) -> String {
        format!("{} = {}", name, value)
    }

    fn call_line(&self, value: &str) -> String {
        value.to_string()
    }

    fn output_line(&self, value: &str, newline: bool) -> String {
        if newline {
            format!("puts({})", value)
        } else {
            format!("print({})", value)
        }
    }

    fn block_end(&self) -> &'static str {
        "end"
    }

    fn comment_line(&self, text: &str) -> String {
        format!("# {}", text)
    }

    /// Upstream emits Ruby block comments (`=begin` … `=end`); matched verbatim.
    fn comment_lines(&self, text: &str) -> Vec<String> {
        vec!["=begin".to_string(), text.to_string(), "=end".to_string()]
    }

    fn return_line(&self, value: &str) -> String {
        format!("return {value}")
    }

    /// Upstream RubyGenerator writes the functions before the main body.
    fn functions_first(&self) -> bool {
        true
    }

    fn if_header(&self, cond: &str) -> String {
        format!("if {} then", cond)
    }

    fn else_header(&self) -> String {
        "else".to_string()
    }

    fn while_header(&self, cond: &str) -> String {
        format!("while {} do", cond)
    }

    fn do_header(&self) -> String {
        "repeat {".to_string()
    }

    fn do_footer(&self, cond: &str) -> String {
        format!("end while {}", cond)
    }

    /// Ruby has no `stride`; the range's `step` is the idiomatic equivalent.
    fn for_header(&self, var: &str, start: &str, end: &str, incr: &str) -> String {
        format!("for {var} in ({start}..{end}).step({incr}) do")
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
        let _ = g.var_type(base);
        out.push(format!("{} = $stdin.read", name));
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
            ExpressionType::IntegerArray => format!("Array.new({}, 0)", d1),
            ExpressionType::RealArray => format!("Array.new({}, 0.0)", d1),
            ExpressionType::StringArray => format!("Array.new({}, '')", d1),
            ExpressionType::BooleanArray => format!("Array.new({}, false)", d1),
            ExpressionType::IntegerMatrix => {
                format!("Array.new({}) {{ Array.new({}, 0) }}", d1, d2)
            }
            ExpressionType::RealMatrix => {
                format!("Array.new({}) {{ Array.new({}, 0.0) }}", d1, d2)
            }
            ExpressionType::StringMatrix => {
                format!("Array.new({}) {{ Array.new({}, '') }}", d1, d2)
            }
            ExpressionType::BooleanMatrix => {
                format!("Array.new({}) {{ Array.new({}, false) }}", d1, d2)
            }
            ExpressionType::Struct => {
                let sname = g.var_struct_name(name).unwrap_or_else(|| "Struct".into());
                match init_value.filter(|s| !s.trim().is_empty()) {
                    Some(v) => self.parse_gen_expr(g, v)?,
                    None => format!("{sname}.new"),
                }
            }
            ExpressionType::StructArray => {
                let sname = g.var_struct_name(name).unwrap_or_else(|| "Struct".into());
                format!("Array.new({d1}) {{ {sname}.new }}")
            }
            ExpressionType::Map => "{}".to_string(),
        })
    }

    fn emit_structs(&self, g: &mut Gen<'_>) {
        let structs = g.program.structs.clone();
        for s in &structs {
            let fields = s
                .fields
                .iter()
                .map(|f| format!(":{}", f.name))
                .collect::<Vec<_>>()
                .join(", ");
            g.add_line(&format!("{} = Struct.new({fields})", s.name));
        }
        if !structs.is_empty() {
            g.add_empty_line();
        }
    }
}

/// Ruby reserved words that FlowRun permits as identifiers.
const RUBY_KEYWORDS: &[&str] = &[
    "next", "begin", "end", "do", "then", "class", "def", "if", "else", "elsif", "while", "until",
    "for", "in", "return", "break", "redo", "retry", "yield", "self", "nil", "true", "false",
    "and", "or", "not", "module", "case", "when", "unless", "super", "lambda",
];
