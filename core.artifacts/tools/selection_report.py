"""Compare arm selection by exact AST markers, previous and current pages.

The first directory holds the outputs of operations.py and pages.py.
See round4/arm-selection/README.md for the layout. No product decisions
are inferred from the old page. A drawing error on either side is counted.
"""

from collections import Counter
import argparse
import gzip
import json
from pathlib import Path

suites = {
    "guards": "markers",
    "extension": "extended",
    "success": "chosen",
    "loops": "circuits",
    "alternatives": "alts",
}


def read(path):
    return json.loads(path.read_bytes())


def rows(path):
    return [json.loads(r) for r in path.read_bytes().splitlines()]


def record(path):
    detail = read(path / "summary.json")
    got = Counter()
    for _, counts, _ in rows(path / "counts.jsonl"):
        got.update(counts)
    assert got == Counter({k: n for k, (n, _) in detail["cases"].items()})
    return dict(files=detail["files"], counts=got)


def drawings(path):
    s = read(path / "summary.json")
    files = {k: t for k, t, _ in rows(path / "files.jsonl")}
    assert Counter(files.values()) == s["statuses"]
    return files, s


def audit(where, before, after, dest):
    print(where)
    marker = {}
    pictures = {}
    for group, prefix in suites.items():
        left, right = [where / f"{prefix}-{version}" for version in (before, after)]
        original, current = record(left), record(right)
        assert original["files"] == current["files"]
        marker[group] = dict(before=original, after=current)
        first, last = [x["counts"] for x in (original, current)]
        for item in [
            "matched marker",
            "no anchor",
            "source boundaries",
            "body preserved",
        ]:
            assert first[item] == last[item], (group, item)
        assert last["agrees"] == last["edges agree"] == last["matched marker"]
        assert last["no anchor"] == last["absent in both"]
        assert last["source boundaries"] == last["agrees"] + last["absent in both"]
        for prefix_dir, version in ((left, before), (right, after)):
            for k, c, examples in rows(prefix_dir / "counts.jsonl"):
                yield ["insertion", group, k, version, c, examples]

        prev, now = [where / f"{group}-draw-{version}" for version in (before, after)]
        (old, a), (new, b) = map(drawings, (prev, now))
        assert old.keys() == new.keys()
        assert len(new) == current["files"] - (2 if group == "guards" else 0)
        changed = Counter()
        for k in sorted(old):
            differences = []
            if old[k] == new[k] == "ok":
                x, y = [
                    json.loads(
                        gzip.decompress((d / "pages" / (k + ".json.gz")).read_bytes())
                    )
                    for d in (prev, now)
                ]
                differences = [
                    item
                    for item in ("code_panel", "height", "timeline_panel", "claims")
                    if x[item] != y[item]
                ]
                changed.update(differences)
                changed["changed" if differences else "unchanged"] += 1
            yield ["drawing", group, k, old[k], new[k], differences]
        pictures[group] = dict(before=a, after=b, comparison=changed)
        print(
            group,
            "markers",
            first["agrees"],
            "to",
            last["agrees"],
            "of",
            last["matched marker"],
            "drawn",
            a["statuses"],
            b["statuses"],
            "changes",
            changed,
        )
        assert new and set(new.values()) == {"ok"}
    for k in ("rare", "markers-all"):
        marker[k] = dict(after=record(where / f"{k}-{after}"))
    diagnostic = {}
    for k in ["rare-58k", "chosen-58k", "alts-58k", "alts-58l", "markers-all-58m"]:
        diagnostic[k] = read(where / k / "summary.json")
    splits = read(where / "split-checks" / "splits.json")
    negatives = sum(len(v["rejected"]) for v in splits.values())
    totals = {
        k: sum(
            (group[k]["counts"] for group in marker.values() if "before" in group),
            Counter(),
        )
        for k in ("before", "after")
    }
    print("totals", totals)
    print("negative controls", negatives)
    report = {
        "markers": marker,
        "drawings": pictures,
        "all generated and p3_5": totals,
        "trials": diagnostic,
        "rejected": negatives,
        "controls": splits,
    }
    (dest / "selections.json").write_text(json.dumps(report, indent=2) + "\n")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument("version")
    p.add_argument("destination", type=Path)
    p.add_argument("--before", default="57d")
    args = p.parse_args()
    results = audit(args.root, args.before, args.version, args.destination)
    b = b"".join(
        (json.dumps(v, separators=(",", ":")) + "\n").encode() for v in results
    )
    (args.destination / "selections.jsonl.gz").write_bytes(gzip.compress(b, mtime=0))


if __name__ == "__main__":
    main()
