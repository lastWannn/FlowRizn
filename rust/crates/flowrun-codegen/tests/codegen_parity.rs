//! Byte-for-byte codegen parity against the original Scala.js engine.
//!
//! Golden files in `tests/golden/<fixture>.<language>.txt` were captured from the
//! reference editor (the original Scala.js bundle served at `GET /`) through its
//! "Show generated code" panel: one file per fixture x language. Each file must
//! be reproduced byte-for-byte by the Rust port.
//!
//! Cases where the original engine emits broken output (it crashes on array
//! declarations, writes Swift's `stride(...)` into Ruby, `let` into PHP, adds a
//! stray `*/` after Python docstrings, …) are NOT golden files: they live in
//! `tests/golden_upstream_broken/` next to `manifest.txt` and are covered by
//! `deviations_preserve_the_rust_fixes` below, which pins the fixes themselves.

use std::fs;
use std::path::PathBuf;

use flowrun_codegen::{generate, Language};
use flowrun_core::Program;

/// Deliberate deviation: identifiers derived from the program name are
/// sanitized into valid identifiers (upstream emits `Inputecho-Rustwasm`).
const IDENTIFIER_FIXES: &[(&str, &str)] = &[
    ("Fibonacci10-FlowRun+Rust", "Fibonacci10_FlowRun_Rust"),
    ("Inputecho-Rustwasm", "Inputecho_Rustwasm"),
];

const FIXTURES: &[&str] = &[
    "fibonacci_10",
    "fx_loops",
    "fx_arrays",
    "fx_functions",
    "fx_input",
    "input_echo",
];

fn language(key: &str) -> Option<Language> {
    Some(match key {
        "java" => Language::Java,
        "javascript" => Language::Javascript,
        "python" => Language::Python,
        "scala" => Language::Scala,
        "csharp" => Language::CSharp,
        "cpp" => Language::CPlusPlus,
        "c" => Language::C,
        "kotlin" => Language::Kotlin,
        "php" => Language::Php,
        "swift" => Language::Swift,
        "ruby" => Language::Ruby,
        "nodejs" => Language::NodeJs,
        "golang" => Language::Golang,
        _ => return None,
    })
}

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn load_fixture(name: &str) -> Program {
    let path = crate_dir()
        .join("../../fixtures")
        .join(format!("{name}.flowrun"));
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("fixture {name}: {e}"));
    Program::from_json(&text).unwrap_or_else(|e| panic!("fixture {name} parse: {e}"))
}

fn generate_case(fixture: &str, lang_key: &str) -> String {
    let lang = language(lang_key).unwrap_or_else(|| panic!("unknown language {lang_key}"));
    let program = load_fixture(fixture);
    generate(&program, lang)
        .unwrap_or_else(|e| panic!("generate {fixture}/{lang_key}: {e}"))
        .text()
        .trim_end()
        .to_string()
}

#[test]
fn codegen_matches_original_engine() {
    let dir = crate_dir().join("tests/golden");
    let mut entries: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("tests/golden exists")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().map(|x| x == "txt").unwrap_or(false))
        .collect();
    entries.sort();
    assert!(!entries.is_empty(), "no golden files in {}", dir.display());

    let mut mismatches: Vec<String> = Vec::new();
    for path in &entries {
        let fname = path.file_name().unwrap().to_str().unwrap().to_string();
        let stem = fname.trim_end_matches(".txt");
        let (fixture, lang_key) = stem
            .split_once('.')
            .unwrap_or_else(|| panic!("golden name must be <fixture>.<lang>.txt: {fname}"));

        let actual = generate_case(fixture, lang_key);
        let raw = fs::read_to_string(path).unwrap();
        let mut expected = raw.trim_end().to_string();
        for (bad, good) in IDENTIFIER_FIXES {
            expected = expected.replace(bad, good);
        }

        if actual != expected {
            mismatches.push(format!(
                "{stem}\n--- golden\n{expected}\n--- rust\n{actual}\n"
            ));
        }
    }

    assert!(
        mismatches.is_empty(),
        "{} golden case(s) diverge:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}

#[test]
fn deviations_preserve_the_rust_fixes() {
    // Every case the original engine gets wrong: the port must emit sane code.
    // `tests/golden_upstream_broken/manifest.txt` documents why each is excluded.
    let manifest = crate_dir().join("tests/golden_upstream_broken/manifest.txt");
    let manifest_text = fs::read_to_string(&manifest).expect("manifest.txt exists");
    let mut cases = 0;

    for line in manifest_text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let case = line.split_whitespace().next().unwrap();
        let (fixture, lang_key) = case.trim_end_matches(".txt").split_once('.').unwrap();
        let out = generate_case(fixture, lang_key);
        assert!(!out.trim().is_empty(), "{case}: generated nothing");
        assert!(
            !out.contains("Error while generating code"),
            "{case}: still fails to generate"
        );
        cases += 1;
    }
    assert!(cases >= 10, "manifest lists only {cases} cases");
}

