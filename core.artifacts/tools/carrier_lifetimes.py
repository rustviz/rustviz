"""Is using just this holder enough to keep this lender borrowed?

Replace the suffix of a function with two statements and then transpose
them. Only rustc's own error, pointing to the inserted use, counts.
This tests a dependency, not which value a pointer would have at run time.
"""
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import sys


def cases():
    yield "identity_cell_ptr", 8, "r", "&mut b", "E0502"
    yield "identity_cell_set", 7, "r", "&mut b", "E0502"
    yield "iter_mut_holder_1399", 26, "e2", "t1", "E0505"
    yield "iter_mut_holder_1399", 29, "e3", "t1", "E0505"
    yield "iter_next_into_holder_1395", 25, "el2", "t1", "E0505"
    yield "field_reborrow_param_1538", 33, "h3", "m3", "E0505"
    for lender in ("s", "t"):
        yield "crfix2_repeat_array_slot", 8, "arr", lender, "E0505"
    for name,line in (("alias_d_capture",16), ("alias_d_nested",17), ("alias_d_raw",16),
                      ("alias_d_via",15), ("proof_argument_alias",15)):
        for lender in ("s2","t","s"):
            yield name, line, "h", lender, "E0505"
    yield "iter_mut_holder_1399", 28, "it", "t1", "E0505"


def ask(job):
    i, (name,row,holder,expr,expect), after = job
    tc = Path(os.environ["TC"])
    dest = output / "trial" / str(i)
    dest.mkdir(parents=True, exist_ok=True)
    path = dest / "input.rs"
    original = (source/(name+".rs")).read_text().splitlines(keepends=True)
    prefix = "".join(original[:row-1])
    if expr == "&mut b":
        assert prefix.count("let b = 2;") == 1
        prefix = prefix.replace("let b = 2;", "let mut b = 2;")
    assert original[row-1].startswith("    ")
    suffix = "".join(original[original.index("}\n",row-1):])
    use = f"    let _read = &{holder};\n"
    trial = f"    let _probe = {expr};\n"
    prefix += use if after else ""
    path.write_text(prefix + trial + ("" if after else use) + suffix)
    run = subprocess.run([str(tc/"bin/rustc"), "--sysroot", str(tc), "--edition=2024",
                          "--crate-name=user_code", "--crate-type=lib", "--emit=metadata",
                          "--error-format=json", "--out-dir", str(dest), str(path)],
                         cwd=dest, capture_output=True, timeout=60)
    (dest/"diag.jsonl").write_bytes(run.stderr)
    errors = [(e["code"]["code"],e["message"],[
        (s["is_primary"],s["byte_start"],s["byte_end"],s.get("label"))
        for s in e["spans"] if s["file_name"] == str(path)])
        for e in map(json.loads,run.stderr.splitlines()) if e["level"]=="error" and e.get("code")]
    lo, hi = len(prefix.encode()), len((prefix+trial).encode())
    want = "accepted" if after else expect
    if want == "accepted":
        ok = run.returncode == 0 and not errors
    else:
        ok = bool(run.returncode and errors) and all(
            code == want and any(p and lo <= l < r <= hi for p,l,r,_ in spans)
            and any(not p and l < r <= lo and "borrow" in (label or "") for p,l,r,label in spans)
            and any(not p and hi <= l < r <= hi+len(use) for p,l,r,_ in spans)
            for code,_,spans in errors)
    return dict(file=name, row=row, holder=holder, expr=expr, after=after, span=[lo,hi],
                expected=want, errors=errors, agreed=ok)


def additional():
    for row,holder in [(68,"it3"),(69,"o"),(73,"it4"),(76,"it5"),(79,"it6"),
                       (82,"it7"),(85,"it8"),(104,"it2")]:
        yield "iter_mut_holder_1399", row, holder, "t1", "E0505"
    for place in ("a","b","c"):
        yield "p4_indexed_review",11,"chosen",place,"E0505"
    for place in ("a","b","c","d"):
        yield "p4_indexed_review",21,"corner",place,"E0505"


if __name__ == "__main__":
    source, output = (Path(p).resolve() for p in sys.argv[1:3])
    trials=additional if sys.argv[3:]==["--additional"] else cases
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        records = list(pool.map(ask, ((2*i+n,case,bool(n)) for i,case in enumerate(trials()) for n in (0,1))))
    (output/"lifetimes.json").write_text(json.dumps(records,indent=1)+"\n")
    bad = [r for r in records if not r["agreed"]]
    print("lifetimes", len(records), Counter(r["expected"] for r in records), len(bad), "errors",bad[:1])
    sys.exit(bool(bad))
