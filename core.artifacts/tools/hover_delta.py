"""Check every tag, child and attribute when removing unapproved hovers."""

from pathlib import Path
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from xml.etree import ElementTree
import os, gzip, sys, json, html

a, b = map(Path, sys.argv[1:])


def panel(p, k):
    return json.load(gzip.open(p / "pages" / (k + ".json.gz")))


def layout(el):
    attrs = {
        k: v
        for k, v in el.attrib.items()
        if k not in ("data-tooltip-text", "pointer-events", "class")
    }
    return (
        el.tag,
        attrs,
        (el.text or "").strip(),
        [s for s in el.get("class", "").split() if s != "tooltip-trigger"],
    )


def compare(name):
    old = panel(a, name)
    new = panel(b, name)
    counts = Counter()
    examples = {}

    def note(k, x=""):
        counts[k] += 1
        if x:
            examples.setdefault(k, x)

    if old["claims"] != new["claims"]:
        note("changed claims", name)
    if old["code_panel"] != new["code_panel"]:
        note("changed code", name)
    if old["height"] != new["height"]:
        note("changed height", name)
    previous = list(ElementTree.fromstring(old["timeline_panel"]).iter())
    current = list(ElementTree.fromstring(new["timeline_panel"]).iter())
    if len(previous) != len(current):
        note("changed tag count", name)
    for x, y in zip(previous, current):
        k = (name, x.get("data-rv-id"), y.get("data-rv-id"))
        if layout(x) != layout(y):
            note("changed geometry or label", k)
        oldtext = x.get("data-tooltip-text", "")
        newtext = y.get("data-tooltip-text", "")
        trigger = "tooltip-trigger" in y.get("class", "").split()
        if trigger != bool(newtext):
            note("trigger mismatch", k)
        if y.get("data-rv-hover") is not None:
            note("unfilled slot", k)
        if oldtext == newtext:
            if oldtext:
                note("same text")
            if x.get("pointer-events") != y.get("pointer-events"):
                note("unrelated pointer change", k)
            continue
        kind = x.get("data-rv-kind")
        if (
            not newtext
            and kind in ("header", "closure_frame")
            and y.get("pointer-events") == "none"
            and not new.get("claims", {}).get(k[2])
        ):
            note("removed " + kind, k)
        elif html.unescape(oldtext) == html.unescape(newtext):
            note("encoding", k)
        else:
            note("other text", (*k, oldtext, newtext))
    return counts, examples


if __name__ == "__main__":
    keys = sorted(json.loads((b / "sources.json").read_bytes()))
    c = Counter()
    p = Counter()
    ex = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for stats, sample in pool.map(compare, keys, chunksize=6):
            c.update(stats)
            p.update(stats.keys())
            for k, x in sample.items():
                ex.setdefault(k, x)
    counts = {k: [n, p[k]] for k, n in c.most_common()}
    print(b.name, "compared hovers", len(keys), counts)
    (b / "hover-delta.json").write_text(
        json.dumps(dict(counts=counts, examples=ex), indent=1, ensure_ascii=False)
        + "\n"
    )
