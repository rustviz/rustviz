"""Check alternatives that become reachable only after hiding a top stroke."""
import json
import re
import shutil
import subprocess
import sys
import tempfile
import zlib
from xml.sax.saxutils import escape

from svg_replays import base, rb, read, structural


def obscured(name, owner, event, cite):
    directory = base / sys.argv[1]
    b = read(directory, name, owner)
    claim, = b.reasons[event]
    target = b.conclusions[claim][1][cite][0]
    m = b.d.marks[target]
    assert m.hit and m.end > m.line and m.role in ("line", "branch_line")
    group = {a.id for a in b.d.marks
             if (a.role, a.handle, a.line, a.end, a.lane, a.binding, a.words)
             == (m.role, m.handle, m.line, m.end, m.lane, m.binding, m.words)}
    top = {a.id for a in b.d.marks if a.id in group and a.hit}
    assert top and top < group
    stem = name + ".rs.z"
    f = directory / stem
    raw = json.loads(zlib.decompress(f.read_bytes()))
    saved = rb.args.view
    cases = [("original", set()), ("expose", top), ("hide", group)]
    with tempfile.TemporaryDirectory(prefix="occlusion-", dir=base) as tmp:
        parent = base / tmp
        for label, hidden in cases:
            svg = raw["timeline_panel"]
            for key in sorted(hidden):
                pattern = "(?:" + "|".join(map(re.escape, sorted({key, escape(key)}))) + ")"
                svg, count = re.subn(r'<[^<>]*\bdata-rv-id="' + pattern + r'"[^<>]*>',
                                     lambda match: structural("hidden")(match[0]), svg)
                assert count == 1, key
            path = parent / "in" / label / stem
            path.parent.mkdir(parents=True)
            data = dict(code_panel=raw["code_panel"], timeline_panel=svg)
            path.write_bytes(zlib.compress(json.dumps(data).encode()))
            shutil.copyfile(f.with_suffix(".rustc"), path.with_suffix(".rustc"))
        subprocess.run(["node", "scripts/rv3_hovers.mjs", "rustviz-lib/src/helpers.js",
                        parent / "in", parent / "view"], check=True)
        try:
            rb.args.view = parent / "view"
            for path in list(rb.args.view.iterdir()):
                path.rename(path.with_name("hit-" + path.name))
            for label, hidden in cases:
                edited = read(parent / "in" / label, name, owner)
                live = {a.id for a in edited.d.marks if a.id in group and a.hit}
                assert not live & hidden
                if label == "original":
                    assert live == top
                if label == "hide":
                    assert not live
                assert bool(edited.reasons[event]) == bool(live), (label, live)
                if live:
                    claim, = edited.reasons[event]
                    cited = {edited.d.marks[h[0]].id for h in edited.conclusions[claim][1]}
                    assert live <= cited and not hidden & cited
                print(name, owner, event, label, len(hidden), "hidden,", len(live), "reachable,",
                      "stated" if live else "open")
        finally:
            rb.args.view = saved
