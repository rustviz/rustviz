"""Does an earlier guard affect the permission to change a lender in a later arm?"""

from pathlib import Path
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import sys, os, json

sys.path.insert(0, str(Path(__file__).resolve().parent))
from operand_probes import check


def cases():
    for via in ["direct", "call"]:
        rhs = "&s" if via == "direct" else "id(&s)"
        header = "fn id(s:&String)->&String {s}"
        body = [
            "fn f(y:Option<i32>,mut s:String,mut t:String) {",
            "let mut r = &t;",
            "match y {",
            "Some(_) if { r = "
            + rhs
            + "; r.len() > 3 } => { #won let _ = r.len(); %won }",
            "Some(_) => { #lost let _ = r.len(); %lost }",
            "None => { #none let _ = r.len(); %none }",
            "}",
            "}",
        ]
        for tall, sep in enumerate((" ", "\n")):
            yield f"guard_{via}_{tall}", bool(tall), sep.join([header, *body]) + "\n"


def insert(body, hole=None, op=""):
    for key in ("won", "lost", "none"):
        for p in ("#", "%"):
            tag = p + key
            body = body.replace(tag, op if hole == tag else "")
    return body


def probes():
    for label, tall, src in cases():
        for arm in ("won", "lost", "none"):
            for x in "st":
                for p in ("#", "%"):
                    stmt = f"{x}.push('!');"
                    # A guard can in principle be skipped. This is a
                    # prediction for the borrow checker, including its
                    # imaginary edges between arms.
                    blocked = p == "#" and (x == "s" or arm != "won")
                    yield label, tall, f"{p}{arm} {x}", insert(
                        src, p + arm, stmt
                    ), stmt, ("E0502" if blocked else None)


if __name__ == "__main__":
    p = Path(sys.argv[1])
    dest = p / "guards"
    dest.mkdir(exist_ok=True)
    for label, tall, src in cases():
        (dest / (label + ".rs")).write_text(insert(src))
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rows = list(pool.map(check, probes()))
    (p / "guard-end-probes.json").write_text(json.dumps(rows, indent=1) + "\n")
    bad = [r for r in rows if not r["ok"]]
    print(len(rows), Counter((x["point"], x["ok"]) for x in rows), len(bad), bad[:1])
    if bad:
        sys.exit(1)
