"""Check each painted closure border against a single body, before and after layout.

Use pages.py --checks output directories. A prior record can have combined
several bodies. Compare the complete multiset of its body-local reasons
against the individual frames, before comparing claims with hover bullets.
Report changes to any other mark separately, including sign changes.
"""

import argparse
import gzip
import html
import json
import os
import subprocess
import tempfile
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree import ElementTree as ET


def signature(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"))


def sentence(rule):
    # The six approved forms. This check starts from the typed inputs
    # and does not parse names back out of a rendered sentence.
    if "Body" in rule:
        body = rule["Body"]
        if body == "Anonymous":
            return "The body of the closure."
        if "Passed" in body:
            return f"The body of the closure passed to {body['Passed']}."
        return f"The body of the closure {body['Named']['text']}."
    c = rule["Capture"]
    owner = c["by"]["text"]
    who = "The closure" if owner == "the closure" else owner
    what = c["place"]["text"]
    mode = c["mode"]
    stem = f"{who} captures {what} by "
    if "Reference" in mode:
        how = {"Shared": "immutable", "Mutable": "mutable"}[mode["Reference"]]
        return stem + f"{how} reference."
    how = {"Move": "moves", "Copy": "is copied"}[mode["Value"]]
    return stem + f"value, so {what} {how} into {owner}."


def inventory(page):
    m = page["checks"]["marks"]
    return {name: m["list"][index] for name, index in m["elements"]}


def entries(marks):
    return Counter(
        signature((b, reason))
        for mark in marks.values()
        if mark["kind"] == "Frame"
        for b, part in mark["reason"]["parts"]
        for reason in part["causes"]
    )


def others(p, marks):
    return {
        k: (m, p["claims"].get(k)) for k, m in marks.items() if m["kind"] != "Frame"
    }


def read(pair):
    path, before = pair
    key = path.name[:-8]
    page = json.load(gzip.open(path))
    marks = inventory(page)
    bodies = {b["body"]: b for b in page["checks"]["rustc"]}
    nodes = {}
    issues = []
    count = Counter(pages=1)

    def record(test, *args):
        count[test] += 1
        if args:
            issues.append((key, test, *args))

    if before:
        old = json.load(gzip.open(before))
        prior = inventory(old)
        count["previous borders"] = sum(m["kind"] == "Frame" for m in prior.values())
        old_entries = entries(prior)
        new_entries = entries(marks)
        count["previous reasons"] = old_entries.total()
        count["compared"] += 1
        if old_entries != new_entries:
            record(
                "error changed inputs",
                old_entries - new_entries,
                new_entries - old_entries,
            )
        for m in prior.values():
            if m["kind"] == "Frame" and len(m["reason"]["parts"]) > 1:
                record("previous combined frame", [b for b, _ in m["reason"]["parts"]])
        left, right = others(old, prior), others(page, marks)
        for k in sorted(left.keys() | right.keys()):
            if left.get(k) != right.get(k):
                record("other mark changed", k)
    else:
        record("no prior page", key)
    seen = set()
    rectangles = {}
    for node in ET.fromstring(page["timeline_panel"]).iter():
        if node.get("data-rv-kind") != "closure_frame":
            continue
        name = node.get("data-rv-id")
        if name in nodes or name not in marks:
            record("error frame identity", name)
            continue
        nodes[name] = node
        m = marks[name]
        parts = m["reason"]["parts"]
        record("borders")
        if len(parts) != 1 or m["kind"] != "Frame":
            record("error combined", name, [b for b, _ in parts])
            continue
        ((body, part),) = parts
        if body in seen or body != m["body"] or bodies[body]["kind"] != "Closure":
            record("error body", name, body)
        seen.add(body)
        reasons = part["causes"]
        evidence = [r["fact"] for r in reasons]
        ids = [c["Capture"] for c in evidence if isinstance(c, dict) and "Capture" in c]
        if (
            evidence.count("Closure") != 1
            or evidence[0] != "Closure"
            or len(set(map(tuple, ids))) != len(evidence) - 1
            or any(not r.get("piece") for r in reasons)
        ):
            record("error capture inputs", name, evidence)
        count["capture subjects"] += len(ids)
        count["capture entries"] += len(set(i for i, j in ids))
        if not ids:
            record("empty capture list")
        promised = [r["data"]["Rule"] for r in reasons]
        claims = [s["claim"] for s in page["claims"][name]]
        if Counter(map(signature, claims)) != Counter(map(signature, promised)):
            record("error different claims", name, claims, promised)
        details = json.loads(node.get("data-rv-details", "{}"))
        items = details.get("items", [])
        texts = [i["text"] for i in items]
        if (
            texts != list(map(sentence, claims))
            or not texts
            or not texts[0].startswith("The body of ")
            or any(not i.get("pieces") for i in items)
            or html.unescape(node.get("data-tooltip-text", "")) != " ".join(texts)
        ):
            record("error bullet", name, claims, texts, node.get("data-tooltip-text"))
        rects = [r for r in node if r.tag.endswith("}rect")]
        dim = [
            tuple(float(r.get(k)) for k in ("x", "y", "width", "height")) for r in rects
        ]
        if (
            len(dim) != 2
            or dim[0] != dim[1]
            or min(dim[0]) <= 0
            or rects[0].get("pointer-events") != "none"
            or rects[1].get("pointer-events") != "stroke"
            or rects[1].get("fill") != "none"
        ):
            record("error hit area", name, dim)
            continue
        if dim[0] in rectangles:
            record("error identical borders", name, rectangles[dim[0]])
        rectangles[dim[0]] = name
    missing = {k for k, m in marks.items() if m["kind"] == "Frame"} ^ nodes.keys()
    if missing:
        record("error unpainted frame", sorted(missing))
    for body, rustc in bodies.items():
        if rustc["kind"] == "Closure" and body not in seen:
            src = rustc["source"]
            record(
                "no frame for closure"
                + (" in expansion" if src["macros"] or src["lowering"] else ""),
                body,
                rustc["name"],
                src,
            )
    return count, issues


def verify_coroutines(sample, dest):
    """The rustc inventory includes generated poll bodies among closures.

    Ask a separate compiler for the exact receiver of every missing name.
    Matching a file containing an async block would not suffice.
    """
    sources = json.loads((sample / "sources.json").read_text())
    missing = {}
    for row in gzip.open(dest / "frames.jsonl.gz"):
        program, problem, *args = json.loads(row)
        if problem.startswith("no frame for closure"):
            missing.setdefault(program, []).append(args)
    checked = []
    failures = []
    for program, names in sorted(missing.items()):
        source = sources[program]
        with tempfile.TemporaryDirectory() as d:
            out = Path(d) / "page.mir"
            subprocess.run(
                [
                    str(Path(os.environ["TC"]) / "bin/rustc"),
                    "--edition=2024",
                    "--crate-type=lib",
                    "--crate-name=user_code",
                    "--emit=mir",
                    "-A",
                    "warnings",
                    source,
                    "-o",
                    str(out),
                ],
                check=True,
                capture_output=True,
            )
            code = out.read_text().splitlines()
        for body, name, span in names:
            rows = [
                s.replace(source, Path(source).name)
                for s in code
                if s.startswith(f"fn {name}(_1: Pin<&mut {{async ") and " -> Poll<" in s
            ]
            if not rows and "::" in name:
                # Method bodies are headed by <impl at file:line:...>.
                # Both the generated name and the concrete future
                # type on the receiver must identify the same method.
                method, suffix = name.rsplit("::", 1)
                label = method.rsplit("::", 1)[-1]
                receiver = (
                    f"{label}::{suffix}(_1: Pin<&mut {{async fn body of {method}()}}>"
                )
                rows = [
                    s.replace(source, Path(source).name)
                    for s in code
                    if s.startswith("fn <impl at ")
                    and s.partition(">::")[2].startswith(receiver)
                    and " -> Poll<" in s
                ]
            item = [program, body, name, span, rows]
            (checked if len(rows) == 1 else failures).append(item)
    (dest / "poll.json").write_text(
        json.dumps(
            dict(checked=checked, failures=failures), indent=2, ensure_ascii=False
        )
        + "\n"
    )
    print(
        sample.name, "compiler poll bodies", len(checked), "unexplained", len(failures)
    )
    assert not failures, failures[:3]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sample", type=Path)
    parser.add_argument("dest", type=Path)
    parser.add_argument("prior", type=Path, nargs="*")
    parser.add_argument("--verify-coroutines", action="store_true")
    args = parser.parse_args()
    args.dest.mkdir(parents=True, exist_ok=True)
    pairs = []
    for file in sorted((args.sample / "pages").glob("*.json.gz")):
        prior = (d / "pages" / file.name for d in args.prior)
        pairs.append((file, next((p for p in prior if p.is_file()), None)))
    counts, pages = Counter(), Counter()
    with gzip.GzipFile(
        args.dest / "frames.jsonl.gz", "wb", mtime=0
    ) as f, ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for count, issues in pool.map(read, pairs, chunksize=4):
            counts.update(count)
            pages.update([k for k, v in count.items() if v])
            for issue in issues:
                f.write((json.dumps(issue, ensure_ascii=False) + "\n").encode())
    result = {k: [counts[k], pages[k]] for k in sorted(counts)}
    print(args.sample.name, result)
    (args.dest / "frames.json").write_text(json.dumps(result, indent=2) + "\n")
    if args.verify_coroutines:
        verify_coroutines(args.sample, args.dest)
    assert pairs and not any(k.startswith("error") for k in counts)


if __name__ == "__main__":
    main()
