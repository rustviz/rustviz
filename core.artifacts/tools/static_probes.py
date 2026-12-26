"""Check mutable access, assignment and moving from static and const items."""

import json, os, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from operand_probes import check


def trials():
    for ty, value, copy in [
        ("String", "String::new()", False),
        ("Option<String>", "Some(String::new())", False),
        ("(String,usize)", "(String::new(),1)", False),
        ("[String;1]", "[String::new()]", False),
        ("usize", "42", True),
        ("Option<usize>", "Some(42)", True),
        ("&'static str", '"hi"', True),
        ("&'static String", "&BASE", True),
        ("[u32;2]", "[1,2]", True),
    ]:
        for scope in ["static", "const", "associated"]:
            decl = (
                f"const ITEM:{ty}={value};"
                if scope != "static"
                else f"static ITEM:{ty}={value};"
            )
            key = "ITEM"
            if scope == "associated":
                decl = "struct S; impl S { " + decl + " }"
                key = "S::ITEM"
            controls = [
                ("base", "", None),
                ("shared", f"let _r=&{key};", None),
                (
                    "repeat",
                    f"drop({key}); drop({key});",
                    "E0507" if scope == "static" and not copy else None,
                ),
                (
                    "return",
                    f"let _r=|| -> {ty} {{ {key} }};",
                    "E0507" if scope == "static" and not copy else None,
                ),
            ]
            if scope == "static":
                controls.extend(
                    [
                        ("mut", f"let _r=&mut {key};", "E0596"),
                        ("assign", f"{key}={value};", "E0594"),
                    ]
                )
            for tall in (False, True):
                for method, edit, code in controls:
                    src = ("\n" if tall else " ").join(
                        [
                            "static BASE:String=String::new();",
                            decl,
                            "fn use_it(){",
                            edit,
                            "}",
                        ]
                    )
                    yield scope + "/" + ty, tall, method, src, edit, code


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        data = list(pool.map(check, trials()))
    (Path(sys.argv[1]) / "static-probes.json").write_text(
        json.dumps(data, indent=1) + "\n"
    )
    errors = [r for r in data if not r["ok"]]
    print(
        "static probes",
        len(data),
        "accepted",
        sum(not r["observed"] for r in data),
        "errors",
        len(errors),
        str(errors[:1])[:340],
    )
    if errors:
        sys.exit(1)
