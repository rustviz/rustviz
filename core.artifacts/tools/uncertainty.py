"""Check every qualified caption against source bytes and the independent MIR.

Use the raw successor list including imaginary edges. Remove landing pads
and the separate cancellation destinations of both Yield and async Drop.
A first and a later iteration must enter a header from different inputs,
one of them reachable by going around a cycle. Compare each cause, the
additional limit after a release, and the actual text on each SVG element.
"""

import gzip, html, json, os, re, sys
from pathlib import Path
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from xml.etree import ElementTree

root = Path(sys.argv[1])
files = json.loads((root / "sources.json").read_text())
unsure = re.compile(r"\bmay\b|\b[Ii]f it (?:does|still has)\b")
forms = {
    "Macro": r"\w+\s*!\s*[({\[]",
    "OrPattern": r"\|",
    "And": r"&&",
    "Or": r"\|\|",
    "Question": r"\?",
    "LetElse": r"\blet\b[\s\S]*\belse\b",
    **{s: r"\b" + s.lower() + r"\b" for s in ("If", "Match", "For", "While", "Loop")},
}


def written(code, f):
    lo, hi = f["source"]
    if not 0 <= lo < hi <= len(code):
        return False
    text = code[lo:hi].decode("utf8", "replace")
    if f["kind"] == "Guard":
        before = code[:lo].decode("utf8", "replace")
        return bool(re.search(r"\bif\s*$", before) or re.search(r"\bif\b", text))
    return bool(re.search(forms[f["kind"]], text))


def reach(edges, n):
    seen = set()
    todo = [n]
    while todo:
        x = todo.pop()
        if x in seen:
            continue
        seen.add(x)
        todo.extend(edges[x] - seen)
    return seen


def valid(f, w, edges, visited):
    a = f["at"]
    x, y = f["along"]
    if x == y or any(i not in visited for i in [a, x, y]):
        return False
    site = dict(kind=f["kind"], source=f["source"])
    if f["entering"]:
        if not (a in edges[x] and a in edges[y]):
            return False
        cycle = reach(edges, a)
        return (x in cycle or y in cycle) and any(
            int(i) in cycle and r == site for i, r in w["loops"].items()
        )
    return x in edges[a] and y in edges[a] and w["choices"].get(str(a)) == site


def uncertain(data):
    if "Event" in data:
        e = data["Event"]
        v = e["what"]
        d = v.get("Destruction", {})
        return int(e["may"]) + int(
            v.get("Leaves", {}).get("then") == "IfPresent"
            or any(
                d.get(a, {}).get("frequency") == "Conditional" for a in ["Old", "Part"]
            )
        )
    state = data.get("State", {})
    if not isinstance(state, dict):
        return 0
    here = state.get("Here", {})
    return int(any(here.get(a, {}).get("may") for a in ["Moved", "Empty", "Lent"]))


