#!/usr/bin/env python3
"""Development-only probe: run css-parsing-tests JSON fixtures against
target/debug/examples/dump_css.

Usage:
    cargo build --example dump_css
    python3 tools/css_parsing_probe.py <fixture-directory> [--verbose]

The fixture directory must contain the css-parsing-tests JSON files. The
fixtures are not vendored in this repository. Supported files cover CSS Syntax
Level 3 component values, rules, declarations, at-rules, and An+B. Files for
byte-encoding stylesheets and CSS Color 4/5 color functions are reported as
skipped because they are outside this phase's supported syntax scope. This
probe is not part of the normal test suite and does not claim full conformance;
recorded results and known failures are in docs/KNOWN_GAPS.md.
"""
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
BIN = ROOT / "target" / "debug" / "examples" / "dump_css"

FILES = [
    ("component_value_list.json", "component-value-list"),
    ("one_component_value.json", "one-component-value"),
    ("declaration_list.json", "declaration-list"),
    ("blocks_contents.json", "blocks-contents"),
    ("one_declaration.json", "one-declaration"),
    ("one_rule.json", "one-rule"),
    ("rule_list.json", "rule-list"),
    ("stylesheet.json", "stylesheet"),
    ("An+B.json", "an-plus-b"),
]

SKIPPED = [
    ("stylesheet_bytes.json", "byte-encoding stylesheets are outside this phase"),
    ("color_function_4.json", "CSS Color 4/5 functions are not implemented in this phase"),
    ("color_functions_5.json", "CSS Color 4/5 functions are not implemented in this phase"),
    ("color_hexadecimal_3.json", "property color-value parsing is not part of the syntax fixtures"),
    ("color_hexadecimal_4.json", "CSS Color 4 syntax is not implemented in this phase"),
    ("color_hsl_3.json", "property color-value parsing is not part of the syntax fixtures"),
    ("color_hsl_4.json", "CSS Color 4 syntax is not implemented in this phase"),
    ("color_hwb_4.json", "CSS Color 4 syntax is not implemented in this phase"),
    ("color_keywords_3.json", "property color-value parsing is not part of the syntax fixtures"),
    ("color_keywords_4.json", "CSS Color 4 syntax is not implemented in this phase"),
    ("color_lab_4.json", "CSS Color 4 syntax is not implemented in this phase"),
    ("color_lch_4.json", "CSS Color 4 syntax is not implemented in this phase"),
    ("color_oklab_4.json", "CSS Color 4 syntax is not implemented in this phase"),
    ("color_oklch_4.json", "CSS Color 4 syntax is not implemented in this phase"),
]


def main():
    if len(sys.argv) not in (2, 3) or (len(sys.argv) == 3 and sys.argv[2] != "--verbose"):
        print(__doc__.strip())
        return 2
    verbose = len(sys.argv) == 3
    fixture_dir = pathlib.Path(sys.argv[1])
    if not fixture_dir.is_dir():
        print(f"fixture directory does not exist: {fixture_dir}", file=sys.stderr)
        return 2
    if not BIN.is_file():
        print(f"missing probe binary: {BIN} (run `cargo build --example dump_css`)", file=sys.stderr)
        return 2

    total = passed = failed = 0
    failures = []
    print("file                       total  passed  failed")
    for filename, mode in FILES:
        path = fixture_dir / filename
        if not path.is_file():
            print(f"missing fixture file: {path}", file=sys.stderr)
            return 2
        data = json.loads(path.read_text(encoding="utf-8"))
        if len(data) % 2 != 0:
            print(f"invalid fixture shape: {path}", file=sys.stderr)
            return 2
        file_total = file_passed = file_failed = 0
        for index in range(0, len(data), 2):
            case_input = data[index]
            expected = data[index + 1]
            encoded = case_input.encode("utf-8", errors="surrogatepass")
            if filename == "stylesheet_bytes.json":
                continue
            result = subprocess.run(
                [str(BIN), mode],
                input=encoded,
                capture_output=True,
            )
            if result.returncode != 0:
                actual = {"probe_error": result.stderr.decode("utf-8", errors="replace")}
            else:
                try:
                    actual = json.loads(result.stdout.decode("utf-8"))
                except json.JSONDecodeError as exc:
                    actual = {"probe_error": f"invalid JSON: {exc}"}
            file_total += 1
            if actual == expected:
                file_passed += 1
            else:
                file_failed += 1
                failures.append((filename, index // 2, case_input, expected, actual))
        total += file_total
        passed += file_passed
        failed += file_failed
        print(f"{filename:<26} {file_total:>5} {file_passed:>7} {file_failed:>7}")

    print(f"total={total} passed={passed} failed={failed}")
    print("skipped:")
    for filename, reason in SKIPPED:
        print(f"  {filename}: {reason}")

    if failures:
        print("failures:")
        limit = len(failures) if verbose else 40
        for filename, index, case_input, expected, actual in failures[:limit]:
            print(
                f"  {filename}#{index} input={case_input!r} "
                f"expected={json.dumps(expected, ensure_ascii=False)} "
                f"actual={json.dumps(actual, ensure_ascii=False)}"
            )
        if len(failures) > limit:
            print(f"  ... {len(failures) - limit} more (use --verbose)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
