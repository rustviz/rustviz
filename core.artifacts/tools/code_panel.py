"""Compare rendered code and link contents to loaded program files.

This check reads XML text nodes in order. It allows removal of the
annotation suffix, visible control pictures and tab expansion. It uses
the row map to select shown rows, independently checking that all hidden
programs have a marker. It cannot decide which items a marker hides.
"""

import gzip, json, os, re, sys, unicodedata, xml.etree.ElementTree as ET
from pathlib import Path
from collections import Counter
from concurrent.futures import ProcessPoolExecutor

main, extra, dest = map(Path, sys.argv[1:])
marker = re.compile(r"//\s*rustviz\s*:\s*(hide|skip)(?:\s|$)")


def plain(source):
    out = []
    col = 0
    for c in source:
        if c == "\t":
            width = 4 - col % 4
            out.append(" " * width)
            col += width
            continue
        if c in "\ue000\ue001\ufffe\uffff":
            c = "\ufffd"
        if ord(c) < 32:
            c = chr(0x2400 + ord(c))
        col += (
            0
            if unicodedata.combining(c)
            else 2 if unicodedata.east_asian_width(c) in "WF" else 1
        )
        out.append(c)
    return "".join(out)


def measure(job):
    path, source = job
    page = json.load(gzip.open(path))
    text = Path(source).read_bytes().decode("utf-8-sig").replace("\r\n", "\n")
    lines = text.split("\n")
    if lines[-1] == "":
        lines.pop()
    data = page["checks"]
    by_row = data["rows"] or {}
    visible = {printed: int(source) for source, printed in by_row.items()}
    assert len(visible) == len(by_row)
    counts = Counter(programs=1, physical=len(lines), hidden=len(lines) - len(visible))
    fails = []

    def fail(kind, *detail):
        counts["issues"] += 1
        fails.append((kind, *detail))

    if counts["hidden"] and not any(marker.search(line) for line in lines):
        fail("missing_source_lines", counts["hidden"])
    marked, printed = Counter(), Counter()
    seen = []
    for row in ET.fromstring(page["code_panel"]).iter():
        if row.get("class") != "code":
            continue
        if row.get("data-rv-kind") != "code_line":
            counts["spacers"] += 1
            if "".join(row.itertext()).strip():
                fail("spacer_text", row.get("y"))
            continue
        number = int(row.attrib["data-rv-line"])
        seen.append(number)
        if number not in visible:
            fail("unmapped", number)
            continue
        original = visible[number]
        source = lines[original - 1]
        first = row[0]
        if first.get("class") != "line-number" or int(first.text) != number:
            fail("gutter", number)
        content = "".join(row.itertext())
        prefix = " " + first.text
        assert content.startswith(prefix) and content.endswith(" ")
        shown = content[len(prefix) : -1]
        if plain(source) != shown:
            offsets = [
                m.start()
                for m in marker.finditer(source)
                if plain(source[: m.start()].rstrip()) == shown
            ]
            if offsets:
                counts["markers"] += 1
            else:
                fail("source", number, original, source, shown)
        counts["lines"] += 1
        for part in row.iter():
            if "data-hash" not in part.attrib:
                continue
            label = "".join(part.itertext())
            printed[original, label] += 1
            counts["words"] += 1
    if seen != sorted(visible):
        fail("printed", seen, sorted(visible))
    for mark in data["marks"]["list"]:
        kind = mark["kind"]
        if isinstance(kind, dict) and "CodeWord" in kind:
            row = mark["rows"][0]
            start, end = [kind["CodeWord"][k] for k in ("from", "to")]
            raw = lines[row - 1].encode()[start:end].decode()
            label = plain(raw)
            marked[row, label] += 1
            on = mark.get("on")
            if on is None:
                counts["without_endpoint"] += 1
            elif "Function" in on:
                counts["functions"] += 1
                if raw != on["Function"]:
                    fail("call_label", row, raw, on)
            else:
                counts["columns"] += 1
                if raw != on["Column"]["label"]:
                    fail("column_label", row, raw, on)
    for side, d in [
        ("missing_link", marked - printed),
        ("extra_link", printed - marked),
    ]:
        for (row, label), n in sorted(d.items()):
            fail(side, row, label, n)
    return path.stem, counts, fails


if __name__ == "__main__":
    jobs = []
    for run in [main, extra]:
        for name, source in json.loads((run / "sources.json").read_text()).items():
            jobs.append((run / "pages" / (name + ".json.gz"), source))
    counts = Counter()
    reports = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for name, c, errors in pool.map(measure, jobs, chunksize=6):
            counts.update(c)
            if errors:
                reports[name] = errors
    print(counts, len(reports))
    dest.mkdir(parents=True, exist_ok=True)
    (dest / "code-panel.json").write_text(
        json.dumps(
            dict(totals=counts, affected=len(reports), issues=reports),
            indent=2,
            ensure_ascii=False,
        )
        + "\n"
    )
    if reports:
        sys.exit(1)
