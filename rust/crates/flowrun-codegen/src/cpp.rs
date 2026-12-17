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
            Builtin::Sqrt => format!("sqrt({})", arg(args, 0)),
            Builtin::Pow => format!("pow({}, {})", arg(args, 0), arg(args, 1)),
            Builtin::Length => format!("(int){}.length()", arg(args, 0)),
            Builtin::CharAt => format!("string(1, string({}).at({}))", arg(args, 0), arg(args, 1)),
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
            Builtin::PopBack => {
                let v = arg(args, 0);
                format!("([&](){{ auto _v = {v}.back(); {v}.pop_back(); return _v; }})()")
            }
            Builtin::VecInsert => format!(
                "{}.insert({}.begin() + {}, {})",
                arg(args, 0),
                arg(args, 0),
                arg(args, 1),
                arg(args, 2)
            ),
            Builtin::VecErase => {
                let v = arg(args, 0);
                let i = arg(args, 1);
                format!(
                    "([&](){{ auto _v = {v}[{i}]; {v}.erase({v}.begin() + ({i})); return _v; }})()"
                )
            }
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
            Builtin::VecSortDesc => {
                let v = arg(args, 0);
                format!("sort({v}.begin(), {v}.end(), [](const auto& a, const auto& b){{ return a > b; }})")
            }
            Builtin::VecSortBy => {
                let v = arg(args, 0);
                let f = strip_quotes(arg(args, 1));
                format!("sort({v}.begin(), {v}.end(), [](const auto& a, const auto& b){{ return a.{f} < b.{f}; }})")
            }
            Builtin::VecSortByDesc => {
                let v = arg(args, 0);
                let f = strip_quotes(arg(args, 1));
                format!("sort({v}.begin(), {v}.end(), [](const auto& a, const auto& b){{ return a.{f} > b.{f}; }})")
            }
            Builtin::VecFindBy => {
                let v = arg(args, 0);
                let f = strip_quotes(arg(args, 1));
                let target = arg(args, 2);
                format!(
                    "([&](){{ for (size_t i = 0; i < {v}.size(); ++i) if ({v}[i].{f} == {target}) return (int)i; return -1; }})()"
                )
            }
            Builtin::VecAvg => {
                let v = arg(args, 0);
                format!("(accumulate({v}.begin(), {v}.end(), 0.0) / {v}.size())")
            }
            // <stack> & <queue>
            Builtin::StackPush | Builtin::QueuePush => {
                format!("{}.push_back({})", arg(args, 0), arg(args, 1))
            }
            Builtin::StackPop => {
                let s = arg(args, 0);
                format!("([&](){{ auto _v = {s}.back(); {s}.pop_back(); return _v; }})()")
            }
            Builtin::StackTop | Builtin::QueueBack => format!("{}.back()", arg(args, 0)),
            Builtin::StackSize | Builtin::QueueSize => format!("(int){}.size()", arg(args, 0)),
            Builtin::StackEmpty | Builtin::QueueEmpty => format!("{}.empty()", arg(args, 0)),
            Builtin::QueuePop => {
                let q = arg(args, 0);
                format!("([&](){{ auto _v = {q}.front(); {q}.erase({q}.begin()); return _v; }})()")
            }
            Builtin::QueueFront => format!("{}.front()", arg(args, 0)),
            // <map>
            Builtin::MapSet => {
                let m = arg(args, 0);
                let k = arg(args, 1);
                let v = arg(args, 2);
                format!("({m}[{k}] = {v}, (int){m}.size())")
            }
            Builtin::MapGet => format!("{}.at({})", arg(args, 0), arg(args, 1)),
            Builtin::MapGetOr => {
                let m = arg(args, 0);
                let k = arg(args, 1);
                let d = arg(args, 2);
                format!("({m}.count({k}) ? {m}.at({k}) : ({d}))")
            }
            Builtin::MapHas => format!("({}.count({}) > 0)", arg(args, 0), arg(args, 1)),
            Builtin::MapDel => format!("({}.erase({}) > 0)", arg(args, 0), arg(args, 1)),
            Builtin::MapClear => format!("({}.clear(), 0)", arg(args, 0)),
            Builtin::MapSize => format!("(int){}.size()", arg(args, 0)),
            Builtin::MapKeys => {
                let m = arg(args, 0);
                format!(
                    "([&](){{ vector<string> _ks; for (const auto& _kv : {m}) _ks.push_back(_kv.first); return _ks; }})()"
                )
            }
        }
    }

    fn struct_construct(&self, name: &str, args: &[String]) -> String {
        format!("{name}{{{}}}", args.join(", "))
    }
}

