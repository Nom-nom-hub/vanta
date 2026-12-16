//! Runs a JavaScript fixture file with the Phase 6 engine.
//!
//! Usage: `cargo run --example run_js -- tests/fixtures/phase6_core.js`

use std::process::ExitCode;

use vanta::dom::Document;
use vanta::js::Runtime;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("usage: run_js <script.js>");
        return ExitCode::from(2);
    };
    let source = match std::fs::read_to_string(&path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("cannot read {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let mut doc = Document::new();
    let mut runtime = Runtime::new();
    let mut failed = false;
    if let Err(error) = runtime.run_script(&mut doc, &source, &path) {
        eprintln!("{}", error.stack_string());
        failed = true;
    }
    if !failed && let Err(error) = runtime.run_event_loop(&mut doc) {
        eprintln!("{}", error.stack_string());
        failed = true;
    }
    for entry in runtime.console_entries() {
        println!("{}", entry.text);
    }
    for error in runtime.uncaught_errors() {
        eprintln!("{}", error.stack_string());
        failed = true;
    }
    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
