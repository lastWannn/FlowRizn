//! Print every language's generated code for the Fibonacci fixture:
//! `cargo run -p flowrun-codegen --example dump_all`

use flowrun_codegen::{generate, Language};
use flowrun_core::Program;

const FIB: &str = include_str!("../../../fixtures/fibonacci_10.flowrun");

fn main() {
    let program = Program::from_json(FIB).expect("fixture loads");
    let mut all: Vec<Language> = Language::EDITOR.to_vec();
    all.push(Language::NodeJs);
    all.push(Language::Golang);
    for lang in all {
        println!("########## {}", lang.name());
        match generate(&program, lang) {
            Ok(res) => println!("{}", res.text()),
            Err(e) => println!("ERROR: {e}"),
        }
        println!();
    }
}
