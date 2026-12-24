"""Check the two Box types with a compiler insertion, and the edition change.

All compilations stop at metadata. Scratch directory is retained.
"""

import json, subprocess, sys
from pathlib import Path


def controls(out, scratch):
    scratch.mkdir(exist_ok=True, parents=True)
    results = []

    def test(file, before, ins, expected, edition=2024, setup=()):
        path = Path("rustviz-plugin/tests") / (file + ".rs")
        text = path.read_text()
        for old, new in setup:
            assert text.count(old) == 1
            text = text.replace(old, new)
        code = text.splitlines()
        if before == "return answer;":
            j = code.index("    match r {")
            code[j] = "    let answer = match r {"
            k = code.index("    }", j)
            code[k : k + 1] = ["    };", "    return answer;"]
        if before == "end of main":
            assert code[-1] == "}"
            rows = [len(code) - 1]
        else:
            rows = [i for i, s in enumerate(code) if s.strip() == before]
        assert len(rows) == 1, rows
        i = rows[0]
        code.insert(i, ins)
        src = scratch / f"case{len(results)}.rs"
        src.write_text("\n".join(code) + "\n")
        p = subprocess.run(
            [
                "rustc",
                f"--edition={edition}",
                "--emit=metadata",
                "--crate-type=lib",
                "--error-format=json",
                "-A",
                "warnings",
                "--out-dir",
                str(scratch),
                str(src),
            ],
            capture_output=True,
            text=True,
        )
        errors = []
        for entry in map(json.loads, p.stderr.splitlines()):
            if entry.get("level") == "error" and entry.get("code"):
                errors.append(
                    dict(
                        code=entry["code"]["code"],
                        message=entry["message"],
                        labels=[
                            [s["line_start"], s["is_primary"], s["label"]]
                            for s in entry["spans"]
                        ],
                    )
                )
        if expected:
            assert (
                p.returncode != 0 and len(errors) == 1 and errors[0]["code"] == expected
            )
            assert any(
                line == i + 1 and primary for line, primary, _ in errors[0]["labels"]
            )
        else:
            assert not errors and p.returncode == 0, p.stderr
        results.append(
            dict(
                path=str(path),
                row=i + 1,
                before=before,
                added=ins,
                edition=edition,
                setup=setup,
                errors=errors,
            )
        )

    for path, before, field, ty in [
        (
            "rv3_issues/1763_box_in_field_move",
            "let x = h.inner.a;",
            "h.inner",
            "Box<P>",
        ),
        ("rv3_table_titles_1848", "drop(b.inner.x);", "b.inner", "Box<Pair>"),
    ]:
        test(path, before, f"let _: &{ty} = &{field};", None)
        test(path, before, f"let _: &String = &{field};", "E0308")
    for edition in [2021, 2024]:
        for use in ["drop(h);", "let _ = &h;"]:
            test(
                "closure_never_call_1562",
                'println!("{}", s6);',
                use,
                "E0382" if edition == 2021 else None,
                edition,
            )
    for insert, expected in [
        ("let _=1;", None),
        ("drop(r);", "E0382"),
        ("let _=&r;", "E0382"),
    ]:
        test(
            "inline/brief_conditions_earlier_mutable_pattern_does_not_undo_the_later_moves",
            "return answer;",
            insert,
            expected,
        )
    test("rare/condition_checked_before_cleanup", "}", "let _=&v;", "E0381")
    for macro, error in [("assert", None), ("debug_assert", "E0381")]:
        test(
            "rare/argument_of_failing_operation",
            "let x = &a[0];",
            "let n: i32; " + macro + "!({ n=1; true }); std::hint::black_box(n);",
            error,
        )
    for macro in ["assert", "assert_ne"]:
        args = "ok" if macro == "assert" else "ok, false"
        test(
            "rare/argument_of_failing_operation",
            "let x = &a[0];",
            "let z=String::new(); "
            + macro
            + "!("
            + args
            + ', "{}", { drop(z); 1 }); drop(z);',
            None,
        )
    for i in range(3):
        test("or_pattern_three_places", "end of main", f"let _ = &t.{i};", "E0382")
    it = "let total: usize = it.sum();"
    split = [
        ("let v = vec!", "let mut v = vec!"),
        ("let total: usize = v", "let it = v"),
        (".sum();", ";\n    " + it),
    ]
    for at, err in [(it, "E0502"), ("let first = &v", None)]:
        test("crfix2_iter_chain_holder", at, "v.push(String::new());", err, setup=split)
    for at, ins, err in [
        ("v.len(),", "v.push(4);", "E0499"),
        ("v.len(),", "let _ = v.len();", None),
        ('println!("{:?}", v);', "v.push(4);", None),
    ]:
        change = []
        if at == "v.len(),":
            change = [
                ("        v.len(),", "        {\n            v.len()\n        },")
            ]
            at = "v.len()"
        test("crfix2_twophase_multirow", at, ins, err, setup=change)
    for path, before, var in [
        ("reassign_same_loan_1497_1517", "let _ = h.n;", "s4"),
        (
            "inline/tooltip_restrictions_survive_invisible_successors_4",
            "match 0 {",
            "s",
        ),
    ]:
        insert = var + ".push('!');"
        test(path, before, insert, "E0499")
        if var == "s4":
            test(
                path,
                "// after use",
                insert,
                None,
                setup=[(before, before + "\n    // after use")],
            )
        else:
            test(path, "end of main", insert, None)
    (out / "scope-controls.json").write_text(json.dumps(results, indent=2) + "\n")
    print(len(results), "controls agree")


if __name__ == "__main__":
    controls(*map(Path, sys.argv[1:]))
