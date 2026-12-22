#!/usr/bin/env python3
"""First step for a part: list the faults that repeat, before reading any page.

    scripts/old-test-finds.py DUMP_DIR [PROGRAM...] > finds.tsv

Reads the marks that `dump_programs` or `RV_REGRESSIONS_DUMP` wrote (see
old-test-view.py), or `RV_LEARNER_DUMP`, of all programs in DUMP_DIR or of those named. Prints one
row per program and kind: its first mark, and how many there are. The columns
are those of finds.tsv. A summary goes to stderr. KIND=missing-arrow lists
every mark of one kind. `KIND='told-lone-dot (often fine)'` is only listed that way.

Each row is a *candidate*: a pattern in the texts or the marks, not a proof.
Read the page, and ask rustc (old-test-probe.py), before a row goes into the
report or a `known_wrong`. What no pattern shows still needs the page read.
"""
import importlib.util, os, re, sys
import xml.etree.ElementTree as ET
from collections import Counter, defaultdict
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
spec = importlib.util.spec_from_file_location("view", Path(__file__).with_name("old-test-view.py"))
view = importlib.util.module_from_spec(spec)
spec.loader.exec_module(view)

# kind: (misleads a beginner, what to look for, the pattern in a text)
TEXTS = {
    "one-of-two-borrows-ends": ("yes", "one borrow ends and another goes on, told as one borrow",
        r"borrow of \S+ ends (when|for|if|in) .* and continues (when|for|to|in)"),
    "end-before-the-write": ("yes", "the borrow's end is told before the write made through it",
        r"borrow of \S+( created for \S+)? ends here\. (When [^.]*, t|T)his (writes|assignment writes)"),
    "unique-borrow-called-immutable": ("yes", "a closure's exclusive access is called an immutable or unique borrow",
        r"unique (immutable )?borrow|borrows \S+ uniquely"),
    "ends-not-told-apart": ("a little", "two borrows of one variable end, and the first has no name",
        r"borrow of (\S+) ends here\. The (?:im)?mutable borrow of \1 (?:for|created for) "),
    "compiler-words (known)": ("yes", "words of the compiler",
        r"checker|[Tt]racking|drop flag|destructor|reborrow|lifetime Rust inferred|two-phase|discriminant|\bMIR\b"),
    "on-this-path": ("a little", "doesn't name the condition, or stands on a line without a fork", r"[Oo]n this path"),
    "exit-told-again (known)": ("a little", "the return of an earlier line is told again", r"[Oo]n (the |a )?return at L"),
    "if-the-call-returns": ("a little", "nothing asks that here", r"if the call returns"),
    "caption-without-content": ("a little", "says nothing about the variable", r"This line tracks"),
    "article": ("no", "a for an", r"\b(?:holds|owns|returns|receives|gets) a (?:[AEFHILMNORSX]\b|[AEIO][a-z])"),
    "lower-case-sentence": ("no", "a sentence starts with a small letter", r"^(the|when|this|in|on) |\. (the|when|this) "),
}
BRANCH_VALUE = re.compile(r"\s*(?:let (?:mut )?)?([\w.*]+)(?:: [^=]+)? = (?:if|match|loop)\b.*[^;]$")


def strokes(svg):
    """{column: [segment]} and [(mark id, column, x, y, text)] of the dots of a panel."""
    root = ET.parse(svg).getroot()
    lines, dots = defaultdict(list), []
    for g in root.iter():
        kind = g.get("data-rv-kind")
        if not g.get("data-rv-id") or g.get("data-rv-part") is not None:
            continue
        if kind in ("line", "branch_line"):
            points = []
            for d in g.iter():
                if d.get("x1"):
                    points += [(float(d.get("x1")), float(d.get("y1"))), (float(d.get("x2")), float(d.get("y2")))]
                if d.get("points") and "notch" not in (d.get("style") or ""):
                    n = [float(x) for x in re.split("[ ,]+", d.get("points").strip())]
                    points += zip(n[::2], n[1::2])
            lines[g.get("data-rv-var")] += zip(points, points[1:])
        elif kind == "dot":
            c = next((c for c in g.iter() if c.get("cx")), None)
            if c is not None:
                dots.append((g.get("data-rv-id"), g.get("data-rv-var"), float(c.get("cx")), float(c.get("cy")), g.get("data-tooltip-text") or ""))
    return lines, dots


