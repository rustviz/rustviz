"""Inspect a complete enum field and its neighbours at a shared cleanup."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json, os, sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from operand_probes import check


def probes():
    for kind, declaration, pattern in (
        ("one", "Option<String>", "Some(name)"),
        ("two", "Option<(String, String)>", "Some((name, _))"),
        ("both", "Option<(String, String)>", "Some((name, tail))"),
        ("nested", "Option<Option<String>>", "Some(Some(name))"),
        ("variant", "E", "E::First(name, _)"),
    ):
        for capture in (False, True):
            # Keep both operands in the environment. Writing a new value
            # on just one branch still leaves the target initialized.
            header = "enum E { First(String, String), Second(String), Other }\n"
            if capture:
                receiver, moved = "u", "taken"
                start = f"fn run(mut u:{declaration}, taken:String, fresh:{declaration}, yes:bool) {{\n    let once = || {{\n"
                end = "    };\n    once();\n}\n"
            else:
                receiver, moved = "p.a", "p.b"
                start = f"struct Pair {{ a:{declaration}, b:String }}\nfn run(mut p:Pair, fresh:{declaration}, yes:bool) {{\n"
                end = "}\n"
            s = header + start + f"""        drop({moved});
        let {pattern} = {receiver} else {{
            #before
            if yes {{ {receiver} = fresh; }}
            #return
            return;
        }};
        #matched
        drop(name);
""" + end
            for point, var, expected in (
                ("before", receiver, None),
                ("before", "fresh", None),
                ("return", receiver, None),
                ("return", moved, "E0382"),
                ("return", "fresh", "E0382"),
                ("matched", receiver, "E0382"),
                ("matched", "fresh", None),
                ("matched", "name", None),
            ):
                inserted = f"let _inspect = &{var};"
                source = s.replace("#" + point, inserted)
                for discard in ["before", "return", "matched"]:
                    source = source.replace("#" + discard, "")
                yield kind + (
                    " capture" if capture else " field"
                ), True, point, source, inserted, expected

    # The two generated examples that changed. Keep each use on
    # its own copy, including the one in the successful pattern.
    directory = Path(__file__).resolve().parents[1] / "round4/intact"
    for key, before, var, expected in (
        ("p_003589", "            return;", "u", None),
        ("p_003589", "            return;", "p.0", "E0382"),
        ("p_003589", "    };\n    cl2();", "u", "E0382"),
        ("p_003589", "    };\n    cl2();", "le2", None),
        ("p_000678", "    };\n    cl3();", "p", None),
        ("p_000678", "                p = if flag", "p", "E0382"),
    ):
        original = (directory / (key + ".rs")).read_text()
        assert original.count(before) == 1
        inserted = f"let _inspect = &{var};"
        source = original.replace(before, "        " + inserted + "\n" + before)
        yield key, True, before, source, inserted, expected


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        results = list(pool.map(check, probes()))
    Path(sys.argv[1]).write_text(json.dumps(results, indent=2) + "\n")
    bad = [r for r in results if not r["ok"]]
    print(
        "intact",
        len(results),
        "refused",
        sum(bool(r["observed"]) for r in results),
        "mismatches",
        len(bad),
    )
    if bad:
        print(bad[0])
        sys.exit(1)
