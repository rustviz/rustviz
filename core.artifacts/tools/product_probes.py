"""Borrow-check field obligations when a move leaves one drop instruction."""

from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json, os, sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from operand_probes import check


def trials():
    for tall in [False, True]:
        sep = "\n" if tall else " "
        for label, definition, ty, left, right, owned in [
            ("tuple", "struct K;", "(K,K,String)", "p.0", "p.1", "p.2"),
            (
                "tuple struct",
                "struct K; struct Row(K,K,String);",
                "Row",
                "p.0",
                "p.1",
                "p.2",
            ),
            (
                "named",
                "struct K; struct Row {text:String,x:K,y:K}",
                "Row",
                "p.x",
                "p.y",
                "p.text",
            ),
            (
                "nested tuple",
                "struct K;",
                "((K,K,String),String)",
                "p.0.0",
                "p.0.1",
                "p.0.2",
            ),
            (
                "nested other part",
                "struct K;",
                "((K,K,String),String)",
                "p.0.0",
                "p.0.1",
                "p.1",
            ),
            (
                "manual",
                "type K=std::mem::ManuallyDrop<String>;",
                "(K,K,String)",
                "p.0",
                "p.1",
                "p.2",
            ),
            ("references", "", "(&'r mut i8,&'r mut i8,String)", "p.0", "p.1", "p.2"),
            (
                "generic pair",
                "struct K; struct Row<T>{ value:T,tag:K,other:K }",
                "Row<String>",
                "p.tag",
                "p.other",
                "p.value",
            ),
        ]:
            sig = f"fn f<'r>(mut p:{ty},q:{ty},c:bool){{"
            for rhs in [left, right, None, "p"]:

                def take(field):
                    if label == "manual" and field != "p":
                        return f"drop(std::mem::ManuallyDrop::into_inner({field}));"
                    return f"drop({field});"

                a = take(left)
                b = take(rhs) if rhs else ""
                for point in ["then", "else", "join", "replaced"]:
                    moved = {
                        "then": {left},
                        "else": {rhs},
                        "join": {left, rhs},
                        "replaced": set(),
                    }[point] - {None}
                    for subject in ["p", owned, left, right]:
                        inserted = f"let check=&{subject};"
                        takes = any(
                            subject == m or m == "p" or subject == "p" for m in moved
                        )
                        at = lambda p: inserted if point == p else ""
                        src = sep.join(
                            [
                                definition,
                                sig,
                                "if c {",
                                a,
                                at("then"),
                                "} else {",
                                b,
                                at("else"),
                                "}",
                                at("join"),
                                "p=q;" if point == "replaced" else "",
                                at("replaced"),
                                "}",
                            ]
                        )
                        yield (
                            f"{label} {left} or {rhs} {subject}",
                            tall,
                            point,
                            src,
                            inserted,
                            "E0382" if takes else None,
                        )
        # Use a destructor that takes the mutable reference again. If
        # it must run, clearing the String before that point is rejected.
        head = [
            "struct K;",
            "struct Holder<'a>(&'a mut String);",
            "impl Drop for Holder<'_> {fn drop(&mut self){self.0.clear()}}",
            "fn f(s:&mut String,t:&mut String,c:bool){",
            "let mut p=(K,K,Holder(s));",
        ]
        for action in [
            "drop(p.0);",
            "if c {drop(p.0)}else{drop(p.1)}",
            "if c {drop(p.0)}",
        ]:
            for point, body, blocked in [
                ("live", [], True),
                # Taking or overwriting only the field keeps the
                # reference region in the tuple live on this compiler.
                ("field consumed", ["drop(p.2);"], True),
                ("replaced", ["p=(K,K,Holder(t));"], False),
                ("field consumed on one path", ["if c {drop(p.2)}"], True),
                ("field assigned", ["p.2=Holder(t);"], True),
                ("left scope", ["}"], False),
            ]:
                inserted = "s.clear();"
                src = sep.join(
                    [
                        *head[:-1],
                        "{" if point == "left scope" else "",
                        head[-1],
                        action,
                        *body,
                        inserted,
                        "}",
                    ]
                )
                yield (
                    "drop uses reference " + action,
                    tall,
                    point,
                    src,
                    inserted,
                    "E0499" if blocked else None,
                )


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        results = list(pool.map(check, trials()))
    errors = [r for r in results if not r["ok"]]
    print(
        len(results),
        Counter(r["observed"][0][0] if r["observed"] else "ok" for r in results),
        len(errors),
        "unexpected",
        errors[:1],
    )
    (Path(sys.argv[1]) / "product-probes.json").write_text(
        json.dumps(results, indent=1) + "\n"
    )
    assert not errors
