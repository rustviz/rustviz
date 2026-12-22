#!/usr/bin/env python3
"""Which tests name a program, also through a constant.

    scripts/old_tests.py PROGRAM...

Prints `FILE:LINE  TEST  [through CONSTANT]` for every function, table entry
and constant of rustviz-lib/tests/ that names the program, with or without its
folder. The tables of `learner.rs` and `regressions/` are left out. The other
`old-test-*.py` scripts use this file.
"""
import re, sys
from functools import lru_cache
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TESTS = ROOT / "rustviz-lib/tests"
PROGRAMS = ROOT / "rustviz-plugin/tests"
HEAD = re.compile(r"( *)(?:pub(?:\([a-z]+\))? )?(fn|const|static) (\w+)|(    )(TooltipExpect) \{")


@lru_cache(None)
def items():
    """(file, first line, head line, last line, kind, name) from 0, of every fn, constant and table entry."""
    out = []
    for file in sorted(TESTS.rglob("*.rs")):
        if file.name == "learner.rs" or file.parent.name == "regressions":
            continue
        lines = file.read_text().split("\n")
        i = 0
        while i < len(lines):
            m = HEAD.match(lines[i])
            if not m:
                i += 1
                continue
            indent, kind, name = m[1] or m[4] or "", m[2] or m[5], m[3] or "entry"
            end = i
            ends_here = kind in ("const", "static") and lines[i].rstrip().endswith(";") or re.search(r"\{.*\}$", lines[i])
            if not ends_here:
                while end + 1 < len(lines) and not re.match(indent + r"[}\])]", lines[end]):
                    end += 1
            start = i
            while start and re.match(r"\s*(//|#\[)", lines[start - 1]):
                start -= 1
            out.append((file, start, i, end, kind, name))
            # The entries of a table are items of their own.
            i = i + 1 if kind in ("const", "static") else end + 1
    return out


@lru_cache(None)
def text(file):
    return file.read_text().split("\n")


def body(item):
    file, _, head, end, *_ = item
    return "\n".join(text(file)[head:end + 1])


def naming(program):
    """[(item, constant or None)]: the items that name the program."""
    base = re.escape(program.split("/")[-1])
    folder = re.escape(program.rsplit("/", 1)[0]) if "/" in program else r"[\w/]+"
    # A program of the same name in another folder is another program.
    name = re.compile(rf'"(?:{folder}/)?{base}(?:\.rs)?"')
    found, constants = [], []
    for item in items():
        if not name.search(body(item)):
            continue
        if item[4] in ("const", "static"):
            # A table's entries are found by themselves.
            if "TooltipExpect {" not in body(item):
                constants.append(item)
        else:
            found.append((item, None))
    have = {item for item, _ in found}
    for constant in constants:
        used = re.compile(rf"\b{constant[5]}\b")
        for item in items():
            if item[4] not in ("const", "static") and item not in have and used.search(body(item)):
                found.append((item, constant[5]))
                have.add(item)
    return found


if __name__ == "__main__":
    for program in sys.argv[1:]:
        print(program)
        for (file, _, head, _, _, name), constant in naming(program):
            print(f"  {file.relative_to(TESTS)}:{head + 1}  {name}" + (f"  [through {constant}]" if constant else ""))
