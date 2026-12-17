//! `codegen/CGenerator.scala`.

use crate::brace::{arg, generate_gen, Brace};
use crate::{CodeGen, Gen};
use flowrun_core::{Builtin, ExpressionType, Function};

pub struct C;

impl CodeGen for C {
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
            // <time.h>
            Builtin::Clock => "((double)clock())".to_string(),
            Builtin::ClocksPerSec => "((double)CLOCKS_PER_SEC)".to_string(),
            Builtin::Time => "((double)time(NULL))".to_string(),
            Builtin::DiffTime => format!("difftime({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::NowMs => "((double)clock() * 1000.0 / CLOCKS_PER_SEC)".to_string(),
            Builtin::NowUs => "((double)clock() * 1000000.0 / CLOCKS_PER_SEC)".to_string(),
            Builtin::ElapsedMs => format!(
                "(((double)clock() * 1000.0 / CLOCKS_PER_SEC) - ({}))",
                arg(args, 0)
            ),
            Builtin::ElapsedSec => {
                format!("(((double)clock() - ({})) / CLOCKS_PER_SEC)", arg(args, 0))
            }
            // <math.h>
            Builtin::Round => format!("round({})", arg(args, 0)),
            Builtin::Trunc => format!("trunc({})", arg(args, 0)),
            Builtin::Cbrt => format!("cbrt({})", arg(args, 0)),
            Builtin::Exp => format!("exp({})", arg(args, 0)),
            Builtin::Hypot => format!("hypot({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Asin => format!("asin({})", arg(args, 0)),
            Builtin::Acos => format!("acos({})", arg(args, 0)),
            Builtin::Atan => format!("atan({})", arg(args, 0)),
            Builtin::Atan2 => format!("atan2({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Fmod => format!("fmod({}, {})", arg(args, 0), arg(args, 1)),
            // utility
            Builtin::Min => format!(
                "(({0}) < ({1}) ? ({0}) : ({1}))",
                arg(args, 0),
                arg(args, 1)
            ),
            Builtin::Max => format!(
                "(({0}) > ({1}) ? ({0}) : ({1}))",
                arg(args, 0),
                arg(args, 1)
            ),
            Builtin::Clamp => format!(
                "(({0}) < ({1}) ? ({1}) : (({0}) > ({2}) ? ({2}) : ({0})))",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::Gcd => format!("gcd({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Lcm => format!("lcm({}, {})", arg(args, 0), arg(args, 1)),
            // <stdlib.h>
            Builtin::RandomRange => format!(
                "(({}) + rand() % (({}) - ({}) + 1))",
                arg(args, 0),
                arg(args, 1),
                arg(args, 0)
            ),
            Builtin::RandomReal => "((double)rand() / RAND_MAX)".to_string(),
            // <string.h>
            Builtin::Substring => format!(
                "substring({}, {}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::IndexOf => format!("indexOf({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Contains => format!("(strstr({}, {}) != NULL)", arg(args, 0), arg(args, 1)),
            Builtin::ToUpper => format!("toUpper({})", arg(args, 0)),
            Builtin::ToLower => format!("toLower({})", arg(args, 0)),
            Builtin::Trim => format!("trim({})", arg(args, 0)),
            Builtin::Replace => format!(
                "replaceAll({}, {}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            // Konversi
            Builtin::IntToReal => format!("((double)({}))", arg(args, 0)),
            Builtin::IntToString => format!("int2string({})", arg(args, 0)),
            Builtin::RealToString => format!("real2string({})", arg(args, 0)),
            Builtin::StringToReal => format!("atof({})", arg(args, 0)),
            Builtin::BoolToString => format!("(({}) ? \"true\" : \"false\")", arg(args, 0)),
            Builtin::Fixed => format!("fixed({}, {})", arg(args, 0), arg(args, 1)),
            // <vector>
            Builtin::PushBack => format!("vec_push_back(&{}, {})", arg(args, 0), arg(args, 1)),
            Builtin::PopBack => format!("vec_pop_back(&{})", arg(args, 0)),
            Builtin::VecInsert => format!(
                "vec_insert(&{}, {}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::VecErase => format!("vec_erase(&{}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecClear => format!("vec_clear(&{})", arg(args, 0)),
            Builtin::VecResize => format!("vec_resize(&{}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecSize => format!("vec_size(&{})", arg(args, 0)),
            Builtin::VecEmpty => format!("vec_empty(&{})", arg(args, 0)),
            Builtin::VecFront => format!("{}[0]", arg(args, 0)),
            Builtin::VecBack => format!("vec_back(&{})", arg(args, 0)),
            Builtin::VecAt => format!("{}[{}]", arg(args, 0), arg(args, 1)),
            Builtin::VecSort => format!("vec_sort(&{})", arg(args, 0)),
            Builtin::VecReverse => format!("vec_reverse(&{})", arg(args, 0)),
            Builtin::VecFind => format!("vec_find(&{}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecContains => format!("(vec_find(&{}, {}) >= 0)", arg(args, 0), arg(args, 1)),
            Builtin::VecSwap => format!(
                "vec_swap(&{}, {}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::VecSum => format!("vec_sum(&{})", arg(args, 0)),
            Builtin::VecMin => format!("vec_min(&{})", arg(args, 0)),
            Builtin::VecMax => format!("vec_max(&{})", arg(args, 0)),
            Builtin::VecJoin => format!("vec_join(&{}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecSortDesc => format!("vec_sort_desc(&{})", arg(args, 0)),
            Builtin::VecSortBy => format!("vec_sort_by(&{}, {})", arg(args, 0), arg(args, 1)),
            Builtin::VecSortByDesc => {
                format!("vec_sort_by_desc(&{}, {})", arg(args, 0), arg(args, 1))
            }
            Builtin::VecFindBy => format!(
                "vec_find_by(&{}, {}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::VecAvg => format!("vec_avg(&{})", arg(args, 0)),
            Builtin::StackPush | Builtin::QueuePush => {
                format!("vec_push_back(&{}, {})", arg(args, 0), arg(args, 1))
            }
            Builtin::StackPop => format!("vec_pop_back(&{})", arg(args, 0)),
            Builtin::StackTop | Builtin::QueueBack => format!("vec_back(&{})", arg(args, 0)),
            Builtin::StackSize | Builtin::QueueSize => format!("vec_size(&{})", arg(args, 0)),
            Builtin::StackEmpty | Builtin::QueueEmpty => format!("vec_empty(&{})", arg(args, 0)),
            Builtin::QueuePop => format!("vec_erase(&{}, 0)", arg(args, 0)),
            Builtin::QueueFront => format!("{}[0]", arg(args, 0)),
            Builtin::MapSet => format!(
                "map_set(&{}, {}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::MapGet => format!("map_get(&{}, {})", arg(args, 0), arg(args, 1)),
            Builtin::MapGetOr => format!(
                "map_get_or(&{}, {}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::MapHas => format!("map_has(&{}, {})", arg(args, 0), arg(args, 1)),
            Builtin::MapDel => format!("map_del(&{}, {})", arg(args, 0), arg(args, 1)),
            Builtin::MapClear => format!("map_clear(&{})", arg(args, 0)),
            Builtin::MapSize => format!("map_size(&{})", arg(args, 0)),
            Builtin::MapKeys => format!("map_keys(&{})", arg(args, 0)),
        }
    }
}

impl Brace for C {
    fn prelude(&self, g: &mut Gen<'_>) -> Result<(), String> {
        use crate::ProgramExt;
        g.add_line("#include <stdbool.h>");
        g.add_line("#include <string.h>");
        g.add_line("#include <stdio.h>");
        if g.program.uses_any_builtin(&[
            Builtin::Clock,
            Builtin::ClocksPerSec,
            Builtin::Time,
            Builtin::DiffTime,
            Builtin::NowMs,
            Builtin::NowUs,
            Builtin::ElapsedMs,
            Builtin::ElapsedSec,
        ]) {
            g.add_line("#include <time.h>");
        }
        if g.program.uses_any_builtin(&[
            Builtin::Round,
            Builtin::Trunc,
            Builtin::Cbrt,
            Builtin::Exp,
            Builtin::Hypot,
            Builtin::Asin,
            Builtin::Acos,
            Builtin::Atan,
            Builtin::Atan2,
            Builtin::Fmod,
        ]) {
            g.add_line("#include <math.h>");
        }
        if g.program.uses_any_builtin(&[
            Builtin::RandomRange,
            Builtin::RandomReal,
            Builtin::StringToReal,
        ]) {
            g.add_line("#include <stdlib.h>");
        }
        Ok(())
    }

    fn emit_structs(&self, g: &mut Gen<'_>) {
        let defs = g.program.structs.clone();
        for s in &defs {
            g.add_empty_line();
            g.add_line("typedef struct {");
            g.incr_indent();
            for f in &s.fields {
                let line = match f.tpe {
                    ExpressionType::Integer => format!("int {};", f.name),
                    ExpressionType::Real => format!("double {};", f.name),
                    ExpressionType::String => format!("char {}[100];", f.name),
                    ExpressionType::Boolean => format!("bool {};", f.name),
                    ExpressionType::Struct => {
                        format!(
                            "{} {};",
                            f.struct_name.as_deref().unwrap_or("Struct"),
                            f.name
                        )
                    }
                    other => format!("{} {};", gen_type(other), f.name),
                };
                g.add_line(&line);
            }
            g.decr_indent();
            g.add_line(&format!("}} {};", s.name));
        }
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
            .map(|p| {
                format!(
                    "{} {}",
                    gen_type_named(p.tpe, p.struct_name.as_deref()),
                    p.name
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "{} {}({}) {{",
            gen_type_named(f.tpe, f.return_struct_name.as_deref()),
            f.name,
            params
        )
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

    fn output_line(&self, value: &str, _newline: bool) -> String {
        format!("printf({});", value)
    }

    /// C needs a format string: upstream emits a bare `printf(expr)`, which does
    /// not compile for numeric output, so the specifier is derived from the
    /// expression's first atom instead.
    fn output_line_typed(&self, g: &Gen<'_>, value: &str, newline: bool) -> String {
        // Upstream drops `newline` here, which concatenates every value into one
        // line; keeping the flag makes the generated C actually readable.
        let spec = c_format(g, value);
        if newline {
            format!("printf(\"{}\\n\", {});", spec, value)
        } else {
            format!("printf(\"{}\", {});", spec, value)
        }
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
        let mut out = Vec::new();
        if let Some(p) = prompt {
            out.push(format!("printf(\"{}\");", p));
        }
        let tpe = g.var_type(name).unwrap_or(ExpressionType::String);
        // Upstream uses "%d" for every type; kept verbatim so the output matches.
        let pointer = match tpe {
            ExpressionType::String | ExpressionType::StringArray | ExpressionType::StringMatrix => {
                name.to_string()
            }
            ExpressionType::Void => return Err("Void cannot be entered".to_string()),
            _ => format!("&{}", name),
        };
        out.push(format!("scanf(\"%d\", {});", pointer));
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
            ExpressionType::Struct => {
                let sname = g
                    .var_struct_name(name)
                    .unwrap_or_else(|| "Struct".to_string());
                match init_value.filter(|s| !s.trim().is_empty()) {
                    Some(v) => format!("{sname} {name} = {};", self.parse_gen_expr(g, v)?),
                    None => format!("{sname} {name} = {{0}};"),
                }
            }
            ExpressionType::StructArray => {
                let sname = g
                    .var_struct_name(name)
                    .unwrap_or_else(|| "Struct".to_string());
                format!("{sname} {name}[{d1}];")
            }
            ExpressionType::Map => format!("Map {name} = map_new();"),
        })
    }
}

fn gen_type_named(tpe: ExpressionType, struct_name: Option<&str>) -> String {
    match tpe {
        ExpressionType::Struct => struct_name.unwrap_or("Struct").to_string(),
        ExpressionType::StructArray => format!("{}*", struct_name.unwrap_or("Struct")),
        other => gen_type(other),
    }
}

fn gen_type(tpe: ExpressionType) -> String {
    match tpe {
        ExpressionType::Void => "void",
        ExpressionType::Integer => "int",
        ExpressionType::IntegerArray | ExpressionType::IntegerMatrix => "int",
        ExpressionType::Real => "double",
        ExpressionType::RealArray | ExpressionType::RealMatrix => "double",
        ExpressionType::String => "char",
        ExpressionType::StringArray | ExpressionType::StringMatrix => "char",
        ExpressionType::Boolean => "bool",
        ExpressionType::BooleanArray | ExpressionType::BooleanMatrix => "bool",
        ExpressionType::Struct => "Struct",
        ExpressionType::StructArray => "Struct*",
        ExpressionType::Map => "Map",
    }
    .to_string()
}

/// Pick a `printf` conversion for an expression: string variables and string
/// literals print as `%s`, everything else as `%d`/`%lf`.
fn c_format(g: &Gen<'_>, value: &str) -> &'static str {
    let trimmed = value.trim();
    if trimmed.starts_with('"') {
        return "%s";
    }
    // A bare identifier resolves through the symbol table; anything more complex
    // (`a[i]`, `x + y`) is numeric in every FlowRun program that reaches C.
    let ident: String = trimmed
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    match g.var_type(&ident) {
        Some(ExpressionType::String) => "%s",
        Some(ExpressionType::Real) => "%lf",
        _ => "%d",
    }
}
