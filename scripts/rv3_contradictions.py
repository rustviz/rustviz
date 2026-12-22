"""Reject contradictory outcomes stated as one simultaneous condition.

This checks only what a reader sees, including qualifications repeated
inside a tooltip. A claim naming a different visit ("and then") is not
a conjunction. Separate arms need not agree. No proof records, installed
templates or producer branch labels participate in this screen.
"""
from itertools import combinations
import re

start = re.compile(r"(?<!\w)(?:[Ww]hen|[Ii]f|[Oo]n each pass where|[Ww]hile) ")
tokens = re.compile(r'''"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])'|[(){}\[\]]| and then | and |&&|\|\||==|!=|>=|<=|>|<|,|\.(?=\s|$)''')
negate = {"==": "!=", "!=": "==", ">": "<=", ">=": "<", "<": ">=", "<=": ">"}
reverse = {"==": "==", "!=": "!=", ">": "<", ">=": "<=", "<": ">", "<=": ">="}
integer = re.compile(r"(-?(?:0x[\da-fA-F_]+|0o[0-7_]+|0b[01_]+|[\d_]+))(?:[iu](?:8|16|32|64|128|size))?")
simple = re.compile(r'''true|false|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])' ''', re.X)


def outer(text):
    depth = 0
    for m in tokens.finditer(text):
        part = m[0]
        if part in "([{":
            depth += 1
        elif part in ")]}":
            depth -= 1
        elif not depth:
            yield m


def ungroup(s):
    s = s.strip()
    while s.startswith("(") and s.endswith(")"):
        depth = 0
        for m in tokens.finditer(s):
            if m[0] in "([{":
                depth += 1
            if m[0] in ")]}":
                depth -= 1
            if depth == 0:
                break
        if m.end() != len(s):
            break
        s = s[1:-1].strip()
    return s


def literal(text):
    m = integer.fullmatch(text)
    if m and any(c.isdigit() for c in m[1]):
        n = m[1].replace("_", "")
        return int(n, 0 if n.lstrip("-").lower().startswith(("0x","0b","0o")) else 10)
    if simple.fullmatch(text):
        return text


def atoms(expr, value=True):
    expr = ungroup(expr)
    parts = list(outer(expr))
    for op, required in (("||", False), ("&&", True)):
        joins = [t for t in parts if t[0] == op]
        if joins:
            if value == required:
                i = 0
                for t in joins:
                    yield from atoms(expr[i:t.start()], value)
                    i = t.end()
                yield from atoms(expr[i:], value)
            return
    cmp = [t for t in parts if t[0] in negate]
    if len(cmp) == 1:
        t, = cmp
        left, right = ungroup(expr[:t.start()]), ungroup(expr[t.end():])
        op = t[0] if value else negate[t[0]]
        if literal(left) is not None and literal(right) is None:
            left, right, op = right, left, reverse[op]
        n = literal(right)
        if left and n is not None:
            yield left, op, n
        else:
            # A repeated nonliteral comparison and its inverse.
            if left > right:
                left, right, op = right, left, reverse[op]
            yield (left, right), op, "same expression"
        return
    if expr.startswith("!") and not expr.startswith("!="):
        yield from atoms(expr[1:], not value)
    elif expr:
        yield expr, "==", "true" if value else "false"


def constraints(term):
    m = re.fullmatch(r"(.+) is (true|false)", term)
    if m:
        yield from atoms(m[1], m[2] == "true")
    elif any(t[0] in negate or t[0] in ("&&", "||") for t in outer(ungroup(term))):
        yield from atoms(term)


def opposed(a, b):
    left, op, n = a
    right, other, m = b
    if left != right:
        return False
    if n == m and (op == negate[other] or op == "==" and other in ("<", ">")
                   or other == "==" and op in ("<", ">") or {op, other} == {"<", ">"}):
        return True
    if op == other == "==" and n != m:
        return True
    if not isinstance(m, int) or not isinstance(n, int):
        return False
    if op == other == "!=":
        return False
    # For two comparisons against integral constants, feasibility can
    # only change at either endpoint or an adjacent integer.
    def fits(x, rel, y):
        return {"==": x == y, "!=": x != y, "<": x < y, ">": x > y,
                "<=": x <= y, ">=": x >= y}[rel]
    return not any(fits(x, op, n) and fits(x, other, m)
                   for v in (n, m) for x in (v-1, v, v+1))


def conflicts(words):
    if " and " not in words and "&&" not in words and "||" not in words:
        return
    for m in start.finditer(words):
        tail = words[m.end():]
        terms = []
        i = 0
        for t in outer(tail):
            if t[0] not in (" and ", " and then ", ",", "."):
                continue
            terms.append(tail[i:t.start()].strip())
            i = t.end()
            if t[0] == " and ":
                continue
            if t[0] == ",":
                claims = [a for term in terms for a in constraints(term)]
                for a, b in combinations(claims, 2):
                    if opposed(a, b):
                        yield tail[:t.start()], a, b
                        break
            break


def inspect(d):
    for mark in d.marks:
        for style, words in enumerate(mark.words):
            for conflict in conflicts(words):
                d.flag(mark, "contradictory condition", conflict, style)
