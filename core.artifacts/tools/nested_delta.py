"""Compare every page and every drop with the preceding scope-only change.

Include changes that are invisible on the page. For a tuple component
the implicit selector of a payload drop can now have two possible tags
even when the owner certainly drops.
"""

from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from functools import partial
from pathlib import Path
import gzip, json, os, sys


def proof(raw, w, i, x, y):
    delta = {
        k: [x.get(k), y.get(k)] for k in x.keys() | y.keys() if x.get(k) != y.get(k)
    }
    p = y["place"]
    ev = [
        e
        for e in raw["runtime"]
        if e["place"] == p and not e["cleanup"] and e["runtime"][0] in y["blocks"]
    ]
    confirmations = []
    for enum, tag, choices in w["discriminants"].get(str(i), []):
        tests = []
        for e in raw["events"]:
            if e.get("op") != "Discriminant" or e["input"] != enum:
                continue
            b, n = e["at"]
            z = raw["blocks"][b]
            if z["end"] == [b, n + 1] and z["tested"] == e["place"]:
                tests.append(b)

        def reaches(variant):
            # If an earlier component fails, the compiler can leave a
            # later component untested. Neither tag is then ruled out.
            end = w["locations"][y["at"]][0]
            seen = set()
            todo = [0]
            while todo:
                b = todo.pop()
                if b == end:
                    return True
                if b in seen:
                    continue
                seen.add(b)
                z = raw["blocks"][b]
                if b in tests:
                    todo.append(dict(z["switch"]).get(str(variant), z["otherwise"]))
                else:
                    todo.extend(bb for bb, _ in z["targets"])
            return False

        arrivals = [v for v in [0, 1] if reaches(v)]
        confirmations.append(
            dict(enum=enum, tag=tag, available=choices, tests=tests, reaches=arrivals)
        )
    verified = (
        delta == dict(frequency=["Always", "Sometimes"], guarded=[False, True])
        and bool(ev)
        and y["original"] == "Sometimes"
        and not y["replaced"]
        and y["owner"] == [y["whole"], "Always"]
        and all(
            v["present"] and not v["absent"] and not v["partial"]
            for _, v in y["inputs"]
        )
        and not y["in_parts"]
        and len(confirmations) == 1
        and confirmations[0]["tests"]
        and confirmations[0]["available"] == confirmations[0]["reaches"] == [0, 1]
    )
    return dict(
        body=raw["name"],
        point=y["at"],
        part=p,
        change=delta,
        checks=confirmations,
        owner=y["owner"],
        drops=[r["runtime"] for r in ev],
        verified=bool(verified),
    )


def check(before, after, name):
    a, b = (
        json.load(gzip.open(root / "pages" / (name + ".json.gz")))
        for root in [before, after]
    )
    errors = []
    changes = []
    if set(a) != set(b):
        errors.append("page keys")
    for k in a:
        if k != "checks" and a[k] != b.get(k):
            errors.append("page " + k)
    x, y = a["checks"], b["checks"]
    for k in x.keys() | y.keys():
        if k != "witnesses" and x.get(k) != y.get(k):
            errors.append("checks " + k)
    raw = {m["body"]: m for m in y["rustc"]}
    for u, v in zip(x["witnesses"], y["witnesses"], strict=True):
        for k in (u.keys() | v.keys()) - {"cleanup", "discriminants"}:
            if u.get(k) != v.get(k):
                errors.append("witness " + k)
        assert "discriminants" not in u and "discriminants" in v
        for i, (old, new) in enumerate(zip(u["cleanup"], v["cleanup"], strict=True)):
            if old == new:
                continue
            item = proof(raw[v["body"]], v, i, old, new)
            changes.append(item)
            if not item["verified"]:
                errors.append("unaccounted change")
    return name, errors, changes


if __name__ == "__main__":
    before, after, out = map(Path, sys.argv[1:])
    get = lambda d: json.loads((d / "sources.json").read_text())
    keys = get(before)
    assert keys == get(after)
    errors = {}
    results = {}
    with ProcessPoolExecutor(
        max_workers=int(os.environ["STEVEDORE_THREADS"])
    ) as workers:
        for name, bad, changes in workers.map(
            partial(check, before, after), keys, chunksize=9
        ):
            if bad:
                errors[name] = bad
            if changes:
                results[name] = changes
    counts = Counter(label for bad in errors.values() for label in bad)
    print(
        len(keys),
        "pages",
        len(results),
        "with changes",
        sum(map(len, results.values())),
        "records",
        counts,
    )
    (out / "nested-delta.json").write_text(
        json.dumps(
            dict(pages=len(keys), errors=errors, changes=results),
            indent=2,
            sort_keys=True,
        )
        + "\n"
    )
    assert not errors
