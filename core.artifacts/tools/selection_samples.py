"""Generate guard, subsequent candidate and loop examples for operations.py.
Use a sibling directory for results. Pass the original pairs sources.json
as the second argument to include both p3_5 spellings verbatim.
"""

import argparse
import itertools
import json
from pathlib import Path


def save(root, files, key, text):
    p = root / (key + ".rs")
    assert key not in files
    p.write_text(text)
    files[key] = str(p.resolve())


def guards(root, pairs):
    files = {k: v for k, v in json.load(pairs.open()).items() if k.startswith("p3_5")}
    for binding, inspect in [
        ("Some(s)", "s.len() < n"),
        ("Some(ref s)", "s.len() < n"),
        ("None", "n > 2"),
        ("Some(_)", "n > 2"),
    ]:
        for g, stmt in itertools.product(
            [
                "",
                " if " + inspect,
                " if n == 2 && " + inspect,
                " if n == 2 || " + inspect,
            ],
            ["break", "continue", "return", "return drop(n)"],
        ):
            id = "arm_" + str(len(files))
            src = f"""fn use_first(items:Vec<Option<String>>,n:usize) {{
    for x in items {{
        match x {{
            {binding}{g} => {{
                {stmt};
            }}
            _ => {{}}
        }}
        drop(n);
    }}
}}
"""
            save(root, files, id, src)
    for g, stmt in itertools.product(
        ["", " if a.is_empty()", " if !a.is_empty() && v", " if v || a.is_empty()"],
        ["break", "continue", "return"],
    ):
        id = "or_" + str(len(files))
        src = f"""fn choose(items:Vec<Result<String,String>>,v:bool) {{
    for x in items {{
        match x {{
            Ok(a) | Err(a){g} => {{
                {stmt};
            }}
            _ => {{}}
        }}
    }}
}}
"""
        save(root, files, id, src)
    return files


def extension(root, pairs):
    files = {}
    for what, ty, alternatives in [
        ("bool", "bool", ["false", "true", "_"]),
        ("constant", "i32", ["1", "2..=4", "_"]),
        ("empty", "Option<String>", ["None", "Some(_)", "_"]),
        ("named", "Option<String>", ["Some(t)", "None", "_"]),
        ("res", "Result<String,String>", ["Ok(t)", "Err(t)", "_"]),
        (
            "parts",
            "Result<(String, i32),String>",
            ["Ok((s, 2))", "Ok(_)", "Err(_)", "_"],
        ),
        ("variants", "Result<String,String>", ["Ok(t) | Err(t)", "_"]),
        ("all", "String", ["_"]),
        ("unit", "()", ["_"]),
    ]:
        for i, pat in enumerate(alternatives):
            for j, guard in enumerate(
                [
                    "",
                    " if flag",
                    " if !flag",
                    " if !flag && n > 1",
                    " if n > 1 || flag",
                    " if let Some(_) = pick",
                    " if flag && let Some(_) = pick",
                ]
            ):
                for finish, stmt in [
                    ("jumper", "continue;"),
                    ("tail", "continue"),
                    ("leave", "break;"),
                    ("exit", "return;"),
                ]:
                    arms = ["            " + q + " => {}" for q in alternatives[:i]]
                    arms.append(
                        "            "
                        + pat
                        + guard
                        + " => {\n                "
                        + stmt
                        + "\n            }"
                    )
                    arms.append("            _ => {}")
                    src = "\n".join(
                        [
                            f"fn check(input:Vec<{ty}>,flag:bool,n:i32,pick:Option<i32>) {{",
                            "    for x in input {",
                            "        match x {",
                            *arms,
                            "        }",
                            "        drop(n);",
                            "    }",
                            "}",
                            "",
                        ]
                    )
                    save(root, files, f"{what}_{i}_{j}_{finish}", src)
    for what, test in [
        ("cond", "if flag"),
        ("not", "if !flag"),
        ("rhs", "if flag && x.is_some()"),
        ("alt", "if flag || x.is_some()"),
        ("test", "if let Some(y) = x"),
    ]:
        for side in (0, 1):
            for stmt in ["continue", "break", "return"]:
                jump = "\n            " + stmt + ";\n        "
                save(
                    root,
                    files,
                    f"bool_{what}_{side}_{stmt}",
                    f"""fn take(input:Vec<Option<String>>,flag:bool) {{
    for x in input {{
        {test} {{{'' if side else jump}}} else {{{jump if side else ''}}}
        drop(flag);
    }}
}}
""",
                )
    return files


