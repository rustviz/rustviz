"""Compile examples and individual uses before and after the selected borrow."""

from concurrent.futures import ThreadPoolExecutor
from collections import Counter
from pathlib import Path
import json, os, sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from operand_probes import check


def bodies():
    for inputs in ("aa", "ab", "abc", "abca", "abab", "aaaa"):
        for borrow, how in (("&", "shared"), ("&mut ", "exclusive")):
            arms = [borrow + x for x in inputs]
            args = ["i:u8", *["mut " + k + ":String" for k in "abc"]]
            cases = [f"{i} => {a}," for i, a in enumerate(arms[:-1])]
            match = ["let t = match i {", *cases, "_ => " + arms[-1], "};"]
            conditions = [f"if i == {i} " for i, _ in enumerate(cases)]
            early = [
                s + "{ break 'find " + a + "; }"
                for s, a in zip(conditions, arms[:-1], strict=True)
            ]
            writes = [
                s + "{ t = " + a + "; } else"
                for s, a in zip(conditions, arms[:-1], strict=True)
            ]
            chain = [
                s + "{ " + a + " } else"
                for s, a in zip(conditions, arms[:-1], strict=True)
            ]
            for mode, choice in {
                "match": match,
                "if": ["let t =", *chain, "{ " + arms[-1] + " };"],
                "late": ["let t;", *writes, "{ t = " + arms[-1] + "; }"],
                "break": ["let t = 'find: {", *early, arms[-1], "};"],
            }.items():
                for tall, sep in enumerate([" ", "\n"]):
                    head = "fn f(" + ", ".join(args) + ") {"
                    use = "t.push('!');" if how == "exclusive" else "let _ = t.len();"
                    text = (
                        sep.join([head, *choice, "#before", use, "#after", "}"]) + "\n"
                    )
                    label = f"{mode}_{how}_{inputs}_{tall}"
                    yield label, bool(tall), text, how, set(inputs)


def statements():
    for label, tall, src, how, inputs in bodies():
        for k in "abc":
            for side in ("before", "after"):
                constrained = k in inputs and side == "before"
                for action, statement, code in [
                    ("move", f"drop({k});", "E0505"),
                    (
                        "change",
                        f"{k}.push('x');",
                        "E0499" if how == "exclusive" else "E0502",
                    ),
                    (
                        "read",
                        f"let _ = {k}.len();",
                        "E0502" if how == "exclusive" else None,
                    ),
                ]:
                    body = (
                        src.replace("#" + side, statement)
                        .replace("#after", "")
                        .replace("#before", "")
                    )
                    yield label, tall, f"{action} {k} {side}", body, statement, (
                        code if constrained else None
                    )


if __name__ == "__main__":
    dest = Path(sys.argv[1])
    folder = dest / "arms"
    folder.mkdir(exist_ok=True)
    for label, tall, src, _, _ in bodies():
        (folder / (label + ".rs")).write_text(
            src.replace("#before", "").replace("#after", "")
        )
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rows = list(pool.map(check, statements()))
    (dest / "end-probes.json").write_text(json.dumps(rows, indent=1) + "\n")
    bad = [r for r in rows if not r["ok"]]
    print(
        len(rows),
        Counter(x["observed"][0][0] if x["observed"] else "ok" for x in rows),
        len(bad),
        bad[:1],
    )
    if bad:
        sys.exit(1)
