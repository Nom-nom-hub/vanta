//! Differential sanity check against Node for test expectations only.
//! Node is never a dependency; the test skips when `node` is unavailable.

use std::process::Command;

use vanta::dom::Document;
use vanta::js::Runtime;

#[test]
fn differential_results_match_node() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("phase6_differential.js");
    let source = std::fs::read_to_string(&path).expect("fixture exists");
    let output = match Command::new("node").arg(&path).output() {
        Ok(output) => output,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("skipping Node differential check: node is not installed");
            return;
        }
        Err(error) => panic!("failed to run node: {error}"),
    };
    assert!(
        output.status.success(),
        "node failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let node_stdout = String::from_utf8_lossy(&output.stdout)
        .trim_end()
        .to_string();

    let mut doc = Document::new();
    let mut rt = Runtime::new();
    rt.run_script(&mut doc, &source, "phase6_differential.js")
        .expect("differential fixture runs");
    assert!(
        rt.uncaught_errors().is_empty(),
        "unexpected uncaught errors: {:?}",
        rt.uncaught_errors()
    );
    let engine_stdout = rt.console_output().trim_end().to_string();
    assert!(!node_stdout.is_empty(), "node produced no output");
    assert_eq!(engine_stdout, node_stdout, "engine output must match Node");
}
