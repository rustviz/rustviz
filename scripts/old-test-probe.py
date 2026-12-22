#!/usr/bin/env python3
"""Ask rustc about many small changes of our programs at once.

    scripts/old-test-probe.py TABLE.tsv [WORK_DIR]

One table per part, not one compile at a time. A row is

    PROGRAM <tab> CHANGE <tab> EXPECTED

with PROGRAM as a path under rustviz-plugin/tests without .rs, and CHANGE
either `7: let _ = &s;` (insert after line 7) or `7= return;` (replace line
7). EXPECTED is `ok` or an error code: E0381 (no value yet), E0382 (moved),
E0499, E0502, E0505, E0506 (borrowed), E0501 (a closure has it). `#` starts a
comment. Only checks (`--emit=metadata`), runs nothing. A row that comes out
otherwise starts with X; then the expectation or the program's reading is
wrong, not yet the figure.
"""
import os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

PROGRAMS = Path(__file__).resolve().parent.parent / "rustviz-plugin/tests"
CHANNEL = re.search(r'channel *= *"(.*?)"', (PROGRAMS.parent / "rust-toolchain.toml").read_text())[1]


def probe(work, i, row):
    try:
        prog, change, expected = row
        n, how, new = re.fullmatch(r"(\d+)([:=]) ?(.*)", change).groups()
    except (ValueError, AttributeError):
        return False, "\t".join(row) + "\tbad row"
    lines = (PROGRAMS / f"{prog}.rs").read_text().split("\n")
    if how == ":":
        lines.insert(int(n), new)
    else:
        lines[int(n) - 1] = new
    file = work / f"p{i}.rs"
    file.write_text("\n".join(lines))
    kind = [] if any(re.match(r"(pub )?(async )?fn main\b", l) for l in lines) else ["--crate-type=lib"]
    r = subprocess.run(["rustc", f"+{CHANNEL}", "--edition=2024", "--emit=metadata", "-Awarnings", "--out-dir", work, file, *kind],
                       capture_output=True, text=True)
    codes = sorted(set(re.findall(r"error\[(E\d+)\]", r.stderr)))
    got = "ok" if r.returncode == 0 else ",".join(codes) or "error: " + r.stderr[:300]
    return got == expected or expected in codes, "\t".join((*row, got))


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    rows = [l.split("\t") for l in Path(sys.argv[1]).read_text().split("\n") if l.strip() and l[0] != "#"]
    with tempfile.TemporaryDirectory(dir=sys.argv[2] if len(sys.argv) > 2 else None) as tmp:
        with ThreadPoolExecutor(int(os.environ.get("RV_TEST_WORKERS", 4))) as pool:
            out = list(pool.map(lambda a: probe(Path(tmp), *a), enumerate(rows)))
    for good, line in out:
        print(("  " if good else "X ") + line)
    wrong = sum(not good for good, _ in out)
    print(f"{len(out)} probes, {wrong} otherwise than expected")
    sys.exit(bool(wrong))


if __name__ == "__main__":
    main()
