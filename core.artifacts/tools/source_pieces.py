"""Compare every drawn underline with the bytes in the input program.

python3 -IB core.artifacts/tools/source_pieces.py PAGES OUT [PRIOR]

PAGES is the output of pages.py --checks. Compare the pieces on the
finished SVG with the compiler offsets in the mark's evidence. The
browser check separately measures the positions of the actual glyphs.
PRIOR, if supplied, is a drawing of these inputs before joining lines.
"""

import argparse, bisect, gzip, json, os, re, unicodedata
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree.ElementTree import fromstring


def columns(text):
    result = []
    position = 0
    for c in text:
        if c == "\t":
            width = 4 - position % 4
            result.append(" " * width)
        else:
            width = (
                0
                if unicodedata.combining(c)
                else 1 + int(unicodedata.east_asian_width(c) in "WF")
            )
            result.append(c)
        position += width
    return "".join(result)


def numbered_lines(panel):
    for e in fromstring(panel).iter():
        if e.get("data-rv-kind") == "code_line":
            g = next(iter(e))
            yield int(e.get("data-rv-line")), "".join(e.itertext())[
                len(e.text or "") + len("".join(g.itertext())) :
            ]


def causes(mark):
    for body, group in mark["reason"]["parts"]:
        for r in group["causes"]:
            if r["fact"] not in group.get("omitted", ()):
                yield body, r


def events(p, resolve=False):
    # Count witnesses, not IDs. A joined line or dot must still
    # account for every mark in each contributing body.
    for m in p["checks"]["marks"]["list"]:
        for body, r in causes(m):
            fact = r["fact"]
            col = (
                (m.get("on") or {}).get("Column")
                if isinstance(m.get("on"), dict)
                else None
            )
            # The checker interns projections in discovery order.
            # Compare the corresponding places as a second test when
            # a column index changed between the two revisions.
            if resolve and col and isinstance(fact, dict):
                tag = next(iter(fact))
                key = [col.get("label"), col.get("places")]
                if tag == "Header":
                    fact = {"Header": key}
                elif tag == "Line":
                    fact = {"Line": [key, fact[tag][1]]}
                elif tag == "Strand":
                    fact = {"Strand": dict(fact[tag], slot=key)}
            yield (
                json.dumps(m["kind"], sort_keys=True),
                body,
                r["at"],
                r.get("way"),
                r.get("jump"),
                json.dumps(fact, sort_keys=True),
            )


def selection(source, lines, report, counts):
    # rustc normalizes a BOM and CRLF before interning spans.
    data = Path(source).read_text(encoding="utf-8-sig").encode("utf8")
    offsets = [0] + [m.end() for m in re.finditer(b"\n", data)]
    # The display may omit whole functions or the comment after
    # a statement. Match a displayed row against the *whole* source
    # line first, then its exact prefix before a directive. Control
    # pictures consume one UTF-16 unit, like the XML-illegal scalar.
    source_lines = data.decode().split("\n")
    rendered_source = []
    markers = re.compile(r"//\s*rustviz\s*:\s*(?:skip|hide)(?=\s|$)")

    def rendered(line):
        return "".join(
            (
                chr(0x2400 + ord(c))
                if ord(c) < 32 and c not in "\n\r\t"
                else "�" if c in "\ufffe\uffff" else c
            )
            for c in columns(line)
        ).rstrip()

    for line in source_lines:
        choices = {rendered(line): len(line.encode())}
        for m in markers.finditer(line):
            prefix = line[: m.start()].rstrip()
            choices[rendered(prefix)] = len(prefix.encode())
        rendered_source.append(choices)
    projected = {}
    prev = 0
    for number, text in sorted(lines.items()):
        raw = text.rstrip()
        pos = next(
            (i for i in range(prev, len(source_lines)) if raw in rendered_source[i]),
            None,
        )
        if pos is None:
            report("unmatched source line", number, raw)
            pos = prev
        else:
            if pos != prev:
                counts["skipped source rows"] += pos - prev
            if raw != columns(source_lines[pos]).rstrip():
                counts["directives or XML pictures"] += 1
        # A span crossing a stripped directive ends at the last byte of
        # the visible prefix on that row. Retain the whole input when a
        # marker occurs inside a string or an ordinary comment.
        projected[pos] = number, (
            rendered_source[pos].get(raw) if pos < len(rendered_source) else None
        )
        prev = pos + 1

    def expected(span):
        lo, hi = span
        result = []
        for n in range(
            bisect.bisect_right(offsets, lo) - 1, bisect.bisect_left(offsets, hi)
        ):
            if n not in projected:
                continue
            line_start = offsets[n]
            row, size = projected[n]
            end = line_start + size if size is not None else len(data)
            chosen = data[max(lo, line_start) : min(hi, end)].decode("utf-8")
            text = chosen.strip()
            if not text:
                continue
            prefix = (
                data[line_start : max(lo, line_start)].decode("utf-8")
                + chosen[: len(chosen) - len(chosen.lstrip())]
            )
            a = len(columns(prefix).encode("utf-16-le")) // 2
            b = len(columns(prefix + text).encode("utf-16-le")) // 2
            result.append((row, a, b))
        return tuple(result)

    return expected


