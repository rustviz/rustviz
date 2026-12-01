#!/usr/bin/env python3
"""Print a proposed patch for a reviewed ID-only corpus failure.

Generate PARITY with clause-parity.py. Pass the fixture path used in that
TSV, the old XML-decoded ID, and the file and line of the assertion. For
example, from the repository root:

  python3 scripts/pin-rewrite.py parity.tsv example.svg 'x@L8:dot:move' \
      rustviz-lib/tests/corpus.rs 12345

The assertion must contain one literal ID or a complete serialized
data-rv-id attribute. Review the row change before using the patch.
Computed IDs and ambiguous mappings require manual review.
"""

import argparse
import csv
from difflib import unified_diff
from html import escape
from pathlib import Path
import re
import sys


TOKEN = re.compile(r'''
    (?P<line_comment>//[^\n]*)
  | (?P<block_comment>/\*)
  | (?<!\w)(?P<raw_prefix>br|cr|r)(?P<hashes>\#*)"
  | (?P<cooked_prefix>(?<!\w)[bc])?(?P<cooked>"(?:\\[\s\S]|[^"\\])*")
  | (?:b)?'(?:\\(?:u\{[0-9a-fA-F_]+\}|x[0-9a-fA-F]{2}|.)|[^'\\\n])'
''', re.VERBOSE)
COMMENT_EDGE = re.compile(r"/\*|\*/")


def replacement_id(parity, fixture, old_id):
    with parity.open(encoding="utf-8", newline="") as stream:
        reader = csv.DictReader(stream, delimiter="\t")
        required = {"fixture", "change", "kind", "id", "replacement_id"}
        if not required.issubset(reader.fieldnames or ()):
            raise ValueError("expected the ID columns from clause-parity.py")
        rows = [row for row in reader if row["fixture"] == fixture and row["id"]]
    lost = [row for row in rows if row["change"] == "lost" and row["id"] == old_id]
    if len(lost) != 1 or not lost[0]["replacement_id"]:
        raise ValueError("expected exactly one lost ID with a mapped replacement")
    replacement = lost[0]["replacement_id"]
    added = [row for row in rows if row["change"] == "new" and row["id"] == replacement]
    inbound = [row for row in rows if row["change"] == "lost" and row["replacement_id"] == replacement]
    if replacement == old_id or len(inbound) != 1 or len(added) != 1 or added[0]["kind"] != lost[0]["kind"]:
        raise ValueError("replacement must be a unique new ID of the same element kind")
    if any(ord(ch) < 32 for ch in old_id + replacement):
        raise ValueError("IDs must fit inside a single string literal on one line")
    return replacement


def literal_contents(source):
    """Yield the bounds of ordinary and raw Rust string contents."""
    position = 0
    while token := TOKEN.search(source, position):
        position = token.end()
        if token["block_comment"]:
            depth = 1
            for edge in COMMENT_EDGE.finditer(source, position):
                depth += 1 if edge[0] == "/*" else -1
                if depth == 0:
                    position = edge.end()
                    break
            else:
                raise ValueError("unterminated Rust block comment")
        elif token["raw_prefix"]:
            end = source.find('"' + token["hashes"], position)
            if end == -1:
                raise ValueError("unterminated raw Rust string")
            if token["raw_prefix"] == "r":
                yield position, end, token["hashes"]
            position = end + 1 + len(token["hashes"])
        elif token["cooked"] and not token["cooked_prefix"]:
            yield token.start("cooked") + 1, position - 1, None


def propose(source, line, old_id, new_id):
    lines = source.splitlines(keepends=True)
    if not 1 <= line <= len(lines):
        raise ValueError("assertion line is outside the file")
    start_line = sum(map(len, lines[:line - 1]))
    end_line = start_line + len(lines[line - 1])
    def serialized(value):
        encoded = escape(value, quote=True).replace("&#x27;", "&apos;")
        return f'data-rv-id="{encoded}"'
    variants = ((old_id, new_id), (serialized(old_id), serialized(new_id)))
    matches = []
    for start, end, hashes in literal_contents(source):
        if start > end_line:
            break
        if not start_line <= start <= end < end_line:
            continue
        for before, after in variants:
            if hashes is None:
                before = before.replace("\\", "\\\\").replace('"', '\\"')
                after = after.replace("\\", "\\\\").replace('"', '\\"')
            if source[start:end] == before:
                if hashes is not None and ('"' + hashes) in after:
                    raise ValueError("replacement contains the raw string terminator")
                matches.append((start, end, after))
    if len(matches) != 1:
        raise ValueError("expected exactly one matching ID literal on the assertion line")
    start, end, after = matches[0]
    return source[:start] + after + source[end:]


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n", 1)[0])
    parser.add_argument("parity", type=Path)
    parser.add_argument("fixture", help="fixture path as given in the parity TSV")
    parser.add_argument("old_id", help="XML-decoded ID from the old renderer")
    parser.add_argument("assertions", type=Path, help="repository-relative Rust source path")
    parser.add_argument("line", type=int, help="one-based assertion line")
    args = parser.parse_args()

    try:
        if args.assertions.is_absolute() or ".." in args.assertions.parts:
            raise ValueError("pass a repository-relative assertion path")
        new_id = replacement_id(args.parity, args.fixture, args.old_id)
        source = args.assertions.read_bytes().decode("utf-8")
        changed = propose(source, args.line, args.old_id, new_id)
        if not source.endswith("\n"):
            raise ValueError("assertion file must end with a newline")
    except (OSError, ValueError) as error:
        parser.exit(2, f"{parser.prog}: {error}\n")

    diff = unified_diff(source.splitlines(keepends=True), changed.splitlines(keepends=True),
                        fromfile=f"a/{args.assertions}", tofile=f"b/{args.assertions}")
    sys.stdout.write("".join(diff))


if __name__ == "__main__":
    main()
