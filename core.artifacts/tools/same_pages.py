"""Compare full SVG bytes and all exported evidence, also program by program.

same_pages.py BEFORE AFTER RESULT
Use pages.py with --checks. The sources and paired files must cover both
suites. Any additions are listed separately. Keep the per-part hashes
even for an unsuccessful comparison.
"""

from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, hashlib, json, os, sys

before, after, dest = map(Path, sys.argv[1:4])


def suite(d):
    programs = json.load(open(d / "sources.json"))
    assert programs and json.load(open(d / "summary.json"))["statuses"] == {
        "ok": len(programs)
    }
    assert {p.name[:-8] for p in (d / "pages").glob("*.json.gz")} == programs.keys()
    return programs


def encoded(value):
    if isinstance(value, str):
        return value.encode()
    return json.dumps(
        value, sort_keys=True, separators=(",", ":"), ensure_ascii=False
    ).encode()


def values(page):
    assert {"code_panel", "timeline_panel", "height", "checks"} <= page.keys()
    return {
        **{k: v for k, v in page.items() if k != "checks"},
        **{"checks." + k: v for k, v in page["checks"].items()},
    }


def compare(name):
    old, new = [
        (p / "pages" / (name + ".json.gz")).read_bytes() for p in (before, after)
    ]
    if old == new:
        return name, hashlib.sha256(old).hexdigest(), {}
    a, b = [values(json.loads(gzip.decompress(data))) for data in [old, new]]
    diffs = {}
    for k in a.keys() | b.keys():
        x = encoded(a[k]) if k in a else None
        y = encoded(b[k]) if k in b else None
        if x != y:
            pos = next(
                (i for i, (u, v) in enumerate(zip(x or b"", y or b"")) if u != v),
                min(len(x or b""), len(y or b"")),
            )

            def describe(z):
                if z is not None:
                    return [
                        len(z),
                        hashlib.sha256(z).hexdigest(),
                        z[max(pos - 70, 0) : pos + 144].decode(errors="replace"),
                    ]

            diffs[k] = [pos, describe(x), describe(y)]
    return name, [hashlib.sha256(t).hexdigest() for t in (old, new)], diffs


if __name__ == "__main__":
    base, now = suite(before), suite(after)
    assert base.items() <= now.items()
    status = Counter()
    records = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for name, hashes, diff in pool.map(compare, sorted(base), chunksize=8):
            status.update(diff.keys())
            records[name] = [hashes, diff]
    result = {
        "base": before.name,
        "current": after.name,
        "programs": len(base),
        "identical files": sum(isinstance(r[0], str) for r in records.values()),
        "equal panels and data": sum(not r[1] for r in records.values()),
        "differing parts": status,
        "added": sorted(now.keys() - base.keys()),
    }
    print(result, flush=True)
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.with_suffix(".json").write_text(json.dumps(result, indent=2) + "\n")
    dest.with_suffix(".json.gz").write_bytes(
        gzip.compress(
            json.dumps(records, sort_keys=True, ensure_ascii=False).encode(), mtime=0
        )
    )
    if status:
        sys.exit(1)
