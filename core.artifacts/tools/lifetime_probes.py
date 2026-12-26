"""Insert uses discriminating lifetimes from the current reference values."""

import json, os, sys
from concurrent.futures import ThreadPoolExecutor
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from operand_probes import check


def trials():
    head = "fn f(mut a:String,mut b:String,mut c:String){"
    for tall in (False, True):
        sep = "\n" if tall else " "
        for mutable in (False, True):
            loan = "&mut " if mutable else "&"
            for same in (False, True):
                for case in ("binding", "field"):
                    s = "s" if case == "binding" else "s.0"
                    start = "let mut s=" + (
                        loan + "a;" if case == "binding" else "(" + loan + "a,);"
                    )
                    write = (
                        (s + "=" + loan + "b;")
                        if same
                        else start.replace(loan + "a", loan + "b")
                    )
                    base = [
                        head,
                        start,
                        "let h=" + s + ";",
                        write,
                        "let _=h.len();",
                        "}",
                    ]
                    for point in (0, 1, 2):
                        for place in ("a", "b", "c"):
                            for read in (False, True):
                                trial = (
                                    "let read=&" + place + ";"
                                    if read
                                    else place + ".clear();"
                                )
                                statements = base.copy()
                                statements.insert(point + 3, trial)
                                live = (point < 2 and place == "a") or (
                                    place == "b" and same and point == 1
                                )
                                refusal = None
                                if live and mutable:
                                    refusal = "E0502" if read else "E0499"
                                if live and not mutable and not read:
                                    refusal = "E0502"
                                yield (
                                    case + (" rewrite" if same else " shadow"),
                                    tall,
                                    point,
                                    sep.join(statements),
                                    trial,
                                    refusal,
                                )
                    both = "let pair=(" + loan + "*h," + loan + "*" + s + ");"
                    yield (
                        case + " both usable",
                        tall,
                        1,
                        sep.join(base[:4] + [both, "drop(pair);", "}"]),
                        both,
                        None,
                    )

        for kind, make, moved, use, live in [
            ("tuple", "let p=(&mut a,7);", "drop(p.0);", "let z=p.1;", True),
            ("field write", "let mut p=(&mut a,7);", "drop(p.0);", "p.1=4;", True),
            (
                "sibling first",
                "let p=(&mut a,7); let k=p.1;",
                "drop(p.0);",
                "let z=k;",
                False,
            ),
            ("whole move", "let p=(&mut a,7);", "drop(p);", "let z=2;", False),
            (
                "named",
                "struct S<'a>{r:&'a mut String,k:u32} let p=S{r:&mut a,k:1};",
                "drop(p.r);",
                "let z=p.k;",
                True,
            ),
            (
                "other reference",
                "let p=(&mut a,&mut b);",
                "drop(p.0);",
                "p.1.clear();",
                True,
            ),
        ]:
            for point in (0, 1, 2):
                for place in ("a", "b", "c"):
                    for read in (False, True):
                        trial = (
                            "let trial=&" + place + ";"
                            if read
                            else "(&mut " + place + ").clear();"
                        )
                        statements = [head, make, moved, use, "}"]
                        statements.insert(2 + point, trial)
                        locked = (
                            place == "a" and (point == 0 or point == 1 and live)
                        ) or (place == "b" and point < 2 and kind == "other reference")
                        refusal = ("E0502" if read else "E0499") if locked else None
                        yield (kind, tall, point, sep.join(statements), trial, refusal)


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rows = list(pool.map(check, trials()))
    (Path(sys.argv[1]) / "lifetime-probes.json").write_text(
        json.dumps(rows, indent=1) + "\n"
    )
    errors = [r for r in rows if not r["ok"]]
    print(
        len(rows),
        Counter(r["observed"][0][0] if r["observed"] else "ok" for r in rows),
        len(errors),
        "unexpected",
        errors[:1],
    )
    assert not errors
