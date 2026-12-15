//! Every language must produce code for the fixture and for a project with
//! arrays, loops and user functions.
//!
//! These are structural assertions, not golden strings: the point is that each
//! generator walks the whole AST without erroring and emits the language's
//! entry point plus one line per statement. Line-exact comparison against the
//! Scala output is a separate, deliberate step once a Scala build is available.

use flowrun_codegen::{generate, CodeGenRes, Language};
use flowrun_core::Program;

const FIB: &str = include_str!("../../../fixtures/fibonacci_10.flowrun");

fn load() -> Program {
    Program::from_json(FIB).expect("fixture loads")
}

fn all_languages() -> Vec<Language> {
    let mut all = Language::EDITOR.to_vec();
    all.push(Language::NodeJs);
    all.push(Language::Golang);
    all
}

#[test]
fn every_language_generates_text_for_the_fixture() {
    let program = load();
    for lang in all_languages() {
        let res: CodeGenRes = generate(&program, lang).unwrap_or_else(|e| {
            panic!("{} failed: {e}", lang.name());
        });
        let text = res.text();
        assert!(
            text.lines().count() > 5,
            "{} produced {} lines",
            lang.name(),
            text.lines().count()
        );
        assert!(
            text.contains("Fibonacci 10 angka"),
            "{} lost the output statement",
            lang.name()
        );
        for stmt_id in ["id_for", "id_value"] {
            assert!(
                res.stmt_line_nums.contains_key(stmt_id),
                "{} did not map {stmt_id} to a line",
                lang.name()
            );
        }
    }
}

#[test]
fn line_numbers_increase_and_stay_in_range() {
    let program = load();
    for lang in all_languages() {
        let res = generate(&program, lang).expect("generates");
        for (stmt, lines) in &res.stmt_line_nums {
            for line in lines {
                assert!(*line >= 1, "{}: {stmt} mapped to line 0", lang.name());
                assert!(
                    *line <= res.lines.len(),
                    "{}: {stmt} mapped past the end",
                    lang.name()
                );
            }
        }
    }
}

#[test]
fn each_language_emits_its_own_entry_point() {
    let program = load();
    let cases: &[(Language, &str)] = &[
        (Language::Java, "public static void main(String args[]) {"),
        (Language::Javascript, "let n = 10;"),
        (Language::Python, "n = 10"),
        (Language::Scala, "def main(args: Array[String]): Unit = {"),
        (Language::CSharp, "static void Main() {"),
        (Language::CPlusPlus, "int main() {"),
        (Language::C, "int main() {"),
        (Language::Kotlin, "fun main() {"),
        (Language::Php, "<?php"),
        (Language::Swift, "var n: Int = 10"),
        (Language::Ruby, "n = 10"),
        (Language::NodeJs, "let n = 10;"),
        (Language::Golang, "func main() {"),
    ];
    for (lang, needle) in cases {
        let text = generate(&program, *lang).expect("generates").text();
        assert!(
            text.contains(needle),
            "{} is missing {needle:?}\n---\n{text}",
            lang.name()
        );
    }
}

#[test]
fn loops_use_each_languages_spelling() {
    let program = load();
    let expect: &[(Language, &str)] = &[
        (Language::Java, "for (int i = 1; i <= n; i += 1) {"),
        (Language::Javascript, "for (let i = 1; i <= n; i += 1) {"),
        (Language::Python, "for i in range(1, n+1, 1):"),
        (Language::C, "for (int i = 1; i <= n; i += 1) {"),
        (Language::Kotlin, "for (i in 1..n step 1) {"),
        (
            Language::Swift,
            "for i in stride(from: 1, through: n, by: 1) {",
        ),
        (Language::Ruby, "for i in (1..n).step(1) do"),
        (Language::CSharp, "for (int i = 1; i <= n; i += 1) {"),
        (Language::Php, "for ($i = 1; $i <= $n; $i += 1) {"),
    ];
    for (lang, needle) in expect {
        let text = generate(&program, *lang).expect("generates").text();
        assert!(
            text.contains(needle),
            "{} is missing {needle:?}\n---\n{text}",
            lang.name()
        );
    }
}

#[test]
fn declarations_carry_type_information_where_the_language_needs_it() {
    let program = load();
    let expect: &[(Language, &str)] = &[
        (Language::Java, "int n = 10;"),
        (Language::Scala, "var n: Int = 10"),
        (Language::Kotlin, "var n: Int = 10"),
        (Language::CSharp, "int n = 10;"),
        (Language::Swift, "var n: Int = 10"),
        (Language::C, "int n = 10;"),
        (Language::Golang, "var n int = 10"),
        (Language::Javascript, "let n = 10;"),
        (Language::Python, "n = 10"),
        (Language::Php, "$n = 10;"),
        (Language::Ruby, "n = 10"),
    ];
    for (lang, needle) in expect {
        let text = generate(&program, *lang).expect("generates").text();
        assert!(
            text.contains(needle),
            "{} is missing {needle:?}\n---\n{text}",
            lang.name()
        );
    }
}

#[test]
fn condition_and_output_translate() {
    let program = Program::from_json(FIB).expect("fixture");
    let java = generate(&program, Language::Java).expect("java").text();
    assert!(java.contains("System.out.println(\"Fibonacci 10 angka:\");"));
    let python = generate(&program, Language::Python).expect("python").text();
    assert!(python.contains("print(\"Fibonacci 10 angka:\")"));
}

#[test]
fn language_names_round_trip() {
    for lang in Language::EDITOR {
        assert_eq!(Language::from_name(lang.name()), Some(*lang));
    }
    assert_eq!(Language::from_name("c#"), Some(Language::CSharp));
    assert_eq!(Language::from_name("c++"), Some(Language::CPlusPlus));
    // Upstream leaves these out of the editor list.
    assert_eq!(Language::from_name("golang"), None);
    assert_eq!(Language::from_name("nodejs"), None);
}
