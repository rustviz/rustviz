"""Probe borrow-checking paths separately from drop elaboration."""

from concurrent.futures import ThreadPoolExecutor
from collections import Counter
from pathlib import Path
import os, json, sys

sys.path.insert(0, str(Path(__file__).parent))
from operand_probes import check


def inputs():
    for tall in [False, True]:
        sep = "\n" if tall else " "
        for left in ["let _=a", "let (..)=()", "c", "let true=c"]:
            for replace in [False, True]:
                statements = [
                    "fn f(a:String,b:String,c:bool){",
                    "let mut t;",
                    "if " + left + " && { t=a; c } {}",
                ]
                if replace:
                    statements.append("t=b;")
                for name, code in [
                    ("a", "E0382"),
                    ("t", None if replace else "E0381"),
                    ("b", "E0382" if replace else None),
                ]:
                    for use in ["let probe=&" + name + ";", "drop( " + name + " );"]:
                        yield left, tall, 1 if replace else 0, sep.join(
                            statements + [use, "}"]
                        ), use, code
        for pat in ["let ((z,_)|(_,z))=x;", "let (z,_)=x;", "let (_,z)=x;"]:
            for replace in [False, True]:
                body = [
                    "fn f(mut x:(String,String),y:(String,String)){",
                    pat,
                    "drop(z);",
                ]
                if replace:
                    body.append("x=y;")
                for name in ["x", "x.0", "x.1"]:
                    moved = not replace and (
                        name == "x" or "|" in pat or (name == "x.0") == ("(z,_)" in pat)
                    )
                    for use in ["let probe=&" + name + ";", "drop( " + name + " );"]:
                        yield pat, tall, 1 if replace else 0, sep.join(
                            body + [use, "}"]
                        ), use, ("E0382" if moved else None)
        for head, tail, missing in [
            ("match p { (x,_,_) | (_,x,_) | (_,_,x) => drop(x) }", "", {0, 1, 2}),
            (
                "match p { (x,_,_) | (_,x,_) | (_,_,x) => drop(x) }",
                "p.0=String::new();",
                {1, 2},
            ),
            ("let (x,_,_)=p;", "p.0=String::new();", set()),
            ("if let _=() {} else { drop(p.0); }", "", {0}),
            ("if let _=() {} else { drop(p.0); }", "p.0=String::new();", set()),
        ]:
            for i in [None, 0, 1, 2]:
                name = "p" if i is None else f"p.{i}"
                for use in ["let probe=&" + name + ";", "drop( " + name + " );"]:
                    body = ["fn f(mut p:(String,String,String)){", head, tail, use, "}"]
                    bad = bool(missing) if i is None else i in missing
                    yield head, tall, int(bool(tail)), sep.join(body), use, (
                        "E0382" if bad else None
                    )
        for head, error in [
            ("if let (_,)=(c,)", "E0381"),
            ("if c", "E0381"),
            ("", None),
        ]:
            for use in ["let probe=&s;", "drop( s );"]:
                src = sep.join(
                    [
                        "fn f(c:bool) {",
                        "let s:String;",
                        head + " { s=String::new(); }",
                        use,
                        "}",
                    ]
                )
                yield head, tall, 0, src, use, error
        for cond in ["let _=()", "c"]:
            for dead in ["drop(p);", "drop(p.1);", "drop(String::new());"]:
                for name in ["p", "p.0", "p.1"]:
                    moved = name != "p.1" or dead != "drop(String::new());"
                    for use in ["let probe=&" + name + ";", "drop( " + name + " );"]:
                        statements = [
                            "fn f(p:(String,String),c:bool){",
                            "if "
                            + cond
                            + " { if c {drop(p.0);} } else { "
                            + dead
                            + " }",
                            use,
                            "}",
                        ]
                        yield cond + " " + dead, tall, 0, sep.join(statements), use, (
                            "E0382" if moved else None
                        )


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rs = list(pool.map(check, inputs()))
    errors = [r for r in rs if not r["ok"]]
    (Path(sys.argv[1]) / "cleanup-probes.json").write_text(
        json.dumps(rs, indent=1) + "\n"
    )
    print(
        len(rs),
        Counter(r["observed"][0][0] if r["observed"] else "ok" for r in rs),
        len(errors),
        "unexpected",
        errors[:1],
    )
    assert not errors
