"""Ask rustc at every edit visible in a generated loop's SVG.

Give a .rs file and the driver's checked and page JSON for that file.
Use the pinned compiler from the project. Only the generated examples
with ordinary local names and scalar or String references are intended.
"""
from bisect import bisect_right
from collections import Counter
from dataclasses import dataclass
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET


@dataclass
class Question:
    offset: int
    line: int
    statement: str
    allowed: bool
    tooltip: str


def statements(name, kind, answer):
    yield f"let saved_book = &{name};", answer["read"]
    yield f"let saved_book = &mut {name};", answer["exclusive"]
    yield f"let saved_book = {name};", answer["take"] if answer.get("take") is not None else answer["read"]
    if isinstance(kind, dict):
        assert kind in ({"Mutable": "String"}, {"Shared": "String"})
        if "Mutable" in kind:
            yield f"let saved_book = &*{name};", answer["through"]["read"]
            yield f"*{name} = String::new();", answer["through"]["write"]
            value = "new_mutable_page()"
        else:
            yield f"let saved_book = &*{name};", answer["read"]
            value = "new_page()"
    else:
        value = {"Bool": "true", "I32": "5", "String": "String::new()"}[kind]
    yield f"{name} = {value};", answer["assign"]


def questions(src, record, tree):
    """Join the actual SVG questions to the permission record on every visit."""
    bindings = record["written"]["Ok"]["bindings"]
    visits = record["values"]["Ok"]["words"]
    body = str(record["owner"])
    owed = {}
    for visit, word in enumerate(visits):
        for g in word["value"]["gaps"]:
            pos = ("Inline", g["inline"]) if "inline" in g else ("Gap", g["first"])
            for slot, answer in zip(g.get("active", range(len(g["slots"]))), g["slots"]):
                key = (*pos, slot)
                owed.setdefault(key, {})[visit] = answer

    for mark in tree.iter():
        if mark.get("data-rv-kind") != "line" or mark.get("data-rv-body") != body:
            continue
        words = json.loads(mark.attrib["data-rv-details"])["items"]
        key, = [(kind, first, slot)
                for w in words for kind in ("Gap", "Inline")
                if isinstance(w["fact"],dict) and kind in w["fact"]
                for first, slot in [w["fact"][kind]]]
        which, start, slot = key
        answers = owed.pop(key)
        assert sum(1 << n for n in answers) == int(mark.get("data-rv-ways"), 16)
        b = bindings[slot]
        name = b["name"]
        assert re.sub(r"[₀-₉]", "", mark.get("data-rv-label")) == name
        if any("hidden_by" in a for a in answers.values()):
            assert all("hidden_by" in a for a in answers.values())
            continue
        tip = mark.attrib["data-tooltip-text"]
        edits = [list(statements(name, b["ty"], a)) for a in answers.values()]
        assert all(e == edits[0] for e in edits)
        if which == "Gap":
            line = int(mark.attrib["data-rv-line-end"])
            assert int(mark.attrib["data-rv-line"]) < start <= line
            at = sum(map(len, src.splitlines(keepends=True)[:line - 1]))
        else:
            at = start
            line = src[:at].count(b"\n") + 1
            assert int(mark.attrib["data-rv-line"]) == line
        # Read the answer for ordinary uses straight from the ink.
        a = next(iter(answers.values()))
        ink = mark.attrib["data-rv-state"]
        assert (ink == "full_privilege") == a["exclusive"], (line, name, ink, a)
        assert (ink in ("full_privilege", "partial_privilege")) == a["read"], (line, name, ink, a)
        if "can’t use " + mark.get("data-rv-label") in tip:
            assert not a["read"], tip
        if "until you assign it a new value" in tip:
            assert a["assign"], tip
        for stmt, ok in edits[0]:
            yield Question(at, line, stmt, ok, tip)
    assert not owed, (record["name"], list(owed)[:3])

SUPPORT = b"""
fn new_page() -> &'static String { loop {} }
fn new_mutable_page() -> &'static mut String { loop {} }
fn use_after_a_move(book: String) {
    let saved = book;
    let other = book;
}
"""


def compile_edits(folder, src, record, batch):
    """Duplicate only the edited function, leaving all helpers intact."""
    code = bytearray(src)
    bad = len(code)
    code.extend(SUPPORT)
    left = src.index(b"fn " + record["name"].encode() + b"(") + 3
    args = src.index(b"(", left)
    end = record["written"]["Ok"]["block"]["end"]
    starts = [0, bad]
    for i, q in enumerate(batch):
        assert args < q.offset < end
        starts.append(len(code))
        code.extend(f"fn book_at_line_{q.line}_example_{i}".encode())
        code.extend(src[args:q.offset])
        code.extend((" " + q.statement + " ").encode())
        code.extend(src[q.offset:end] + b"\n")

    path = folder / "edits.rs"
    path.write_bytes(code)
    result = subprocess.run([
        os.environ.get("RUSTC", "rustc"), "--edition=2024", "--crate-type=lib",
        "--emit=metadata", "-Zmir-opt-level=0", "-Coverflow-checks=yes",
        "--allow", "warnings", "--error-format=json", "--out-dir", folder, path
    ], text=True, capture_output=True)
    refused = [set() for _ in starts]
    for line in result.stderr.splitlines():
        msg = json.loads(line)
        if msg["level"] != "error" or not msg.get("code"):
            continue
        primary = [s["byte_start"] for s in msg["spans"] if s["is_primary"]]
        assert primary, line
        for offset in primary:
            index = bisect_right(starts, offset) - 1
            code = msg["code"]["code"]
            if code not in {"E0382", "E0384", "E0499", "E0502", "E0503", "E0505",
                            "E0506", "E0507", "E0594", "E0596", "E0597", "E0716"}:
                raise ValueError((line, batch[index-2] if index > 1 else "control"))
            refused[index].add(code)
    assert result.returncode == 1 and refused[:2] == [set(), {"E0382"}], result.stderr[:400]
    return refused[2:]


def check(file, checked, page):
    src = Path(file).read_bytes()
    tree = ET.fromstring(json.loads(Path(page).read_text())["timeline_panel"])
    totals = Counter()
    for record in json.loads(Path(checked).read_text()):
        if not record.get("written", {}).get("Ok", {}).get("iteration"):
            continue
        assert record["decision"] == "Inside", record["name"]
        edits = list(questions(src, record, tree))
        assert edits
        totals["functions"] += 1
        with tempfile.TemporaryDirectory() as tmp:
            for i in range(0, len(edits), 384):
                group = edits[i:i+384]
                codes = compile_edits(Path(tmp), src, record, group)
                for q, errors in zip(group, codes):
                    totals["denied" if errors else "allowed"] += 1
                    if q.allowed != (not errors):
                        totals["wrong"] += 1
                        print(f"{file} {record['name']} L{q.line} byte {q.offset}: {q.statement}"
                              f"\n  Page says {q.tooltip}"
                              f"\n  Compiler says {', '.join(sorted(errors)) or 'accepted'}", flush=True)
    return totals


if __name__ == "__main__":
    if len(sys.argv) != 4:
        raise SystemExit("try_loop_edits.py SOURCE CHECKED_JSON PAGE_JSON")
    counts = check(*sys.argv[1:])
    print(dict(counts))
    sys.exit(int(bool(counts["wrong"])))
