"""What the continuation can change. All programs are checked as metadata."""

from pathlib import Path
import json, sys, tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reader_errors as reader

out = []


def check(name, src, use, expected, where="at use", branch=None):
    assert src.count("INSERT") == 1
    ln = src[: src.index("INSERT")].count("\n") + 1
    trials = []
    for kind, probe, diagnostic in [
        ("original", "", None),
        ("straight", use, expected),
        ("branch", "if false { " + use + " loop {} }", branch),
    ]:
        program = src.replace("INSERT", probe)
        rc, _, errors = reader.run(program, "2021", td, name + "_" + kind)
        status = reader.diagnostic(rc, errors, ln)
        trials.append(dict(kind=kind, diagnosis=status, errors=errors))
        if diagnostic:
            assert status["where"] == where and diagnostic in status["codes"], (
                name,
                trials,
            )
        else:
            assert rc == 0, (name, trials)
    out.append(dict(test=name, src=src, use=use, line=ln, trials=trials))


with tempfile.TemporaryDirectory() as td:
    check(
        "use_of_reference",
        """fn f() {
    let s = String::new();
    let vr = &s;
    drop(s);
    INSERT
}""",
        "let _ = vr.len();",
        "E0505",
        "across previous conflict",
        "E0505",
    )
    check(
        "read_after_move",
        """fn f() {
    let s = String::new();
    drop(s);
    INSERT
}""",
        "let _ = &s;",
        "E0382",
        branch="E0382",
    )
    mutable = """fn f() {
    let mut s = String::new();
    let r = &mut s;
    INSERT
    r.clear();
}"""
    check("read_lent", mutable, "let _ = &s;", "E0502")
    check("move_lent", mutable, "drop(s);", "E0505")
    reserving = """fn f() {
    let mut items = vec![0];
    items.push({
        INSERT
        1
    });
}"""
    check("read_during_arguments", reserving, "let _ = items.len();", None)
    check(
        "change_during_arguments",
        reserving,
        "items.clear();",
        "E0499",
    )
    tie = """fn pick<'a,'b>(x:&'a str,_y:&'a str)->&'a str { x }
fn f() {
    let a = String::new();
    let b = String::new();
    let r = pick(&a,&b);
    INSERT
    let _ = r.len();
}"""
    for suffix, src, second in [
        ("same", tie, "E0505"),
        ("independent", tie.replace("_y:&'a", "_y:&'b"), None),
    ]:
        check("first_" + suffix, src, "drop(a);", "E0505")
        check("second_" + suffix, src, "drop(b);", second)
    check(
        "maybe_assigned",
        """fn f(flag: bool) {
    let s: String;
    if flag { s = String::new(); }
    INSERT
}""",
        "s = String::new();",
        "E0384",
        branch="E0384",
    )
    check(
        "unassigned",
        """fn f() {
    let s: String;
    INSERT
}""",
        "s = String::new();",
        None,
    )
print(json.dumps(out, indent=2))
