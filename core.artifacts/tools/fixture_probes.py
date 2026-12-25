"""Rustc insertions on the old fixtures that changed under per-expression certainty.

Get the sources from the test suite, as compiled by the plugin tests.
The braced variants introduce an insertion point around a single operand.
Compile an unmodified variant alongside every insertion. Match diagnostic
code and primary span, not just a nonzero process exit.
"""

from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
import os, json, sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from operand_probes import check


def samples():
    root = Path("rustviz-plugin/tests")

    def source(name):
        return (root / (name + ".rs")).read_text()

    r = source("inline/skipped_moves_return_leaves_above_both_moves")
    for var in ("x", "y"):
        r = r.replace("{ " + var + " }", "{ let sent = " + var + "; sent }")
    yield "two breaks above two moves", r, [
        ("first reached", "let sent = x;", "let _ = &x;", False, None),
        ("first transferred", "let sent = x;", "let _ = &x;", True, "E0382"),
        ("other still here", "let sent = x;", "let _ = &y;", True, None),
        ("second reached", "let sent = y;", "let _ = &y;", False, None),
        ("second transferred", "let sent = y;", "let _ = &y;", True, "E0382"),
        ("first still here", "let sent = y;", "let _ = &x;", True, None),
        ("return before both", "return;", "let _ = (&x,&y);", False, None),
        ("joined first", "drop(v);", "let _ = &x;", False, "E0382"),
        ("joined second", "drop(v);", "let _ = &y;", False, "E0382"),
        ("joined v", "drop(v);", "let _ = &v;", False, None),
    ]
    r = source("rv3_1916_same_row_assignment")
    yield "after either of two writes", r, [
        ("before first", "s = String::new();", "let _ = &s;", False, "E0382"),
        ("between", "s = String::new();", "let _ = &s;", True, None),
        ("before second", 's = String::from("hey");', "let _ = &s;", False, None),
        ("after second", 's = String::from("hey");', "let _ = &s;", True, None),
    ]
    r = source("edition2024/join_write_review").split("pub fn nested")[0]
    first = "s = String::new();"
    yield "replacement after let chain", r, [
        ("selected and restored", "s = x;", "let _ = &s;", True, None),
        ("at replacement", first, "let _ = &s;", False, "E0382"),
        ("after replacement", first, "let _ = &s;", True, None),
        ("paths meet", "true };", "let _ = &s;", True, "E0382"),
    ]
    r = source("arm_value_after_early_exit_1501").split("fn second")[0]
    r = r[r.index("fn first(") :]
    yield "return before move", r, [
        ("inside return", "return 1;", "let _ = s.len();", False, None),
        ("before return on other path", "t.len()", "let _ = s.len();", False, "E0382"),
        ("holder on other path", "t.len()", "let _ = t.len();", False, None),
    ]
    r = source("rare/ways_into_an_exit")
    yield "two exits", r, [
        ("before last read", "if stop {", "s.clear();", True, "E0502"),
        ("earlier exit", "read(r); return;", "let _ = &value;", False, None),
        ("after last read", "return;", "s.clear();", False, None),
        ("continuing exit", "    s.clear();\n}", 's.push_str("!");', False, None),
    ]
    r = source("arm_binding_value_1327")
    r = r[r.index("fn if_let_ref_default") : r.index("fn mut_ref")].replace(
        "let s2 =", "let mut s2 ="
    )
    yield "two loans until the value is read", r, [
        ("selected x2", "{ x2 }", "s2.clear();", True, "E0502"),
        ("selected d2", "{ d2 }", "s2.clear();", True, "E0502"),
        ("at join", 'println!("{}", r2);', "s2.clear();", False, "E0502"),
        ("after read", 'println!("{}", r2);', "s2.clear();", True, None),
    ]
    r = source(
        "inline/shadow_identity_a_later_let_in_a_guard_shadows_the_previous_link_first"
    )
    r = r.replace("x > 0", "{ x > 0 }").replace("=> drop(x),", "=> { drop(x); },")
    yield "move after successful guard", r, [
        ("before choice", "{ x > 0 }", "let _ = &a;", True, None),
        ("success", "c => {", "let _ = &a;", True, "E0382"),
        ("check copied x", "c => {", "let _: i32 = x;", True, None),
        ("fallthrough", "_ => {", "let _ = &a;", True, None),
        ("outer x", "_ => {", "let _: u32 = x;", True, None),
    ]
    r = Path("core.artifacts/debate/programs/arrows.rs").read_text()
    yield "copy in nested choice", r, [
        (place, "sink(x, y);", "let _: (u8,u8) = (x,y);", place == "after", None)
        for place in ("before", "after")
    ]
    r = source("rare/argument_of_failing_operation")
    r = r[r.index("pub fn explicit") : r.index("pub fn after")]
    yield "macro versus braced false path", r, [
        ("on failure", "drop(s); panic!", "let _ = &s;", False, None),
        (
            "after failure operand",
            'panic!("rejected"); }',
            "let _ = &s;",
            False,
            "E0382",
        ),
        ("on continuation", "drop(s);\n}\npub fn separate", "let _ = &s;", False, None),
        ("after formatted operand", 'assert!(ok, "{}", s);', "let _ = &s;", True, None),
        ("in debug argument", "{ drop(s); ok }", "let _ = &s;", True, "E0382"),
    ]

    for ty, pat in [
        ("Result<String,String>", "Ok"),
        ("Result<String,String>", "Err"),
        ("Option<String>", "Some"),
    ]:
        r = (
            "fn f(x: "
            + ty
            + ") { let value = std::hint::black_box(x); if let "
            + pat
            + "(item) = value { drop(item); } else { /* other */ } /* join */ }"
        )
        yield "scrutinee " + pat, r, [
            ("before choice", "if let", "let _ = &value;", False, None),
            ("payload transferred", "drop(item);", "let _ = &value;", False, "E0382"),
            ("payload owned", "drop(item);", "let _ = &item;", False, None),
            ("other variant", "/* other */", "let _ = &value;", True, None),
            ("after choice", "/* join */", "let _ = &value;", True, "E0382"),
        ]
    yield "different early exits", "fn f(a: Option<()>, b: Option<String>) -> Option<()> { a?; b?; Some(()) }", [
        ("before first", "a?;", "let _ = &b;", False, None),
        ("before second", "b?;", "let _ = &b;", False, None),
        ("after second", "b?;", "let _ = &b;", True, "E0382"),
    ]
    r = source("rare/two_ways_out")
    yield "test and selected arm", r, [
        ("before test", "if line[i]", "let _ = seats.len();", False, "E0502"),
        ("true edge", "return false;", "let _ = seats.len();", False, None),
        ("false edge", "line[i] = true;", "let _ = seats.len();", False, "E0502"),
        ("after last use", "line[i] = true;", "let _ = seats.len();", True, None),
    ]

    r = source("field_until_new_target").replace(
        "let tracks = vec!", "let mut tracks = vec!"
    )
    yield "two loans of tracks on the test", r, [
        ("before comparison", "if tracks[1]", "tracks.clear();", False, "E0502"),
        ("before reassignment", "best = &tracks[1];", "tracks.clear();", False, None),
        ("after reassignment", "best = &tracks[1];", "tracks.clear();", True, "E0502"),
        (
            "after both ways meet",
            'println!("{} {}",',
            "tracks.clear();",
            False,
            "E0502",
        ),
    ]


def jobs():
    for case, text, probes in samples():
        yield case, False, "base", text, "", None
        for name, at, op, after, code in probes:
            assert text.count(at) == 1, (case, at)
            op = "/* probe */ " + op
            assert op not in text, (case, op)
            if at.startswith("{ "):
                idx = text.index(at) + (
                    len("{ drop(s);") if at == "{ drop(s); ok }" else 1
                )
            else:
                idx = text.index(at) + (len(at) if after else 0)
            yield case, False, name, text[:idx] + " " + op + " " + text[idx:], op, code


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as p:
        answers = list(p.map(check, jobs()))
    out = Path(sys.argv[1])
    out.mkdir(exist_ok=True, parents=True)
    (out / "fixture-probes.json").write_text(json.dumps(answers, indent=2) + "\n")
    missed = [v for v in answers if not v["ok"]]
    print(
        len(answers),
        "compiles",
        sum(bool(r["observed"]) for r in answers),
        "refused",
        len(missed),
        "unexpected",
    )
    for r in missed:
        print(r["case"], r["point"], r["observed"][:2])
    assert not missed
