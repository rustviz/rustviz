"""Compile one extra borrow before and after each named movement into a replacement.
Never link or run the snippets. Check both primary and moved-here locations.
"""
import gzip
import json
import os
import subprocess
import sys
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


def jobs(directory):
    records = json.loads((directory / "replacements.json").read_text())
    sources = json.loads((directory / "sources.json").read_text())
    for key, hits in records["records"].items():
        source = Path(sources[key]).read_bytes()
        marks = json.load(gzip.open(directory / "pages" / (key + ".json.gz")))["checks"]["marks"]
        ids = dict(marks["elements"])
        for h in hits:
            lo, hi = h["piece"]
            assert source[lo:hi].decode() == h["assignment"]
            if h["assignment"] == h["left"]:
                # The compiler lowers a destructuring assignment to
                # individual writes with just the left subplace as span.
                a = source.rfind(b"\n", 0, lo) + 1
                b = source.index(b"\n", hi)
                assert source[a:b].strip().startswith(b"(") and source[a:b].count(b";") == 1
                lo, hi = a, source.index(b";", hi)
            for mid in h["arrows"]:
                mark = marks["list"][ids[mid]]
                for _, group in mark["reason"]["parts"]:
                    for c in group["causes"]:
                        give = c["data"]["Event"]["what"]["Transfer"].get("Give")
                        if not give:
                            continue
                        origin = give["from"]["value"]
                        name = origin.get("var")
                        if name is None:
                            yield key, mid, None, "unnamed", None, None, None
                            continue
                        assert name.isidentifier(), name
                        statement = b"let _ = &" + name.encode() + b";"
                        for side in ("before", "after"):
                            change = (statement + source[lo:hi] + b";" if side == "before"
                                      else source[lo:hi] + b";" + statement)
                            boundary = lo + 1 + (0 if side == "before" else hi - lo + 1)
                            augmented = source[:lo] + b"{" + change + b"}" + source[hi:]
                            yield key, mid, name, side, augmented, boundary, [lo + 1, hi + 1]


def probe(task):
    index, (key, mid, name, side, source, boundary, old) = task
    if side == "unnamed":
        return [key, mid, name, side, "temporary"]
    tc = Path(os.environ["TC"])
    path = dest / str(index)
    path.mkdir(parents=True, exist_ok=True)
    code = path / "input.rs"
    code.write_bytes(source)
    cmd = [str(tc / "bin/rustc"), "--sysroot", str(tc), "--crate-type=lib", "--edition=2024",
           "--crate-name=user_code", "--emit=metadata", "--error-format=json", "--out-dir", str(path), str(code)]
    result = subprocess.run(cmd, capture_output=True, timeout=60, cwd=path)
    (path / "diagnostics.jsonl").write_bytes(result.stderr)
    errors = []
    for raw in result.stderr.splitlines():
        item = json.loads(raw)
        if item.get("level") == "error" and item.get("code"):
            errors.append([item["code"]["code"],
                           [[s["byte_start"], s["byte_end"], s["is_primary"], s["label"]]
                            for s in item["spans"] if Path(s["file_name"]) == code]])
    if side == "before":
        ok = result.returncode == 0 and not errors
    else:
        ok = (result.returncode != 0 and len(errors) == 1 and errors[0][0] == "E0382"
              and any(primary and start >= boundary and end <= boundary + len(b"let _ = &;") + len(name.encode())
                      for start, end, primary, _ in errors[0][1])
              and any(not primary and old[0] <= start < end <= old[1] and "moved here" in (label or "")
                      for start, end, primary, label in errors[0][1]))
    return [key, mid, name, side, "agreed" if ok else "unconfirmed", errors]


if __name__ == "__main__":
    folder = Path(sys.argv[1])
    dest = folder / "probe-inputs"
    with ThreadPoolExecutor(max_workers=int(os.environ["STEVEDORE_THREADS"])) as pool:
        tests = list(pool.map(probe, enumerate(jobs(folder))))
    counts = Counter(f"{side} {answer}" for _, _, _, side, answer, *_ in tests)
    (folder / "replacement-probes.json").write_text(json.dumps(dict(counts=counts, tests=tests), indent=1) + "\n")
    print(folder.name, counts, flush=True)
    assert not any("unconfirmed" in k for k in counts)
