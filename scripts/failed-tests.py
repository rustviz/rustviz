#!/usr/bin/env python3
"""List the failing tests of a `cargo test` log, from libtest's summaries.

Usage: python3 scripts/failed-tests.py [--targets] [--counts] LOG

Prints one failing test name per line, sorted. With --targets, each name
is prefixed by its test target ("tests/learner.rs<TAB>name"). With --counts,
prints each target's "passed failed" totals instead.

The names come from the list libtest prints after each test binary has
finished ("failures:", one indented name per line, then "test result:").
Grepping the per-test status lines (`^test NAME ... FAILED$`) is not
reliable under `-- --nocapture`: other test threads' output lands in the
middle of a status line, so a failing test can be missing from one run's
list and present in the next (the single-mode "flaky" tests of intU8 and
wt1 were this).

>>> log = '''     Running tests/learner.rs (target/debug/deps/learner-0)
... test a ... ok
... thread 'b' panicked at x.rs:1:5test b ... :FAILED1
... failures:
...
... failures:
...     b
...     c
...
... test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.00s
...      Running tests/book.rs (target/debug/deps/book-0)
... test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
... '''
>>> parse(log.split("\\n"))[0]
[('tests/learner.rs', 'b'), ('tests/learner.rs', 'c')]
>>> parse(log.split("\\n"))[1]
[('tests/learner.rs', 1, 2), ('tests/book.rs', 3, 0)]

Run the focused tests with python3 -m doctest scripts/failed-tests.py.
"""

import re
import sys


def parse(lines):
    """(failures, counts): [(target, name)] and [(target, passed, failed)]."""
    failures, counts = [], []
    target = None
    block = []
    in_block = False
    for line in lines:
        running = re.match(r"\s+Running (\S+)", line)
        if running:
            target, in_block = running.group(1), False
        elif line == "failures:":
            # libtest prints "failures:" twice; the names follow the second.
            block, in_block = [], True
        elif in_block and re.fullmatch(r"    \S+", line):
            block.append(line.strip())
        elif in_block and line == "":
            continue
        else:
            result = re.match(r"test result: \w+\. (\d+) passed; (\d+) failed;", line)
            if result:
                if in_block:
                    failures.extend((target, name) for name in block)
                counts.append((target, int(result.group(1)), int(result.group(2))))
            in_block = False
    return sorted(set(failures)), counts


def main():
    args = sys.argv[1:]
    flags = {a for a in args if a.startswith("--")}
    paths = [a for a in args if not a.startswith("--")]
    if len(paths) != 1 or flags - {"--targets", "--counts"}:
        sys.exit(__doc__.split("\n\n")[1])
    with open(paths[0], errors="replace") as f:
        failures, counts = parse(f.read().split("\n"))
    if "--counts" in flags:
        for target, passed, failed in counts:
            print(f"{target}\t{passed}\t{failed}")
    elif "--targets" in flags:
        for target, name in failures:
            print(f"{target}\t{name}")
    else:
        for name in sorted({name for _, name in failures}):
            print(name)


if __name__ == "__main__":
    main()
