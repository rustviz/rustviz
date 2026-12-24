"""For each gap with a different named keeper, ask rustc before and after
the last use. Keep the *whole* diagnostic, including the reason for a
borrow being required. An immutable binding can block both writes too.
"""

from pathlib import Path
import json, gzip, os, sys, subprocess
from concurrent.futures import ProcessPoolExecutor

work = Path(sys.argv[1])
paths = json.load(open(work / 'sources.json'))


def query(job):
    file, mark, line, var, claimed, mode = job
    src = Path(paths[file]).read_text().splitlines(True)
    result = dict(file=file, mark=mark, slot=var, until=line, by=claimed,
                  source_line=src[line-1].rstrip())
    fresh = f"let _check = &mut {var};"
    if mode == "Shared" and var in ("b", "other"):
        fresh = f"std::mem::drop({var});"
    result["operation"] = fresh
    for label, pos in [("control", None), ("prior", line-1), ("following", line)]:
        # The end of the function is not followed by any gap inside.
        if label == "following" and result["source_line"].strip() == "}":
            continue
        trial = src.copy()
        if pos is not None:
            trial.insert(pos, f"    {fresh}\n")
        cmd = ["rustc", "-", "--crate-type=lib", "--edition=2024", "--error-format=json",
               "--emit=metadata", "-Awarnings", "-o", str(work / f"nll_{os.getpid()}.rmeta")]
        p = subprocess.run(cmd, input="".join(trial), text=True, capture_output=True, timeout=60)
        errors = [d for d in map(json.loads, p.stderr.splitlines()) if d["level"] == "error" and d["code"]]
        assert p.returncode == (1 if errors else 0), p.stderr
        assert label != "control" or not errors
        result[label] = errors
    return result


if __name__ == '__main__':
    changed = json.load(gzip.open(work / "claim-changes.json.gz"))
    jobs = [
        (k, added[0], c["line"], c["what"]["text"], [n["text"] for n in c["by"]], c["how"])
        for k, marks in changed.items()
        for event, _, added, claim in marks
        if event == 'claim in' and 'Borrowed' in claim
        for c in [claim["Borrowed"]]
    ]
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        results = list(pool.map(query, jobs))
    (work / 'check-ties.json.gz').write_bytes(
        gzip.compress(json.dumps(results, separators=(",", ":")).encode(), mtime=0))
    for x in results:
        print(x["file"], x["slot"], x["by"], x["until"],
              [[e["code"]["code"] for e in x.get(k, [])] for k in ("prior","following")])
