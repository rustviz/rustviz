#!/usr/bin/env python3
"""Compare the teaching clauses and pin IDs in two sets of RustViz SVGs.

Usage: python3 scripts/clause-parity.py OLD_DIR NEW_DIR > parity.tsv

Both directories must contain the same relative .svg paths. For each
fixture, clauses form a set at each (data-rv-var, gutter row). A line or
bracket contributes its tooltip across its inclusive row range; headers
use an empty row and arrows use their starting column. Added visual rows
share the gutter number assigned by the renderer.

The TSV lists lost and new clauses as unjudged, ready for a reviewer to
set judged-true or judged-false. ID rows have an empty status and give full
XML-decoded IDs (including part and duplicate suffixes) and an optional
replacement for each lost ID. Read the TSV with a tab-delimited CSV reader.
To migrate a pin, look up its (fixture, id) on a lost row. Use XML escaping
when a test matches the serialized attribute instead of its decoded value.

Exit status: 0 for parity, 1 for differences, 2 for invalid input.
Run the focused tests with python3 -m doctest scripts/clause-parity.py.
"""

import argparse
from collections import Counter, defaultdict
import csv
from dataclasses import dataclass
from html import unescape
from pathlib import Path
import re
import sys
import xml.etree.ElementTree as ET


PIN_KINDS = {"dot", "arrow", "line", "branch_line", "bracket", "stop_bar"}
BREAK_TAG = re.compile(r"</?(?:br|div|p|li|ul|ol)(?=[\s/>])[^>]*>", re.IGNORECASE)
INLINE_TAG = re.compile(r"</?(?:span|b|strong|em|i|code|small|u|sub|sup)(?=[\s/>])[^>]*>", re.IGNORECASE)
SENTENCE_END = re.compile(r"""
    <(?P<styled>span|code)(?=[\s>])[^>]*>.*?</(?P=styled)\s*>
  | (?P<quoted>`[^`]*`)
  | [.!?]+[\"'’”)]*(?:</[a-z]+\s*>)*(?=\s|&nbsp;|$)
""", re.VERBOSE | re.IGNORECASE | re.DOTALL)


def tooltip_clauses(title):
    """Split HTML tooltip text, after the surrounding SVG is XML-decoded.

    >>> sorted(tooltip_clauses('• <span>p.1</span> moves.  Next &lt;T&gt;.<br />• It uses `x? y`.'))
    ['It uses `x? y`.', 'Next <T>.', 'p.1 moves.']
    >>> tooltip_clauses('  &amp;T  stays\xa0 borrowed  ')
    frozenset({'&T stays borrowed'})
    >>> sorted(tooltip_clauses('<span>println!</span> borrows x. x stays owned.'))
    ['println! borrows x.', 'x stays owned.']
    """
    def plain(text):
        text = unescape(INLINE_TAG.sub("", text))
        return " ".join(text.split()).removeprefix("•").lstrip()

    clauses = set()
    for block in BREAK_TAG.split(title):
        start = 0
        for match in SENTENCE_END.finditer(block):
            if match.lastgroup is not None:
                continue
            clauses.add(plain(block[start:match.end()]))
            start = match.end()
        clauses.add(plain(block[start:]))
    return frozenset(clauses - {""})


@dataclass(frozen=True)
class Pin:
    kind: str
    column: str
    target: str
    rows: tuple[int, int]
    events: tuple[str, ...]
    state: str = ""
    part: str = ""
    drop: str = ""
    clauses: frozenset[str] = frozenset()

    def signature(self):
        return (self.kind, self.column, self.target, tuple(sorted(self.events)),
                self.state, self.part, self.drop, self.clauses)


def read_svg(path):
    """Return the clauses by column and row, and the pinnable elements by ID.

    >>> from io import StringIO
    >>> svg = StringIO('''<svg xmlns="http://www.w3.org/2000/svg">
    ... <line data-rv-id="x@L2-3:line:full_privilege" data-rv-kind="line"
    ...       data-rv-var="x" data-rv-line="2" data-rv-line-end="3"
    ...       data-rv-state="full_privilege" data-tooltip-text="x holds a value."/>
    ... </svg>''')
    >>> clauses, pins = read_svg(svg)
    >>> sorted(clauses.items())
    [(('x', 2), {'x holds a value.'}), (('x', 3), {'x holds a value.'})]
    >>> pins['x@L2-3:line:full_privilege'].rows
    (2, 3)
    """
    root = ET.parse(path).getroot()
    if root.tag.rsplit("}", 1)[-1] != "svg":
        raise ValueError("expected an SVG root element")

    clauses = defaultdict(set)
    pins = {}
    for node in root.iter():
        kind = node.get("data-rv-kind", "")
        column = node.get("data-rv-var", "")
        title = node.get("data-tooltip-text")
        if title is None and kind:
            # A renderer can also supply a native SVG title.
            title = node.findtext("{*}title")
        if title is None and kind not in PIN_KINDS:
            continue

        line = node.get("data-rv-line")
        end_line = node.get("data-rv-line-end", line)
        row = int(line) if line is not None else 0
        end = int(end_line) if end_line is not None else 0
        if end < row or (row < 1 and kind != "header"):
            raise ValueError(f"invalid gutter rows for {node.get('data-rv-id')!r}")
        if not column:
            raise ValueError(f"missing column for {node.get('data-rv-id')!r}")

        text = tooltip_clauses(title) if title else frozenset()
        if text:
            for covered_row in range(row, end + 1):
                clauses[column, covered_row].update(text)

        if kind in PIN_KINDS:
            element_id = node.get("data-rv-id")
            if not element_id or element_id in pins:
                raise ValueError(f"missing or duplicate pin ID {element_id!r}")
            pins[element_id] = Pin(
                kind, column, node.get("data-rv-to", ""), (row, end),
                tuple(node.get("data-rv-event", "").split()),
                node.get("data-rv-state", ""), node.get("data-rv-part", ""),
                node.get("data-rv-drop", ""), text,
            )
    return clauses, pins


