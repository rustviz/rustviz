"""Ask rustc which siblings, wholes and replacements may still be used."""

from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
import sys, os, json
from collections import Counter

sys.path.insert(0, str(Path(__file__).resolve().parent))
from operand_probes import check


def trials():
    for tall in (False, True):
        sep = "\n" if tall else " "
        for seq, expected in [
            (["fn f(s:String,n:u8){", "match n {_=>{},1=>drop(s),}"], {"s": "E0382"}),
            (["fn f(s:String){", "if let _=() {} else {drop(s)}"], {"s": "E0382"}),
            (["fn f(){", "let s;", "if let _=() {s=String::new();}"], {"s": "E0381"}),
            (
                ["fn f(mut p:(String,String)){", "let ((x,_)|(_,x))=p;", "drop(x);"],
                {"p": "E0382", "p.0": "E0382", "p.1": "E0382"},
            ),
            (
                [
                    "fn f(mut p:(String,String)){",
                    "let ((x,_)|(_,x))=p;",
                    "drop(x);",
                    "p.0=String::new();",
                ],
                {"p": "E0382", "p.0": None, "p.1": "E0382"},
            ),
            (
                ["fn f(p:(String,String)){", "if let _=() {} else { drop(p.0) }"],
                {"p": "E0382", "p.0": "E0382", "p.1": None},
            ),
            (
                [
                    "fn f(mut p:(String,String),c:bool){",
                    "if let _=() {if c {drop(p.0)}} else {drop(p)}",
                ],
                {"p": "E0382", "p.0": "E0382", "p.1": "E0382"},
            ),
            (
                [
                    "fn f(t:(String,String,String)){",
                    "let ((x,_,_)|(_,x,_)|(_,_,x))=t;",
                    "drop(x);",
                ],
                {s: "E0382" for s in ["t", "t.0", "t.1", "t.2"]},
            ),
        ]:
            for s, out in expected.items():
                for action in ("let test=&" + s + ";", "drop( " + s + " );"):
                    yield (
                        "checked " + s,
                        tall,
                        0,
                        sep.join(seq + [action, "}"]),
                        action,
                        out,
                    )
        for level in range(1, 4):
            first = "Option<String>"
            pat = "Some(word)"
            for j in range(level - 1):
                first = "Option<" + first + ">"
                pat = "Some(" + pat + ")"
            seq = [
                "fn f(mut p:Box<(" + first + ",String)>,c:bool){",
                "let " + pat + " = p.0 else {return};",
                "drop(word);",
            ]
            for i, tail in enumerate(
                (
                    [],
                    ["if c {drop(p.1)}"],
                    ["drop(p.1);"],
                    ["if c {drop(p.1)}", "p.1=String::new();"],
                )
            ):
                for s in ["p", "p.0", "p.1"]:
                    for action in ("let test=&" + s + ";", "drop( " + s + " );"):
                        yield (
                            "box " + s,
                            tall,
                            i,
                            sep.join(seq + tail + [action, "}"]),
                            action,
                            None if s == "p.1" and i in [0, 3] else "E0382",
                        )


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as p:
        rows = list(p.map(check, trials()))
    bad = [r for r in rows if not r["ok"]]
    print(
        "insertions",
        len(rows),
        Counter(r["expected"] for r in rows),
        len(bad),
        "unexpected",
        bad[:1],
    )
    (Path(sys.argv[1]) / "field-probes.json").write_text(
        json.dumps(rows, indent=1) + "\n"
    )
    assert not bad
