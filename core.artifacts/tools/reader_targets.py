"""Separate a borrow's referent from the last use chosen for a diagnostic.

The reader checks at the last row of the stroke. Its note about the
'single holder' asks a second question. Preserve the first diagnostic,
then omit just one of the two remaining uses at a time and ask rustc
about each lender, both before and after reassignment.
"""

from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
import gzip, json, os, re

# Lenders, paired uses and their rows, row of the reassignment.
# Each program uses String owners. Rebinding a String to itself moves
# its value without taking subsequent uses of that name out of scope.
cases = {
    ("borrow_end_nll", 32): ("a", "b", "h", "o", 32, 33, 31),
    ("borrow_end_nll", 44): ("c", "d", "h2", "o2", 44, 45, 43),
    ("borrow_end_nll_call_deref", 19): ("p", "q", "h", "o", 19, 20, 18),
    ("borrow_end_nll_call_deref", 31): ("a", "b", "h", "o", 31, 32, 30),
    ("p4_owner_segments_review", 32): ("first", "second", "old", "h.r", 34, 36, 32),
    ("ref_swap_keeps_borrow", 17): ("a", "b", "q", "p", 18, 18, 17),
    ("rv3_facts_holds", 52): ("a", "b", "old", "h.r", 53, 53, 52),
    ("rv3_release_occurrences", 32): ("a", "b", "old", "r", 32, 33, 31),
}


def check(lines, compile_copy, findings, dest):
    def examine(task):
        key, row, mask = task
        prog, asked = key
        a, b, left, right, i, j, write = cases[key]
        src = lines(prog)
        assert "=" in src[write - 1]
        for var, use in [(left, i), (right, j)]:
            assert re.search(r"\b" + re.escape(var) + r"\b", src[use - 1]), (key, var)
        if i == j and mask:
            keep = [x for bit, x in [(1, left), (2, right)] if not mask & bit]
            src[i - 1] = "".join(
                "let _ = core::hint::black_box(&" + x + ");" for x in keep
            )
        else:
            if mask & 1:
                src[i - 1] = ""
            if mask & 2:
                src[j - 1] = ""
        control = compile_copy(prog, src, [], row, "let _ = ();")
        assert not control["errors"], (key, row, mask, control)
        trials = {}

        def attempt(x, stmt):
            out = compile_copy(prog, src, [], row, stmt)
            codes = [
                c
                for c, m, spans in out["errors"]
                if any(n == row and primary for n, _, primary, _ in spans)
            ]
            assert (not out["errors"] and not codes) or len(codes) == len(
                out["errors"]
            ), (key, row, mask, x, out)
            trials[x] = {"direct": codes or ["ok"], "reply": out}

        for x in [a, b]:
            attempt(x, f"let mut {x} = {x};")
        if asked == row and not mask:
            # Exact operation used by the independent reader.
            if left == "h2":
                stmt = f"let _ = core::hint::black_box(&{a});"
            elif a in ("first",) or prog in (
                "ref_swap_keeps_borrow",
                "rv3_facts_holds",
            ):
                stmt = f"core::mem::drop({a});"
            else:
                stmt = f"let _ = core::hint::black_box(&mut {a});"
            attempt("original", stmt)
        return dict(
            program=prog,
            line=asked,
            at=row,
            mask=mask,
            uses=[src[i - 1], src[j - 1]],
            tests=trials,
        )

    tasks = []
    for key, (a, b, x, y, i, j, write) in cases.items():
        for row in sorted({key[1], write, write + 1, i, j, j + 1}):
            tasks.extend((key, row, mask) for mask in range(4))
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        data = list(pool.map(examine, tasks))
    dest.mkdir(exist_ok=True, parents=True)
    (dest / "target-copies.json.gz").write_bytes(
        gzip.compress(json.dumps(data).encode(), mtime=0)
    )
    table = defaultdict(list)
    proved = {}
    for t in data:
        key = t["program"], t["line"]
        a, b, x, y, i, j, write = cases[key]
        at = t["at"]
        mask = t["mask"]
        either = (at <= i and not (mask & 1)) or (at <= j and not (mask & 2))
        # With a direct reassignment only keeping the old copy in
        # use through the assignment connects the two loans. With
        # a field write the assignment itself keeps the old loan.
        if at == write:
            expected = (y == "h.r" or x == "q" or not (mask & 1), x == "q")
        elif y == "h.r" or x == "q":
            expected = (either, either)
        else:
            expected = (not (mask & 1) and either, either)

        flags = []
        for owner in [a, b]:
            answer = t["tests"][owner]["direct"]
            assert answer in (["ok"], ["E0505"]), t
            flags.append(owner if answer != ["ok"] else "-")
        assert tuple(k != "-" for k in flags) == expected, (t, expected)
        if "original" in t["tests"]:
            answer = t["tests"]["original"]["direct"]
            assert answer == (["E0505"] if x == "q" or y == "h.r" else ["E0502"]), t
            proved[key] = answer

        table[t["program"], t["line"], t["at"]].append(",".join(flags))
    assert set(proved) == set(cases)
    for r in findings:
        key = r["program"], r["line"]
        if r["rule"] != "ref_target_rustc_mismatch" or key not in proved:
            continue
        a, b, x, *_ = cases[key]
        cursor = x if x != "q" else "t"
        assert f"'{cursor}' is the sole holder borrowing '{a}'" in r["why"], r
    print(
        "Reference targets",
        len(proved),
        "original refusals and",
        len(data) * 2,
        "paired moves checked",
    )
    headings = [
        "program",
        "report",
        "at",
        "both uses",
        "second only",
        "first only",
        "neither",
    ]
    rows = [list(k) + v for k, v in table.items()]
    (dest / "target-copies.tsv").write_text(
        "".join("\t".join(map(str, r)) + "\n" for r in [headings, *rows])
    )
    return set(proved)
