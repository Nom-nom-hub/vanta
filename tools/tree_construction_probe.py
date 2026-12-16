#!/usr/bin/env python3
"""Development-only probe: run WPT html5lib-style tree-construction .dat files
against target/debug/examples/dump_tree.

Usage:
    cargo build --example dump_tree
    python3 tools/tree_construction_probe.py <fixture-directory>

The fixture directory must contain the WPT
`html/syntax/parsing/resources/tree-construction` `.dat` files. The fixtures
are not vendored in this repository. Fragment tests (`#document-fragment`) are
counted as skipped because fragment parsing is outside Phase 1 scope. This
probe is not part of the normal test suite and does not claim full
conformance; recorded results and known failures are in docs/KNOWN_GAPS.md.
"""
import os
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
BIN = ROOT / "target" / "debug" / "examples" / "dump_tree"


def parse_tests(text):
    tests = []
    current = None
    section = "ignore"
    for line in text.split("\n"):
        if line == "#data":
            if current is not None:
                tests.append(current)
            current = {"data": [], "document": [], "fragment": None, "flags": []}
            section = "data"
            continue
        if current is None:
            continue
        if line.startswith("#"):
            section = line[1:].strip()
            if section in ("script-on", "script-off"):
                current["flags"].append(section)
            continue
        if section == "data":
            current["data"].append(line)
        elif section == "document":
            current["document"].append(line)
        elif section == "document-fragment":
            current["fragment"] = line.strip()
            section = "ignore"
        elif section == "description":
            pass
    if current is not None:
        tests.append(current)
    for test in tests:
        test["data"] = "\n".join(test["data"])
        test["document"] = "\n".join(test["document"]).strip("\n")
    return tests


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
        print(f"missing probe binary: {BIN} (run `cargo build --example dump_tree`)", file=sys.stderr)
        return 2
    files = sorted(fixture_dir.glob("*.dat"))
    if not files:
        print(f"no .dat fixtures found in {fixture_dir}", file=sys.stderr)
        return 2

    total = skipped = passed = failed = 0
    failures = []
    for path in files:
        text = path.read_text(encoding="utf-8", errors="surrogateescape")
        for index, test in enumerate(parse_tests(text)):
            total += 1
            if test["fragment"] is not None:
                skipped += 1
                continue
            env = dict(os.environ)
            env["VANTA_SCRIPTING"] = "0" if "script-off" in test["flags"] else "1"
            result = subprocess.run(
                [str(BIN)],
                input=test["data"],
                capture_output=True,
                text=True,
                env=env,
            )
            actual = result.stdout.strip("\n")
            expected = test["document"]
            if actual == expected:
                passed += 1
            else:
                failed += 1
                failures.append(
                    (f"{path.name}#{index}", test["data"], expected, actual, test["flags"])
                )
    print(f"total={total} passed={passed} failed={failed} skipped_fragment={skipped}")
    print("failures:")
    for name, data, expected, actual, flags in failures:
        print(f"  {name} flags={flags} data={data[:120]!r}")
    if verbose:
        for name, data, expected, actual, flags in failures:
            print("\n===", name, flags, "===")
            print("DATA:", repr(data[:300]))
            print("EXPECTED:\n" + expected[:1200])
            print("ACTUAL:\n" + actual[:1200])
    return 0


if __name__ == "__main__":
    sys.exit(main())
