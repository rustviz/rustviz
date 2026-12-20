#!/usr/bin/env python3
"""Compare individual rustc occurrences with what a reader can point to.

Inputs are the raw MIR events (even for hidden operations), HIR, the two
SVG panels and a Chromium hit-test capture. Neither the product contract
nor any of the product's text/proof records participate. Empty cells
stay open. The output is a gzip stream, one JSON object per program.
Occurrence numbers are stable within the same raw compiler export. A
citation is a target number and one or more precise sentence numbers in
*each* style. A component also records the necessary other occurrences.

Schema 2. Links address program-wide claims by a string including the
body ID. Occurrence indices and the via list in a claim are local to
that same body. A cite spans [start, number] in each of the target's
two sentence arrays, Explain first. Never re-split the display text.
"""
import argparse
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
import gzip
import hashlib
import json
import multiprocessing
from pathlib import Path
import re
import sys
import zlib

import rv3_readback as rb
from rv3_observe import Body, pointer_targets


def read_program(d):
    targets = list(pointer_targets(d))
    rows = []
    uses = set()
    claims = {}
    readers = {}
    refused = []
    counts = Counter(figures=1)
    for b in d.bodies.values():
        proof = Body(d, b, targets)
        proof.prove()
        def key(n):
            return f"b{proof.body}/{n}"
        for indices, citations, reason in proof.refused:
            refused.append(dict(body=proof.body,indices=indices,reason=reason,
                                marks=[proof.by_target[c[0]].m.id for c in citations]))
        for k,(indices, citations, reason) in enumerate(proof.conclusions):
            if all(proof.rows[n]["rule"] for n in indices):
                continue
            support = proof.placements[k]
            refs = []
            for (num,full,brief),anchor in zip(citations,support["anchors"],strict=True):
                uses.add(num)
                refs.append(dict(target=num,explain=full,brief=brief,**anchor))
                for style,(start,size) in enumerate((full,brief)):
                    for sentence in range(start,start+size):
                        address = num,style,sentence
                        owner = readers.setdefault(address,proof.body)
                        if owner != proof.body:
                            raise ValueError(("sentence used in two bodies",d.name,address,owner,proof.body))
            claims[key(k)] = dict(body=proof.body,indices=indices,reason=reason,cites=refs,
                                  via=support["via"],related=support["related"])
        for n, r in enumerate(proof.rows):
            result = r["rule"] or ("stated" if proof.reasons[n] else "missing")
            # The later, approved compiler exclusions can overlap
            # established readings. Keep the full proof and both
            # citations whenever the original reader can supply them.
            reason = r["detail"]
            if result == "missing" and r.get("extension"):
                result, reason = r["extension"]
                assert result in ("C3", "C5", "C8", "C10") and reason
            counts[result] += 1
            counts["total"] += 1
            e = r["raw"]
            links = [key(k) for k in proof.reasons[n]]
            assert all(n in claims[x]["indices"] and claims[x]["body"] == proof.body for x in links)
            rows.append(dict(body=proof.body, index=n, k=e["k"], at=e["at"], to=e.get("successor"),
                             place=e["place"], line=r["line"], lane=r["lane"], owner=r["owner"],
                             result=result, reason=reason, links=links))
    receipts = {}
    for t in targets:
        if t.target in uses:
            m = t.m
            receipts[t.target] = dict(id=m.id, at=m.line, hit=m.hit, role=m.role, column=m.column,
                                      lane=m.lane, binding=m.binding and (m.binding.body, m.binding.local),
                                      text=m.words,symbols=m.symbols,sentences=[rb.clauses(text) for text in m.words])
    return dict(schema=2,program=d.name,events=rows,claims=claims,targets=receipts,
                refused=refused), counts


def process(job):
    root, f = job
    d = rb.Drawing(root, f)
    doc, counts = read_program(d)
    # Bind the ledger to the exact raw compiler records on disk.
    doc["compiler"] = rb.digest(zlib.decompress(f.with_suffix(".rustc").read_bytes()))
    suite = d.name.partition("/")[0]
    if suite not in ("book", "combos", "generated"):
        suite = "corpus"
    counts["affected"] = int(bool(counts["missing"]))
    return suite, counts, json.dumps(doc, ensure_ascii=False, separators=(",", ":"))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument("--tests", type=Path, default=Path("rustviz-plugin/tests"))
    p.add_argument("--viewer", type=Path, default=Path("rustviz-lib/src/helpers.js"))
    p.add_argument("--filter", default="")
    p.add_argument("--combos", type=Path, required=True)
    p.add_argument("--work", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--jobs", type=int, default=6)
    args = p.parse_args()
    args.view = args.root.parent
    args.generated = args.view / "generated"
    args.examples = args.view / "examples"
    rb.args = args
    rb.viewer = rb.digest(args.viewer.read_bytes())
    rb.driver = hashlib.sha256(Path(__file__).with_name("rv3_attachment_hir.rs").read_bytes()).digest()
    counts = defaultdict(Counter)
    jobs = [(args.root, f) for f in sorted(args.root.rglob("*.rs.z")) if re.search(args.filter, str(f))]
    if not jobs:
        raise ValueError("empty set")
    with ProcessPoolExecutor(args.jobs, mp_context=multiprocessing.get_context("fork")) as pool, \
            gzip.open(args.out, "wt", compresslevel=2) as out:
        for suite, tally, data in pool.map(process, jobs, chunksize=3):
            counts[suite].update(tally)
            print(data, file=out)
    for group in counts.values():
        assert group["total"] == group["missing"] + group["stated"] + sum(group[f"C{i}"] for i in range(1, 11))
    print(json.dumps(counts, sort_keys=True, indent=2))
    return int(any(c["missing"] for c in counts.values()))


if __name__ == "__main__":
    sys.exit(main())
