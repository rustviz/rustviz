"""Check all silent SVG strokes against flow flags at their input.

Usage: python3 -IB expression_states.py FOLDER OUTPUT [FOLDER OUTPUT ...]
A branch covering only part of a value needs a different stroke from
a branch with no value. The SVG metadata groups both as NoValue, so
inspect the actual polylines too. For complete values compare drawing
and SVG here. The independent mode test in structure.rs checks the
drawing against rustc's restriction at the same instruction.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from html import unescape
import gzip, json, sys, os, re

sys.path.insert(0, str(Path(__file__).resolve().parent))
from expression_lines import silent, attrs


def position(body, slot, at, lo, hi):
    return body, slot, json.dumps(at, sort_keys=True), lo, hi


def flags(data):
    present, absent, stored, ever, partial = data
    if not stored or not present:
        return "absent"
    if partial:
        return "part"
    if absent:
        return "possibly absent"
    return "whole"


def validate(style, state, flow):
    if state["waits"]:
        return False
    if flow != "whole":
        want = "part" if flow == "part" else "unusable"
        return state["shows"] == "NoValue" and style == want
    return style == {"ReadOnly": "hollow", "Lent": "lent", "All": "solid"}.get(
        state["shows"]
    )


def style(raw):
    lines = re.findall(r"<polyline [^>]*>", raw)
    entries = []
    for line in lines:
        found = re.search(r' class="([^"]+)"', line)
        if not found:
            return None
        k = found[1]
        if "stroke-dasharray:" in line:
            if k != "hollow" or "stroke-dasharray: 4 4;" not in line:
                return None
            k = "unusable"
        entries.append(k)
    if not entries or len(set(entries)) != 1:
        return None
    if entries[0] in ("unusable", "hollow") and len(entries) % 2:
        return None
    return entries[0]


def check(file):
    page = json.load(gzip.open(file))
    raw = {}
    for w in page["checks"]["witnesses"]:
        for s, _, paths in w["joins"]:
            for *_, spans in paths:
                for lo, hi, which, at, bits in spans:
                    if which != "inside":
                        continue
                    key = position(w["body"], s, at, lo, hi)
                    assert raw.setdefault(key, bits) == bits
    marks = page["checks"]["marks"]
    index = dict(marks["elements"])
    totals = Counter()
    issues = []
    expected = Counter()
    seen = Counter()
    for name, i in marks["elements"]:
        x = marks["list"][i]
        if "Line" in x["kind"] and any(
            "Inside" in cause["data"].get("State", {})
            for _, group in x["reason"]["parts"]
            for cause in group["causes"]
        ):
            expected[name] += 1
    for m in silent.finditer(page["timeline_panel"]):
        name = unescape(dict(attrs.findall(m[0]))["id"])
        seen[name] += 1
        a = marks["list"][index[name]]
        brush = style(m[0])
        totals["strokes"] += 1
        for body, group in a["reason"]["parts"]:
            for part in group["causes"]:
                s, at = part["fact"]["Line"]
                interval = part["data"]["State"]["Inside"]
                key = position(body, s, at, interval["above"], interval["below"])
                if key not in raw:
                    issues.append(("no input", name, key))
                    continue
                flow = flags(raw[key])
                totals["inputs"] += 1
                totals["value / " + flow] += 1
                totals["ink / " + str(brush)] += 1
                if not validate(brush, a["state"], flow):
                    issues.append(("different", name, key, raw[key], a["state"], brush))
                    continue
                wrong = (
                    '<polyline class="solid"/>'
                    if brush != "solid"
                    else '<polyline class="lent"/>'
                )
                if validate(style(wrong), a["state"], flow):
                    issues.append(("wrong stroke passed", name, key))
                else:
                    totals["rejected wrong stroke"] += 1
                if brush == "unusable":
                    plain = style(m[0].replace(" stroke-dasharray: 4 4;", ""))
                    if validate(plain, a["state"], flow):
                        issues.append(("lost dashes passed", name, key))
                    else:
                        totals["rejected lost dashes"] += 1
    if expected != seen:
        issues.append(("SVG count", dict(expected - seen), dict(seen - expected)))
    return file.name[:-8], totals, issues


def run(root, out):
    counts, programs = Counter(), Counter()
    errors = {}
    files = sorted((root / "pages").glob("*.json.gz"))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for name, totals, issues in pool.map(check, files, chunksize=8):
            counts.update(totals)
            programs.update(totals.keys())
            if issues:
                errors[name] = issues
    report = dict(
        programs=len(files),
        cases={k: [n, programs[k]] for k, n in counts.items()},
        issues=errors,
    )
    out.mkdir(exist_ok=True, parents=True)
    (out / "expression-states.json").write_text(
        json.dumps(report, indent=2, sort_keys=True) + "\n"
    )
    print(root.name, len(files), report["cases"], "failures", len(errors), flush=True)
    return bool(errors)


if __name__ == "__main__":
    sys.exit(
        max(
            run(Path(a), Path(b))
            for a, b in zip(sys.argv[1::2], sys.argv[2::2], strict=True)
        )
    )
