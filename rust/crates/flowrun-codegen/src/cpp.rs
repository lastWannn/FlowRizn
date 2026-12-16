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
            // <ctime>
            Builtin::Clock => "((double)clock())".to_string(),
            Builtin::ClocksPerSec => "((double)CLOCKS_PER_SEC)".to_string(),
            Builtin::Time => "((double)time(nullptr))".to_string(),
            Builtin::DiffTime => format!("difftime({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::NowMs => "((double)clock() * 1000.0 / CLOCKS_PER_SEC)".to_string(),
            Builtin::NowUs => "((double)clock() * 1000000.0 / CLOCKS_PER_SEC)".to_string(),
            Builtin::ElapsedMs => format!(
                "(((double)clock() * 1000.0 / CLOCKS_PER_SEC) - ({}))",
                arg(args, 0)
            ),
            Builtin::ElapsedSec => format!(
                "(((double)clock() - ({})) / CLOCKS_PER_SEC)",
                arg(args, 0)
            ),
            // <cmath>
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
            // <algorithm> & <numeric>
            Builtin::Min => format!("min({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Max => format!("max({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Clamp => format!("clamp({}, {}, {})", arg(args, 0), arg(args, 1), arg(args, 2)),
            Builtin::Gcd => format!("gcd({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Lcm => format!("lcm({}, {})", arg(args, 0), arg(args, 1)),
            // <cstdlib>
            Builtin::RandomRange => format!(
                "(({}) + rand() % (({}) - ({}) + 1))",
                arg(args, 0),
                arg(args, 1),
                arg(args, 0)
            ),
            Builtin::RandomReal => "((double)rand() / RAND_MAX)".to_string(),
            // <string>
            Builtin::Substring => format!(
                "string({}).substr({}, ({}) - ({}))",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2),
                arg(args, 1)
            ),
            Builtin::IndexOf => format!("(int)string({}).find({})", arg(args, 0), arg(args, 1)),
            Builtin::Contains => format!(
                "(string({}).find({}) != string::npos)",
                arg(args, 0),
                arg(args, 1)
            ),
            Builtin::ToUpper => format!("toUpper({})", arg(args, 0)),
            Builtin::ToLower => format!("toLower({})", arg(args, 0)),
            Builtin::Trim => format!("trim({})", arg(args, 0)),
            Builtin::Replace => format!(
                "replaceAll({}, {}, {})",
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            // Konversi & <iomanip>
            Builtin::IntToReal => format!("((double)({}))", arg(args, 0)),
            Builtin::IntToString => format!("to_string({})", arg(args, 0)),
            Builtin::RealToString => format!("to_string({})", arg(args, 0)),
            Builtin::StringToReal => format!("stod({})", arg(args, 0)),
            Builtin::BoolToString => format!("(({}) ? \"true\" : \"false\")", arg(args, 0)),
            Builtin::Fixed => format!(
                "([](double v, int p){{ ostringstream os; os << fixed << setprecision(p) << v; return os.str(); }})({}, {})",
                arg(args, 0),
                arg(args, 1)
            ),
            // <vector>
            Builtin::PushBack => format!("{}.push_back({})", arg(args, 0), arg(args, 1)),
            Builtin::PopBack => format!("{}.pop_back()", arg(args, 0)),
            Builtin::VecInsert => format!(
                "{}.insert({}.begin() + {}, {})",
                arg(args, 0),
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::VecErase => format!(
                "{}.erase({}.begin() + {})",
                arg(args, 0),
                arg(args, 0),
                arg(args, 1)
            ),
            Builtin::VecClear => format!("{}.clear()", arg(args, 0)),
            Builtin::VecResize => format!("{}.resize({})", arg(args, 0), arg(args, 1)),
            Builtin::VecSize => format!("(int){}.size()", arg(args, 0)),
            Builtin::VecEmpty => format!("{}.empty()", arg(args, 0)),
            Builtin::VecFront => format!("{}.front()", arg(args, 0)),
            Builtin::VecBack => format!("{}.back()", arg(args, 0)),
            Builtin::VecAt => format!("{}.at({})", arg(args, 0), arg(args, 1)),
            Builtin::VecSort => format!("sort({}.begin(), {}.end())", arg(args, 0), arg(args, 0)),
            Builtin::VecReverse => {
                format!("reverse({}.begin(), {}.end())", arg(args, 0), arg(args, 0))
            }
            Builtin::VecFind => {
                let v = arg(args, 0);
                let x = arg(args, 1);
                format!(
                    "([&](){{ auto it = find({v}.begin(), {v}.end(), {x}); return it == {v}.end() ? -1 : (int)(it - {v}.begin()); }})()"
                )
            }
            Builtin::VecContains => {
                let v = arg(args, 0);
                let x = arg(args, 1);
                format!("(find({v}.begin(), {v}.end(), {x}) != {v}.end())")
            }
            Builtin::VecSwap => {
                let v = arg(args, 0);
                format!("swap({v}[{}], {v}[{}])", arg(args, 1), arg(args, 2))
            }
            Builtin::VecSum => {
                let v = arg(args, 0);
                format!("accumulate({v}.begin(), {v}.end(), 0)")
            }
            Builtin::VecMin => {
                let v = arg(args, 0);
                format!("(*min_element({v}.begin(), {v}.end()))")
            }
            Builtin::VecMax => {
                let v = arg(args, 0);
                format!("(*max_element({v}.begin(), {v}.end()))")
            }
            Builtin::VecJoin => {
                let v = arg(args, 0);
                let sep = arg(args, 1);
                format!(
                    "([&](){{ ostringstream os; for (size_t i = 0; i < {v}.size(); ++i) {{ if (i) os << {sep}; os << {v}[i]; }} return os.str(); }})()"
                )
            }
        }
    }
}

impl Brace for CPlusPlus {
    fn prelude(&self, g: &mut Gen<'_>) -> Result<(), String> {
        use crate::ProgramExt;
        let uses_vector = g
            .program
            .uses_any_builtin(flowrun_core::builtins::VECTOR_BUILTINS);
        let uses_ctime = g.program.uses_any_builtin(&[
            Builtin::Clock,
            Builtin::ClocksPerSec,
            Builtin::Time,
            Builtin::DiffTime,
            Builtin::NowMs,
            Builtin::NowUs,
            Builtin::ElapsedMs,
            Builtin::ElapsedSec,
        ]);
        let uses_algo = g.program.uses_any_builtin(&[
            Builtin::Min,
            Builtin::Max,
            Builtin::Clamp,
            Builtin::ToUpper,
            Builtin::ToLower,
            Builtin::VecSort,
            Builtin::VecReverse,
            Builtin::VecFind,
            Builtin::VecContains,
            Builtin::VecMin,
            Builtin::VecMax,
            Builtin::VecSwap,
        ]);
        let uses_numeric = g
            .program
            .uses_any_builtin(&[Builtin::Gcd, Builtin::Lcm, Builtin::VecSum]);
        let uses_cstdlib = g
            .program
            .uses_any_builtin(&[Builtin::RandomRange, Builtin::RandomReal]);
        let struct_has_string = g.program.structs.iter().any(|s| {
            s.fields
                .iter()
                .any(|f| f.tpe == ExpressionType::String)
        });
        let uses_string = uses_vector
            || struct_has_string
            || g.program.uses_any_builtin(&[
                Builtin::Substring,
                Builtin::IndexOf,
                Builtin::Contains,
                Builtin::ToUpper,
                Builtin::ToLower,
                Builtin::Trim,
                Builtin::Replace,
                Builtin::IntToString,
                Builtin::RealToString,
                Builtin::StringToReal,
                Builtin::Fixed,
                Builtin::VecJoin,
            ]);
        let uses_fixed = g.program.uses_builtin(Builtin::Fixed);
        let uses_join = g.program.uses_builtin(Builtin::VecJoin);
        let modern_cpp = !g.program.structs.is_empty()
            || uses_vector
            || uses_ctime
            || uses_algo
            || uses_numeric
            || uses_cstdlib
            || uses_string
            || uses_fixed;

        if !modern_cpp {
            g.add_line("using namespace std;");
            g.add_line("#include <stdbool.h>");
            g.add_line("#include <cmath>");
            g.add_line("#include <iostream>");
            return Ok(());
        }

        g.add_line("#include <cmath>");
        g.add_line("#include <iostream>");
        if uses_vector {
            g.add_line("#include <vector>");
        }
        if uses_ctime {
            g.add_line("#include <ctime>");
        }
        if uses_algo {
            g.add_line("#include <algorithm>");
        }
        if uses_numeric {
            g.add_line("#include <numeric>");
        }
        if uses_cstdlib {
            g.add_line("#include <cstdlib>");
        }
        if uses_string {
            g.add_line("#include <string>");
        }
        if uses_fixed {
            g.add_line("#include <iomanip>");
            g.add_line("#include <sstream>");
        } else if uses_join {
            g.add_line("#include <sstream>");
        }
        g.add_line("using namespace std;");
        Ok(())
    }

    fn emit_structs(&self, g: &mut Gen<'_>) {
        let defs = g.program.structs.clone();
        for s in &defs {
            g.add_empty_line();
            g.add_line(&format!("struct {} {{", s.name));
            g.incr_indent();
            for f in &s.fields {
                let ft = match f.tpe {
                    ExpressionType::Integer => "int".to_string(),
                    ExpressionType::Real => "double".to_string(),
                    ExpressionType::String => "string".to_string(),
                    ExpressionType::Boolean => "bool".to_string(),
                    ExpressionType::Struct => {
                        f.struct_name.clone().unwrap_or_else(|| "Struct".into())
                    }
                    other => gen_type(other),
                };
                g.add_line(&format!("{ft} {};", f.name));
            }
            g.decr_indent();
            g.add_line("};");
        }
    }

    fn main_header(&self) -> String {
        "int main() {".to_string()
    }

    fn main_footer(&self) -> Vec<String> {
        vec!["return 0;".to_string()]
    }

    fn function_header(&self, g: &Gen<'_>, f: &Function) -> String {
        use crate::ProgramExt;
        let uses_vec = g
            .program
            .uses_any_builtin(flowrun_core::builtins::VECTOR_BUILTINS);
        let params = f
            .parameters
            .iter()
            .map(|p| {
                let ty = if uses_vec && p.tpe.is_array() {
                    match p.tpe {
                        ExpressionType::IntegerArray => "vector<int>&".to_string(),
                        ExpressionType::RealArray => "vector<double>&".to_string(),
                        ExpressionType::StringArray => "vector<string>&".to_string(),
                        ExpressionType::BooleanArray => "vector<bool>&".to_string(),
                        ExpressionType::StructArray => {
                            format!("vector<{}>&", p.struct_name.as_deref().unwrap_or("Struct"))
                        }
                        other => gen_type_named(other, p.struct_name.as_deref()),
                    }
                } else {
                    gen_type_named(p.tpe, p.struct_name.as_deref())
                };
                format!("{ty} {}", p.name)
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

        let uses_vec = {
            use crate::ProgramExt;
            g.program
                .uses_any_builtin(flowrun_core::builtins::VECTOR_BUILTINS)
        };
        if uses_vec {
            let is_zero = d1.trim().is_empty() || d1.trim() == "0";
            match tpe {
                ExpressionType::IntegerArray => {
                    return Ok(if is_zero {
                        format!("vector<int> {name};")
                    } else {
                        format!("vector<int> {name}({d1}, 0);")
                    });
                }
                ExpressionType::RealArray => {
                    return Ok(if is_zero {
                        format!("vector<double> {name};")
                    } else {
                        format!("vector<double> {name}({d1}, 0.0);")
                    });
                }
                ExpressionType::StringArray => {
                    return Ok(if is_zero {
                        format!("vector<string> {name};")
                    } else {
                        format!("vector<string> {name}({d1}, \"\");")
                    });
                }
                ExpressionType::BooleanArray => {
                    return Ok(if is_zero {
                        format!("vector<bool> {name};")
                    } else {
                        format!("vector<bool> {name}({d1}, false);")
                    });
                }
                ExpressionType::StructArray => {
                    let sname = g
                        .var_struct_name(name)
                        .unwrap_or_else(|| "Struct".to_string());
                    return Ok(if is_zero {
                        format!("vector<{sname}> {name};")
                    } else {
                        format!("vector<{sname}> {name}({d1});")
                    });
                }
                _ => {}
            }
        }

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
                    None => format!("{sname} {name}{{}};"),
                }
            }
            ExpressionType::StructArray => {
                let sname = g
                    .var_struct_name(name)
                    .unwrap_or_else(|| "Struct".to_string());
                format!("{sname} {name}[{d1}]{{}};")
            }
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
        ExpressionType::IntegerArray => "int*",
        ExpressionType::IntegerMatrix => "int**",
        ExpressionType::Real => "double",
        ExpressionType::RealArray | ExpressionType::RealMatrix => "double",
        ExpressionType::String => "char",
        ExpressionType::StringArray | ExpressionType::StringMatrix => "char",
        ExpressionType::Boolean => "bool",
        ExpressionType::BooleanArray | ExpressionType::BooleanMatrix => "bool",
        ExpressionType::Struct => "Struct",
        ExpressionType::StructArray => "Struct*",
    }
    .to_string()
}
