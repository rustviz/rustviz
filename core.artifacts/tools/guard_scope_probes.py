"""Insert uses before and after a guard's last real read and in its arm."""

import json, os, sys
from concurrent.futures import ThreadPoolExecutor
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from operand_probes import check


def trials():
    for tall in (False, True):
        sep = "\n" if tall else " "
        for kind, ty, pat, first, extra in [
            ("ref", "String", "ref mut x", "let ok=x.is_empty();", []),
            (
                "variant",
                "Option<String>",
                "Some(ref mut x)",
                "let ok=x.is_empty();",
                [],
            ),
            (
                "nested",
                "Option<(String,i32)>",
                "Some((ref mut x,_))",
                "let ok=x.is_empty();",
                [],
            ),
            (
                "alternatives",
                "Result<String,String>",
                "Ok(ref mut x)|Err(ref mut x)",
                "let ok=x.is_empty();",
                [],
            ),
            ("unused", "Option<String>", "Some(ref mut x)", "let ok=b;", []),
            (
                "moved",
                "Option<String>",
                "Some(mut x)",
                "let ok=x.is_empty();",
                [("x=String::new();", "E0594")],
            ),
            ("copy", "Option<i32>", "Some(mut x)", "let ok=x==2;", [("x=7;", "E0594")]),
        ]:
            move = None if kind == "copy" else "E0507"
            use = "let test=&mut x;" if kind in ("moved", "copy") else "x.clear();"
            for inserted, refusal in [
                ("let test=&x;", None),
                ("let test=x;", move),
                (use, "E0596"),
                *extra,
            ]:
                for shape, cond in [
                    ("linear", ["ok && b"]),
                    ("nested", ["if b {", "!ok", "} else {", "ok", "}"]),
                    ("early", ["if b {", "return;", "}", "ok"]),
                ]:
                    for point in (0, 1, 2, 3):
                        if point == 2 and shape == "linear":
                            continue
                        body = [
                            "fn f(mut a:" + ty + ",b:bool){",
                            "match a {",
                            pat + " if {",
                            first,
                            *cond,
                            "} => {",
                            "}",
                            "_=>(),",
                            "}",
                            "}",
                        ]
                        at = [3, 4, 5, len(body) - 4][point]
                        body.insert(at, inserted)
                        yield (
                            kind + " " + shape,
                            tall,
                            point,
                            sep.join(body),
                            inserted,
                            refusal if point != 3 else None,
                        )
        for point in (0, 1, 2, 3):
            for inserted in ("let test=&a;", "a.clear();"):
                body = [
                    "fn f(mut a:String,b:bool){",
                    "match a {",
                    "ref mut x if {",
                    "let ok=x.is_empty();",
                    "if b {",
                    "return;",
                    "}",
                    "ok",
                    "} => {x.clear();}",
                    "_=>(),",
                    "}",
                    "}",
                ]
                body.insert([4, 5, 7, 11][point], inserted)
                refusal = (
                    None
                    if point in (1, 3)
                    else "E0502" if "&a" in inserted else "E0499"
                )
                yield (
                    "lender on return",
                    tall,
                    point,
                    sep.join(body),
                    inserted,
                    refusal,
                )


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rows = list(pool.map(check, trials()))
    (Path(sys.argv[1]) / "guard-probes.json").write_text(
        json.dumps(rows, indent=1) + "\n"
    )
    errors = [r for r in rows if not r["ok"]]
    print(
        len(rows),
        Counter(r["observed"][0][0] if r["observed"] else "ok" for r in rows),
        len(errors),
        "unexpected",
    )
    for r in errors[:3]:
        print(r)
    assert not errors
