"""Test the independent line checks on copies of real exported records.

Choose one combined run on each page with a state at a statement gap.
Run both checks as-is first. Keep all Rust input and SVG geometry fixed.
Usage: interval_controls.py PAGES OUT [directory containing the two checks]
"""

from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from copy import deepcopy
from pathlib import Path
import gzip, json, os, sys, runpy

sample, out = map(Path, sys.argv[1:3])
code = Path(sys.argv[3]) if len(sys.argv) > 3 else Path(__file__).parent
audit = runpy.run_path(str(code / "svg_audit.py"))["audit"]
boundaries = runpy.run_path(str(code / "written_marks.py"))["inspect_document"]


def test(p):
    doc = json.load(gzip.open(p))
    name = p.name[:-8]
    # The row checks for a single value at a gap are stronger than
    # for a strand that is only waiting for a different branch.
    for ix, m in enumerate(doc["checks"]["marks"]["list"]):
        if not (isinstance(m["kind"], dict) and "Line" in m["kind"]):
            continue
        [(body, part)] = m["reason"]["parts"]
        c = part["causes"]
        if len(c) > 1 and "Here" in c[0]["data"]["State"]:
            break
    else:
        return {"no such run": 1}, []
    versions = {}
    reasons = deepcopy(c)
    versions["omitted section"] = reasons[1:]
    versions["repeated section"] = reasons[:1] + reasons
    changed = deepcopy(c)
    changed[0]["interval"][1] += 1
    versions["shifted boundary"] = changed
    changed = deepcopy(c)
    changed[0]["data"]["State"] = "Elsewhere"
    versions["different state"] = changed
    changed = deepcopy(c)
    # Keep all instruction numbers. Only change the side of a point
    # on which the claim is made. -1 cannot be an original edge ID.
    changed[0]["fact"]["Line"][1] = {"Along": -1}
    versions["different side"] = changed
    errors = []
    cases = Counter()
    for kind, reasons in [("original", c), *versions.items()]:
        part["causes"] = reasons
        s = set(audit(doc)[1])
        w = {k for k in boundaries(name, doc)[1] if k.startswith("error")}
        if kind == "original":
            ok = not s and not w
        elif kind == "different side":
            ok = {"lost-line", "extra-line"} <= s and "error side" in w
        else:
            ok = "state-identity" in s and (
                "error line partition" in w or "error missing suffix" in w
            )
            if kind == "omitted section":
                ok = ok and "lost-line" in s
            if kind == "repeated section":
                ok = ok and "extra-line" in s
        if ok:
            cases[kind] += 1
        else:
            errors.append([name, ix, kind, sorted(s), sorted(w)])
    return cases, errors


if __name__ == "__main__":
    counts = Counter()
    errors = []
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for c, e in pool.map(
            test, sorted((sample / "pages").glob("*.json.gz")), chunksize=3
        ):
            counts.update(c)
            errors.extend(e)
    stats = dict(counts=counts, failures=len(errors), examples=errors[:10])
    print(sample.name, stats)
    (out / "interval-controls.json").write_text(json.dumps(stats, indent=2) + "\n")
    assert not errors and counts["original"] and len(counts) >= 6
