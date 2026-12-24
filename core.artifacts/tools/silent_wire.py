"""Follow every missing explanation from the initial list to the actual SVG.

The list is keyed by the requested insertion and declaration. Do not assume
that the same row, the same variable name in another closure, or a statement
at the borrowed place itself answers the question. Check the column's mark,
its wire claim, and the text on the element. Include every unresolved match.
"""

from collections import Counter, defaultdict
import gzip, html, json, re, sys
from pathlib import Path
from xml.etree import ElementTree

base, run, page = map(Path, sys.argv[1:])
sources = {
    Path(s).resolve(): k
    for k, s in json.loads((page / "sources.json").read_bytes()).items()
}


def failures(folder):
    for line in gzip.open(folder / "silent.jsonl.gz"):
        path, row, name, op, family, status, lines, diag = json.loads(line)
        if family == "borrow" and status == "silent":
            for fn, ident, *_ in lines:
                yield (path, row, name, op, fn, tuple(ident)), diag


def fits(claim, words):
    if "Borrowed" in claim:
        m = claim["Borrowed"]
        kind = "immutably" if m["how"] == "Shared" else "mutably"
        first = "may be" if m["may"] else "is"
        target = m["what"]["text"]
        if f" {first} borrowed {kind} by " not in words:
            return False
        if m["how"] == "Shared":
            action = f"can only read {target} or borrow it immutably"
        else:
            action = f"can’t use {target}"
        line = m.get("line")
        ending = f"Until L{line}, you {action}." if line else f"You {action} here."
        return ending in html.unescape(words)
    if "Reserved" in claim:
        return " borrows " in words and "can still be read" in words
    return "Guard" in claim and (
        f"Until the guard is done, {claim['Guard']['what']['text']} can’t be reassigned or borrowed mutably."
        in html.unescape(words)
    )


def columns(path):
    data = json.load(
        gzip.open(page / "pages" / (sources[Path(path).resolve()] + ".json.gz"))
    )
    d = data["checks"]
    bodies = {b["body"]: b for b in d["rustc"]}
    names = defaultdict(list)
    ids = dict(d["marks"]["elements"])
    for el in ElementTree.fromstring(data["timeline_panel"]).iter():
        mid = el.get("data-rv-id")
        if mid not in ids:
            continue
        m = d["marks"]["list"][ids[mid]]
        if "Line" not in m["kind"]:
            continue
        fn = bodies[m["body"]]["name"]
        a, b = m["rows"]
        col = m["on"]["Column"]
        words = el.get("data-tooltip-text", "")
        for s in data["claims"].get(mid, []):
            if s["claim"] == "OtherPathBeside":
                continue
            for row in range(a + 1, b + 1):
                names[fn, col["label"], row].append(
                    [mid, s["claim"], words, col["places"], m["body"]]
                )
    return names, bodies


before = dict(failures(base))
after = dict(failures(run))
jobs = defaultdict(list)
for query in sorted(before.keys() | after.keys()):
    jobs[query[0]].append(query)
counts = Counter()
programs = defaultdict(set)
details = []
for file, questions in jobs.items():
    locations, bodies = columns(file)
    for query in questions:
        _, row, name, op, fn, decl = query
        annotations = locations[fn, name, row]
        label = (
            "new silence"
            if query not in before
            else "still silent" if query in after else "explained"
        )
        evidence = []
        if len(annotations) != 1:
            label = "review marks"
            evidence = annotations
        else:
            mid, claim, words, places, body = annotations[0]
            proof = fits(claim, words)
            if label == "explained":
                if not proof:
                    label = "review missing words"
                else:
                    assert not fits(claim, "This variable owns its value.")
                    assert not fits({"Holds": {}}, words)
                    if claim.get("Borrowed",{}).get("how") == "Shared":
                        assert not fits(claim, words.replace("or borrow it immutably", "but not change or move it"))
                        counts["rejected prior wording"] += 1
                        programs["rejected prior wording"].add(file)
                    for control in (
                        "rejected neutral hover",
                        "rejected different claim",
                    ):
                        counts[control] += 1
                        programs[control].add(file)
            elif proof:
                label = "review unexpected words"
            else:
                b = bodies[body]
                arg = b["vars"][1] if len(b["vars"]) > 1 else {}
                if b["kind"] == "Closure" and any(
                    n["place"] in places and n["place"]["projection"][-1:] == ["deref"]
                    for n in arg.get("names", [])
                ):
                    label += " through captured reference"
                elif any(
                    l.get("activate")
                    and any(l["place"]["local"] == p["local"] for p in places)
                    for l in b["loans"]
                ):
                    label += " with reservation"
            evidence = [mid, words, claim]
        counts[label] += 1
        programs[label].add(file)
        details.append([query, label, evidence, after.get(query, before.get(query))])
stats = {k: [v, len(programs[k])] for k, v in counts.items()}
print(page.name, "initially silent borrow questions on actual SVG", stats)
(page / "silent-wire.json.gz").write_bytes(
    gzip.compress(
        json.dumps(dict(counts=stats, results=details), ensure_ascii=False).encode(),
        mtime=0,
    )
)
