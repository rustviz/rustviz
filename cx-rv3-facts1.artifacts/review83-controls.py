"""Recheck Astra's mark-only edits, then contradict either style in a live hover."""
from collections import Counter
from pathlib import Path
from xml.etree import ElementTree as ET
import json, re, shutil, subprocess, sys, tempfile, zlib
from observe_case import rb, base
import rv3_attachments as att
from rv3_outcome_claims import inspect_live

root = base / sys.argv[1]
rb.args.generated = base / sys.argv[2]
att.args = rb.args
att.sysroot = rb.sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
att.driver_version = rb.driver
ET.register_namespace("", "http://www.w3.org/2000/svg")
ET.register_namespace("xlink", "http://www.w3.org/1999/xlink")
viewer = "rustviz-lib/src/helpers.js"
counts = Counter()


def inputs(stem):
    path = root / "generated" / (stem + ".rs.z")
    return path, json.loads(zlib.decompress(path.read_bytes()))


def store_copy(group, path, drawing):
    f = group / "generated" / path.name
    f.parent.mkdir(parents=True, exist_ok=True)
    f.write_bytes(zlib.compress(json.dumps(drawing).encode()))
    shutil.copyfile(path.with_suffix(".rustc"), f.with_suffix(".rustc"))
    return f


def change_words(panel, condition, style, old, new):
    attr = "data-tooltip-" + ("brief" if style else "text")
    hits = 0
    def edit(m):
        nonlocal hits
        if not condition(m[0]):
            return m[0]
        def replace(v):
            nonlocal hits
            before = v[1]
            if old not in before:
                return v[0]
            hits += 1
            return attr + '="' + before.replace(old, new, 1) + '"'
        return re.sub(attr + '="([^"]*)"', replace, m[0])
    changed = re.sub(r'<[^<>]* data-rv-id="[^"]*"[^<>]*>', edit, panel)
    assert hits and panel != changed, (old, new, style)
    return changed


def tamper(run):
    # Original edits, including *only* data-rv-leg or the line pair.
    edits = [
        ("capture", "p.a@L3-4:line:revoked_privilege", "full explain",
         {"data-tooltip-text": lambda x: x + " You can move p.a here."}),
        ("capture", "p.a@L3-4:line:revoked_privilege", "full brief",
         {"data-tooltip-brief": lambda x: x + " You can move p.a here."}),
        ("capref", "s@L3-4:line:revoked_privilege", "interval",
         {"data-rv-line": lambda _: "7", "data-rv-line-end": lambda _: "8"}),
        ("nested", "s@L12-13:branch_line:full_privilege", "leg", {"data-rv-leg": lambda _: "9.0"}),
        ("nested", "s@L12-13:branch_line:full_privilege", "proof ranges", {"data-rv-proofs": lambda _: None}),
    ]
    for i, (name, prefix, issue, changes) in enumerate(edits):
        path, data = inputs(name)
        svg = ET.fromstring(data["timeline_panel"])
        touched = 0
        for n in svg.iter():
            if not n.get("data-rv-id", "").startswith(prefix):
                continue
            for key, modify in changes.items():
                old = n.get(key)
                value = modify(old)
                assert old != value
                if value is None:
                    del n.attrib[key]
                else:
                    n.set(key, value)
            touched += 1
        assert touched, (name, prefix)
        data["timeline_panel"] = ET.tostring(svg, encoding="unicode")
        q = store_copy(run / "struct" / str(i), path, data)
        _, original, _ = att.program((path, "generated/" + path.name[:-2]))
        assert not original, (name, original)
        _, thrown, _ = att.program((q, "generated/" + path.name[:-2]))
        assert sum(t["issue"] == "attachment " + issue for t in thrown) == touched, (issue, thrown)
        print("integrity", name, issue, touched)
        counts["integrity edits"] += 1


def revisions(stem, panel):
    yield "control", None, panel
    for style in range(2):
        if stem == "nested":
            arm = lambda tag: 'data-rv-id="s@L12-13:branch_line:' in tag
            yield "joint denial", style, change_words(
                panel, arm, style, "s still owns its String", "s may have moved. No read here")
            continue
        subject = {"pattern": "t", "chain": "x", "guardwhile": "s", "dropchain": "x"}[stem]
        def target(tag):
            return f'data-rv-id="{subject}@L' in tag and ":dot:owner_go_out_of_scope" in tag
        if stem == "pattern":
            yield "wrong condition", style, change_words(panel, target, style, "b is false", "b is true")
        else:
            for change, old, new in [
                ("unqualified", f"If the condition fails after binding {subject}, ", ""),
                ("passed", "condition fails", "condition passes"),
                ("binding", f"after binding {subject}, ", "after binding w, "),
                ("line", "After the move on L", "After the move on L9"),
                ("scope", "After the move on", "After the drop on"),
            ]:
                yield change, style, change_words(panel, target, style, old, new)


with tempfile.TemporaryDirectory(prefix="review-edits-", dir=base) as tmp:
    run = Path(tmp)
    tamper(run)
    trials = []
    for stem in ("nested", "chain", "guardwhile", "dropchain", "pattern"):
        path, raw = inputs(stem)
        for change, style, panel in revisions(stem, raw["timeline_panel"]):
            group = run / "in" / str(len(trials))
            # No proof records, CSS classification or flags supplied by a scoring pass.
            f = store_copy(group, path, dict(timeline_panel=panel, code_panel=raw["code_panel"]))
            trials.append((stem, group, f, change, style))
    main = base / sys.argv[3]
    path = main/"edition2024/cn2w2_producers_batch_b.rs.z"
    fielddata = json.loads(zlib.decompress(path.read_bytes()))
    for style in (None, 0, 1):
        for old, new in ([(None, None)] if style is None else [
                ("c is false", "c is true"), ("a.0", "a.1"), ("with a.", "with b.")]):
            panel = fielddata["timeline_panel"]
            if style is not None:
                panel = change_words(panel, lambda tag: 'data-rv-id="a.0@L67:dot:' in tag, style, old, new)
            group = run / "in" / str(len(trials))
            f = group / path.relative_to(main)
            f.parent.mkdir(parents=True)
            f.write_bytes(zlib.compress(json.dumps(dict(
                code_panel=fielddata["code_panel"], timeline_panel=panel)).encode()))
            shutil.copyfile(path.with_suffix(".rustc"), f.with_suffix(".rustc"))
            trials.append(("field", group, f, "control" if style is None else old, style))
    subprocess.run(["node", "scripts/rv3_hovers.mjs", viewer, run / "in", run / "view"], check=True)
    rb.args.view = run / "view"
    for entry in list(rb.args.view.iterdir()):
        entry.rename(entry.with_name("hit-" + entry.name))
    for stem, group, f, change, style in trials:
        d = rb.Drawing(group, f)
        inspect_live(d)
        if change == "control":
            assert not d.issues, (stem, d.issues)
            assert d.stats["live arm tail ok" if stem == "nested" else "live chain exits"]
        else:
            kind = {"nested": "live arm return", "field": "field at condition exit"}.get(stem, "condition exit")
            assert d.issues and all(q["issue"] == kind and q["style"] == style and q["reached"]
                                    for q in d.issues), (stem, change, d.issues)
        print("browser", stem, change, style, [q["issue"] for q in d.issues])
        counts["control" if style is None else ("Brief" if style else "Explain")] += 1
assert counts == {"integrity edits": 5, "control": 6, "Brief": 20, "Explain": 20}
print("Outcome trials", dict(counts))
