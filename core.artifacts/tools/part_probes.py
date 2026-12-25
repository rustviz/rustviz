"""A compiler check for the difference between a value and its parts.

Each control and each variant is compiled only as a library. Even a
new test of the tag is rejected after moving an enum payload. Rustc
distinguishes this from consuming the whole enum in the diagnostic. Capture the actual ranges of all refused reads.
"""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import os, sys, json

sys.path.insert(0, str(Path(__file__).resolve().parent))
from operand_probes import check


def cases():
    for ty, tag, pattern in [
        ("Option<String>", "Some", "Some(text)"),
        ("Result<String,String>", "Ok", "Ok(text)"),
        ("Result<String,String>", "Err", "Err(text)"),
    ]:
        for how in ("whole", "payload", "guarded", "borrow"):
            selected = "ref text" if how == "borrow" else "text"
            p = pattern.replace("text", selected)
            if how == "whole":
                code = f"fn probe(x:{ty}) {{ let other=x; @ drop(other); }}"
            elif how == "guarded":
                code = f"fn probe(x:{ty}) {{match x {{ {p} if text.len()>4 => {{ @ drop(text); }}, _=>{{}} }} }}"
            else:
                code = f"fn probe(x:{ty}) {{if let {p}=x {{ @ drop(text); }} }}"
            for part, expr, missing in [
                ("baseline", "", False),
                ("tag", f"let observed=matches!(x,{tag}(_));", how != "borrow"),
                ("whole", "let observed=&x;", how != "borrow"),
            ]:
                yield f"{tag} {how}", False, part, code.replace("@", expr), expr, (
                    "E0382" if missing else None
                )

    for ty, component, other in [
        ("(String,u32)", "0", "1"),
        ("(String,String)", "0", "1"),
        ("(String,String)", "1", "0"),
        ("Person", "name", "age"),
        ("Stack", "label", "items"),
    ]:
        code = "struct Person {name:String,age:u32}\nstruct Stack {items:Vec<i32>, label:String}\n"
        code += f"fn probe(x:{ty}) {{ let text=x.{component}; @ drop(text); }}"
        for part, expr, missing in [
            ("baseline", "", False),
            ("whole", "let observed=&x;", True),
            ("sibling", f"let observed=&x.{other};", False),
            ("part", f"let observed=&x.{component};", True),
        ]:
            yield f"{ty} .{component}", True, part, code.replace("@", expr), expr, (
                "E0382" if missing else None
            )

    # The false condition leaves both values intact. The two true
    # alternatives consume opposite fields before the common exit.
    for end, branch in [
        ("left", "drop(t.0);"),
        ("right", "drop(t.1);"),
        ("both ways", "if c {drop(t.0);} else {drop(t.1);}"),
        ("untouched", ""),
    ]:
        code = f"fn probe(t:(String,String),c:bool) {{ {branch} @ }}"
        for part in ["", "t", "t.0", "t.1"]:
            expr = f"let observed=&{part};" if part else ""
            moved = bool(part and branch) and (part == "t" or part in branch)
            yield f"exit {end}", True, part, code.replace("@", expr), expr, (
                "E0382" if moved else None
            )


def run(out):
    with ThreadPoolExecutor(max_workers=int(os.environ["STEVEDORE_THREADS"])) as pool:
        records = list(pool.map(check, cases()))
    for r in records:
        if not r["tall"] and r["expected"] == "E0382":
            partial = not r["case"].endswith(" whole")
            word = "partially moved value" if partial else "of moved value"
            r["expected_diagnostic"] = word
            r["ok"] &= all(word in msg for _, msg, *_ in r["observed"])
    bad = [r for r in records if not r["ok"]]
    print(
        "parts",
        len(records),
        sum(bool(r["observed"]) for r in records),
        "refused",
        len(bad),
        "unexpected",
    )
    for r in bad:
        print(r["case"], r["point"], r["expected"], str(r["observed"])[:160])
    out.mkdir(parents=True, exist_ok=True)
    (out / "part-probes.json").write_text(
        json.dumps(records, indent=2, sort_keys=True) + "\n"
    )
    assert not bad


if __name__ == "__main__":
    run(Path(sys.argv[1]))
