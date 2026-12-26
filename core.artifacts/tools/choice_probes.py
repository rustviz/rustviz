"""Check copying an arm's input separately from the loans kept by the result."""

from pathlib import Path
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import os, sys, json

sys.path.insert(0, str(Path(__file__).parent))
from operand_probes import check


def trials():
    for source, setup in [
        ("x", "let x=&a;"),
        ("pair.0", "let pair=(&a, 1u8);"),
        ("h.s", "let h=Hold{s:&a};"),
    ]:
        for cond in [
            "if test {X} else {&b}",
            "if !test {&b} else {X}",
            "match flag {Some(_) => X, None => &b}",
            "if test {X} else {X}",
        ]:
            for tall in [False, True]:
                for point in range(2):
                    for probe in [source, "a", "b", "c"]:
                        mutation = probe != source
                        use = (
                            probe + ".clear();"
                            if mutation
                            else "let again=" + probe + "; let _=again.len();"
                        )
                        bad = point == 0 and (
                            probe == "a" or (probe == "b" and "&b" in cond)
                        )
                        pieces = [
                            "struct Hold<'a>{s:&'a String}",
                            "fn f(test:bool,flag:Option<i32>,mut a:String,mut b:String,mut c:String){",
                            setup,
                            "let r=" + cond.replace("X", source) + ";",
                            "let _=r.len();",
                            "}",
                        ]
                        pieces.insert(4 + point, use)
                        yield (
                            source + " " + cond,
                            tall,
                            point,
                            ("\n" if tall else " ").join(pieces),
                            use,
                            "E0502" if bad else None,
                        )


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rows = list(pool.map(check, trials()))
    (Path(sys.argv[1]) / "choice-probes.json").write_text(
        json.dumps(rows, indent=1) + "\n"
    )
    bad = [r for r in rows if not r["ok"]]
    print(
        len(rows),
        Counter(r["observed"][0][0] if r["observed"] else "ok" for r in rows),
        len(bad),
        bad[:1],
    )
    assert not bad