def success(root, pairs):
    files = {}
    for k, arms in dict(
        same=["None", "Some(x) if x.is_empty()", "Some(_)"],
        bound=["None", "Some(x) if x.is_empty()", "Some(t)"],
        sibling=["Some(x) if x.is_empty()", "Some(_)", "None"],
        reverse=["Some(x) if x.is_empty()", "None", "Some(_)"],
        wildcard=["Some(x) if x.is_empty()", "_"],
        other=["None", "Some(_) if flag", "_"],
        double=["Some(x) if x.len()==1", "Some(y) if y.is_empty()", "Some(_)", "None"],
        nofield=["None if flag", "Some(_)", "None"],
        empty=["None if flag", "None", "Some(_)"],
        union=["Some(_) | None"],
        later=["Some(t) if !flag || t.len()==3", "None | Some(_)"],
        alls=["t if t.is_some()", "t"],
        lone=["_"],
        yes=["Some(x) if (x.is_empty())", "None", "_"],
        cond=["None if (flag)", "Some(_)", "_"],
        group=["x if let Some(ref t) = x && !t.is_empty()", "_"],
    ).items():
        for i, target in enumerate(arms):
            for b, stmt in enumerate(["continue;", "continue", "break;", "return;"]):
                for m, otherwise in enumerate(["{}", "drop(flag),", "continue,"]):

                    def lines():
                        yield "fn check(input: Vec<Option<String>>,flag:bool){"
                        yield "    for value in input {"
                        yield "        match value {"
                        for j, pat in enumerate(arms):
                            if i == j:
                                yield f"            {pat} => {{"
                                yield "                " + stmt
                                yield "            }"
                            else:
                                yield f"            {pat} => {otherwise}"
                        yield "        }"
                        yield "        drop(flag);"
                        yield "    }"
                        yield "}"

                    f = f"{k}_{i}_{m}_{b}"
                    save(root, files, f, "\n".join(lines()) + "\n")
    return files


def loops(root, pairs):
    files = {}
    for k, body in {
        "test": "if flag {\n                <jump>\n            }",
        "both": "if n > 0 && flag {\n                <jump>\n            } else { continue; }",
        "either": "if !flag || n == 2 && m != 1 { } else {\n                <jump>\n            }",
        "bind": "if let Some(x) = t {\n                <jump>\n            }",
        "store": "match t { Some(q) => {\n                <jump>\n            }, None=> {} }",
        "empty": "match t { None => {}, Some(_) => {\n                <jump>\n            } }",
        "myguard": "match t { Some(y) if y > n => {\n                <jump>\n            }, _=> {} }",
        "case": "match t { Some(1) => {}, Some(2) => {\n                <jump>\n            }, _ =>{} }",
        "wild": "match t { Some(1) => {}, Some(2) => {}, _ => {\n                <jump>\n            }}",
        "single": "match t { _ => {\n                <jump>\n            }}",
        "statement": "let _a = flag;\n        <jump>",
        "nested": "match t { Some(y) if y == n => { if flag {\n                <jump>\n            } }, None=>{}, _=>{} }",
        "last": "match flag { true if n > 0=>{}, true => {}, _ => {\n                <jump>\n            } }",
    }.items():
        for i, each in enumerate(
            ("loop", "while flag", "while let Some(m) = t", "'l: loop")
        ):
            for j, stmt in enumerate(["continue;", "continue", "break;", "return;"]):
                for m, end in enumerate(["", "        drop(n);"]):
                    src = "\n".join(
                        [
                            "fn check(t:Option<u32>,flag:bool, n:u32, m:u32){",
                            "    " + each + " {",
                            "        " + body.replace("<jump>", stmt),
                            end,
                            "    }",
                            "}",
                            "",
                        ]
                    )
                    if k == "statement" and end and not stmt.endswith(";"):
                        continue
                    name = f"{k}_{i}_{m}_{j}"
                    save(root, files, name, src)
    return files


def alternatives(root, pairs):
    files = {}
    for i, pat in enumerate(
        (
            "E::A(t) | E::B(t)",
            "E::A(_) | E::B(_)",
            "E::A(_) | E::B(_) | E::C",
            "E::B(_) | E::A(_) | E::C",
        )
    ):
        for j, guard in enumerate(
            ["", " if yes", " if !yes && some", " if yes || some"]
        ):
            for l, extra in enumerate(
                [
                    "",
                    "E::C => {}",
                    "E::A(t) | E::B(t) if yes => {}",
                    "E::D if !yes => {}",
                ]
            ):
                for k, last in enumerate(
                    ["_", "E::D", "E::C | E::D", "E::A(_) | E::B(_) | E::C | E::D"]
                ):
                    tail = "" if k in [0, 3] else "_ => {}"
                    text = f"""enum E {{ A(String), B(String), C, D }}

fn check(input: Vec<E>, yes:bool, some:bool) {{
    for x in input {{
        match x {{
            {pat}{guard} => {{}}
            {extra}
            {last} => {{
                continue;
            }}
            {tail}
        }}
        drop(some);
    }}
}}
"""
                    save(root, files, f"or_{i}_{j}_{l}_{k}", text)
    return files


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path)
    p.add_argument("pairs", type=Path)
    args = p.parse_args()
    for generate in (guards, extension, success, loops, alternatives):
        root = args.out / generate.__name__
        root.mkdir(parents=True, exist_ok=True)
        files = generate(root, args.pairs)
        (root / "sources.json").write_text(json.dumps(files, indent=2) + "\n")
        print(root, len(files))


if __name__ == "__main__":
    main()