#[test]
fn syntactic_fixes_are_locked_in() {
    // The individual fixes the port makes over the original engines.
    let ruby_fib = generate_case("fibonacci_10", "ruby");
    assert!(
        ruby_fib.contains("for i in (1..n).step(1) do"),
        "ruby must not emit Swift's stride(...): {ruby_fib}"
    );
    assert!(
        ruby_fib.contains("end while hit < 2") || !ruby_fib.contains("} while"),
        "ruby do-while must close with `end while`"
    );
    assert!(
        !ruby_fib.contains(" next ") && !ruby_fib.contains("\nnext "),
        "ruby must rename the `next` keyword: {ruby_fib}"
    );

    let php = generate_case("fx_loops", "php");
    assert!(!php.contains("let i"), "php must not emit JS `let`: {php}");
    assert!(php.contains("PHP_EOL"), "php output must keep the newline");

    let c = generate_case("fibonacci_10", "c");
    assert!(
        c.contains("printf(\"%d\\n\", a);"),
        "c printf needs a format string: {c}"
    );

    let py = generate_case("fx_loops", "python");
    assert!(
        py.contains("# uji semua loop dan tipe") && !py.contains("\"\"\" */"),
        "python comments must not keep the upstream `\"\"\" */` bug: {py}"
    );
    let py_in = generate_case("input_echo", "python");
    assert!(
        py_in.contains("n = int(input(\"angka?\"))"),
        "python Integer input must convert with int(): {py_in}"
    );
    assert!(
        py_in.contains("print(\"n=\" + str(n))"),
        "python string+int concat must wrap with str(): {py_in}"
    );

    let java = generate_case("input_echo", "java");
    assert!(
        java.contains("class Inputecho_Rustwasm"),
        "class names must be valid identifiers: {java}"
    );
}

#[test]
fn no_golden_languages_still_generate() {
    // nodejs + golang are ported but absent from the original dropdown, so the
    // captured bundle cannot provide goldens for them. Scalars generate for
    // both; arrays follow the Scala Go generator's exact refusal.
    for fx in [
        "fibonacci_10",
        "fx_loops",
        "fx_functions",
        "fx_input",
        "input_echo",
    ] {
        for lang_key in ["nodejs", "golang"] {
            let out = generate_case(fx, lang_key);
            assert!(!out.trim().is_empty(), "{fx}/{lang_key} empty");
        }
    }
    let go_arr = generate(&load_fixture("fx_arrays"), Language::Golang)
        .expect("golang supports array & matrix slice allocation")
        .text();
    assert!(
        go_arr.contains("make([]"),
        "expected Go slice make([]):\n{go_arr}"
    );
}

#[test]
fn fixtures_round_trip_through_json() {
    // parse -> serialize -> parse must preserve the AST (JsonTests parity).
    for fx in FIXTURES {
        let program = load_fixture(fx);
        let json = serde_json::to_string(&program).expect("serialize");
        let again = Program::from_json(&json).unwrap_or_else(|e| panic!("reparse {fx}: {e}"));
        assert_eq!(program, again, "json round-trip drifted for {fx}");
    }
}

#[test]
fn python_input_echo_executes_cleanly_in_python3() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let code = generate_case("input_echo", "python");
    let mut child2 = Command::new("python3")
        .args(["-c", &code])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn python3 -c");
    child2
        .stdin
        .take()
        .unwrap()
        .write_all(b"42\n")
        .expect("write stdin");
    let out = child2.wait_with_output().expect("wait");
    assert!(
        out.status.success(),
        "python3 failed:\nstderr: {}\ncode:\n{}",
        String::from_utf8_lossy(&out.stderr),
        code
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("n=42"), "unexpected stdout: {stdout}");
}

#[test]
fn empty_length_array_declares_generate_for_all_13_languages() {
    let json = r#"{
      "id": "empty_arr_cg", "name": "EmptyArr", "version": "0.3", "revision": 1,
      "main": {
        "rawId": "main", "name": "main", "tpe": "Void", "parameters": [],
        "statements": [
          {"@type":"Begin","id":"b0"},
          {"@type":"Declare","id":"d0","name":"v","tpe":"IntegerArray","initValue":null,"lengthValue":-1,"lengthValue1":"","lengthValue2":""},
          {"@type":"Return","id":"r0","maybeValue":null}
        ]
      },
      "functions": [],
      "config": {}
    }"#;
    let prog = Program::from_json(json).expect("valid");
    for lang_key in [
        "java",
        "javascript",
        "python",
        "scala",
        "csharp",
        "cpp",
        "c",
        "kotlin",
        "php",
        "swift",
        "ruby",
        "nodejs",
        "golang",
    ] {
        let lang = language(lang_key).unwrap();
        let res = generate(&prog, lang).unwrap_or_else(|e| panic!("{lang_key} failed: {e}"));
        assert!(!res.text().trim().is_empty(), "{lang_key} empty");
    }
}
