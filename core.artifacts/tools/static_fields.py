"""Test permissions for the value of a static and individual fields.

Make a separate compiler input per access. The raw address controls
for mutable statics avoid creating references to mutable statics.
"""

from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json, sys, os

sys.path.insert(0, str(Path(__file__).parent))
from operand_probes import check


def probes():
    for is_mut in (False, True):
        for ty, value, fields in [
            (
                "Row",
                "Row { count:3, label:String::new() }",
                [
                    ("", False, "Row { count:2, label:String::new() }"),
                    (".count", True, "8"),
                    (".label", False, "String::new()"),
                ],
            ),
            ("Pt", "Pt { x:0, y:0 }", [(".x", True, "1"), (".y", True, "1")]),
            ("Vec<String>", "Vec::new()", [("", False, "Vec::new()")]),
            (
                "(u8,String)",
                "(0,String::new())",
                [(".0", True, "7"), (".1", False, "String::new()")],
            ),
            ("u32", "0", [("", True, "2")]),
            ("&'static str", '"a"', [("", True, '"b"')]),
        ]:
            for suffix, copy, other in fields:
                place = "T" + suffix
                ops = [
                    ("base", "", None),
                    ("move", f"drop({place});", None if copy else "E0507"),
                    ("assign", f"{place}={other};", None if is_mut else "E0594"),
                ]
                if is_mut:
                    ops += [("address", f"let _r=&raw mut {place};", None)]
                else:
                    ops += [
                        ("borrow", f"let _r=&{place};", None),
                        ("mut", f"let _r=&mut {place};", "E0596"),
                        (
                            "under loan",
                            f"let r=&{place}; drop({place}); drop(r);",
                            None if copy else "E0507",
                        ),
                    ]
                for tall in (False, True):
                    for op, line, code in ops:
                        kw = "static mut" if is_mut else "static"
                        src = ("\n" if tall else " ").join(
                            [
                                "struct Pt { x:i32, y:i32 }",
                                "struct Row { count:u32, label:String }",
                                f"{kw} T:{ty}={value};",
                                "fn f() { unsafe {",
                                line,
                                "} }",
                            ]
                        )
                        yield f"{kw} {ty}{suffix}", tall, op, src, line, code


def compare(records):
    for row in records:
        if not row["is_static_item"]:
            continue
        op = row["question"]
        name = row["place"]
        root = name.split(".")[0]
        actual = [x.replace("’", "'") for x in row["header"]["items"]]
        expected = (
            f"{name} can't be moved out of a static."
            if op == "move"
            else f"{root} is a static, so you can't reassign {name} or borrow it mutably."
        )
        code = dict(move="E0507", mut="E0596", assign="E0594")[op]
        assert (
            expected in actual
            and row["rustc_codes"] == [code]
            and row["rustc_where"] == "here"
        ), row
        assert expected not in [x.replace("can't", "can") for x in actual]
        yield op


if __name__ == "__main__":
    out = Path(sys.argv[1])
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        data = list(pool.map(check, probes()))
    (out / "field-probes.json").write_text(json.dumps(data, indent=1) + "\n")
    errors = [r for r in data if not r["ok"]]
    print(
        "static fields",
        len(data),
        "accepted",
        sum(not r["observed"] for r in data),
        "errors",
        len(errors),
        str(errors[:1])[:300],
    )
    assert not errors
    print(
        "classified by header and refusal",
        Counter(compare(map(json.loads, open(out / "permissions/found.jsonl")))),
    )
