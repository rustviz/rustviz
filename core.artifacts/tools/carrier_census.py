"""Check all sentences of the form 'x holds/owns a ... that borrows ...'.

Walk MIR with and without the borrow checker's extra edges. Record both
directions of disagreement, including cases where the route itself could
not be proved. Reproduce from a pages.py --checks directory. No page or
compiler outputs are modified.
"""
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip
import json
import os
import sys
import traceback

sys.path.insert(0,str(Path(__file__).resolve().parent))
from carrier_paths import Replay, path, canonical
from carrier_inputs import Inputs

expanded = "--inputs" in sys.argv
experiment = "inputs" if expanded else "carriers"


def places(w, cause):
    fact = cause["fact"]
    if "Line" in fact:
        yield fact["Line"][1]
        return
    cut = fact["Strand"]
    seen = set()
    for slot, _, pieces in w["joins"]:
        if slot == cut["slot"]:
            for *_, spans in pieces:
                for a, b, kind, at, _ in spans:
                    if kind == "here" and a < cut["below"] and b > cut["above"] and canonical(at) not in seen:
                        seen.add(canonical(at))
                        yield at


def inspect(file):
    page = json.load(gzip.open(file))
    checks = page["checks"]
    raw = {b["body"]:b for b in checks["rustc"]}
    witness = {w["body"]:w for w in checks["witnesses"]}
    marks = checks["marks"]
    issues, cache, counts = [], {}, Counter()
    for mid, index in marks["elements"]:
        claims = [e["claim"] for e in page["claims"].get(mid, [])]
        counts["IsBorrowing claims"] += sum("IsBorrowing" in claim for claim in claims)
        any_lenders = False
        for body, part in marks["list"][index]["reason"]["parts"]:
            for c in part["causes"]:
                state = c["data"].get("State")
                if not isinstance(state, dict) or "Here" not in state:
                    continue
                st = state["Here"].get("Carrier")
                if not st:
                    continue
                any_lenders = True
                holder = path(st["what"]["place"])
                counts["carrier causes"] += 1
                counts["owner" if st["owns"] else "other"] += 1
                counts["reference" if raw[body]["vars"][holder[0]]["ref"] else "container"] += 1
                counts["multiple"] += int(len(st["borrows"]) > 1)
                try:
                    at = list(places(witness[body], c))
                    assert at
                    assert any("IsBorrowing" in e and e["IsBorrowing"]["what"] == st["what"] for e in claims)
                    for pos in at:
                        for loan in st["borrows"]:
                            p = loan["what"]["place"]
                            route, status = {}, []
                            for graph in ("targets","checked_targets"):
                                k = body, path(p), graph
                                if k not in cache:
                                    cache[k] = (Inputs if expanded else Replay)(raw[body], p, graph)
                                engine = cache[k]
                                ways = engine.incoming(witness[body], pos, holder)
                                route[graph] = dict(origins=engine.origins, ways=ways)
                                if not engine.origins or not ways:
                                    status.append("unknown")
                                elif len(ways) == 2:
                                    status.append("opposite")
                                else:
                                    status.append("all" if ways[0][0] else "missing")
                            key = "/".join(status)
                            counts[key] += 1
                            if key != "all/all":
                                issues.append(dict(body=body, fn=raw[body]["name"], mark=mid, at=pos, status=key,
                                    lender=loan["what"], holder=st["what"], route=route))
                except Exception:
                    counts["exceptions"] += 1
                    issues.append(dict(mark=mid, error=traceback.format_exc().splitlines()[-5:]))
        if any_lenders:
            counts["carrier marks"] += 1
        elif any("IsBorrowing" in e for e in claims):
            counts["missing causes"] += 1
            issues.append(dict(mark=mid, error="No contributing carrier"))
    return file.name[:-8], counts, issues


def main(directory, out):
    counts, pages, found = Counter(), Counter(), {}
    out.mkdir(parents=True, exist_ok=True)
    files = sorted((directory/"pages").glob("*.json.gz"))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as workers:
        for key, nums, issues in workers.map(inspect, files, chunksize=12):
            counts.update(nums)
            pages.update(k for k,v in nums.items() if v)
            if issues:
                found[key] = issues
    report = dict(inputs=len(files), counts=counts, pages=pages, disputed=len(found))
    print(out.name, report, flush=True)
    (out/f"{experiment}.json").write_text(json.dumps(report, indent=1, sort_keys=True)+"\n")
    with gzip.GzipFile(out/f"{experiment}.issues.json.gz", "wb", mtime=0) as f:
        f.write(json.dumps(found, ensure_ascii=False, separators=(",",":")).encode())
    return bool(found)


if __name__ == "__main__":
    sys.exit(main(*map(Path,[x for x in sys.argv[1:] if x != "--inputs"])))
