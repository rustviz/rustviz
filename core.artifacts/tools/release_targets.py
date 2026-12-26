"""Separate replacing a reference from writing through it at a release.

Use assignment destinations at one exact compiler location, independently
of the phase, label and input order of the dot. Include both ends and the
arrow itself. Report other ways of naming the projection for review.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree.ElementTree import fromstring
import gzip, json, os, re, sys


def key(p):
    return p["local"], p["projection"]


def replaces(p, q):
    x, a = key(p)
    y, b = key(q)
    return x == y and a[: len(b)] == b and "deref" in a[len(b) :]


def judge(name, words, changed, direct):
    subject = re.fullmatch(r"what (.+) (points|pointed) to", name)
    if not subject:
        return "wrong" if changed and direct else "other spelling"
    tense = "pointed" if changed else "points"
    expected = f"what {subject.group(1)} {tense} to"
    if name != expected or expected not in words:
        return "wrong"
    return "past" if changed else "current"


def read(fp):
    doc = json.load(gzip.open(fp))
    c = doc["checks"]
    if not doc["timeline_panel"]:
        return Counter(), []
    targets = {}
    writes = {}
    raw = set()
    for b in c["rustc"]:
        for loan in b["loans"]:
            targets[b["body"], loan["loan"]] = loan["place"]
        for e in b["events"]:
            k = b["body"], tuple(e["at"])
            if e["k"] in ("Assignment", "CallResult"):
                writes[k] = e["place"]
            if e["k"] == "LoanEnd" and not e["imaginary"]:
                raw.add((*k, e["loan"]))
    ws = {w["body"]: w for w in c["witnesses"]}
    items = {
        e.get("data-rv-id"): json.loads(e.get("data-rv-details"))["items"]
        for e in fromstring(doc["timeline_panel"]).iter()
        if e.get("data-rv-details")
    }
    unique = defaultdict(set)
    stats = Counter()
    rows = []
    for mid, i in c["marks"]["elements"]:
        m = c["marks"]["list"][i]
        claims = doc["claims"].get(mid, [])
        if not any("BorrowEnds" in x["claim"] for x in claims):
            continue
        kind = m["kind"] if isinstance(m["kind"], str) else next(iter(m["kind"]))
        for ix, cl in enumerate(claims):
            if "BorrowEnds" not in cl["claim"]:
                continue
            words = next(
                item["text"]
                for group, item in zip(c["bullets"][str(i)], items[mid])
                if ix in group
            )
            for part, j in c["steps"][str(i)][ix]:
                body, a = m["reason"]["parts"][part]
                z = a["causes"][j]
                if "End" not in z["fact"]:
                    continue
                w = ws[body]
                data = z["data"]["Event"]["what"]
                loan = (
                    data["End"]["loan"]
                    if "End" in data
                    else data["Transfer"]["Back"]["to"]["value"]
                )
                if "loan" not in loan:
                    continue
                number = loan["loan"]
                pos = tuple(w["locations"][z["at"]])
                id = body, pos, number
                place = targets[body, number]
                dest = writes.get((body, pos))
                name = loan["what"]["text"]
                stats["all marks"] += 1
                unique["all"].add(id)
                if "deref" not in place["projection"]:
                    continue
                unique["projection"].add(id)
                changed = bool(dest and replaces(place, dest))
                ref = re.fullmatch(r"what (.+) (points|pointed) to", name)
                if changed:
                    unique["replaced"].add(id)
                    unique["compiler end" if id in raw else "other end"].add(id)
                if not ref and not changed:
                    continue
                direct = place["projection"][-1] == "deref"
                status = judge(name, words, changed, direct)
                if ref or status == "wrong":
                    if changed:
                        unique["named replacement"].add(id)
                    unique[status].add(id)
                if status in ("past", "current"):
                    opposite = (
                        name.replace("pointed to", "points to")
                        if changed
                        else name.replace("points to", "pointed to")
                    )
                    bad = words.replace(name, opposite)
                    assert judge(name, bad, changed, direct) == "wrong"
                    assert judge(opposite, bad, changed, direct) == "wrong"
                    stats["rejected reversed words"] += 1
                    stats["rejected reversed evidence and words"] += 1
                    if changed and direct:
                        assert (
                            judge("r", words.replace(name, "r"), changed, direct)
                            == "wrong"
                        )
                        stats["rejected missing target"] += 1
                if changed or status == "wrong":
                    stats[kind + " " + status] += 1
                    rows.append(
                        dict(
                            mark=mid,
                            step=id,
                            place=place,
                            dest=dest,
                            range=z.get("piece"),
                            name=name,
                            words=words,
                            status=status,
                        )
                    )
    for k, v in unique.items():
        stats["ends " + k] += len(v)
        stats["pages " + k] += bool(v)
    return stats, rows


def run(d):
    files = sorted((d / "pages").glob("*.json.gz"))
    stats = Counter()
    cases = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for path, (c, rows) in zip(
            files, pool.map(read, files, chunksize=10), strict=True
        ):
            stats.update(c)
            if rows:
                cases[path.stem[:-5]] = rows
    (d / "release-targets.json").write_text(
        json.dumps(dict(stats=stats, cases=cases), indent=1) + "\n"
    )
    print(d.name, len(files), stats, flush=True)
    return bool(stats["ends wrong"]) or not files


if __name__ == "__main__":
    baseline = "--baseline" in sys.argv
    failed = [run(Path(d)) for d in sys.argv[1:] if d != "--baseline"]
    sys.exit(not baseline and (not failed or any(failed)))
