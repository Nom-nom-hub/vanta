//! VANTA browser binary entry point.

use std::process::ExitCode;

fn main() -> ExitCode {
    vanta_app::run_cli()
}
