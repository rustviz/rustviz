"""Use the survivor, its moved sibling, or the whole on each incoming arm."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import sys, os, json

sys.path.insert(0, str(Path(__file__).resolve().parent))
from operand_probes import check


def programs():
    for n in [2, 3, 4]:
        allparts = set(range(n))
        for shape in ["array", "variant", "tuple"]:
            name = {
                "array": f"[String;{n}]",
                "variant": "V",
                "tuple": "(" + ",".join(["String"] * n) + ")",
            }[shape]

            def pat(names):
                inside = ",".join(names)
                if shape == "array":
                    return "[" + inside + "]"
                return ("V::A" if shape == "variant" else "") + "(" + inside + ")"

            header = (
                (
                    "enum V { A(" + ",".join(["String"] * n) + ") } "
                    if shape == "variant"
                    else ""
                )
                + "fn f(x:"
                + name
                + ",which:usize){# match which {"
            )
            uses = [
                (
                    "let "
                    + pat(["extra" if i == j else "_" for i in range(n)])
                    + "=x;",
                    {j},
                )
                for j in range(n)
            ]
            uses.append(("drop(x);", allparts))
            options = [
                ("one left", [allparts - {i} for i in range(n)]),
                (
                    "sometimes none",
                    [{0}, *([allparts - {1}] if n > 2 else []), allparts],
                ),
                ("same every way", [{0}, {0}]),
            ]
            if n >= 3:
                options.append(("one moved", [{i} for i in range(n)]))
            for label, moves in options:
                source = header
                for i, parts in enumerate(moves):
                    branch = str(i) if i + 1 < len(moves) else "_"
                    bind = pat([f"p{j}" if j in parts else "_" for j in range(n)])
                    source += f" {branch}=>{{ let {bind}=x;# }},"
                yield f"{shape} {n} {label}", source + " } # }", [
                    set(),
                    *moves,
                    set.union(*moves),
                ], uses

    lead = "struct G<'a>(&'a mut String); impl Drop for G<'_>{fn drop(&mut self){self.0.clear();}} "
    source = (
        lead
        + "fn f(s:&mut String,t:&mut String,c:bool){# {let v=[G(s),G(t)];# if c {let [x,_]=v;drop(x);#} else {let [_,y]=v;drop(y);#} #}#}"
    )
    # rustc still considers both loans live for the array's destruction
    # even inside the branch after dropping one element. A complete move
    # of the array instead ends both loans before the closing brace.
    for var in ("s", "t"):
        test = [(var + ".clear();", {0})]
        yield f"drop uses {var}", source, [set(), {0}, {0}, {0}, {0}, set()], test
        yield f"drop uses whole {var}", lead + "fn f(s:&mut String,t:&mut String){# {let v=[G(s),G(t)];# drop(v);#}#}", [
            set(),
            {0},
            set(),
            set(),
        ], test


def jobs():
    for label, template, steps, uses in programs():
        head, *tails = template.split("#")
        assert len(tails) == len(steps)
        for i, missing in enumerate(steps):
            for use, requires in uses:
                insert = (
                    f"if which==99{{{use}return;}}"
                    if i == 0 and not label.startswith("drop uses")
                    else use
                )
                source = head + "".join(
                    (insert if j == i else "") + s for j, s in enumerate(tails)
                )
                refused = "E0499" if label.startswith("drop uses") else "E0382"
                for tall in [True, False]:
                    yield label, tall, i, (
                        source.replace(";", ";\n").replace("{", "{\n")
                        if tall
                        else source
                    ), use, (refused if missing & requires else None)


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as p:
        results = list(p.map(check, jobs()))
    bad = [x for x in results if not x["ok"]]
    (Path(sys.argv[1]) / "joint-probes.json").write_text(
        json.dumps(results, indent=1) + "\n"
    )
    print(
        len(results),
        "compiles",
        sum(bool(x["observed"]) for x in results),
        "refusals",
        len(bad),
        "unexpected",
        bad[:2],
    )
    assert not bad
