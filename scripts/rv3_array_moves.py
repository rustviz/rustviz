"""Read fixed array moves on the stroke immediately after an irrefutable pattern.

This check uses raw Move operands, including subslices, and an independent
rustc edit on the displayed binding. It does not use the proof log or the
producer's descriptions of which fields or indices are missing.
"""
import re


def pattern(d, b):
    r = d.bodies[b.body]
    param = r["vars"][b.local]
    shape = re.fullmatch(r"\[.+; (\d+)\]", param["ty"])
    if not (shape and param["arg"]):
        return
    size = int(shape[1])
    indices, rows, exits = set(), set(), set()
    # Restrict inference to one line of unconditional entry-block moves.
    # No other move, store, refill or intervening drop on this binding.
    for e in d.events(b, ("Move", "Assignment", "CallResult", "DropSite", "ScopeEnd")):
        block, _ = e["at"]
        if r["blocks"][block]["cleanup"]:
            continue
        if e["k"] in ("DropSite", "ScopeEnd") and not e["place"]["projection"]:
            exits.add(d.site(b, e)["line"])
            continue
        proj = e["place"]["projection"]
        if block or e["k"] != "Move" or e["copy_type"] or len(proj) != 1:
            return
        if "constant_index" in proj[0]:
            c = proj[0]["constant_index"]
            if c["from_end"] or c["min_length"] != size or not e["move_out"]:
                return
            first, end = c["offset"], c["offset"] + 1
        elif "subslice" in proj[0]:
            c = proj[0]["subslice"]
            if c["from_end"]:
                return
            first, end = c["from"], c["to"]
        else:
            return
        if not 0 <= first < end <= size or not indices.isdisjoint(range(first, end)):
            return
        indices.update(range(first, end))
        rows.add(d.site(b, e)["line"])
    if len(rows) == len(exits) == 1 and len(indices) > 1:
        return rows.pop(), exits.pop(), sorted(indices)


def read(words, subject, expected, brief):
    """Expand exactly the indices claimed. Reject overlaps and missing items."""
    restriction = (f" No whole use of {subject}." if brief else
                   f" You can’t use {subject} as a whole.")
    suffix = (" moved out." if brief else " were moved out.") + restriction
    if not words.endswith(suffix):
        return False
    term = re.compile(re.escape(subject) + r"\[(0|[1-9]\d*)\]")
    found = []
    for part in re.split(r", (?:and )?| and ", words[:-len(suffix)]):
        bounds = part.split(" through ")
        names = [term.fullmatch(x) for x in bounds]
        if len(names) > 2 or not all(names):
            return False
        start, last = int(names[0][1]), int(names[-1][1])
        if last < start or last - start >= len(expected) or (len(names) == 2 and last == start):
            return False
        found.extend(range(start, last + 1))
    return found == expected


def inspect(d):
    # Work both ways. A missing stroke cannot nominate itself for a check.
    expected = {}
    for bindings in d.bindings.values():
        for b in bindings:
            if moved := pattern(d, b):
                expected[b] = moved
    found = set()
    for m in d.marks:
        if m.role not in ("line", "branch_line") and any(
                "] through " in w and "moved out." in w for w in m.words):
            d.flag(m, "array restriction on wrong mark", m.role)
    for m, _ in d.strokes:
        claim = any(s and "] through " in s and "moved out." in s for s in m.words)
        b = m.binding
        info = expected.get(b)
        if (not info or m.role != "line" or m.lane or m.column != b.name
                or (m.line, m.end) != info[:2] or m.line >= m.end):
            if claim:
                d.flag(m, "array range without matching moves", [m.line, m.end, info])
            continue
        row, _, elements = info
        if not claim and len(elements) <= 12:
            continue
        found.add(b)
        d.stats["array pattern indices"] += len(elements)
        if not m.hit or not all(m.words):
            d.flag(m, "array restriction unreachable", [row, elements])
        for style, words in enumerate(m.words):
            if not words or not read(words, b.name, elements, style):
                d.flag(m, "wrong array elements or whole use", [row, elements], style)
        result = d.probe(m, b, b.name)
        if result != "E0382":
            d.flag(m, "array whole read unconfirmed", result)
        else:
            d.stats["array forbidden read"] += 1
    for b in expected.keys() - found:
        row, end, elements = expected[b]
        if len(elements) > 12:
            from rv3_readback import Mark
            missing = Mark(None, b.name, row, end, "", [], [], b, "line")
            d.flag(missing, "missing array stroke", [row, end, elements])
