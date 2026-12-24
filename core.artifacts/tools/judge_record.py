"""Retain individual new adjudications alongside the frozen review."""

import sys, gzip, json
from pathlib import Path
from collections import Counter


def save(folder, out, n):
    name = "review" + str(n)
    results = json.loads((folder / (name + ".json")).read_bytes())
    prior = "review" + str(n - 1)
    base = json.loads((folder / (prior + ".json")).read_bytes())
    answers = []
    counts = Counter()
    for i, (a, b) in enumerate(
        zip(
            (folder / (prior + ".jsonl")).open(),
            (folder / (name + ".jsonl")).open(),
            strict=True,
        )
    ):
        if a == b:
            continue
        x, y = json.loads(a), json.loads(b)
        if x == y:
            continue
        assert x[0] == "review" and y[0] == "measurement"
        assert x[2:-1] == y[2:-1]
        answers.append([i, x, y[1], y[-1]])
        if n == 7:
            counts[y[-1]["written"]] += 1
    assert len(answers) == base["cases"]["review"][0] - results["cases"]["review"][0]
    assert all(results["planted"][k] == v for k, v in base["planted"].items())
    new = sum(v[0] for k, v in results["planted"].items() if k not in base["planted"])
    out.mkdir(exist_ok=True, parents=True)
    results["additional"] = dict(changed=len(answers), negative_tests=new, names=counts)
    (out / (name + ".json")).write_text(
        json.dumps(results, ensure_ascii=False, indent=2, sort_keys=True) + "\n"
    )
    (out / (name + ".json.gz")).write_bytes(
        gzip.compress(
            json.dumps(answers, ensure_ascii=False, separators=(",", ":")).encode(),
            compresslevel=3,
            mtime=0,
        )
    )
    print(folder.name, name, results["cases"]["review"], len(answers), new, counts)


if __name__ == "__main__":
    save(Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3]))
