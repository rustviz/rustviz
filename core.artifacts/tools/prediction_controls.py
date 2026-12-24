"""Compile good and bad uses, including a rejected move blamed on the next read."""

import json, os, sys, tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reader_errors as reader

with tempfile.TemporaryDirectory() as scratch:
    d = Path(scratch)
    os.environ["RV_PROBE_DIR"] = str(d)
    code = """fn look() {
    let s = String::new();
    let t = &s;
    println!("{t} {s}");
}
"""
    src = d / "look.rs"
    src.write_text(code)
    p = [
        (
            "straight",
            "lent_imm" if line == 4 else "alive",
            line,
            "s",
            "s",
            "s",
            "s owns a String.",
            "",
            False,
            op,
            pred,
        )
        for line, op, pred in [
            (3, "read", True),
            (3, "move", True),
            (4, "move", False),
            (5, "move", False),
        ]
    ]
    raw = reader.observe(("look", str(src), p))
    cases = json.loads(next(d.glob("*.json")).read_bytes())
    assert [case["result"] for case in cases] == [
        "accepted",
        "refused by name",
        "refused here",
        "accepted",
    ], cases
    assert cases[1]["isolated"] == 0
    assert cases[2]["isolated"] == 0
    assert cases[2]["straight"]["where"] == "at use"
    assert [case["decision"] for case in cases] == ["same", "same", "same", "different"]
    assert cases[1]["errors"][0][0] == "E0382"
    assert reader.mentions("s", "cannot use `(*s).0` here", [])
    assert not reader.mentions("s", "cannot use `ts` or `self.s` here", [])
    assert sum(raw[0]["tested"].values()) == len(cases)
    print(json.dumps(dict(cases=cases, raw=raw[1]), indent=2))