impl Brace for CPlusPlus {
    fn prelude(&self, g: &mut Gen<'_>) -> Result<(), String> {
        use crate::ProgramExt;
        let uses_vector = uses_cpp_vector(g.program);
        let uses_map = uses_cpp_map(g.program);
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
            Builtin::VecSortDesc,
            Builtin::VecSortBy,
            Builtin::VecSortByDesc,
            Builtin::VecReverse,
            Builtin::VecFind,
            Builtin::VecContains,
            Builtin::VecMin,
            Builtin::VecMax,
            Builtin::VecSwap,
        ]);
        let uses_numeric = g.program.uses_any_builtin(&[
            Builtin::Gcd,
            Builtin::Lcm,
            Builtin::VecSum,
            Builtin::VecAvg,
        ]);
        let uses_cstdlib = g
            .program
            .uses_any_builtin(&[Builtin::RandomRange, Builtin::RandomReal]);
        let struct_has_string = g.program.structs.iter().any(|s| {
            s.fields
                .iter()
                .any(|f| f.tpe == ExpressionType::String || f.tpe == ExpressionType::StringArray)
        });
        let uses_string = uses_vector
            || uses_map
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
        let modern_cpp = is_modern_cpp(g.program);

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
        if uses_map {
            g.add_line("#include <unordered_map>");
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
        if g.program
            .uses_any_builtin(&[Builtin::ToUpper, Builtin::ToLower])
        {
            g.add_line("#include <cctype>");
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

    fn emit_helpers(&self, g: &mut Gen<'_>) {
        use crate::ProgramExt;
        if !is_modern_cpp(g.program) {
            return;
        }
        if g.program.uses_builtin(Builtin::ToUpper) {
            g.add_empty_line();
            g.add_line("string toUpper(string s) {");
            g.incr_indent();
            g.add_line("for (char& c : s) c = (char)toupper((unsigned char)c);");
            g.add_line("return s;");
            g.decr_indent();
            g.add_line("}");
        }
        if g.program.uses_builtin(Builtin::ToLower) {
            g.add_empty_line();
            g.add_line("string toLower(string s) {");
            g.incr_indent();
            g.add_line("for (char& c : s) c = (char)tolower((unsigned char)c);");
            g.add_line("return s;");
            g.decr_indent();
            g.add_line("}");
        }
        if g.program.uses_builtin(Builtin::Trim) {
            g.add_empty_line();
            g.add_line("string trim(string s) {");
            g.incr_indent();
            g.add_line("size_t a = s.find_first_not_of(\" \\t\\r\\n\");");
            g.add_line("if (a == string::npos) return \"\";");
            g.add_line("size_t b = s.find_last_not_of(\" \\t\\r\\n\");");
            g.add_line("return s.substr(a, b - a + 1);");
            g.decr_indent();
            g.add_line("}");
        }
        if g.program.uses_builtin(Builtin::Replace) {
            g.add_empty_line();
            g.add_line("string replaceAll(string s, const string& from, const string& to) {");
            g.incr_indent();
            g.add_line("if (from.empty()) return s;");
            g.add_line("size_t pos = 0;");
            g.add_line("while ((pos = s.find(from, pos)) != string::npos) {");
            g.incr_indent();
            g.add_line("s.replace(pos, from.size(), to);");
            g.add_line("pos += to.size();");
            g.decr_indent();
            g.add_line("}");
            g.add_line("return s;");
            g.decr_indent();
            g.add_line("}");
        }
        // Forward-declare user functions before main() so generated C++ compiles directly with g++.
        let funcs = g.program.functions.clone();
        if !funcs.is_empty() {
            g.add_empty_line();
            for f in &funcs {
                let hdr = self.function_header(g, f);
                let proto = hdr.trim_end_matches(" {").to_string() + ";";
                g.add_line(&proto);
            }
        }
    }

    fn output_expr_line(
        &self,
        g: &mut Gen<'_>,
        expr_src: &str,
        newline: bool,
    ) -> Result<String, String> {
        if !is_modern_cpp(g.program) {
            let gen_value = self.parse_gen_expr(g, expr_src)?;
            return Ok(self.output_line_typed(g, &gen_value, newline));
        }
        let expr = flowrun_core::parse_expression("", expr_src).map_err(|e| e.to_string())?;
        if let Some(parts) = split_string_concat_parts(self, g, &expr) {
            let joined = parts.join(" << ");
            return Ok(if newline {
                format!("cout << {joined} << endl;")
            } else {
                format!("cout << {joined};")
            });
        }
        let gen_value = self.gen_expression(g, &expr);
        Ok(self.output_line_typed(g, &gen_value, newline))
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
                    ExpressionType::IntegerArray => "vector<int>".to_string(),
                    ExpressionType::RealArray => "vector<double>".to_string(),
                    ExpressionType::StringArray => "vector<string>".to_string(),
                    ExpressionType::BooleanArray => "vector<bool>".to_string(),
                    ExpressionType::Map => "unordered_map<string, int>".to_string(),
                    ExpressionType::Struct => {
                        f.struct_name.clone().unwrap_or_else(|| "Struct".into())
                    }
                    ExpressionType::StructArray => {
                        format!("vector<{}>", f.struct_name.as_deref().unwrap_or("Struct"))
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
        let uses_vec = uses_cpp_vector(g.program);
        let params = f
            .parameters
            .iter()
            .map(|p| {
                let ty = if p.tpe == ExpressionType::Map {
                    let vty = infer_map_cpp_val_type(g.program, &p.name);
                    format!("unordered_map<string, {vty}>&")
                } else if uses_vec && p.tpe.is_array() {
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

    fn declare_line(&self, g: &Gen<'_>, name: &str, tpe: ExpressionType, init: &str) -> String {
        match tpe {
            ExpressionType::Integer => format!("int {} = {};", name, init),
            ExpressionType::Real => format!("double {} = {};", name, init),
            ExpressionType::String => {
                if is_modern_cpp(g.program) {
                    format!("string {} = {};", name, init)
                } else {
                    format!("char {}[] = {};", name, init)
                }
            }
            ExpressionType::Boolean => format!("bool {} = {};", name, init),
            // Arrays/matrices/structs arrive from `decl_init` as a full statement.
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

        let uses_vec = uses_cpp_vector(g.program);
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
            ExpressionType::Map => {
                let vty = infer_map_cpp_val_type(g.program, name);
                match init_value.filter(|s| !s.trim().is_empty()) {
                    Some(v) => {
                        format!(
                            "unordered_map<string, {vty}> {name} = {};",
                            self.parse_gen_expr(g, v)?
                        )
                    }
                    None => format!("unordered_map<string, {vty}> {name};"),
                }
            }
        })
    }
}

fn gen_type_named(tpe: ExpressionType, struct_name: Option<&str>) -> String {
    match tpe {
        ExpressionType::Struct => struct_name.unwrap_or("Struct").to_string(),
        ExpressionType::StructArray => format!("{}*", struct_name.unwrap_or("Struct")),
        ExpressionType::Map => "unordered_map<string, int>".to_string(),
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
        ExpressionType::Map => "unordered_map<string, int>",
    }
    .to_string()
}

fn strip_quotes(s: String) -> String {
    s.trim().trim_matches('"').to_string()
}

fn uses_cpp_vector(program: &flowrun_core::Program) -> bool {
    use crate::ProgramExt;
    program.uses_any_builtin(flowrun_core::builtins::VECTOR_BUILTINS)
        || program.uses_any_builtin(flowrun_core::builtins::STACK_BUILTINS)
        || program.uses_any_builtin(flowrun_core::builtins::QUEUE_BUILTINS)
        || program.uses_builtin(Builtin::MapKeys)
        || program
            .structs
            .iter()
            .any(|s| s.fields.iter().any(|f| f.tpe.is_array()))
}

fn uses_cpp_map(program: &flowrun_core::Program) -> bool {
    use crate::ProgramExt;
    fn has_map_decl(stmts: &[flowrun_core::Statement]) -> bool {
        stmts.iter().any(|s| match s {
            flowrun_core::Statement::Declare { tpe, .. } => *tpe == ExpressionType::Map,
            flowrun_core::Statement::If {
                true_block,
                false_block,
                ..
            } => has_map_decl(&true_block.statements) || has_map_decl(&false_block.statements),
            flowrun_core::Statement::While { body, .. }
            | flowrun_core::Statement::DoWhile { body, .. }
            | flowrun_core::Statement::ForLoop { body, .. } => has_map_decl(&body.statements),
            flowrun_core::Statement::Block { statements, .. } => has_map_decl(statements),
            _ => false,
        })
    }
    program.uses_any_builtin(flowrun_core::builtins::MAP_BUILTINS)
        || program
            .structs
            .iter()
            .any(|s| s.fields.iter().any(|f| f.tpe == ExpressionType::Map))
        || program.all_functions().iter().any(|f| {
            f.parameters.iter().any(|p| p.tpe == ExpressionType::Map) || has_map_decl(&f.statements)
        })
}

/// Infer the C++ value type (`int`, `double`, `string`, `bool`) for an
/// `unordered_map<string, V>` by scanning `mapSet(var, k, val)` calls.
fn infer_map_cpp_val_type(program: &flowrun_core::Program, var_name: &str) -> &'static str {
    use flowrun_core::expression::{Atom, Expression, Unary};
    fn scan_expr(expr: &Expression, target: &str, found: &mut Option<&'static str>) {
        if found.is_some() {
            return;
        }
        for atom in expr.collect_atoms() {
            if let Atom::FunctionCall { name, arguments } = atom {
                if name == "mapSet" && arguments.len() == 3 {
                    let is_match = arguments[0]
                        .collect_atoms()
                        .first()
                        .map(|a| matches!(a, Atom::Identifier(id) if id == target))
                        .unwrap_or(false);
                    if is_match {
                        let first_u = &arguments[2]
                            .bool_or_comparison
                            .bool_and_comparison
                            .num_comparison
                            .term
                            .factor
                            .unary;
                        if let Unary::Simple(val_atom) = first_u {
                            match val_atom {
                                Atom::StringLit(_) => *found = Some("string"),
                                Atom::RealLit(_) => *found = Some("double"),
                                Atom::TrueLit | Atom::FalseLit => *found = Some("bool"),
                                Atom::IntegerLit(_) => *found = Some("int"),
                                _ => {}
                            }
                        }
                    }
                }
                for a in arguments {
                    scan_expr(a, target, found);
                }
            }
        }
    }
    fn scan_stmts(
        stmts: &[flowrun_core::Statement],
        target: &str,
        found: &mut Option<&'static str>,
    ) {
        for s in stmts {
            if found.is_some() {
                return;
            }
            match s {
                flowrun_core::Statement::Call { value, .. }
                | flowrun_core::Statement::Assign { value, .. }
                | flowrun_core::Statement::Output { value, .. } => {
                    if let Ok(e) = flowrun_core::parse_expression("", value) {
                        scan_expr(&e, target, found);
                    }
                }
                flowrun_core::Statement::If {
                    true_block,
                    false_block,
                    ..
                } => {
                    scan_stmts(&true_block.statements, target, found);
                    scan_stmts(&false_block.statements, target, found);
                }
                flowrun_core::Statement::While { body, .. }
                | flowrun_core::Statement::DoWhile { body, .. }
                | flowrun_core::Statement::ForLoop { body, .. } => {
                    scan_stmts(&body.statements, target, found);
                }
                flowrun_core::Statement::Block { statements, .. } => {
                    scan_stmts(statements, target, found);
                }
                _ => {}
            }
        }
    }
    let mut found = None;
    for f in program.all_functions() {
        scan_stmts(&f.statements, var_name, &mut found);
    }
    found.unwrap_or("int")
}

fn is_modern_cpp(program: &flowrun_core::Program) -> bool {
    use crate::ProgramExt;
    !program.structs.is_empty()
        || uses_cpp_vector(program)
        || uses_cpp_map(program)
        || program.uses_any_builtin(&[
            Builtin::Clock,
            Builtin::ClocksPerSec,
            Builtin::Time,
            Builtin::DiffTime,
            Builtin::NowMs,
            Builtin::NowUs,
            Builtin::ElapsedMs,
            Builtin::ElapsedSec,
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
            Builtin::Min,
            Builtin::Max,
            Builtin::Clamp,
            Builtin::Gcd,
            Builtin::Lcm,
            Builtin::RandomRange,
            Builtin::RandomReal,
            Builtin::Substring,
            Builtin::IndexOf,
            Builtin::Contains,
            Builtin::ToUpper,
            Builtin::ToLower,
            Builtin::Trim,
            Builtin::Replace,
            Builtin::IntToReal,
            Builtin::IntToString,
            Builtin::RealToString,
            Builtin::StringToReal,
            Builtin::BoolToString,
            Builtin::Fixed,
        ])
}

fn is_string_factor(g: &mut Gen<'_>, factor: &flowrun_core::expression::Factor) -> bool {
    use flowrun_core::expression::{Atom, Unary};
    if !factor.unaries.is_empty() {
        return false;
    }
    let Unary::Simple(atom) = &factor.unary else {
        return false;
    };
    match atom {
        Atom::StringLit(_) => true,
        Atom::Identifier(name) => g.var_type(name) == Some(ExpressionType::String),
        Atom::FieldAccess { .. } => {
            let rendered = CPlusPlus.gen_atom(g, atom);
            g.var_type(&rendered) == Some(ExpressionType::String)
        }
        Atom::FunctionCall { name, .. } => matches!(
            flowrun_core::builtins::lookup(name),
            Some(
                Builtin::Substring
                    | Builtin::ToUpper
                    | Builtin::ToLower
                    | Builtin::Trim
                    | Builtin::Replace
                    | Builtin::IntToString
                    | Builtin::RealToString
                    | Builtin::BoolToString
                    | Builtin::Fixed
                    | Builtin::VecJoin
                    | Builtin::CharAt
            )
        ),
        _ => false,
    }
}

fn is_bool_factor(g: &Gen<'_>, factor: &flowrun_core::expression::Factor) -> bool {
    use flowrun_core::expression::{Atom, Unary};
    if !factor.unaries.is_empty() {
        return false;
    }
    let Unary::Simple(atom) = &factor.unary else {
        return false;
    };
    match atom {
        Atom::TrueLit | Atom::FalseLit => true,
        Atom::Identifier(name) => g.var_type(name) == Some(ExpressionType::Boolean),
        Atom::FunctionCall { name, .. } => matches!(
            flowrun_core::builtins::lookup(name),
            Some(
                Builtin::Contains
                    | Builtin::VecEmpty
                    | Builtin::VecContains
                    | Builtin::StackEmpty
                    | Builtin::QueueEmpty
                    | Builtin::MapHas
                    | Builtin::MapDel
            )
        ),
        _ => false,
    }
}

/// If `expr` is a top-level `+` chain that includes at least one string operand
/// (e.g. `"Peringkat " + (i + 1) + ": " + nama`), return each piece formatted for
/// C++ `cout << p1 << p2 << ...` so the generated C++ compiles cleanly in `g++`.
fn split_string_concat_parts(
    lang: &CPlusPlus,
    g: &mut Gen<'_>,
    expr: &flowrun_core::expression::Expression,
) -> Option<Vec<String>> {
    let or_cmp = &expr.bool_or_comparison;
    if !or_cmp.bool_and_comparisons.is_empty() {
        return None;
    }
    let and_cmp = &or_cmp.bool_and_comparison;
    if !and_cmp.num_comparisons.is_empty() {
        return None;
    }
    let num_cmp = &and_cmp.num_comparison;
    if num_cmp.terms.is_some() {
        return None;
    }
    let term = &num_cmp.term;
    if term.factors.is_empty() {
        return None;
    }
    if !term.factors.iter().all(|f| f.op.text == "+") {
        return None;
    }
    let mut factors: Vec<&flowrun_core::expression::Factor> = vec![&term.factor];
    for fo in &term.factors {
        factors.push(&fo.factor);
    }
    if !factors.iter().any(|f| is_string_factor(g, f)) {
        return None;
    }
    let parts = factors
        .into_iter()
        .map(|f| {
            let is_b = is_bool_factor(g, f);
            let code = lang.gen_factor(g, f);
            if is_b {
                format!("(({code}) ? \"true\" : \"false\")")
            } else {
                code
            }
        })
        .collect();
    Some(parts)
}
