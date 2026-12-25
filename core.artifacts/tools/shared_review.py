"""Check each additional read-only restriction with rustc at that exact gap.

Retain every disputed sentence even if the compiler refuses the proposed access.
The original input is never linked. An inner binding can hide the name of a
capture, in which case an insertion there would ask about the wrong place.
"""
import gzip
import json
import os
import subprocess
import sys
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from shared_lines import coordinates


def jobs(root):
    sources = json.loads((root / "sources.json").read_bytes())
    disputed = defaultdict(list)
    for side, key, mid, result, kind, form, _, cause, text, why in map(
            json.loads, gzip.open(root / "strict-changes.jsonl.gz")):
        if result == "contradicted":
            assert side == "added"
            disputed[key.replace("/", "__"), mid].append([kind, form, cause, text, why])
    for key, diffs in map(json.loads, gzip.open(root / "mark-pairs.jsonl.gz")):
        doc = json.load(gzip.open(root / "pages" / (key + ".json.gz")))["checks"]
        code = Path(sources[key]).read_bytes().splitlines(keepends=True)
        before, after = (coordinates(diffs, side) for side in (0, 2))
        for point in sorted(before.keys() & after.keys()):
            for mid, mark, _, _, c in after[point]:
                if any(c == r[-1] for r in before[point]):
                    continue
                w, = [z for z in doc["witnesses"] if z["body"] == mark["body"]]
                row = c["row"]
                assert w["insertions"][str(row)] == c["at"]
                at = w["locations"][c["at"]]
                lending = c["data"]["State"]["Here"]["Lent"]
                what = lending["loan"]["what"]
                target = what["text"]
                if what.get("var") and target.startswith(what["var"]):
                    name = what["var"]
                    target = name + target[len(name):].lstrip("₀₁₂₃₄₅₆₇₈₉")
                hidden = any(holder.get("var") == what.get("var") for holder in lending["by"])
                data = dict(program=key, mark=mid, at=at, body=mark["body"], row=row, place=target,
                            hidden=hidden, objections=disputed.pop((key, mid), []))
                yield data, b"".join(code[:row-1]), b"".join(code[row-1:])
    assert not disputed, disputed


def compile_pair(job):
    index, (record, head, tail) = job
    if record["hidden"]:
        return record
    tc = Path(os.environ["TC"])
    for mode in ("shared", "mutable"):
        folder = output / str(index) / mode
        folder.mkdir(parents=True, exist_ok=True)
        source = folder / "input.rs"
        borrow = "&mut " if mode == "mutable" else "&"
        line = ("let _ = " + borrow + record["place"] + ";\n").encode()
        source.write_bytes(head + line + tail)
        result = subprocess.run([str(tc / "bin/rustc"), "--sysroot", str(tc), "--edition=2024",
                                 "--crate-type=lib", "--crate-name=user_code", "--out-dir", str(folder),
                                 "--emit=metadata", "--error-format=json", str(source)],
                                cwd=folder, capture_output=True, timeout=60)
        (folder / "diagnostics.jsonl").write_bytes(result.stderr)
        errors = []
        for line_json in result.stderr.splitlines():
            item = json.loads(line_json)
            if item["level"] != "error" or not item.get("code"):
                continue
            errors.append([item["code"]["code"], item["message"], [
                [span["byte_start"], span["byte_end"]]
                for span in item["spans"] if span["is_primary"] and Path(span["file_name"]) == source]])
        direct = [code for code, _, spans in errors
                  if any(len(head) <= a < b <= len(head + line) for a, b in spans)]
        # The attempted write can change how the enclosing closure
        # captures the variable. Keep the single-error count separately.
        agrees = ((result.returncode == 0 and not errors) if mode == "shared" else
                  (result.returncode != 0 and direct and all(e[0] in ("E0596", "E0502") for e in errors)))
        record[mode] = dict(insert=line.decode().strip(), agrees=bool(agrees), errors=errors,
                            primary=direct, span=[len(head), len(head + line)])
    return record


if __name__ == "__main__":
    root = Path(sys.argv[1]).resolve()
    output = root / "insertions"
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        results = list(pool.map(compile_pair, enumerate(jobs(root))))
    counts = Counter()
    bad = []
    for item in results:
        counts["intervals"] += 1
        if item["hidden"]:
            counts["shadowed"] += 1
        for objection in item["objections"]:
            counts["objection " + objection[2]] += 1
        for mode in ("shared", "mutable"):
            if mode not in item:
                continue
            entry = item[mode]
            verdict = "accepted" if not entry["errors"] else "+".join(entry["primary"])
            counts[mode + " " + verdict] += 1
            if len(entry["errors"]) > 1:
                counts["multiple diagnostics"] += 1
                assert not item["objections"]
            if not entry["agrees"]:
                bad.append([item["program"], item["row"], mode, entry])
    (root / "shared-review.json").write_text(json.dumps(dict(counts=counts, failures=bad, records=results),
                                             indent=1, ensure_ascii=False) + "\n")
    print(counts, len(bad), "failures")
    for issue in bad[:6]:
        print(issue)
    assert not bad
