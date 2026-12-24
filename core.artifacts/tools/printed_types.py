"""Compare the actual {T} and temporary names, and search every hover, even headers."""

from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree import ElementTree
import gzip, os, json, re, sys, html

old, new, dest = map(Path, sys.argv[1:])
long_path = re.compile(r"\b(?:std|alloc|core)::(?:\w+::)*")
opaque = re.compile(
    r"\{(?:closure|coroutine|async (?:fn|block|closure))@|/home/|/tmp/|\.rs:\d+:\d+"
)


def hovers(q):
    root = ElementTree.fromstring(q["timeline_panel"])
    return {
        e.get("data-rv-id"): html.unescape(e.get("data-tooltip-text"))
        for e in root.iter()
        if e.get("data-tooltip-text")
    }


def nouns(q):
    for mid, caption in q["claims"].items():
        for i, s in enumerate(caption):
            if not isinstance(s["claim"], dict):
                continue
            for tag, claim in s["claim"].items():
                if isinstance(claim, dict) and claim.get("noun"):
                    yield (mid, i, tag), claim["noun"]


def check(k):
    a, b = [json.load(gzip.open(p / "pages" / (k + ".json.gz"))) for p in (old, new)]
    ah, bh = hovers(a), hovers(b)
    x, y = dict(nouns(a)), dict(nouns(b))
    count = Counter()
    ex = []
    for side, shown in [("before", ah), ("after", bh)]:
        for mid, t in shown.items():
            if opaque.search(t):
                count[side + " internal location"] += 1
                if side == "after":
                    ex.append([mid, "internal", t])
            if long_path.search(t):
                count[side + " long path"] += 1
                if side == "after":
                    ex.append([mid, "path", t])
    for mid in sorted(ah.keys() | bh.keys()):
        if ah.get(mid) != bh.get(mid):
            count["changed hovers"] += 1
    for z in sorted(x.keys() | y.keys()):
        mid, i, kind = z
        left, right = x.get(z), y.get(z)
        tag = "unchanged"
        if not right or not left:
            tag = "different slot"
        elif left != right:
            if long_path.sub("", left) == right:
                tag = "only module path"
            elif opaque.search(left):
                tag = "anonymous type"
            else:
                tag = "other spelling"
        count[tag] += 1
        if tag not in ("unchanged", "only module path"):
            ex.append([mid, kind, i, tag, left, right])
        if kind == "Assigning" and right:
            count["assignment names"] += 1
            if long_path.search(right):
                count["assignment long path"] += 1
    return k, count, ex


if __name__ == "__main__":
    paths = json.load(open(new / "sources.json"))
    total, files, records = Counter(), Counter(), {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, c, ex in pool.map(check, sorted(paths), chunksize=7):
            total.update(c)
            files.update(c.keys())
            if ex:
                records[k] = ex
    counts = {tag: [n, files[tag]] for tag, n in total.items()}
    print(new.name, "printed types", counts)
    dest.mkdir(parents=True, exist_ok=True)
    (dest / "printed-types.json").write_text(json.dumps(counts, indent=2) + "\n")
    (dest / "printed-types.json.gz").write_bytes(
        gzip.compress(json.dumps(records, ensure_ascii=False).encode(), mtime=0)
    )