def screens(prog, dump):
    """(kind, line, column) of every candidate."""
    path = dump / f"{prog.replace('/', '__')}.txt"
    # (The learner table's ids have no folder.)
    file = next(f for f in (view.old_tests.PROGRAMS / f"{prog}.rs", view.old_tests.PROGRAMS / f"learner/{prog}.rs") if f.exists())
    source = [""] + file.read_text().split("\n")
    marks = view.marks(path)
    ends, arrows, held, drops = defaultdict(set), set(), {}, defaultdict(set)
    states = defaultdict(list)
    for name, a, b, kind, field, tip, _ in marks:
        for k, (_, _, pattern) in TEXTS.items():
            if re.search(pattern, tip):
                yield k, a, name
        if kind == "arrow":
            source_, _, to = name.partition(">")
            arrows |= {(source_, a), (to, a)}
        elif kind in ("line", "branch_line"):
            states[name].append((a, b, field.split()[0] if field else "", tip))
            if m := re.search(r"borrowed (?:im)?mutably through (\S+?)\. |(?:im)?mutably borrowed through (\S+?)\. ", tip):
                held[name] = (m[1] or m[2], *([min(a, held[name][1]), max(b, held[name][2])] if name in held else [a, b]))
        elif kind == "dot":
            sentences = [s.lower() for s in re.split(r"(?<=\.) ", tip)]
            bare = [re.sub(r"^when [^,]*, ", "", s) for s in sentences]
            if any(y in (x, z) and re.search(r"ends|stops", x) for x, z, y in zip(sentences, bare, sentences[1:])):
                yield "same-sentence-twice", a, name
            if re.search(r"borrow of " + re.escape(name) + r"\b[^.]* ends", tip):
                ends[name].add(a)
            if "resource is dropped" in tip:
                drops[name].add(a)
            # `x = if c {` stores at the end of the statement.
            m = BRANCH_VALUE.match(source[a]) if a < len(source) else None
            if m and "let " not in source[a] and (name == m[1] or name.startswith(m[1] + ".")) and re.search(r"receives|now holds", tip):
                yield "assignment-told-early", a, name
    # A holder that ends two borrows on one line, with an arrow to one lender only.
    by_holder = defaultdict(set)
    for name, a, b, kind, field, tip, _ in marks:
        if kind in ("line", "branch_line") and name in held:
            by_holder[held[name][0]].add(name)
    for lenders in by_holder.values():
        for lender in lenders:
            for row in ends[lender]:
                if row >= held[lender][2] and (lender, row) not in arrows and any((o, row) in arrows and row in ends[o] for o in lenders - {lender}):
                    yield "missing-arrow", row, lender
    # The holder is dropped on several exits, the lender's end told on some of them.
    for lender, (holder, first, last) in held.items():
        rows = {r for r in drops[holder] if first < r <= last}
        if len(rows) > 1 and rows & ends[lender] and rows - ends[lender]:
            yield "borrow-end-missing-on-one-exit", min(rows - ends[lender]), lender
    # `self holds a mutable reference` while a field is borrowed.
    for name, spans in states.items():
        for a, b, state, tip in spans:
            if tip.endswith("holds a mutable reference here.") and state == "full_privilege":
                field = next((f for f, other in states.items() if f.startswith(name + ".") for c, d, s, _ in other
                              if s in ("partial_privilege", "revoked_privilege") and a < d and c < b), None)
                if field:
                    yield "whole-line-without-field-borrow", a, name
                    break
    svg = path.with_suffix(".svg")
    if svg.exists():
        lines, dots = strokes(svg)
        for ident, var, x, y, tip in dots:
            column = re.sub(r"@b\d+_p[\d.]+", "", var)
            row = int(re.search(r"@L(\d+)", ident)[1])
            touch = [s for s in lines[var] if min(s[0][1], s[1][1]) - 6 <= y <= max(s[0][1], s[1][1]) + 6
                     and min(s[0][0], s[1][0]) - 6 <= x <= max(s[0][0], s[1][0]) + 6]
            if touch and not tip and all(max(s[0][1], s[1][1]) <= y + 6 for s in touch) and (column, row) not in arrows:
                yield "silent-dot-at-line-end", row, column
            if touch or (column, row) in arrows:
                continue
            # (With words, a dot off its line is fine after a move or for a one-row temporary.)
            yield ("silent-lone-dot" if not tip else "told-lone-dot (often fine)"), row, column


STATED = {
    "assignment-told-early": ("yes", "the value of `x = if ... {` is told where the statement starts, not where it is stored"),
    "missing-arrow": ("yes", "the holder ends two borrows here, and one lender has no arrow"),
    "borrow-end-missing-on-one-exit": ("yes", "the holder is dropped on this exit too, but the end of the borrow isn't told"),
    "whole-line-without-field-borrow": ("yes", "the whole is told as free while a field is borrowed"),
    "same-sentence-twice": ("a little", "the same end twice in one text, not told apart"),
    "silent-lone-dot": ("a little", "a dot with no words, no line and no arrow"),
    "silent-dot-at-line-end": ("a little", "the line stops in a dot without words"),
    "told-lone-dot (often fine)": ("no", "a dot with words off its line: fine for a scope end after a move or a one-row temporary"),
}


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    dump = Path(sys.argv[1])
    progs = sys.argv[2:] or sorted(p.stem.replace("__", "/") for p in dump.glob("*.txt"))
    only, rows, count = os.environ.get("KIND"), [], Counter()
    for prog in progs:
        found = defaultdict(list)
        for kind, line, name in screens(prog, dump):
            if (line, name) not in found[kind]:
                found[kind].append((line, name))
        if only != "told-lone-dot (often fine)":
            found.pop("told-lone-dot (often fine)", None)
        for kind, at in found.items():
            count[kind] += 1
            misleads, what = STATED.get(kind) or TEXTS[kind][:2]
            for line, name in (sorted(at) if only == kind else sorted(at)[:1] if not only else []):
                rows.append((prog, str(line), name, what + (f" ({len(at)} marks)" if len(at) > 1 and not only else ""), "", misleads, kind))
    order = {k: i for i, k in enumerate([*TEXTS, *STATED])}
    rows.sort(key=lambda r: ({"yes": 0, "a little": 1}.get(r[5], 2), order[r[6]], r[0]))
    print("program\tline\tvariable\twhat is wrong\trustc's evidence\tmisleads a beginner\tkind")
    for r in rows:
        print("\t".join(r))
    for kind, n in count.most_common():
        print(f"{n:4} programs  {kind}", file=sys.stderr)


if __name__ == "__main__":
    main()
