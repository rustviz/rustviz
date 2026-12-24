"""Independent one-use controls. All inputs compile to metadata only.

Use arm_controls.py OUT SCRATCH [branch] from the worktree. Diagnostics
must point to the new expression or its conflict, and have the exact code.
"""

import json, subprocess, sys
from pathlib import Path

out, scratch = map(Path, sys.argv[1:3])
tests = Path("rustviz-plugin/tests")
scratch.mkdir(exist_ok=True, parents=True)
branch = "branch" in sys.argv[3:]
results = []


def check(name, src, old, new, expected=None):
    assert src.count(old) == 1, (name, old)
    text = src.replace(old, new)
    path = scratch / (name + ".rs")
    path.write_text(text)
    start = src.index(old)
    p = subprocess.run(
        [
            "rustc",
            "--edition=2024",
            "--crate-type=lib",
            "--emit=metadata",
            "--error-format=json",
            "-A",
            "warnings",
            "--out-dir",
            scratch,
            path,
        ],
        capture_output=True,
        text=True,
    )
    errors = []
    for line in p.stderr.splitlines():
        x = json.loads(line)
        if x["level"] != "error" or not x.get("code"):
            continue
        spans = [
            (
                r["line_start"],
                r["column_start"],
                r["line_end"],
                r["column_end"],
                r["label"],
            )
            for r in x["spans"]
        ]
        assert any(start <= r["byte_start"] < start + len(new) for r in x["spans"]), (
            name,
            x["spans"],
        )
        errors.append(dict(code=x["code"]["code"], spans=spans))
    results.append(
        dict(test=name, source=text, errors=errors, accepted=p.returncode == 0)
    )
    if p.returncode == 0:
        assert not expected, name
    else:
        assert expected and {x["code"] for x in errors} == {expected}, (
            name,
            p.stderr[:340],
        )


def ends():
    src = (
        tests / "inline/label_breaks_labelled_block_left_from_a_loop_inside_it.rs"
    ).read_text()
    for where, mark, replacement, code in [
        ("before", "drop(name);", "let _ = &name; drop(name);", None),
        ("after", "drop(name);", "drop(name); let _ = &name;", "E0382"),
        ("joined", 'println!("end");', 'let _ = &name; println!("end");', "E0382"),
        ("break", "break 'all;", "let _ = &name; break 'all;", None),
    ]:
        check("label_" + where, src, mark, replacement, code)

    src = """fn look(_: &i32) -> bool { true }
fn test(a: bool) {
    let mut e = 0;
    let r = &e;
    if a {
    } else if look(r) {
    } else {
    }
    println!("{}", e);
}
"""
    check("before_fork", src, "if a {", "e=1; if a {", "E0506")
    check("first_arm", src, "if a {", "if a { e=1;")
    check("before_last_use", src, "look(r)", "{ e=1; look(r) }", "E0506")
    check("after_last_use", src, "look(r) {", "look(r) { e=1;")
    check("after_arms", src, "println!", "e=1; println!")

    for first in (True, False):
        arms = ['Some(s) => println!("{}", s),', 'None => println!("none"),']
        src = (
            "fn f(mut opt: Option<String>) {\n    match &opt {\n        "
            + "\n        ".join(arms if first else reversed(arms))
            + "\n    }\n}\n"
        )
        for i, arm in enumerate(arms):
            check(
                f"order_{int(first)}_arm_{i}",
                src,
                arm,
                arm.replace("=> ", "=> { opt=None; ").rstrip(",") + " },",
                "E0506" if i == 0 else None,
            )

    src = (tests / "rare/ways_into_an_exit.rs").read_text()
    for j, fn in enumerate(["earlier", "later"]):
        a = src.index("fn " + fn)
        b = src.index("\n}", a)
        part = src[a:b]
        for i, anchor in enumerate(
            ["let _guard = Guard(&mut value);", "value.push('A');", "\n    value"]
        ):
            insert = " value.clear();"
            check(
                f"guard_{j}_way_{i}",
                src,
                part,
                part.replace(
                    anchor, anchor + insert if i != 2 else "\n   " + insert + anchor
                ),
                "E0499" if i == 0 else None,
            )
    check(
        "after_clear",
        src,
        "s.clear();\n    }",
        "s.clear(); dbg!(value);\n    }",
        "E0502",
    )
    check("before_clear", src, "s.clear();\n    }", "dbg!(value); s.clear();\n    }")


def entrances():
    for first in (True, False):
        arms = ["c = &y;", 'println!("{}", c);']
        src = (
            "fn test(flag:bool) {\n    let y = 9;\n    let mut x = 8;\n    let mut c = &x;\n    if flag {\n        "
            + "\n    } else {\n        ".join(arms if first else reversed(arms))
            + "\n    }\n}\n"
        )
        for i, arm in enumerate(arms):
            check(
                f"entrance_{int(first)}_way_{i}",
                src,
                arm,
                "x=1; " + arm,
                "E0506" if i else None,
            )
            check(f"exit_{int(first)}_way_{i}", src, arm, arm + " x=1;")

    for wrapped in (True, False):
        arm = "r = &mut s;"
        if wrapped:
            arm = "{ " + arm + " }"
        src = (
            """fn test(cond: bool) {
    let mut s = String::from("a");
    let mut other = String::from("b");
    let mut r = &mut other;
    if cond {
        """
            + arm
            + """
    } else {
        drop(s);
    }
    r.push_str("!");
}
"""
        )
        for before in (True, False):
            op = "s.clear();"
            check(
                f"block_{int(wrapped)}_before_{int(before)}",
                src,
                arm,
                (op + arm if before else arm + op),
                None if before else "E0499",
            )

    src = (tests / "learner/box_list_push_front.rs").read_text()
    arm = "List::Cons(value, Box::new(self))"
    check("box_before", src, arm, f"let _ = &self; {arm}")
    check("box_after", src, arm, f"let list = {arm}; let _ = &self; list", "E0382")
    src = (tests / "aggregate_operand_loans_1657.rs").read_text()
    marker = "{ b = 2; &b },"
    check("array_before", src, marker, "{ b = 2; b = 3; &b },")
    check(
        "array_after",
        src,
        marker + "\n        p,",
        marker + "\n        { b = 3; p },",
        "E0506",
    )


if __name__ == "__main__":
    entrances() if branch else ends()
    dest = "entrance-controls.json" if branch else "arm-controls.json"
    out.mkdir(exist_ok=True, parents=True)
    (out / dest).write_text(json.dumps(results, indent=2, sort_keys=True) + "\n")
    print(dest, len(results), "accepted", sum(x["accepted"] for x in results))
