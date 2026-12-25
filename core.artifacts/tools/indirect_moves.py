"""Check whether each expression whose assignment has its own column permits a move.

Replace the assignment by a block that binds the left side by value.
Require a primary E0507 at that operand. Emit metadata only.
"""
import json
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


def probes(source):
    records = json.loads((source / "replacements.json").read_text())["records"]
    sources = json.loads((source / "sources.json").read_text())
    for key, hits in records.items():
        for h in hits:
            if h["shared"]:
                continue
            text = Path(sources[key]).read_bytes()
            lo, hi = h["piece"]
            assert text[lo:hi].decode() == h["assignment"]
            left = h["left"].encode()
            assert left in text[lo:hi]
            lead = text[:lo] + b"{ let _moved_out = "
            trial = lead + left + b"; }" + text[hi:]
            yield source.name, key, h["dot"], h["left"], h["name"], trial, len(lead), len(lead) + len(left)


def check(job):
    i, (suite, key, mid, left, target, source, lo, hi) = job
    folder = dest / "move-inputs" / str(i)
    folder.mkdir(parents=True, exist_ok=True)
    path = folder / "input.rs"
    path.write_bytes(source)
    tc = Path(os.environ["TC"])
    result = subprocess.run([str(tc / "bin/rustc"), "--sysroot", str(tc), "--crate-name=user_code",
                             "--edition=2024", "--crate-type=lib", "--emit=metadata", "--error-format=json",
                             "--out-dir", str(folder), str(path)], cwd=folder, capture_output=True, timeout=60)
    (folder / "diagnostics.jsonl").write_bytes(result.stderr)
    errors = []
    for raw in result.stderr.splitlines():
        item = json.loads(raw)
        if item["level"] != "error" or not item.get("code"):
            continue
        errors.append([item["code"]["code"], item["message"], [
            [s["byte_start"], s["byte_end"], s["label"]]
            for s in item["spans"] if s["is_primary"] and Path(s["file_name"]) == path]])
    agreed = (result.returncode != 0 and len(errors) == 1 and errors[0][0] == "E0507" and
              any(lo <= start < end <= hi for start, end, _ in errors[0][2]))
    return dict(suite=suite, program=key, mark=mid, left=left, name=target, span=[lo, hi], agreed=agreed, errors=errors)


if __name__ == "__main__":
    *inputs, dest = map(Path, sys.argv[1:])
    trials = (t for folder in inputs for t in probes(folder))
    with ThreadPoolExecutor(max_workers=int(os.environ["STEVEDORE_THREADS"])) as pool:
        records = list(pool.map(check, enumerate(trials)))
    (dest / "indirect-moves.json").write_text(json.dumps(records, indent=1, ensure_ascii=False) + "\n")
    print("E0507 at the written operand", sum(r["agreed"] for r in records), "of", len(records))
    for r in records:
        if not r["agreed"]:
            print(r)
    assert records and all(r["agreed"] for r in records)
