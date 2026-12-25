"""Insert exactly one read or write while the named holder is live.

Use --emit=metadata. The unsafe controls ask what the compiler rejects.
An accepted unsafe expression says nothing about the validity of executing it.
"""
import json
import os
import subprocess
import sys
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor

PRELUDE = """#![allow(static_mut_refs, dead_code, unused_assignments)]
static mut ITEM: i32 = 0;
static FIXED: i32 = 0;
struct Pair { left: i32, right: i32 }
fn use_mut(_: &mut i32) {}
fn use_ref(_: &i32) {}
fn test(p: &Pair, q: &mut Pair) {
    let mut n = 0;
"""

# initialization, extra use, last use, expected diagnostic
CASES = [
    ("let r = &mut n;", "let _copy = n;", "use_mut(r);", "E0503"),
    ("let r = &n;", "n = 1;", "use_ref(r);", "E0506"),
    ("let r = &mut q.left;", "let _copy = q.left;", "use_mut(r);", "E0503"),
    ("let r = &q.left;", "q.left = 1;", "use_ref(r);", "E0506"),
    ("let r = &p.left;", "p.left = 1;", "use_ref(r);", "E0594"),
    ("let r = &p.left;", "let _copy = p.left;", "use_ref(r);", None),
    ("let r = &p.left;", "use_ref(&p.left);", "use_ref(r);", None),
    ("let r = &FIXED;", "let _copy = FIXED;", "use_ref(r);", None),
    ("let r = &FIXED;", "FIXED = 1;", "use_ref(r);", "E0594"),
    ("let r = &FIXED;", "use_ref(&FIXED);", "use_ref(r);", None),
    ("let r = unsafe { &mut ITEM };", "let _copy = unsafe { ITEM };", "use_mut(r);", None),
    ("let r = unsafe { &ITEM };", "unsafe { ITEM = 1; }", "use_ref(r);", None),
    ("let r = unsafe { &mut ITEM };", "let _copy = ITEM;", "use_mut(r);", "E0133"),
    ("let r = unsafe { &ITEM };", "ITEM = 1;", "use_ref(r);", "E0133"),
    ("let r = &*q;", "q.left = 1;", "let _ = r.left;", "E0506"),
    ("let r = &*q;", "q.left = 1;", "let n = r.left;", "E0506"),
    ("let r = &*q;", "q.left = 1;", "let _n = r.left;", "E0506"),
    ("let r = &*q;", "q.left = 1;", "let _ = r;", "E0506"),
    ("let r = &*q;", "q.left = 1;", "let _ = &r.left;", "E0506"),
    ("let r = &*q;", "q.left = 1;", "let _ = r.left + 1;", "E0506"),
    ("let r = &*q;", "q.left = 1;", "let _ = q.right;", None),
    ("let r = &q.left;", "q.right = 1;", "let _ = r;", None),
]


def probe(index):
    setup, insert, use, want = CASES[index]
    tc = Path(os.environ["TC"])
    path = dest / str(index)
    path.mkdir(parents=True, exist_ok=True)
    source = path / "input.rs"
    prefix = PRELUDE + "    " + setup + "\n    "
    source.write_text(prefix + insert + "\n    " + use + "\n}\n")
    cmd = [str(tc / "bin/rustc"), "--sysroot", str(tc), "--crate-type=lib", "--edition=2024",
           "--crate-name=user_code", "--emit=metadata", "--error-format=json", "--out-dir", str(path), str(source)]
    result = subprocess.run(cmd, capture_output=True, timeout=60, cwd=path)
    (path / "diagnostics.jsonl").write_bytes(result.stderr)
    errors = []
    for raw in result.stderr.splitlines():
        item = json.loads(raw)
        if item["level"] != "error" or not item.get("code"):
            continue
        errors.append([item["code"]["code"], item["message"], [
            [s["byte_start"], s["byte_end"], s["label"]]
            for s in item["spans"] if s["is_primary"] and Path(s["file_name"]) == source]])
    ok = (result.returncode == 0 and not errors if not want else
          result.returncode != 0 and len(errors) == 1 and errors[0][0] == want and
          any(len(prefix) <= a < b <= len(prefix + insert) for a, b, _ in errors[0][2]))
    return dict(setup=setup, insert=insert, use=use, expected=want, agreed=ok, errors=errors)


if __name__ == "__main__":
    folder = Path(sys.argv[1])
    dest = folder / "probe-inputs"
    with ThreadPoolExecutor(max_workers=int(os.environ["STEVEDORE_THREADS"])) as pool:
        results = list(pool.map(probe, range(len(CASES))))
    (folder / "shared-probes.json").write_text(json.dumps(results, indent=1, ensure_ascii=False) + "\n")
    print("agreed", sum(t["agreed"] for t in results), "of", len(results))
    for t in results:
        if not t["agreed"]:
            print(t)
    assert all(t["agreed"] for t in results)
