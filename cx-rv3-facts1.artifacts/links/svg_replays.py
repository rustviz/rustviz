"""Edit SVG, dispatch the viewer again, then re-run the full ledger.

Usage from the worktree: PYTHONPATH=$A python3 .../NAME-svg.py TAG.
Tests select marks by a positive citation, never by producer metadata.
An edit must withdraw credit from the specified event, including
alternative proofs. Only copies of the two panels and raw MIR enter.
"""
from collections import Counter
import json
import re
import shutil
import subprocess
import sys
import tempfile
from xml.sax.saxutils import escape
import zlib

from observe_case import Body, base, pointer_targets, rb


def read(folder, name, owner):
    d = rb.Drawing(folder, folder / (name + ".rs.z"))
    b = Body(d, d.bodies[owner], list(pointer_targets(d)))
    b.prove()
    return b


def words(style, old, new):
    attr = ("data-tooltip-text", "data-tooltip-brief")[style]

    def edit(tag):
        def change(match):
            assert old in match[0], (old, match[0])
            return match[0].replace(old, new)
        return re.sub(r'\b' + attr + r'="[^"]*"', change, tag)

    return edit


def structural(change):
    def edit(tag):
        if change == "hidden":
            if ' style="' in tag:
                return re.sub(r'( style="[^"]*)"', r'\1;display:none"', tag, count=1)
            return tag.replace(" ", ' style="display:none" ', 1)
        if change == "lane":
            return re.sub(r'\bdata-rv-leg="[^"]*"', '', tag).replace(" ", ' data-rv-leg="99999.1" ', 1)
        if change == "no-lane":
            blank = re.sub(r'\bdata-rv-leg="[^"]*"', '', tag)
            return re.sub(r';g=[^;"]+', ';g=', blank)
        attr, value = {"row": ("data-rv-line", "99999"), "role": ("data-rv-kind", "title"),
                       "column": ("data-hash", "99999"),
                       "source": ("data-rv-var", "missing_source"),
                       "destination": ("data-rv-to", "missing_destination")}[change]
        return re.sub(r'\b' + attr + r'="[^"]*"', attr + '="' + value + '"', tag)
    return edit


def run(cases):
    directory = base / sys.argv[1]
    viewer = "rustviz-lib/src/helpers.js"
    jobs = []
    with tempfile.TemporaryDirectory(prefix="svg-", dir=base) as tmp:
        root = base / tmp
        for case in cases:
            name, owner, event, cite, edits, *extra = case
            b = read(directory, name, owner)
            ids = b.reasons[event]
            assert ids, (name, owner, event, "original open")
            # Optional additional targets for independent alternatives.
            # Coincident triggers can show the same combined hover.
            # Identify the underlying SVG node carrying the clause
            # separately when its sibling only contributes other text.
            subset = None
            if isinstance(cite, tuple):
                cite, subset = cite
            mark = b.conclusions[ids[0]][1][cite][0]
            anchors = [mark, *extra]
            if subset is not None:
                assert subset and set(subset) <= set(anchors)
            print(name, owner, event, anchors, [b.d.marks[n].id for n in anchors])
            stem = name + ".rs.z"
            f = directory / stem
            raw = json.loads(zlib.decompress(f.read_bytes()))
            choices = [("control", None)]
            for edit in edits:
                if isinstance(edit, str):
                    choices.append((edit, structural(edit)))
                else:
                    for s, style in enumerate(("Explain", "Brief")):
                        old, new = edit if len(edit) == 2 else edit[2*s:2*s+2]
                        choices.append((style + " " + old, words(s, old, new)))
            for issue, edit in choices:
                svg = raw["timeline_panel"]
                if edit:
                    for pos in (anchors if subset is None else subset):
                        # The XML parser has decoded the identifier. Some
                        # function glyphs serialize the same separator as
                        # &gt; while others leave > literal.
                        raw_id = b.d.marks[pos].id
                        key = "(?:" + "|".join(map(re.escape, sorted({raw_id, escape(raw_id)}))) + ")"
                        svg, count = re.subn(r'<[^<>]*\bdata-rv-id="' + key + r'"[^<>]*>',
                                             lambda m: edit(m[0]), svg)
                        assert count == 1, key
                    assert svg != raw["timeline_panel"], issue
                folder = root / "in" / str(len(jobs))
                element = folder / stem
                element.parent.mkdir(parents=True)
                data = dict(code_panel=raw["code_panel"], timeline_panel=svg)
                element.write_bytes(zlib.compress(json.dumps(data).encode()))
                shutil.copyfile(f.with_suffix(".rustc"), element.with_suffix(".rustc"))
                jobs.append((folder, name, owner, event, anchors, issue))
        subprocess.run(["node", "scripts/rv3_hovers.mjs", viewer, root / "in", root / "view"], check=True)
        rb.args.view = root / "view"
        for path in list(rb.args.view.iterdir()):
            path.rename(path.with_name("hit-" + path.name))
        results = Counter()
        for folder, name, owner, event, anchors, issue in jobs:
            b = read(folder, name, owner)
            hits = [b.d.marks[n].hit for n in anchors]
            assert all(bool(x) == (issue != "hidden") for x in hits), (name, issue, hits)
            assert bool(b.reasons[event]) == (issue == "control"), (name, event, issue, b.reasons[event])
            print(name, owner, event, issue, hits, "stated" if b.reasons[event] else "open")
            results[issue.split(" ")[0]] += 1
        print("SVG trials", len(jobs), dict(results))
