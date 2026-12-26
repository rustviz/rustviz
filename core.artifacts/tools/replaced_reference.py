"""Distinguish the replacement from the object an earlier reborrow keeps."""

from pathlib import Path
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import os, sys, json

sys.path.insert(0, str(Path(__file__).parent))
from operand_probes import check


def examples():
    for target, make in [
        ("r", "let mut r=&mut x;"),
        ("h.target", "let mut h=Hold{target:&mut x};"),
        ("pair.0", "let mut pair=(&mut x,1);"),
    ]:
        for borrow in ["&", "&mut "]:
            start = "struct Hold<'a> { target:&'a mut String } fn f(mut x:String,mut y:String){"
            pre = make + f" let p={borrow}*{target};"
            store = f"{target}=&mut y;"
            last = f"let _={target}.len();"
            for tall in (False, True):
                for place in ["x", "y", target]:
                    for point in range(4):
                        for read in [False, True]:
                            trial = f"let _=&{place};" if read else f"{place}.clear();"
                            locked = (
                                place == "x"
                                and point < 3
                                or place == "y"
                                and 1 <= point < 3
                                or place == target
                                and point == 0
                                and (not read or borrow != "&")
                            )
                            code = None
                            if locked:
                                code = (
                                    "E0502"
                                    if read or place == target and borrow == "&"
                                    else "E0499"
                                )
                            parts = [start, pre, store, "drop(p);", last, "}"]
                            parts.insert(2 + point, trial)
                            yield (
                                target + borrow,
                                tall,
                                point,
                                ("\n" if tall else " ").join(parts),
                                trial,
                                code,
                            )


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rows = list(pool.map(check, examples()))
    (Path(sys.argv[1]) / "replaced-reference.json").write_text(
        json.dumps(rows, indent=1) + "\n"
    )
    errors = [r for r in rows if not r["ok"]]
    print(
        len(rows),
        Counter(r["observed"][0][0] if r["observed"] else "ok" for r in rows),
        len(errors),
        "unexpected",
        errors[:1],
    )
    assert not errors
