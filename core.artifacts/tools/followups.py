"""Check the restored follow-up drawings and the compiler's own diagnosis for each refusal.

After pages.py --checks --suite SOURCES DIRECTORY, run with DIRECTORY,
SOURCES, the supplier's followup-crashes.txt and the desired JSON file.
TC is the repository's pinned Rust toolchain. No example is executed.
"""

from collections import Counter
from hashlib import sha256
from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile


def messages(stderr):
    return [
        s
        for s in stderr.splitlines()
        if s.startswith(("error:", "error[")) and not s.startswith("error: aborting")
    ]


def compiler(source):
    with tempfile.TemporaryDirectory() as root:
        result = subprocess.run(
            [
                Path(os.environ["TC"]) / "bin/rustc",
                "--edition=2024",
                "--crate-name=user_code",
                "--crate-type=lib",
                "--emit=metadata",
                "--out-dir",
                root,
                source,
            ],
            cwd=root,
            capture_output=True,
            text=True,
            timeout=90,
            check=False,
        )
    return result.returncode, messages(result.stderr)


def compare(draw, suite, cases, output):
    sources = json.loads((draw / "sources.json").read_text())
    status = {
        name: (s, n)
        for name, s, n in map(
            json.loads, (draw / "files.jsonl").read_text().splitlines()
        )
    }
    highlighted = {Path(k).stem for k in cases.read_text().splitlines() if k.strip()}
    assert set(sources) == set(status)
    assert set(sources.values()) == {str(p.resolve()) for p in suite.rglob("*.rs")}
    assert highlighted <= sources.keys()
    counts = Counter()
    drawn = set()
    refusals = {}
    inputs = {}
    for name, (state, totals) in sorted(status.items()):
        src = Path(sources[name])
        inputs[name] = sha256(src.read_bytes()).hexdigest()
        if state == "ok":
            assert (draw / "pages" / (name + ".json.gz")).stat().st_size
            counts.update(totals)
            drawn.add(name)
        else:
            assert state == "compiler", (name, state)
            code, why = compiler(src)
            reported = messages((draw / "errors" / (name + ".txt")).read_text())
            assert code == 1 and why and why == reported, (name, code, why, reported)
            refusals[name] = why
    assert highlighted <= drawn, highlighted - drawn
    summary = dict(
        generated=len(sources),
        drawn=len(drawn),
        refusals=refusals,
        listed=len(highlighted),
        listed_drawn=len(highlighted & drawn),
        totals=counts,
    )
    print({k: v for k, v in summary.items() if k != "totals"})
    summary.update(listed_programs=sorted(highlighted), source_sha256=inputs)
    output.write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")


if __name__ == "__main__":
    compare(*map(Path, sys.argv[1:]))
