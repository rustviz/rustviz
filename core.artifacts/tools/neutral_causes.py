"""Break down the reader's findings without changing a verdict or a count.

Usage: python3 -IB neutral_causes.py CACHE OUT
Keep exact rule and program. For a failing narrow/wide pair inspect all
differences, including the ones hidden by an earlier failing category.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import os, sys, gzip, json, shutil

sys.path.insert(0, os.environ["OTHER"])
import invariance as check

# Opposite wordings of a single kind. Compare unnumbered fields inside a
# function for the same parties. A written event, its arrow and its two
# dots can all have a sentence. Keep those populations separate.
pairs = {}
for a, count in [(7, 2), (8, 2), (9, 2), (10, 1), (11, 2), (12, 4), (13, 2), (14, 1)]:
    for i in range(1, 2 * count + 1, 2):
        if a != 13 or i != 1:
            pairs[f"{a}.{i}"] = f"{a}.{i+1}"
pairs["15.1"] = "15.2"
pairs["15.5"] = "15.6"
lookup = {v: (k, b) for k, m in pairs.items() for b, v in enumerate((k, m))}
names = {
    7: "receipt",
    8: "move",
    9: "copy",
    10: "read",
    11: "assignment",
    12: "borrow",
    13: "release",
    14: "scope exit",
    15: "drop",
}


def by_sentence(page):
    states = Counter()
    choices = defaultdict(Counter)
    rows = defaultdict(list)
    for mark in page.marks:
        left = (mark.body, mark.kind, mark.label, mark.to_label)
        if mark.kind in ("line", "branch_line", "bracket"):
            if mark.pointer_none and not mark.tooltip:
                continue
            text = check.LINE_REF_RE.sub("L*", mark.tooltip)
            states[left + (mark.state, mark.stroke_style, text)] += 1
            continue
        for s in mark.sentences:
            if s.wid not in lookup:
                continue
            k, b = lookup[s.wid]
            identity = left + (
                k,
                tuple(
                    sorted(
                        (a, v) for a, v in s.fields.items() if a not in ("ln", "lns")
                    )
                ),
            )
            choices[identity][b] += 1
            rows[identity].append((mark.line, s.wid, s.text))
    return choices, rows, states


def narrow_wide(pid, s1, s2):
    p, q = [check.rc.parse_page(pid, x) for x in [s1, s2]]
    first, last = map(check.extract_layout_invariant, (p, q))
    aspects = [k for k in first if first[k] != last[k]]
    assert aspects, pid
    c1, r1, g1 = by_sentence(p)
    c2, r2, g2 = by_sentence(q)
    flags = set()
    witnesses = []
    for ident in sorted(c1.keys() | c2.keys(), key=str):
        word = ident[4]
        tag = names[int(word.split(".")[0])]
        if word == "7.3":
            tag = "caller result"
        a, b = c1[ident], c2[ident]
        if (a[0] - b[0]) * (a[1] - b[1]) < 0:
            flags.add("certainty of " + tag)
            witnesses.append((ident, r1[ident], r2[ident]))
        if a.total() != b.total():
            flags.add("number of " + tag + " sentences")
        if word == "7.3" and max(a.total(), b.total()) > 1 and a != b:
            flags.add("repeated return changes")
    if "states" in aspects:
        for x, y in ((g1, g2), (g2, g1)):
            for mark in x.keys() - y.keys():
                text = mark[-1]
                if mark[1] == "bracket":
                    flags.add("bracket")
                elif "another path" in text:
                    flags.add("waiting line")
                elif "borrowed " in text:
                    flags.add("borrow line")
                elif "moved" in text:
                    flags.add("move line")
                else:
                    flags.add("other line")
        if g1.keys() == g2.keys():
            flags.add("line order or multiplicity")
    if "columns" in aspects:
        flags.add("columns")
    for a, b in ((first, last), (last, first)):
        if any(k[1] == "drop_shape" for k in a["events"] - b["events"]):
            flags.add("drop shape")
        if any(k[1] == "fn" for k in a["events"] - b["events"]):
            flags.add("function symbols")
        if any(k[1] == "header" for k in a["events"] - b["events"]):
            flags.add("headers")
        for k, v in (a["arrows"] - b["arrows"]).items():
            flags.add("arrow " + str(k[-2]))
        for k in a["calls"] - b["calls"]:
            flags.add("call " + str(k[-2]))
    return dict(aspects=aspects, flags=sorted(flags), witnesses=witnesses)


def job(path):
    name = path.name.removesuffix(".json.gz")
    records = json.load(gzip.open(path))
    # The reader renders the blanks version first when applicable.
    # The last two renders in a width failure are always narrow and wide.
    a, b = records[-2:]
    assert a[2] == b[2] == "ok"
    data = narrow_wide(name, a[1], b[1])
    data.update(size=len(a[0]) + len(b[0]))
    return name, data


def classify(d, rows, out):
    names = {k: v for k, v in rows.items() if v["fmt_status"] == "violation"}
    cases = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, r in pool.map(job, [d / (k + ".json.gz") for k in names], chunksize=8):
            r["first"] = names[k]["fmt_diff"]["cause"]
            cases[k] = r
    with gzip.open(out / "width-details.json.gz", "wt") as f:
        json.dump(cases, f, ensure_ascii=False)
    keys = defaultdict(list)
    for k, case in cases.items():
        for flag in case["flags"]:
            keys[flag].append(k)
        for aspect in case["aspects"]:
            keys["any " + aspect].append(k)
        if case["witnesses"]:
            keys["certainty"].append(k)
        if any(w[0][1] in ("call", "fn") for w in case["witnesses"]):
            keys["certainty on call or symbol"].append(k)
        if all(what in ("states", "columns") for what in case["aspects"]):
            keys["only lines or columns"].append(k)
        if all(what == "states" for what in case["aspects"]):
            keys["only lines"].append(k)
    result = {}
    for k in sorted(keys):
        ids = keys[k]
        result[k] = dict(
            total=len(ids),
            corpus=sum(n.startswith("corpus__") for n in ids),
            smallest=sorted(ids, key=lambda n: cases[n]["size"])[:4],
        )
    (out / "width-counts.json").write_text(json.dumps(result, indent=2) + "\n")
    print(
        "width",
        len(cases),
        {
            k: v["total"]
            for k, v in result.items()
            if k.startswith(("any ", "certainty", "only "))
        },
    )


def report(root, out):
    out.mkdir(exist_ok=True, parents=True)
    shutil.copy(root / "tools.json", out)
    manifest = json.load((root / "manifest.json").open())
    names = set(manifest.pop("programs"))
    manifest.pop("driver")
    (out / "driver.json").write_text(json.dumps(manifest, indent=2) + "\n")
    info = {}
    for label in ("prop3w1", "prop4w1", "prop5w1", "prop4w2"):
        d = root / label
        if not (d / "summary.json").exists():
            continue
        summary = json.load((d / "summary.json").open())
        rows = {
            r["prog_id"]: r for r in map(json.loads, gzip.open(d / "results.jsonl.gz"))
        }
        assert set(rows) == names
        shutil.copy(d / "results.jsonl.gz", out / (label + ".jsonl.gz"))
        (out / (label + ".json.gz")).write_bytes(
            gzip.compress((d / "summary.json").read_bytes(), mtime=0)
        )
        for prefix in (["bc_", "fmt_"] if label == "prop3w1" else [""]):
            counts = Counter(x[prefix + "status"] for x in rows.values())
            fail = [x for x in rows.values() if x[prefix + "status"] == "violation"]
            causes = Counter(
                (x["kind"] + ":" if label.startswith("prop4") else "")
                + x[prefix + "diff"]["cause"]
                for x in fail
            )
            assert dict(counts) == summary[prefix + "counts"], (
                label,
                counts,
                summary[prefix + "counts"],
            )
            assert dict(causes) == summary[prefix + "causes"]
            key = label + prefix
            info[key] = dict(counts=counts, causes=causes, kinds=len(causes))
            print(key, dict(counts), len(causes))
        if label == "prop3w1":
            classify(d, rows, out)
    (out / "counts.json").write_text(json.dumps(info, indent=2, sort_keys=True) + "\n")


if __name__ == "__main__":
    report(*map(Path, sys.argv[1:3]))
