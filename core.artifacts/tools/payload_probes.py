"""Is the field spelled in a variant name the one rustc restricts?
Use one pattern, the opposite one, and the disjunction. Also check the
alternative fixes for a partial move and the three shadowing bindings.
No program runs.
"""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json, os, sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from operand_probes import check


def cases():
    fields = (
        "enum Item { Text { body: String }, Empty } struct Row { a: Item, b: Item } "
    )
    for mode in ("x", "ref mut x", "ref x"):
        for kind, start, pat, components in [
            (
                "field",
                fields + "fn f(mut row:Row) { if let ",
                "Row { @: Item::Text { body:B }, .. }",
                ["a", "b"],
            ),
            (
                "tuple",
                "fn f(mut row:(Option<String>,Option<String>)) { if let ",
                "Some(B)",
                ["0", "1"],
            ),
            (
                "nested",
                "fn f(mut row:(Option<Option<String>>,Option<Option<String>>)) { if let ",
                "Some(Some(B))",
                ["0", "1"],
            ),
            (
                "array",
                "fn f(mut row:[Option<String>;2]) { if let ",
                "Some(B)",
                ["0", "1"],
            ),
        ]:

            def at(i, entry):
                if kind == "field":
                    return entry.replace("@", components[i])
                pair = entry + ", _" if i == 0 else "_, " + entry
                return ("[" + pair + "]") if kind == "array" else ("(" + pair + ")")

            patterns = [at(i, pat.replace("B", mode)) for i in [0, 1]]
            for paths in [[0], [1], [0, 1], [1, 0]]:
                pattern = " | ".join(patterns[i] for i in paths)
                label = (kind, mode, paths)
                for index, field in enumerate(components):
                    target = "row." + field
                    if kind == "array":
                        use = "let " + at(index, "ref extra") + " = row; drop(extra);"
                    else:
                        use = "let _ = &" + target + ";"
                    conflict = {"x": "E0382", "ref mut x": "E0502", "ref x": None}[mode]
                    text = start + pattern + " = row { " + use + " drop(x); } }"
                    yield label, field, text, use, conflict if index in paths else None
                    if kind != "array" and mode != "x":
                        take = "drop(" + target + ");"
                        text = start + pattern + " = row { " + take + " drop(x); } }"
                        yield label, field, text, take, (
                            "E0505" if index in paths else None
                        )
                    if mode == "x" and kind == "field":
                        fix = target + " = Item::Empty; let _ = &row;"
                        text = start + pattern + " = row { " + fix + " drop(x); } }"
                        yield label, "fix " + field, text, fix, (
                            None if paths == [index] else "E0382"
                        )
    for shape in ("named", "pair"):
        for order in ["ab", "ba"]:
            for mode in ("x", "ref mut x", "ref x"):
                for taken in "ab":
                    if shape == "named":
                        header = (
                            "enum T { Text { body:String } } enum E { Pair { "
                            + ", ".join(c + ": T" for c in order)
                            + " } } "
                        )
                        binding = (
                            "E::Pair { "
                            + taken
                            + ": T::Text { body: "
                            + mode
                            + " }, .. }"
                        )
                    else:
                        header = "enum E { Pair(String, String) } "
                        binding = (
                            "E::Pair("
                            + ", ".join(mode if c == taken else "_" for c in order)
                            + ")"
                        )
                    for field in "ab":
                        if shape == "named":
                            probe = (
                                "let E::Pair { " + field + ": ref q, .. } = p; drop(q);"
                            )
                        else:
                            probe = (
                                "let E::Pair("
                                + ", ".join(
                                    "ref q" if c == field else "_" for c in order
                                )
                                + ") = p; drop(q);"
                            )
                        code = (
                            header
                            + "fn f(mut p:E) { let "
                            + binding
                            + " = p; "
                            + probe
                            + " drop(x); }"
                        )
                        conflict = {"x": "E0382", "ref mut x": "E0502", "ref x": None}[
                            mode
                        ]
                        yield (shape, order, taken, mode), field, code, probe, (
                            conflict if field == taken else None
                        )
    for var in "abc":
        insert = "drop(" + var + ");"
        code = (
            "fn f(x:u32,a:Option<String>,b:Option<u8>,c:Option<i32>) { match a { Some(x) if let Some(x) = b && x > 0 && let Some(x) = c => { "
            + insert
            + " drop(x); }, _ => drop(x), } }"
        )
        yield "shadow", var, code, insert, "E0382" if var == "a" else None


def jobs():
    for case, point, code, insert, expected in cases():
        yield case, False, point, code, insert, expected
        src = (
            code.replace(" if let ", "\n if let ")
            .replace(" | ", "\n | ")
            .replace(" { " + insert, " {\n " + insert)
            .replace(" drop(x); }", "\n drop(x);\n }")
        )
        yield case, True, point, src, insert, expected


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        answers = list(pool.map(check, jobs()))
    out = Path(sys.argv[1])
    (out / "payload-probes.json").write_text(json.dumps(answers, indent=1) + "\n")
    errors = [a for a in answers if not a["ok"]]
    print(
        len(answers),
        "compiles",
        sum(bool(r["observed"]) for r in answers),
        "refusals",
        len(errors),
        "unexpected",
        errors[:1],
    )
    assert not errors
