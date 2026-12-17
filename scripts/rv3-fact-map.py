#!/usr/bin/env python3
"""Run the installed plugin differential check on all fixtures and combos.

Use the same PATH, TMPDIR and toolchain as cargo test. No dependency on a
prior render cache. JSONL retains the body, site and both answers even
when the renderer declines a program after gathering its facts.
"""
import argparse
import collections
import concurrent.futures
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TESTS = ROOT / "rustviz-plugin/tests"


def check(source):
    with tempfile.TemporaryDirectory() as work:
        d = Path(work)
        (d / "src").mkdir()
        (d / "src/lib.rs").write_bytes(source.read_bytes())
        (d / "rust-toolchain.toml").write_bytes((ROOT / "rust-toolchain.toml").read_bytes())
        (d / "Cargo.toml").write_text(
            '[package]\nname="map-input"\nversion="0.1.0"\nedition="2024"\n'
        )
        log = d / "map.jsonl"
        env = dict(os.environ, RV3_TOOLTIP_V2="1", RV3_FACT_MAP=str(log))
        env.pop("RV3_TOOLTIP_LOG", None)
        result = subprocess.run(["cargo", "rv-plugin"], cwd=d, env=env,
                                stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        if result.returncode and b"rustviz: unsupported:" not in result.stderr:
            return [{"mismatches": [{"kind": "driver", "error": result.stderr.decode(errors="replace")}]}]
        if not log.is_file() or not log.stat().st_size:
            return [{"mismatches": [{"kind": "no comparison"}]}]
        records = [json.loads(line) for line in log.read_text().splitlines()]
        if result.returncode:
            records[0]["unsupported"] = result.stderr.decode(errors="replace")
        return records


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--combos", type=Path, required=True, help="combos/programs directory")
    ap.add_argument("-o", type=Path, required=True)
    ap.add_argument("-j", type=int, default=4)
    opts = ap.parse_args()
    inputs = sorted(opts.combos.glob("*.rs"))
    if not inputs:
        ap.error("empty combination suite")
    inputs.extend(sorted(TESTS.glob("*.rs")))
    inputs.extend(sorted(TESTS.glob("*/*.rs")))
    inputs.sort(key=lambda p: -p.stat().st_size)
    counts = collections.Counter()
    failures = collections.Counter()
    with opts.o.open("w") as output, concurrent.futures.ThreadPoolExecutor(opts.j) as pool:
        for path, rows in zip(inputs, pool.map(check, inputs)):
            name = str(path.relative_to(TESTS)) if path.is_relative_to(TESTS) else "combos/" + path.name
            for row in rows:
                counts.update(row.get("checked", {}))
                failures.update(x["kind"] for x in row.get("mismatches", []))
                print(json.dumps(dict(row, program=name)), file=output)
    print(json.dumps(dict(files=len(inputs), checked=counts, mismatches=failures)))
    return int(bool(failures))


if __name__ == "__main__":
    raise SystemExit(main())
