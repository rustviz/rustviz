"""Live array restrictions. Re-run the actual viewer on edited SVGs.
No V2 annotations, evidence IDs or source of the producer enter the test.
"""
from collections import Counter
from pathlib import Path
import json, re, shutil, sys, zlib, subprocess, tempfile
from observe_case import rb, base
from links.svg_replays import structural, words
from rv3_array_moves import inspect

root = base / sys.argv[1]
rb.args.generated = base / sys.argv[2]
rb.sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
counts = Counter()
viewer = "rustviz-lib/src/helpers.js"


def edits(hole):
    yield "control", lambda s: s
    for name in ["row", "column", "hidden", "role", "lane"]:
        yield name, structural(name)
    yield "extent", lambda s: re.sub(r'data-rv-line-end="\d+"', 'data-rv-line-end="99"', s)
    for style in (0, 1):
        end = "a[15]" if hole else "a[64]"
        for name, old, new in [
            ("last missing", end, "a[14]" if hole else "a[63]"),
            ("extra", end, "a[16]" if hole else "a[65]"),
            ("different root", end, "b[15]" if hole else "b[64]"),
            ("hole" if hole else "missing head", "a[2]" if hole else "a[0]", "a[1]"),
            ("duplicated", "a[0]", "a[0] and a[0]"),
            ("possible", "moved out.", "possibly moved out."),
            ("whole", "whole use of a" if style else "use a as a whole",
             "whole use of b" if style else "use b as a whole"),
        ]:
            yield ("Brief " if style else "Explain ") + name, words(style, old, new)


with tempfile.TemporaryDirectory(prefix="range-", dir=base) as tmp:
    run = Path(tmp)
    cases = []
    for path in sorted(root.rglob("*.rs.z")):
        hole = "hole" in path.name
        data = json.loads(zlib.decompress(path.read_bytes()))
        for change, edit in edits(hole):
            panel = data["timeline_panel"]
            tag = r'<g [^<>]*data-tooltip-text="a\[0\][^"]* through a\[\d+\][^<>]*>'
            if change == "column":
                tag += r'[\s\S]*?</g>'
            edited, n = re.subn(tag, lambda m: edit(m[0]), panel)
            assert n == 1 and (edited == panel) == (change == "control"), change
            group = run / "in" / str(len(cases))
            f = group / path.relative_to(root)
            f.parent.mkdir(parents=True)
            f.write_bytes(zlib.compress(json.dumps(dict(
                code_panel=data["code_panel"], timeline_panel=edited)).encode()))
            shutil.copyfile(path.with_suffix(".rustc"), f.with_suffix(".rustc"))
            cases.append((group, f, hole, change))
    assert len(cases) == 42
    subprocess.run(["node", "scripts/rv3_hovers.mjs", viewer, run / "in", run / "view"], check=True)
    rb.args.view = run / "view"
    for entry in list(rb.args.view.iterdir()):
        entry.rename(entry.with_name("hit-" + entry.name))
    for group, f, hole, change in cases:
        d = rb.Drawing(group, f)
        inspect(d)
        if change == "control":
            assert not d.issues and d.stats["array pattern indices"] == (15 if hole else 65)
            assert d.stats["array forbidden read"] == 1
        else:
            assert d.issues, (f, change)
            assert not change.startswith(("Explain", "Brief")) or any(
                i["issue"] == "wrong array elements or whole use" and
                i["style"] == int(change.startswith("Brief")) and i["reached"] for i in d.issues)
        print(f.name, change, [i["issue"] for i in d.issues])
        counts[change.split()[0]] += 1
print("Array viewer trials", len(cases), dict(counts))
