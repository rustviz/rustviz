"""Check whether either arm keeps the same owner borrowed after a choice.

Each source edit is isolated. For shared alternatives, require a conflict
at the join and *in each arm*. An error at the join alone could be caused
by a reference that is live on just one incoming path.
"""

import sys
import os
import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path("core.artifacts/tools").resolve()))
from operand_probes import check


def trials():
    tests = Path("rustviz-plugin/tests")
    for path, name, start, end, cuts in [
        ("arm_binding_value_1327.rs", "s2", "let s2 =", 'println!("{}", r2);',
         ["let d2 =", "x2 }", "d2 };"]),
        ("learner/lets_block_value_borrow.rs", "words", "let words =", 'println!("{longest}: {size}");',
         ["let first =", "first }", "second }"]),
    ]:
        source = (tests / path).read_text().replace(start, "let mut " + name + " =", 1)
        use = name + ".clear();"
        for point, anchor, after, refusal in [
            ("original", "", False, False),
            ("before", cuts[0], False, False),
            ("left", cuts[1], False, True),
            ("right", cuts[2], False, True),
            ("join", end, False, True),
            ("after", end, True, False),
        ]:
            i = source.index(anchor) + (len(anchor) if after else 0)
            insert = use if anchor else ""
            edited = source[:i] + insert + source[i:]
            yield path, True, point, edited, insert, "E0502" if refusal else None

    for other in (False, True):
        for swapped in (False, True):
            left, right = ("&s", "&t" if other else "&s")
            if swapped:
                left, right = right, left
            for style in ("if let", "match", "if", "match reversed"):
                first = "{ @l x }"
                second = "{ @r fallback }"
                condition = "let Some(x) = value"
                setup = f"let value = Some({left});"
                if style == "if":
                    setup = f"let x = {left};"
                    expr = f"if flag {first} else {second}"
                elif style == "if let":
                    expr = f"if {condition} {first} else {second}"
                else:
                    arms = [f"Some(x) => {first}", f"None => {second}"]
                    if style == "match reversed":
                        arms.reverse()
                    expr = "match value { " + ", ".join(arms) + " }"
                source = f"""
fn run(mut s: String, mut t: String, flag: bool) {{
    @a let fallback = {right};
    {setup}
    @b let chosen = {expr};
    @c let _ = chosen.len();
    @d
}}
"""
                for name in ("s", "t"):
                    left_live, right_live = left == "&" + name, right == "&" + name
                    both = left_live or right_live
                    positions = dict(a=False, b=both, l=left_live, r=right_live, c=both, d=False)
                    for multiline in (True, False):
                        for point in [*positions, "original"]:
                            edited = source
                            insert = f"{name}.clear();" if point in positions else ""
                            for p in positions:
                                edited = edited.replace("@" + p, insert if p == point else "")
                            if multiline:
                                edited = edited.replace("{ ", "{\n").replace("; ", ";\n").replace(" }", "\n}")
                            else:
                                edited = " ".join(edited.split())
                            expected = "E0502" if positions.get(point) else None
                            yield f"{style}, {left} or {right}, write {name}", multiline, point, edited, insert, expected


def main():
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as workers:
        rows = list(workers.map(check, trials()))
    Path(sys.argv[1]).write_text(json.dumps(rows, indent=1, ensure_ascii=False) + "\n")
    wrong = [row for row in rows if not row["ok"]]
    print("observations", len(rows), "refusals", sum(bool(row["observed"]) for row in rows), "mismatch", len(wrong))
    if wrong:
        print(wrong[0])
        raise SystemExit(1)


if __name__ == "__main__":
    main()
