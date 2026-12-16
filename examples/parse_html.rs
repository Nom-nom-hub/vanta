use std::env;
use std::fs;
use std::io::{self, Read};
use std::process::ExitCode;

use vanta::html::{parse_document, serialize_document};

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let input = match args.next() {
        Some(path) => match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("cannot read {path}: {error}");
                return ExitCode::from(2);
            }
        },
        None => {
            let mut text = String::new();
            if let Err(error) = io::stdin().read_to_string(&mut text) {
                eprintln!("cannot read stdin: {error}");
                return ExitCode::from(2);
            }
            text
        }
    };

    let result = parse_document(&input);
    print!("{}", serialize_document(&result.document));
    for error in &result.errors {
        eprintln!(
            "{} at bytes {}..{}",
            error.code,
            error.span.start(),
            error.span.end()
        );
    }
    if result.dropped_errors > 0 {
        eprintln!(
            "{} additional diagnostics were dropped",
            result.dropped_errors
        );
    }
    if result.has_fatal_error() {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