def map_ids(old, new):
    """Match lost IDs to new IDs with the same non-row attributes and clauses.

    Match a unique same-row event reorder first, then a unique row/range
    change. Identical elements sharing a gutter row remain ambiguous even
    if one of their IDs survives in both renders.

    >>> old = {'a': Pin('dot', 'x', '', (1, 1), ('move', 'acquire'))}
    >>> new = {'b': Pin('dot', 'x', '', (1, 1), ('acquire', 'move')),
    ...        'c': Pin('dot', 'x', '', (2, 2), ('move', 'acquire'))}
    >>> map_ids(old, new)
    {'a': 'b'}
    >>> map_ids(old, {'c': new['c']})
    {'a': 'c'}
    >>> map_ids(old, {'c': new['c'], 'd': new['c']})
    {}
    >>> map_ids(dict(old, retained=old['a']), {'c': new['c'], 'retained': old['a']})
    {}
    >>> from dataclasses import replace
    >>> map_ids(old, {'c': replace(new['c'], clauses=frozenset({'x was copied.'}))})
    {}
    """
    lost = old.keys() - new.keys()
    added = new.keys() - old.keys()
    mapping = {}

    def location(pin):
        return pin.signature(), pin.rows

    before_locations = Counter(map(location, old.values()))
    after_locations = Counter(map(location, new.values()))

    def match_unique(key, changed):
        before = defaultdict(list)
        after = defaultdict(list)
        for element_id in lost:
            before[key(old[element_id])].append(element_id)
        for element_id in added:
            after[key(new[element_id])].append(element_id)
        for signature, sources in before.items():
            targets = after.get(signature, [])
            if len(sources) == len(targets) == 1:
                source, target = sources[0], targets[0]
                a, b = old[source], new[target]
                if before_locations[location(a)] == after_locations[location(b)] == 1 and changed(a, b):
                    mapping[source] = target
                    lost.remove(source)
                    added.remove(target)

    match_unique(location, lambda a, b: a.events != b.events)
    match_unique(Pin.signature, lambda a, b: a.rows != b.rows)
    return mapping


def differences(fixture, old, new):
    old_clauses, old_pins = old
    new_clauses, new_pins = new
    for column, row in sorted(old_clauses.keys() | new_clauses.keys()):
        before = old_clauses.get((column, row), set())
        after = new_clauses.get((column, row), set())
        for change, clauses in (("lost", before - after), ("new", after - before)):
            for clause in sorted(clauses):
                yield fixture, column, row or "", "", change, "unjudged", clause, "", "", ""

    mapping = map_ids(old_pins, new_pins)
    for change, left, right in (("lost", old_pins, new_pins), ("new", new_pins, old_pins)):
        for element_id in sorted(left.keys() - right.keys()):
            pin = left[element_id]
            row, end = pin.rows
            replacement = mapping.get(element_id, "") if change == "lost" else ""
            yield (fixture, pin.column, row, end if end != row else "", change,
                   "", "", pin.kind, element_id, replacement)


def svg_paths(directory):
    if not directory.is_dir():
        raise ValueError(f"not a directory: {directory}")
    return {path.relative_to(directory).as_posix(): path
            for path in directory.rglob("*.svg") if path.is_file()}


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("old", type=Path)
    parser.add_argument("new", type=Path)
    args = parser.parse_args()
    try:
        old = svg_paths(args.old)
        new = svg_paths(args.new)
        if old.keys() != new.keys():
            raise ValueError(f"fixture sets differ: only old={sorted(old.keys() - new.keys())}; "
                             f"only new={sorted(new.keys() - old.keys())}")
        if not old:
            raise ValueError("no SVG fixtures found")

        writer = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
        writer.writerow(("fixture", "column", "row", "row_end", "change", "status",
                         "clause", "kind", "id", "replacement_id"))
        changed = False
        for fixture in sorted(old):
            panels = []
            for path in (old[fixture], new[fixture]):
                try:
                    panels.append(read_svg(path))
                except (ET.ParseError, ValueError) as error:
                    raise ValueError(f"{path}: {error}") from error
            for row in differences(fixture, *panels):
                writer.writerow(row)
                changed = True
        return int(changed)
    except (OSError, ValueError) as error:
        parser.exit(2, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    sys.exit(main())