def process(pair):
    filename, source, old = pair
    program = filename.name[:-8]
    p = json.load(gzip.open(filename))
    marks = p["checks"]["marks"]
    by_id = {k: marks["list"][i] for k, i in marks["elements"]}
    lines = dict(numbered_lines(p["code_panel"]))
    counts = Counter()
    problems = []

    def report(key, id, detail):
        counts[key] += 1
        problems.append((program, key, id, detail))

    if old and old.is_file():
        prev = json.load(gzip.open(old))
        before = Counter(events(prev))
        after = Counter(events(p))
        counts["previous causes"] += before.total()
        counts["now causes"] += after.total()
        for name, diff in [
            ("missing input", before - after),
            ("additional input", after - before),
        ]:
            for item, n in diff.items():
                for i in range(n):
                    report(name, item[0], item[1:])
        if before - after:
            a, b = Counter(events(prev, True)), Counter(events(p, True))
            for item, n in (a - b).items():
                for i in range(n):
                    report("missing after resolving columns", item[0], item[1:])
        counts["previous lines"] += sum(
            m.get("data-rv-kind") in ("line", "branch_line")
            for m in fromstring(prev["timeline_panel"]).iter()
        )
    rendered = defaultdict(list)
    expected = selection(source, lines, report, counts)

    for e in fromstring(p["timeline_panel"]).iter():
        if e.get("data-rv-kind") in ("line", "branch_line"):
            counts["now lines"] += 1
        if "tooltip-trigger" not in e.get("class", "").split():
            continue
        mid = e.get("data-rv-id")
        kind = e.get("data-rv-kind")
        mark = by_id.get(mid)
        if not mark:
            report("no evidence", mid, kind)
            continue
        info = json.loads(e.get("data-rv-details", "{}"))
        items = info.get("items", [])
        segments = [tuple(map(tuple, q)) for q in info.get("pieces", [])]
        counts["triggers"] += 1
        counts[kind] += 1
        counts["pieces"] += len(segments)
        counts["items"] += len(items)
        if not items or not segments:
            report("empty hover", mid, info)
        used = set()
        for item in items:
            used.update(item["pieces"])
            if not item["pieces"]:
                report("empty item", mid, item)
        if used != set(range(1, len(segments) + 1)):
            report("index", mid, info)
        if len(segments) != len(set(segments)):
            report("duplicate piece", mid, info)
        seen = set()
        for k, span in enumerate(segments):
            for r, a, b in span:
                try:
                    text = (
                        lines[r].encode("utf-16-le")[a * 2 : b * 2].decode("utf-16-le")
                    )
                    if len(text.encode("utf-16-le")) != (b - a) * 2 or not text.strip():
                        raise ValueError()
                except (KeyError, ValueError):
                    report("bad selection", mid, [r, a, b])
            if span and seen and (span[-1][0], span[-1][2]) <= max(seen):
                report("disjoint out of order", mid, info)
            if span:
                seen.add(span[0][:2])
        event_pieces = set()
        for _, r in causes(mark):
            event = r["data"].get("Event")
            if event and event["may"]:
                name = next(iter(event["what"]))
                if name == "Transfer":
                    name = next(iter(event["what"][name]))
                report(
                    "possible " + name,
                    mid,
                    [r.get("piece"), r["at"], r.get("way"), r.get("jump")],
                )
            if kind in ("call", "fn"):
                piece = r.get("sign", {}).get("token")
            else:
                piece = r.get("piece")
            if not piece:
                report("missing span", mid, r["fact"])
                continue
            try:
                target = expected(piece)
            except (ValueError, IndexError):
                report("bad span", mid, piece)
                continue
            if not target:
                report("no visible text", mid, piece)
            event_pieces.add(target)
        for span in set(segments) - event_pieces:
            report("extra underline", mid, [span, sorted(event_pieces)])
        for span in event_pieces - set(segments):
            report("no underline", mid, [span, segments])
        if kind in ("line", "branch_line"):
            # Endpoint adjacency in actual SVG coordinates. Keep lanes
            # and labels to distinguish a fork from an uninterrupted run.
            ink = next(
                (
                    c
                    for c in e
                    if c.get("points") and "transparent" in c.get("style", "")
                ),
                None,
            )
            if ink is None:
                report("no stroke path", mid, kind)
                continue
            pts = ink.get("points").split()
            sig = (
                e.get("data-rv-body"),
                e.get("data-rv-var"),
                kind,
                e.get("data-rv-state"),
                e.get("data-tooltip-text"),
            )
            rendered[sig].append((pts[0], pts[-1], mid))
    for group in rendered.values():
        starts = defaultdict(list)
        for a, b, i in group:
            starts[a].append(i)
        for a, b, i in group:
            for j in starts[b]:
                if i != j:
                    report("equal at endpoint", i, j)
    return program, counts, problems


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sample", type=Path)
    parser.add_argument("dest", type=Path)
    parser.add_argument("prior", type=Path, nargs="?")
    args = parser.parse_args()
    args.dest.mkdir(exist_ok=True, parents=True)
    sources = json.loads((args.sample / "sources.json").read_text())
    files = sorted((args.sample / "pages").glob("*.json.gz"))
    pairs = [
        (p, sources[p.name[:-8]], args.prior and args.prior / "pages" / p.name)
        for p in files
    ]
    counts = Counter()
    programs = Counter()
    with ProcessPoolExecutor(
        int(os.environ["STEVEDORE_THREADS"])
    ) as pool, gzip.GzipFile(args.dest / "pieces.jsonl.gz", "wb", mtime=0) as out:
        for name, cases, findings in pool.map(process, pairs, chunksize=4):
            counts += cases
            programs.update([k for k, v in cases.items() if v])
            for row in findings:
                out.write((json.dumps(row, ensure_ascii=False) + "\n").encode())
    result = {k: [n, programs[k]] for k, n in sorted(counts.items())}
    print(args.sample.name, len(files), result)
    (args.dest / "pieces.json").write_text(json.dumps(result, indent=2) + "\n")
    assert (
        files
        and counts["triggers"]
        and not any(
            counts[k]
            for k in (
                "bad span",
                "no evidence",
                "empty hover",
                "index",
                "duplicate piece",
                "empty item",
                "bad selection",
                "extra underline",
                "no underline",
                "no stroke path",
                "no visible text",
                "missing span",
                "unmatched source line",
            )
        )
    )