def check(key):
    src = Path(files[key]).read_text(encoding="utf-8-sig").encode()
    page = json.load(gzip.open(root / "pages" / (key + ".json.gz")))
    c = page["checks"]
    counts = Counter()
    problems = []
    records = []
    graphs = {}

    def error(message, mid, detail):
        counts["error " + message] += 1
        problems.append([key, message, mid, detail])

    for body in c["rustc"]:
        blocks = body["blocks"]
        normal = {
            b["end"][0]: {
                n
                for n, j in b["checked_targets"]
                if not blocks[n]["cleanup"] and n != b["cancel"]
            }
            for b in blocks
        }
        reachable = reach(normal, 0)
        graphs[body["body"]] = (normal, reachable)
        for i in reachable:
            if blocks[i]["cancel"] is not None:
                counts["excluded cancellation"] += 1
            counts["excluded cleanup"] += sum(
                blocks[n]["cleanup"] for n, j in blocks[i]["checked_targets"]
            )
    raw = {body["body"]: body for body in c["rustc"]}
    sites = {w["body"]: w["forks"] for w in c["witnesses"]}
    marks = c["marks"]
    ids = dict(marks["elements"])
    for tag in ElementTree.fromstring(page["timeline_panel"]).iter():
        mid = tag.get("data-rv-id")
        text = html.unescape(tag.get("data-tooltip-text", ""))
        qualified = bool(unsure.search(text))
        if mid not in ids:
            if qualified:
                error("unindexed caption", mid, text)
            continue
        m = marks["list"][ids[mid]]
        supported = []
        for b, g in m["reason"]["parts"]:
            for cause in g["causes"]:
                forks = cause.get("forks", [])
                if len(forks) != uncertain(cause["data"]):
                    error("missing cause", mid, cause)
                for f in forks:
                    supported.append((b, cause["fact"], f))
            for i, after in g.get("following", {}).items():
                f = after.get("fork")
                if after["limit"]["may"] != bool(f):
                    error("following witness", mid, after)
                if f:
                    supported.append((b, {"End": int(i)}, f))
        for b, id, f in supported:
            graph, visited = graphs[b]
            if not valid(f, sites[b], graph, visited):
                error("not distinct checked paths", mid, [b, id, f])
                continue
            if not written(src, f):
                lo, hi = f["source"]
                error(
                    "source",
                    mid,
                    [b, id, f, src[lo:hi].decode("utf8", "replace")[:128]],
                )
                continue
            if f["failure_only"]:
                counts["operand only on failing path"] += 1
            if f["kind"] == "Macro":
                lo, hi = f["source"]
                text = src[lo:hi].decode("utf8", "replace")
                block = raw[b]["blocks"][f["at"]]
                tested = block.get("tested", {}).get("local")
                config = tested is not None and any(
                    name.split("::")[-1] == "cfg"
                    for _, name in raw[b]["vars"][tested]["source"]["macros"]
                )
                if f["failure_only"]:
                    counts["macro failure argument"] += 1
                elif config and re.search(r"\bdebug_assert(?:_eq|_ne)?\s*!", text):
                    counts["macro configuration switch"] += 1
                else:
                    error("unwritten macro choice", mid, [b, id, f, text[:120], block])
            counts["proved cause"] += 1
            if f["entering"]:
                counts["different iterations"] += 1
            other = dict(f, along=[f["along"][0]] * 2)
            if valid(other, sites[b], graph, visited) or written(
                src, dict(f, source=[0, 0])
            ):
                error("invalid proof accepted", mid, f)
            counts["rejected equal edges and empty span"] += 1
        if qualified:
            counts["uncertain texts"] += 1
            if not supported:
                error("no witness", mid, text)
            for k in sorted({f["kind"] for b, id, f in supported}):
                counts["texts / " + k] += 1
            records.append([key, mid, text, supported])
    return counts, problems, records


if __name__ == "__main__":
    stats = Counter()
    programs = Counter()
    issues = []
    target = Path(sys.argv[2]) if len(sys.argv) > 2 else root
    with gzip.GzipFile(
        target / "uncertainty.jsonl.gz", "wb", mtime=0
    ) as out, ProcessPoolExecutor(
        max_workers=int(os.environ["STEVEDORE_THREADS"])
    ) as pool:
        for counts, errors, items in pool.map(check, files, chunksize=12):
            stats.update(counts)
            programs.update(k for k in counts if counts[k])
            issues.extend(errors)
            for item in items:
                out.write((json.dumps(item, ensure_ascii=False) + "\n").encode())
    summary = {k: [stats[k], programs[k]] for k in sorted(stats)}
    (target / "uncertainty.json").write_text(
        json.dumps(
            dict(files=len(files), counts=summary, issues=issues),
            indent=2,
            ensure_ascii=False,
        )
        + "\n"
    )
    print(root.name, len(files), summary)
    if issues:
        print("first", str(issues[0])[:360])
        sys.exit(1)
