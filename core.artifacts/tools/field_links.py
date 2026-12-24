"""Which code highlights have no registered timeline in the figure?"""

import gzip, sys, json
from pathlib import Path
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import os

main, added, index, out = map(Path, sys.argv[1:])


def check(pair):
    tag, source, folder, entries = pair
    page = json.load(gzip.open(folder / "pages" / (tag + ".json.gz")))
    lines = Path(source).read_bytes().decode("utf-8-sig").split("\n")
    roles = {}
    if isinstance(entries, list):
        for line, start, end, role in entries:
            roles.setdefault((line, start, end), set()).add(role)
    by_span = {key: " and ".join(sorted(values)) for key, values in roles.items()}
    for_mark = []
    for m in page["checks"]["marks"]["list"]:
        k = m["kind"]
        if m["on"] is not None or not isinstance(k, dict) or "CodeWord" not in k:
            continue
        row = m["rows"][0]
        a, z = (k["CodeWord"][key] for key in ("from", "to"))
        line = lines[row - 1]
        what = by_span.get(
            (row, a, z), "not parsed" if isinstance(entries, str) else "unmatched"
        )
        for_mark.append(
            (tag, row, a, z, what, line.encode()[a:z].decode(), line.strip())
        )
    return for_mark


if __name__ == "__main__":
    parsed = dict(map(json.loads, index.open()))
    jobs = [
        (tag, path, run, parsed[tag])
        for run in (main, added)
        for tag, path in json.loads((run / "sources.json").read_text()).items()
    ]
    assert len(jobs) == len(parsed)
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rows = [r for a in pool.map(check, jobs, chunksize=10) for r in a]
    counts = Counter(f[4] for f in rows)
    result = dict(
        by_role=counts,
        words=len(rows),
        programs=len(set(r[0] for r in rows)),
        not_parsed={k: e for k, e in parsed.items() if isinstance(e, str)},
    )
    print(counts, result["words"], result["programs"], len(result["not_parsed"]))
    print(*[r[:6] for r in rows if r[4] in ("unmatched", "not parsed")][:8], sep="\n")
    (out / "field-links.json").write_text(
        json.dumps(result, indent=2, ensure_ascii=False) + "\n"
    )
    (out / "field-links.json.gz").write_bytes(
        gzip.compress(json.dumps(rows, ensure_ascii=False).encode(), mtime=0)
    )
