"""Compiler controls for conditions enclosing a written operand or a receipt."""

import sys, os, json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path("core.artifacts/tools").resolve()))
from operand_probes import check


def cases():
    for kind, argument, ret, zero, result in [
        ("Option", "Option<String>", "Option<()>", "Some(())", "Some"),
        ("Result", "Result<String,u8>", "Result<(),u8>", "Ok(())", "Ok::<_,u8>"),
    ]:
        for depth in [1, 2, 3]:
            for guarded in [True, False]:
                start, finish = ("if yes {", "}") if guarded else ("", "")
                rhs = "input?"
                for i in range(depth - 1):
                    rhs = f"{result}({rhs})?"
                base = f"fn test(input:{argument}, yes:bool) -> {ret} {{ let name:String; @a {start} name={rhs}; @b {finish} @c {zero} }}"
                yield f"{kind} {depth} guarded {guarded}", base, {
                    "a": "E0381",
                    "b": None,
                    "c": "E0381" if guarded else None,
                }
    for test in ["assert", "debug_assert"]:
        for gate in ["", "yes || ", "yes && "]:
            code = f"fn test(yes:bool){{let name:String; @a {test}!({gate}{{name=String::new(); @b true}}); @c }}"
            yield test + " " + gate, code, {
                "a": "E0381",
                "b": None,
                "c": (
                    "E0381" if gate == "yes || " or test.startswith("debug") else None
                ),
            }
        code = f'fn test(yes:bool){{let name:String; @a {test}!(yes,"{{}}",{{name=String::new();@b true}}); @c}}'
        yield test + " message", code, {"a": "E0381", "b": None, "c": "E0381"}


def jobs():
    for case, src, points in cases():
        for tall in [False, True]:
            for name, error in list(points.items()) + [("unchanged", None)]:
                text = src.replace(";", ";\n").replace("?", "\n?") if tall else src
                inserted = "let _check=&name;" if name in points else ""
                for p in points:
                    text = text.replace("@" + p, inserted if p == name else "")
                yield case, tall, name, text, inserted, error


with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as workers:
    answers = list(workers.map(check, jobs()))
wrong = [a for a in answers if not a["ok"]]
print(
    "question",
    len(answers),
    "refused",
    sum(bool(a["observed"]) for a in answers),
    "mismatch",
    len(wrong),
)
for r in wrong[:6]:
    print(r["case"], r["point"], r["observed"])
Path(sys.argv[1]).write_text(json.dumps(answers, ensure_ascii=False, indent=1) + "\n")
assert not wrong
