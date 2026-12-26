"""Drop glue after taking a non-Copy key from alternative variants."""

import json, os, sys
from concurrent.futures import ThreadPoolExecutor
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from operand_probes import check


def bodies():
    for count in (2, 3, 4):
        for rest in ("same", "different", "empty"):
            adt = []
            actions = []
            survivors = []
            for i, variant in enumerate("ABCD"[:count]):
                member = "Key"
                bind = "k"
                remain = "_"
                if rest != "empty" or i == 0:
                    member += ", " + (
                        "String" if i == 0 or rest != "different" else "Vec<u8>"
                    )
                    bind += ", _"
                    remain += ", ref data"
                if i % 2:
                    member = "i8, " + member
                    bind = "_, " + bind
                    remain = "_, " + remain
                adt.append(variant + "(" + member + ")")
                actions.append("Choice::" + variant + "(" + bind + ")")
                expr = "drop(data);" if "ref data" in remain else ""
                survivors.append(
                    "Choice::" + variant + "(" + remain + ") => {" + expr + "},"
                )
            head = [
                "struct Key;",
                "enum Choice { " + ", ".join(adt + ["Other(String)", "Stop"]) + " }",
                "fn f(v:Choice) {",
            ]
            after = "match v { " + " ".join(survivors) + " _=>{} }"
            pattern = " | ".join(actions)
            for mode, action in {
                "let": ["let (" + pattern + ")=v else {return};", "drop(k);"],
                "if": ["if let " + pattern + "=v {drop(k)} else {return}"],
                "match": [
                    "match v {",
                    *(act + "=>drop(k)," for act in actions),
                    "_=>return,",
                    "}",
                ],
                "arm": ["match v {", pattern + " => drop(k),", "_=>return,", "}"],
            }.items():
                for tall, sep in enumerate([" ", "\n"]):
                    src = sep.join([*head, *action, "#", "}"]) + "\n"
                    case = "_".join((mode, str(count), rest, str(tall)))
                    yield case, bool(tall), src, after


def uses():
    for case, tall, src, after in bodies():
        for label, statement, expect in [
            ("intact", "drop(v);", "E0382"),
            # Even looking at the discriminant again reads a
            # partially moved value. This differs from the field
            # access on a product in product_probes.py.
            ("second match", after, "E0382"),
        ]:
            yield case, tall, label, src.replace("#", statement), statement, expect
        statement = "v = Choice::Stop; drop(v);"
        refill = src.replace("v:Choice", "mut v:Choice").replace("#", statement)
        yield case, tall, "refilled", refill, statement, None
        if case.startswith("match_"):
            statement = "drop(data.len());"
            hold = src.replace(
                "Choice::A(k, _)=>drop(k),",
                "Choice::A(k, ref data)=>{drop(k); " + statement + "},",
            )
            yield case, tall, "use sibling in first arm", hold.replace(
                "#", ""
            ), statement, None


if __name__ == "__main__":
    p = Path(sys.argv[1])
    tests = p / "variants"
    tests.mkdir(exist_ok=True)
    for name, _, src, _ in bodies():
        (tests / (name + ".rs")).write_text(src.replace("#", ""))
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rows = list(pool.map(check, uses()))
    (p / "variant-probes.json").write_text(json.dumps(rows, indent=1) + "\n")
    bad = [r for r in rows if not r["ok"]]
    print(
        len(rows),
        Counter(r["observed"][0][0] if r["observed"] else "ok" for r in rows),
        len(bad),
        bad[:1],
    )
    if bad:
        sys.exit(1)
