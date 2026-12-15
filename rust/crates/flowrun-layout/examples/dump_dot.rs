//! Print the flowchart DOT for a `.flowrun` file: `cargo run -p flowrun-layout --example dump_dot -- <file>`
//!
//! With no argument the bundled Fibonacci fixture is used.

use flowrun_core::Program;
use flowrun_layout::dot::generate;
use flowrun_layout::FlowRunTheme;

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "fixtures/fibonacci_10.flowrun".to_string());
    let json = std::fs::read_to_string(&path).expect("read .flowrun file");
    let program = Program::from_json(&json).expect("valid .flowrun project");
    println!("{}", generate(&program.main, &FlowRunTheme::default()));
}
