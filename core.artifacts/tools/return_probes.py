"""Add one conflicting use before, within or after a call. Compile only."""

from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import sys, os, json

sys.path.insert(0, str(Path(__file__).parent))
from operand_probes import check


def inputs():
    for tall in [False, True]:
        sep = "\n" if tall else " "
        for ret, body in [
            ("-> !", "panic!()"),
            ("-> !", "loop {}"),
            ("", "panic!()"),
            ("", "()"),
        ]:
            for call in ["stop(&s);", "fp(&s);", "stop(&*(&s));", "let _ = stop(&s);"]:
                start = [
                    "fn stop(_: &String)" + ret + " { " + body + " }",
                    "fn f(b:bool,mut s:String,t:String){",
                    "let fp=stop as fn(&String)" + ret + ";",
                ]
                for use, code in [
                    ("s.clear();", "E0502"),
                    ("let x=&mut s;", "E0502"),
                    ("let x=&s;", None),
                ]:
                    src = sep.join(
                        start + ["let r=&s;", "if b {", use, call, "}", "drop(r);", "}"]
                    )
                    yield body + ret, tall, 0, src, use, None if ret else code
                src = sep.join(
                    start + ["if b {", "drop( t );", call, "}", "drop(t);", "}"]
                )
                yield body + ret, tall, 1, src, "drop(t);", None if ret else "E0382"
        for cmd in ["assert!", "debug_assert!"]:
            for use, code in [
                ("drop(s)", "E0505"),
                ("s.clear()", "E0499"),
                ("s.len()", "E0502"),
            ]:
                for j in range(5):
                    cond = "b" if j != 1 else "{" + use + ";b}"
                    msg = '"{s}"' if j != 2 else '"{:?}",' + use
                    src = sep.join(
                        [
                            "fn f(b:bool,mut s:String){",
                            "let r=&mut s;",
                            use + ";" if j == 0 else "",
                            cmd + "(" + cond + "," + msg + ");",
                            use + ";" if j == 3 else "",
                            "r.clear();",
                            use + ";" if j == 4 else "",
                            "}",
                        ]
                    )
                    yield cmd, tall, j, src, use, None if j in (2, 4) else code
                    if j < 2 and use == "drop(s)":
                        yield cmd, tall, j, src.replace('"{s}"', '"empty"'), use, code


if __name__ == "__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rs = list(pool.map(check, inputs()))
    # The move before a message that also mentions s triggers a
    # second diagnostic at the placeholder. Require both exact spans.
    for r in rs:
        if r["point"] < 2 and r["inserted"] == "drop(s)" and "{s}" in r["source"]:
            src = r["source"].encode()
            a, b = src.index(b"drop(s)") + 5, src.index(b"{s}") + 1
            r["expected"] = [["E0505", a, a + 1, "s"], ["E0382", b, b + 1, "s"]]
            r["ok"] = [[x[0], *x[2:]] for x in r["observed"]] == r["expected"]
    bad = [r for r in rs if not r["ok"]]
    (Path(sys.argv[1]) / "return-probes.json").write_text(
        json.dumps(rs, indent=1) + "\n"
    )
    print(
        len(rs),
        Counter(r["observed"][0][0] if r["observed"] else "ok" for r in rs),
        len(bad),
        "unexpected",
        bad[:1],
    )
    assert not bad
