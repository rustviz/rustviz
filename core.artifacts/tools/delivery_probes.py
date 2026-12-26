"""Check the two sides of a conditional assignment and a struct update."""

from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json, sys, os

sys.path.insert(0, str(Path(__file__).parent))
from operand_probes import check


def trials():
    for tall in (False, True):
        sep = "\n" if tall else " "
        for first, second in [("y", "m"), ("m", "y"), ("y", "y"), ("m", "m")]:
            for match in (False, True):
                head = "fn f(mut y:String,m:String,c:bool){"
                for stage in ("inside first", "inside second", "after", "before"):
                    for name in ("y", "m"):
                        insert = "let check=&" + name + ";"
                        moved = (
                            {
                                "inside first": first,
                                "inside second": second,
                                "before": None,
                            }.get(stage)
                            == name
                            or stage == "after"
                            and name == "m"
                            and name in (first, second)
                        )
                        arml = [
                            "let left=" + first + ";",
                            *([insert] if stage == "inside first" else []),
                            "left",
                        ]
                        armr = [
                            "let right=" + second + ";",
                            *([insert] if stage == "inside second" else []),
                            "right",
                        ]
                        body = [
                            head,
                            *([insert] if stage == "before" else []),
                            "y=match c { true=>{" if match else "y=if c {",
                            *arml,
                            "},false=>{" if match else "} else {",
                            *armr,
                            "}};" if match else "};",
                            *([insert] if stage == "after" else []),
                            "}",
                        ]
                        yield (
                            "choice " + first + " " + second,
                            tall,
                            stage,
                            sep.join(body),
                            insert,
                            "E0382" if moved else None,
                        )
        for owner in ("p", "outer.pair"):
            for explicit in (False, True):
                for stage in ("before", "holding", "restored"):
                    for name in (owner, owner + ".a", owner + ".b"):
                        insert = "let check=&" + name + ";"
                        build = (
                            "let next=P{a:String::new(),"
                            + ("b:" + owner + ".b" if explicit else ".." + owner)
                            + "};"
                        )
                        body = [
                            "struct P{a:String,b:String} struct O{pair:P}",
                            "fn f(mut p:P,mut outer:O){",
                            *([insert] if stage == "before" else []),
                            build,
                            *([insert] if stage == "holding" else []),
                            owner + "=next;",
                            *([insert] if stage == "restored" else []),
                            "}",
                        ]
                        moved = stage == "holding" and name != owner + ".a"
                        yield (
                            "update " + owner,
                            tall,
                            stage,
                            sep.join(body),
                            insert,
                            "E0382" if moved else None,
                        )


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        results = list(pool.map(check, trials()))
    errors = [r for r in results if not r["ok"]]
    print(
        len(results),
        Counter(r["observed"][0][0] if r["observed"] else "ok" for r in results),
        len(errors),
        "unexpected",
        errors[:1],
    )
    (Path(sys.argv[1]) / "delivery-probes.json").write_text(
        json.dumps(results, indent=1) + "\n"
    )
    assert not errors
