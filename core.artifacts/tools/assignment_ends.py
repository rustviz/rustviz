"""Audit numeric deadlines beyond a compiler instruction's own span.

Leave the original warnings in deadlines.json untouched. The span of a destructor
on the left of an assignment is distinct from the span of the assignment. Require
the exact left side, a replacing Drop at the release point, the checker
edge out of that Drop and the exact end of the corresponding HIR expression.
For a jump require the source token and the actual edge from that jump to
the drop, with no intervening branch. All other cases remain questions.
"""

import gzip
import json
import sys
from pathlib import Path


def location(mir, witness, program, edge, row):
    point, way, loans, shown, site = edge
    at = witness["locations"][point]
    start, finish = witness["edges"][way]
    if start != point or not loans or shown != [row]:
        return
    successor = witness["locations"][finish]
    here = [ev for ev in mir["events"] if ev["at"] == at]
    ends = {
        ev["loan"]
        for ev in here
        if ev["k"] == "LoanEnd" and not ev["imaginary"] and ev["successor"] == successor
    }
    if not set(loans) <= ends:
        return
    drops = [ev for ev in here if ev["k"] == "DropSite"]
    if len(drops) != 1:
        return
    if not drops[0]["replace"]:
        exits = {c["jump"] for c in witness["cleanup"] if c["at"] == point}
        if len(exits) != 1 or None in exits:
            return
        jump = exits.pop()
        position = witness["locations"][jump]
        site = mir["sites"]["bb%d[%d]" % tuple(position)]
        # The compiler span may be the operand of a break or
        # even the brace after a continue with no MIR instruction.
        # Require a statement entrance at the jump and the written
        # keyword itself. The brace alone provides no evidence.
        if not any(
            first <= row <= last and jump in starts
            for first, last, starts, _, _ in witness["cuts"]
        ):
            return
        if not 1 <= row <= len(program.splitlines()):
            return
        source = program.splitlines()[row - 1].decode().strip()
        token = source.split(maxsplit=1)[0].rstrip(";") if source else ""
        if (
            token not in ("break", "continue", "return")
            or witness["decisions"][jump][0] != row
        ):
            return
        path = [jump]
        while path[-1] != point:
            out = [n for m, n in witness["edges"] if m == path[-1]]
            if len(out) != 1 or out[0] in path:
                return
            path.append(out[0])
        return dict(
            drop=at,
            place=drops[0]["place"],
            successor=successor,
            loans=loans,
            jump=position,
            compiler_span=site["callsite"],
            keyword=token,
            path=[witness["locations"][n] for n in path],
        )
    assignments = [
        a["expr"]["callsite"]
        for a in mir["assignments"]
        if a["left"]["callsite"] == site["callsite"]
    ]
    if len(assignments) != 1:
        return
    begin, end = assignments[0]
    if not begin <= site["callsite"][0] < site["callsite"][1] <= end:
        return
    if program.count(b"\n", 0, end) + 1 != row:
        return
    return dict(
        drop=at,
        place=drops[0]["place"],
        successor=successor,
        loans=loans,
        left=site["callsite"],
        assignment=[begin, end],
    )


def check(root, out):
    records = json.load(gzip.open(root / "deadlines.json.gz"))
    sources = json.load(open(root / "sources.json"))
    data = []
    questions = []
    for name, items in records.items():
        inspect = [item for item in items if "outside" in item[-1]]
        if not inspect:
            continue
        program = Path(sources[name]).read_bytes()
        doc = json.load(gzip.open(root / "pages" / (name + ".json.gz")))["checks"]
        bodies = {b["body"]: b for b in doc["rustc"]}
        witness = {b["body"]: b for b in doc["witnesses"]}
        for mark, b, _, _, _, row, proof, _, _ in inspect:
            odd = [
                edge
                for edge in proof
                if not edge[-1]["line"]
                <= row
                <= program.count(b"\n", 0, edge[-1]["callsite"][1]) + 1
            ]
            assert odd
            rowproof = []
            for edge in odd:
                args = (bodies[b], witness[b], program, edge)
                facts = location(*args, row)
                if facts:
                    for shifted in [row - 1, row + 1]:
                        altered = list(edge)
                        altered[3] = [shifted]
                        assert not location(*args[:3], altered, shifted)
                rowproof.append(facts)
            record = dict(program=name, body=b, mark=mark, row=row, proof=rowproof)
            (data if all(rowproof) else questions).append(record)
    totals = dict(
        raw=len(data) + len(questions), proved=len(data), unresolved=len(questions)
    )
    assert (
        totals["raw"] == json.load(open(root / "deadlines.json")).get("outside", [0])[0]
    )
    totals["assignments"] = sum(
        all("assignment" in p for p in item["proof"]) for item in data
    )
    totals["jumps"] = sum(all("jump" in p for p in item["proof"]) for item in data)
    result = dict(counts=totals, proofs=data, questions=questions)
    (out / "assignment-ends.json").write_text(json.dumps(result, indent=2) + "\n")
    print(root.name, "assignment ends", totals)


if __name__ == "__main__":
    check(*map(Path, sys.argv[1:]))
