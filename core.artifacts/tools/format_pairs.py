"""Run the independent invariance comparisons on all eight reported pairs.

Inputs are the directory containing the supplied invariance.py, the render
of its generated/pairs directory by pages.py --checks, and a report folder.
Record both forms of the branch comparison and the marks each rejects.
"""

import sys, json, gzip
from pathlib import Path

oracle, base, out = map(Path, sys.argv[1:])
sys.path.insert(0, str(oracle.resolve()))
import invariance as rules


def page(path):
    return json.load(gzip.open(base / "pages" / (path.stem + ".json.gz")))[
        "timeline_panel"
    ]


results = {}
for path in sorted((oracle / "generated/pairs").glob("*.rs")):
    name = path.stem
    if name.startswith("p3_") and name.endswith("_narrow"):
        b = path.with_name(name.removesuffix("_narrow") + "_wide.rs")
        result = dict(layout=rules.compare_prop3_up_to_lines(page(path), page(b), name))
    elif name.startswith("p4_") and name.endswith("_orig"):
        b = path.with_name(name.removesuffix("_orig") + "_trans.rs")
        src = path.read_text()
        dst = b.read_text()
        meta = next(
            m
            for t in (rules.transform_prop4_if_else, rules.transform_prop4_match_arms)
            if (change := t(src))
            for rewritten, m in [change]
            if rewritten.strip() == dst.strip()
        )
        result = dict(
            exact=rules.compare_prop4(page(path), page(b), meta, name),
            branch=rules.compare_prop4(
                page(path), page(b), meta, name, relax_branch_cols=True
            ),
        )
    else:
        continue
    results[name.rsplit("_", 1)[0]] = result
assert len(results) == 8
out.mkdir(exist_ok=True, parents=True)
(out / "format-pairs.json").write_text(
    json.dumps(results, indent=2, sort_keys=True, default=str, ensure_ascii=False)
    + "\n"
)
for k, v in results.items():
    print(k, {a: (b.get("cause", "different") if b else "pass") for a, b in v.items()})

# Extra controls, kept separate from the original denominator of eight.
from xml.etree import ElementTree as ET


def tooltips(panel, name):
    return {
        ident: node.get("data-tooltip-text", "")
        for node in ET.fromstring(panel).iter()
        if (ident := node.get("data-rv-id", "")).startswith(name + "@")
    }


plus = {}
for path in sorted((oracle / "generated/pairs").glob("*.rs")):
    name = path.stem
    if name.startswith(("p5_", "p6_")) and name.endswith("_orig"):
        b = path.with_name(name.removesuffix("_orig") + "_trans.rs")
        original, transformed = page(path), page(b)
        if name.startswith("p5_"):
            result = dict(
                block=rules.compare_prop5(
                    original, transformed, {"kind": "5f_block_wrap"}, name
                )
            )
            subject = "s"
        else:
            change, meta = rules.transform_prop6(path.read_text())
            assert change.strip() == b.read_text().strip()
            result = dict(
                exact=rules.compare_prop6(original, transformed, meta, name),
                merged=rules.compare_prop6(
                    original, transformed, meta, name, merge_ins_gap=True
                ),
            )
            subject = "_y"
        plus[name[:-5]] = dict(
            comparison=result,
            original=tooltips(original, subject),
            transformed=tooltips(transformed, subject),
        )
        print(
            name,
            {
                a: (b.get("cause", "different") if b else "pass")
                for a, b in result.items()
            },
        )
    elif name.startswith("p9_"):
        plus[name] = tooltips(page(path), "value")
        print(
            name,
            [caption for caption in plus[name].values() if "out of scope" in caption],
        )
assert len(plus) == 3
(out / "extra-pairs.json").write_text(
    json.dumps(plus, indent=2, sort_keys=True, default=str, ensure_ascii=False) + "\n"
)
