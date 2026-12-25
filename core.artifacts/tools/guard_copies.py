"""Add braces and a harmless statement before each disputed transfer.

The stamp is an ordinary call visible in borrow-checking MIR. A real
transfer is reached through that call, even though the compiler can
reuse a closing span while retiring temporaries on the rejected path.
"""

from pathlib import Path
import sys, json, gzip
from collections import Counter

stamp = b"::core::hint::black_box(17u32); "


def make(report, base, folder):
    src = json.loads((base / "sources.json").read_text())
    folder.mkdir(exist_ok=True, parents=True)
    controls = {}
    for program, row in json.loads((report / "jump-delta.json").read_text()).items():
        code = Path(src[program]).read_bytes()
        sites = {}
        for e in row["records"]:
            sites[tuple(e["jump"])] = e
        for (a, b), e in sites.items():
            for label, head, tail in [
                ("original", b"", b""),
                ("braces", b"{ ", b"; }"),
                ("explicit", b"{ " + stamp, b"; }"),
            ]:
                key = "test_%03d_" % (len(controls) // 3) + label
                (folder / (key + ".rs")).write_bytes(
                    code[:a] + head + code[a:b] + tail + code[b:]
                )
                assert code[a:b].decode() == e["expression"]
                controls[key] = dict(
                    program=program,
                    kind=e["kind"],
                    body=e["body"],
                    label=label,
                    span=[a + len(head), b + len(head)],
                    before=e["change"],
                    row=code[:a].count(b"\n") + 1,
                )
    (folder / "cases.json").write_text(json.dumps(controls, indent=2) + "\n")
    print("controls", len(controls))


def inspect(doc, case):
    raw = [b for b in doc["rustc"] if b["name"] == case["body"]]
    assert len(raw) == 1, case
    b = raw[0]
    [w] = [v for v in doc["witnesses"] if v["body"] == b["body"]]
    points = [
        i
        for i, p in enumerate(w["places"])
        if p[0] == case["span"] and p[3] == case["kind"]
    ]
    val = dict(points=[w["locations"][i] for i in points])
    errors = []
    if len(points) != 1:
        errors.append("jump count")
    if any(w["decisions"][i][0] != case["row"] for i in points):
        errors.append("row")
    if case["label"] == "explicit":

        def code(loc):
            span = b["sites"]["bb{}[{}]".format(*loc)]["callsite"]
            return case["span"][0] - len(stamp) <= span[0] < span[1] <= case["span"][0]

        calls = [
            ev["at"] for ev in b["events"] if ev["k"] == "CallResult" and code(ev["at"])
        ]
        if len(calls) != 1:
            errors.append("call count")
        else:
            val["call"] = calls[0]
            bb, at = calls[0]
            reachable = set()
            pending = [0]
            while pending:
                m = pending.pop()
                if m in reachable:
                    continue
                reachable.add(m)
                if m == bb:
                    continue
                pending.extend(s for s, k in b["blocks"][m]["targets"])
            if bb not in reachable:
                errors.append("unreachable call")
            if any(n in reachable for n, i in val["points"]):
                errors.append("before call")
    val["errors"] = errors
    return val


def audit(report, draw, folder):
    cases = json.loads((folder / "cases.json").read_text())
    results = {}
    for key, case in cases.items():
        doc = json.load(gzip.open(draw / "pages" / (key + ".json.gz")))["checks"]
        results[key] = dict(**case, **inspect(doc, case))
    bad = Counter((r["label"], e) for r in results.values() for e in r["errors"])
    print(len(results), "drawn", bad)
    (report / "guard-copies.json").write_text(
        json.dumps(results, sort_keys=True, indent=2) + "\n"
    )
    assert not bad


if __name__ == "__main__":
    (make if sys.argv[1] == "make" else audit)(*map(Path, sys.argv[2:]))
