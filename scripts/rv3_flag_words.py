"""Exhaust both texts of a named payload or an element-wise drop.

The callers supply independently checked action intervals. A path belongs
to its own action. No unexamined suffix may undo it. The neighboring
scope and store clauses are allowed here only as context, never receipts.
"""
import re


def neighbors(t, label, hits, *, replace, length=None):
    explain, brief = t.words
    # Match the same actions in the same order, with the same qualifiers.
    # The order in the MIR graph need not be the sentence order.
    if any(k != t.target or x != y for k, x, y in hits):
        return False
    spans = sorted(x for _, x, _ in hits)
    first = stop = spans[0][0]
    if hits[0][1] != spans[0]:
        return False
    for start, size in spans:
        if start != stop or not size:
            return False
        stop += size
    if [x[0] for x in explain[first:stop]] != [x[0] for x in brief[first:stop]]:
        return False
    if first:
        if length is None or replace or first != 1:
            return False
        if (explain[0] != ("", f"Parameter {label} goes out of scope when the function returns.")
                or brief[0] != ("", f"{label} goes out of scope on return.")):
            return False
    a, b = explain[stop:], brief[stop:]
    if not a or not b:
        return not a and not b
    if first or explain[0][0]:
        return False
    if replace:
        return store(label, length, a, b)
    end = f"{label} goes out of scope."
    leaves = f"{label} leaves scope."
    if a == [("", end)] and b == [("", leaves)]:
        return True
    if length is not None:
        return False
    cue = a[0][0]
    if not cue or b[0][0] != cue:
        return False
    if re.fullmatch(r"On return at L[1-9]\d*, (?:when (?:the None arm runs|\w+ == \d+ and matching None), )?", cue):
        return (a == [(cue, f"the None variant of {label} has nothing left to drop.")]
                and b == [(cue, f"nothing to drop in {label}’s None variant.")])
    if re.fullmatch(r"On return at L[1-9]\d*, when \w+ is true and matching Some, ", cue):
        return (a == [(cue, end), ("", "Nothing is left to drop."), ("", end)]
                and b == [(cue, leaves), ("", "Nothing dropped."), ("", leaves)])
    return (cue == "On each pass where matching Some and matching Some, "
            and a == [(cue, leaves), ("", "Any String was moved out."),
                      ("", "Nothing dropped."), ("", end)]
            and b == [(cue, leaves), ("", "No String left to drop."), ("", leaves)])


def store(label, length, a, b):
    if len(a) != len(b):
        return False
    if length is None:
        if a[0] != ("", f"{label} now holds an Option.") or b[0] != ("", f"{label} holds an Option."):
            return False
        if len(a) == 1:
            return True
        cue = "After the paths rejoin, "
        m = re.fullmatch(r"the String in " + re.escape(label) + r" receives the result of (\w+)\.", a[1][1])
        return (len(a) == 2 and a[1][0] == cue and m is not None
                and b[1] == (cue, f"store the result of {m[1]} in the String in {label}."))
    if (len(a) != length + 1 or a[0] != ("", f"{label} now holds an array with {length} elements.")
            or b[0] != ("", f"{label} holds an array ({length} elements).")):
        return False
    for j, ((cue, word), other) in enumerate(zip(a[1:], b[1:], strict=True)):
        name = f"{label}[{j}]"
        m = re.fullmatch(re.escape(name) + r" now holds a value moved from (\w+)’s result\.", word)
        if cue or not m or other != ("", f"{name} gets a value from {m[1]} (moved)."):
            return False
    return True
