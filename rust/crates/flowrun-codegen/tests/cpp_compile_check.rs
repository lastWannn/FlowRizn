use flowrun_codegen::{generate, Language};
use flowrun_core::{
    ast::{Function, Program, Statement},
    ExpressionType, FlowRunConfig,
};
use std::process::Command;

fn compile_and_run_cpp(tag: &str, code: &str) -> String {
    let cpp_path = format!("/tmp/flowrun_gpp_{tag}.cpp");
    let bin_path = format!("/tmp/flowrun_gpp_{tag}.out");
    std::fs::write(&cpp_path, code).unwrap();
    let comp = Command::new("g++")
        .args(["-std=c++17", "-O2", "-Wall", &cpp_path, "-o", &bin_path])
        .output()
        .expect("run g++");
    assert!(
        comp.status.success(),
        "g++ failed for {tag}:\n--- CODE ---\n{code}\n--- STDERR ---\n{}",
        String::from_utf8_lossy(&comp.stderr)
    );
    let run = Command::new(&bin_path)
        .output()
        .expect("run compiled binary");
    assert!(
        run.status.success(),
        "binary failed for {tag}: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let _ = std::fs::remove_file(&cpp_path);
    let _ = std::fs::remove_file(&bin_path);
    String::from_utf8(run.stdout).unwrap()
}

#[test]
fn generated_cpp_for_modern_templates_and_string_helpers_compiles_with_gpp_and_runs() {
    if Command::new("g++").arg("--version").output().is_err() {
        return;
    }

    // 1. Live templates from API (struct_mahasiswa, vector_dinamis, ctime_benchmark)
    if let Ok(raw) = Command::new("curl")
        .args(["-s", "http://127.0.0.1:8088/api/examples"])
        .output()
    {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&raw.stdout) {
            if let Some(examples) = v["examples"].as_array() {
                for slug in [
                    "struct_mahasiswa",
                    "vector_dinamis",
                    "ctime_benchmark",
                    "stl_data_structures",
                ] {
                    if let Some(ex) = examples.iter().find(|e| e["slug"] == slug) {
                        let json = serde_json::to_string(&ex["program"]).unwrap();
                        let prog = Program::from_json(&json).unwrap();
                        let cpp = generate(&prog, Language::CPlusPlus)
                            .unwrap()
                            .lines
                            .join("\n");
                        let out = compile_and_run_cpp(slug, &cpp);
                        println!("[G++ OK] {slug}:\n{out}");
                        if slug == "struct_mahasiswa" {
                            assert!(
                                out.contains("Peringkat 1: Citra (230102) - Nilai 95"),
                                "got:\n{out}"
                            );
                            assert!(
                                out.contains("Peringkat 3: Andi (230101) - Nilai 78"),
                                "got:\n{out}"
                            );
                        } else if slug == "vector_dinamis" {
                            assert!(
                                out.contains("Awal (5 elemen): [40, 25, 10, 35, 20]"),
                                "got:\n{out}"
                            );
                            assert!(
                                out.contains("Setelah vecSort: [10, 20, 25, 35, 40]"),
                                "got:\n{out}"
                            );
                            assert!(
                                out.contains("front=10, back=40, min=10, max=40, sum=130"),
                                "got:\n{out}"
                            );
                            assert!(
                                out.contains("popBack=40 | setelah vecReverse: [35, 25, 20, 10]"),
                                "got:\n{out}"
                            );
                            assert!(
                                out.contains("Cari 25 -> indeks 1 (ada? true)"),
                                "got:\n{out}"
                            );
                        } else if slug == "ctime_benchmark" {
                            assert!(out.contains("Jumlah data: 30"), "got:\n{out}");
                            assert!(out.contains("Waktu eksekusi (<ctime>):"), "got:\n{out}");
                        } else if slug == "stl_data_structures" {
                            assert!(out.contains("Rata tugas Andi: 85.0"), "got:\n{out}");
                            assert!(
                                out.contains("Juara 1: Citra (95) | Budi di indeks 1"),
                                "got:\n{out}"
                            );
                            assert!(
                                out.contains("Stack pop (LIFO): 30, top sekarang: 20"),
                                "got:\n{out}"
                            );
                            assert!(
                                out.contains("Queue pop (FIFO): A1, depan sekarang: A2"),
                                "got:\n{out}"
                            );
                            assert!(
                                out.contains("Map (3): Citra=95, Budi=88 | ada Dini? false"),
                                "got:\n{out}"
                            );
                        }
                    }
                }
            }
        }
    }

    // 2. String helpers + math (toUpper, toLower, trim, replace, sqrt, pow)
    let prog = Program {
        id: "p_str".into(),
        name: "StrHelpers".into(),
        config: FlowRunConfig::default(),
        structs: vec![],
        functions: vec![],
        main: Function {
            raw_id: "main".into(),
            name: "main".into(),
            parameters: vec![],
            tpe: ExpressionType::Void,
            return_struct_name: None,
            statements: vec![
                Statement::Begin { id: "b".into() },
                Statement::Declare {
                    id: "d1".into(), name: "s".into(), tpe: ExpressionType::String,
                    struct_name: None, init_value: Some("\"  Halo Dunia  \"".into()),
                    length_value: -1, length_value1: String::new(), length_value2: String::new(),
                },
                Statement::Output {
                    id: "o1".into(),
                    value: "toUpper(trim(s)) + \"|\" + toLower(replace(trim(s), \"Dunia\", \"C++\")) + \"|\" + sqrt(16) + \"|\" + pow(2, 3)".into(),
                    newline: true,
                },
                Statement::Return { id: "r".into(), maybe_value: None },
            ],
        },
        version: "0.3".into(),
        revision: 1,
    };
    let cpp = generate(&prog, Language::CPlusPlus)
        .unwrap()
        .lines
        .join("\n");
    let out = compile_and_run_cpp("str_helpers", &cpp);
    assert_eq!(out.trim(), "HALO DUNIA|halo c++|4|8");
    println!("[G++ OK] str_helpers: {}", out.trim());
}
