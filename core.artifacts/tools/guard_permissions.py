"""Inspect the dot of the tested binding as well as the line before a guard use."""

from pathlib import Path
from collections import Counter, defaultdict
from xml.etree.ElementTree import fromstring
import json, gzip, sys, os
from concurrent.futures import ProcessPoolExecutor


def offer(question, claim, text):
    name = claim.get("what", {}).get("text")
    if (
        name != question["col_id"].split("@b", 1)[0]
        or claim["what"].get("var") != question["label"]
    ):
        return False
    if not claim.get("read_only") and question["question"] == "move":
        return False
    form = (
        "you can only read " + name + " or borrow it immutably."
        if claim.get("read_only")
        else name + " can’t be reassigned or borrowed mutably."
    )
    return "Until the guard is done, " + form in text


def one(job):
    path, queries = job
    p = json.load(gzip.open(path))
    c = p["checks"]
    elements = {
        e.get("data-rv-id"): e
        for e in fromstring(p["timeline_panel"]).iter()
        if e.get("data-rv-details")
    }
    results = []
    for q in queries:
        loc = q["line"]
        decl = q["header"]["decl_line"]
        records = []
        for mid, i in c["marks"]["elements"]:
            if mid.split("@L", 1)[0] != q["col_id"] or mid not in elements:
                continue
            m = c["marks"]["list"][i]
            field = m["kind"]
            if field == "Dot":
                where = (
                    "same row dot"
                    if m["rows"][0] == loc
                    else "earlier dot" if m["rows"][0] == decl else None
                )
            elif "Line" in field and m["rows"][0] < loc <= m["rows"][-1]:
                where = "line"
            else:
                continue
            if not where:
                continue
            el = elements[mid]
            if el.get("pointer-events") == "none":
                continue
            items = json.loads(el.get("data-rv-details"))["items"]
            for n, cl in enumerate(p["claims"].get(mid, [])):
                if not isinstance(cl["claim"], dict) or "Guard" not in cl["claim"]:
                    continue
                guard = cl["claim"]["Guard"]
                for item, ns in zip(items, c["bullets"][str(i)], strict=True):
                    if n not in ns:
                        continue
                    text = item["text"]
                    if not offer(q, guard, text):
                        continue
                    assert not offer(q, guard, "")
                    assert not offer(q, dict(guard, what={}), text)
                    records.append([where, mid, n, text])
        kind = next(
            (
                tag
                for tag in ("line", "same row dot", "earlier dot")
                if any(row[0] == tag for row in records)
            ),
            "unanswered",
        )
        results.append(dict(input=q, found=records, answer=kind))
    return results


def run(root, questions, out):
    queries = defaultdict(list)
    for q in map(json.loads, questions.read_text().splitlines()):
        queries[q["program"]].append(q)

    def file(k):
        s, key = k.split("/", 1)
        return root / s / "pages" / (key + ".json.gz")

    jobs = [(file(k), qs) for k, qs in queries.items()]
    counts = Counter()
    cases = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, records in zip(queries, pool.map(one, jobs), strict=True):
            for r in records:
                question = r["input"]
                counts[question["gap_kind"] + " " + r["answer"]] += 1
                counts["accepted labels"] += len(r["found"])
                counts["rejected empty"] += len(r["found"])
                counts["rejected missing subject"] += len(r["found"])
            cases[k] = records
    (out / "guard-permissions.json").write_text(
        json.dumps(dict(counts=counts, cases=cases), indent=1) + "\n"
    )
    print(root.name, len(cases), counts)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
