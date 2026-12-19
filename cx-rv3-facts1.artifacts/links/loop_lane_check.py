"""A branch stroke cannot be turned into a plain exhaustion by editing its dot."""
import json
import re
import shutil
import subprocess
import sys
import tempfile
import zlib

from observe_case import base, only, rb
from svg_replays import read, structural


def exhaustion():
    root = base / sys.argv[1]
    f = "borrow_ends_at_condition_exit_1525"
    b = read(root, f, 9)
    n = 38
    e = b.events[n]
    assert e["k"] == "LoanEnd" and e["at"] == [11, 0] and e["successor"] == [13, 0]
    t = only(t for t in b.lines[69] if t.m.role == "dot" and t.m.column == "o"
             and t.m.lane == "14.0" and t.m.binding and t.m.binding.local == e["place"]["local"])
    mark = t.m
    assert mark.hit and b.d.stroke_lanes[mark.id] == mark.lane
    assert all("When the loop runs out of items, " in s for s in mark.words)
    print("baseline", t.target, mark.id, mark.lane, b.d.stroke_lanes[mark.id], b.reasons[n])
    orig = rb.args.view
    stem = f + ".rs.z"
    source = root / stem
    raw = json.loads(zlib.decompress(source.read_bytes()))
    with tempfile.TemporaryDirectory(dir=base, prefix="exhaust-") as tmp:
        parent = base / tmp
        folders = []
        for label in ("no-lane", "lane"):
            svg, count = re.subn(r'<[^<>]*\bdata-rv-id="' + re.escape(mark.id) + r'"[^<>]*>',
                                 lambda m: structural(label)(m[0]), raw["timeline_panel"])
            assert count == 1 and svg != raw["timeline_panel"]
            path = parent / "in" / label / stem
            path.parent.mkdir(parents=True)
            panels = dict(code_panel=raw["code_panel"], timeline_panel=svg)
            path.write_bytes(zlib.compress(json.dumps(panels).encode()))
            shutil.copyfile(source.with_suffix(".rustc"), path.with_suffix(".rustc"))
            folders.append(path.parent)
        subprocess.run(["node", "scripts/rv3_hovers.mjs", "rustviz-lib/src/helpers.js",
                        parent / "in", parent / "view"], check=True)
        try:
            rb.args.view = parent / "view"
            for path in list(rb.args.view.iterdir()):
                path.rename(path.with_name("hit-" + path.name))
            for folder, wanted in zip(folders, ("", "99999.1"), strict=True):
                test = read(folder, f, 9)
                m = only(a.m for a in test.target if a.m.id == mark.id)
                assert m.hit and m.lane == wanted and m.words == mark.words
                assert test.d.stroke_lanes[m.id] == mark.lane
                claims = [test.conclusions[k] for k in test.reasons[n]]
                print(folder.name, m.hit, repr(m.lane), test.d.stroke_lanes[m.id], claims, flush=True)
                assert not claims, (n, claims)
        finally:
            rb.args.view = orig


if __name__ == "__main__":
    exhaustion()
