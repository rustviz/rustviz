"""Check lender/holder, address and exclusive-capture claims with one use.

From the repository root, pass an output directory and a scratch directory.
Compile the original before changing any line. Record both the successful
and the rejected edits, with the compiler's labels. Nothing is executed.
"""

from pathlib import Path
import json, runpy, sys
import collections

compile_copy = runpy.run_path(str(Path(__file__).with_name("holder_gaps.py")))[
    "compile_copy"
]
tests = Path("rustviz-plugin/tests")


def probes():
    for stem in ["swap_ties_lifetimes", "swap_by_mutable_borrow"]:
        path = tests / "rare" / (stem + ".rs")
        for used in "xy":
            # Remove the other last use. A later use of this reference
            # alone must be sufficient to reject each read.
            for lender in "ab":
                yield path, [
                    "    " + ("y" if used == "x" else "x") + ".push("
                ], used + ".push(", f"::std::hint::black_box(&{lender});", "E0502"
    p = tests / "rv3_issues/1625_repoint_with_live_reborrow.rs"
    for used in ["r", "a"]:
        for lender in "xy":
            yield p, [
                "    *" + ("r" if used == "a" else "a") + " = "
            ], "*" + used + " = ", f"::std::hint::black_box(&{lender});", (
                "E0502"
                if (lender, used) in [("x", "a"), ("y", "r"), ("y", "a")]
                else None
            )
    # p.a and p are both shared. Dropping p.b is disjoint from
    # the first loan. The second and its last use are decisive.
    p = tests / "inline/two_borrows_top.rs"
    for remove in ([], ['        println!("{}", r2.b);']):
        yield p, remove, "    let r2 = &p;\n", "::std::mem::drop(p.b);", (
            "E0505" if not remove else None
        )
    p = tests / "rv3_issues/1716_closure_unique_capture_of_struct.rs"
    for use, code in [
        ("::std::hint::black_box(&h);", "E0501"),
        ("*h.r = 3;", "E0506"),
        ("*h.r += 3;", "E0503 E0506"),
    ]:
        yield p, [], "f();", use, code
    yield tests / "ref_static_lender_mut.rs", [], "*r += 1;", "unsafe { ::std::hint::black_box(COUNTER); }", None


def main(out, scratch):
    out.mkdir(parents=True, exist_ok=True)
    scratch.mkdir(parents=True, exist_ok=True)
    results = []
    seen = set()
    for i, (path, removed, before, use, code) in enumerate(probes()):
        src = path.read_text()
        if path not in seen:
            assert not compile_copy(scratch / "control.rs", src), path
            seen.add(path)
        lines = [
            s for s in src.splitlines() if not any(s.startswith(r) for r in removed)
        ]
        assert len(lines) == len(src.splitlines()) - len(removed)
        if before.endswith("\n"):
            pos = lines.index(before.rstrip()) + 1
        else:
            (pos,) = [
                j for j, line in enumerate(lines) if line.lstrip().startswith(before)
            ]
        assert not compile_copy(scratch / "variant.rs", "\n".join(lines) + "\n"), (
            path,
            i,
        )
        lines.insert(pos, "    " + use)
        errors = compile_copy(scratch / f"use{i}.rs", "\n".join(lines) + "\n")
        # Read-modify-write elicits two errors at this line. Require
        # the full set and a primary span on the inserted statement.
        ok = sorted(error["code"] for error in errors) == (code or "").split() and all(
            any(row == pos + 1 and primary for row, primary, _ in error["labels"])
            for error in errors
        )
        results.append(
            dict(
                source=str(path),
                removed=removed,
                before=before,
                added=use,
                row=pos + 1,
                expected=code,
                errors=errors,
                agrees=ok,
            )
        )
    print(
        "Inserted uses",
        len(results),
        collections.Counter((x["expected"], x["agrees"]) for x in results),
    )
    (out / "holders-and-captures.json").write_text(json.dumps(results, indent=2) + "\n")
    assert all(x["agrees"] for x in results)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
