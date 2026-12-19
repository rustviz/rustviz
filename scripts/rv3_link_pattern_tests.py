"""Pattern tests that copy a projected scalar without moving it.

Read the SwitchInt operand itself, the written scrutinee and the
complete tuple path. The test does not credit any pattern binding or
later read. Accept only an unqualified test outside a selected arm.
"""
from rv3_contact import access_name, resolved_use
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import outcomes


def part(ty, pos):
    """An exact tuple field in a balanced, printed MIR type."""
    if not ty.startswith("(") or not ty.endswith(")") or pos < 0:
        return
    nest = []
    fields = []
    start = 1
    for k, c in enumerate(ty[1:-1], 1):
        if c in "(<[":
            nest.append(c)
        elif c in ")>]":
            if not nest or nest.pop() != {")": "(", ">": "<", "]": "["}[c]:
                return
        elif c == "," and not nest:
            fields.append(ty[start:k])
            start = k + 2
            if ty[k+1] != " ":
                return
        elif not (c.isalnum() or c in ", &'_:;"):
            return
    if fields and not nest and start < len(ty) - 1:
        fields.append(ty[start:-1])
        if pos < len(fields) and all(fields):
            return fields[pos]


def scalar(b, n):
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    path = p["projection"]
    ty = b.v[l]["ty"]
    if (not b.root(l) or not path or not e["copy_type"] or e["move_out"] or e["ordinal"] != 0
            or e["op"] != "SwitchInt" or not e["repr"]["plain"] or e["repr"]["glue"]):
        return
    prefix = ""
    if path[0] == "deref":
        if ty.startswith("std::boxed::Box<") and ty.endswith(">") and len(path) > 1:
            ty = ty[len("std::boxed::Box<"):-1]
            prefix = "*"
        elif b.v[l]["immutable_ref"] and ty.startswith("&") and len(path) == 1:
            ty = ty[1:]
        else:
            return
        path = path[1:]
    if len(e["fields"]) != len(path):
        return
    for step, field in zip(path, e["fields"], strict=True):
        if not isinstance(step, dict) or set(step) != {"field"} or str(step["field"]) != field:
            return
        ty = part(ty, step["field"])
        if not ty:
            return
    if ty == e["type"] and ty in ("bool", "u8", "i32", "u32", "usize"):
        return prefix


def scrutinee(b, n, prefix):
    site = b.site(n)
    a, z = span = tuple(site["span"])
    owner = b.owner
    if site["span"] != site["callsite"] or site["macros"] or site["lowering"]:
        return
    d = b.d
    test = only(v for v in d.hir["test"] if v[4] == owner and v[6:8] == span
                and v[0] < a < z < v[10] < v[11] == v[1] and v[2] == v[3] == site["line"])
    if test and not prefix:
        bounds = test[10:12]
    elif (only(v for v in d.hir["match"] if v[0] == a and v[1] > z and v[2] == site["line"])
          and d.source[a:z].startswith(b"match ")):
        bounds = (a + len("match ") + len(prefix), z)
        if d.source[a:bounds[0]].decode() != "match " + prefix:
            return
    else:
        return
    l = b.events[n]["place"]["local"]
    use = only(v for v in d.hir["use"] if v[4] == owner and v[:2] == bounds)
    if use and resolved_use(b, l, list(bounds), True) and use[-1] == b.root(l):
        return use


def switch(b, n):
    e = b.events[n]
    bb = e["at"][0]
    block = b.blocks[bb]
    if (block["end"] != e["at"] or block.get("tested") != e["place"] or not block.get("switch")
            or block["cleanup"] or not block["real"] or block.get("invalid")
            or list(outcomes(b, bb)) or only(b.peers(e["at"], "Copy")) != n):
        return
    cases = [block.get("otherwise"), *(k for _, k in block["switch"])]
    if (None in cases or len(set(cases)) < 2 or set(cases) != {k for k, _ in block["targets"]}
            or any(b.blocks[k]["cleanup"] for k in cases)
            or any(m != n and b.events[m]["place"] == e["place"] and b.events[m]["op"] == "SwitchInt"
                   and b.site(n)["line"] == b.site(m)["line"] for m in b.kind["Copy"])):
        return
    prefix = scalar(b, n)
    return scrutinee(b, n, prefix) if prefix is not None else None


def readings(b, n, use):
    d = b.d
    l = b.events[n]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        k = m.binding
        if (not k or k.body != b.body or k.local != l or k.name != use[-1] or k.name != b.root(l)
                or use[5:7] != (k.start, k.stop) or d.by_definition.get((b.body, k.start, k.stop)) != k
                or m.lane or not dot(b, n, m) or m.symbols[1] or not (label := access_name(b, n, m))):
            continue
        tag = only(h for h, col in d.columns.items() if col == k.name and b.binding(m, h) == k)
        if not tag or not {use[:2], (k.start, k.stop)} <= d.tokens[tag]:
            continue
        left, _, suffix = m.symbols[0].partition(".")
        if left.partition("@")[0] + ("." + suffix if suffix else "") != m.column:
            continue
        if any(sum(w == f"This test copies {label}." for _, w in seq) != 1 for seq in t.words):
            continue
        head = quote(f"This test copies {label}.")
        hit = t.match([head, quote("It doesn’t move it.")], head,
                      context=lambda m, seq, start, size: not any(c for c, _ in seq[start:start+size]))
        if hit:
            yield hit


def pattern_tests(b):
    for n in b.kind["Copy"]:
        if b.rows[n]["rule"] or b.reasons[n] or b.events[n]["op"] != "SwitchInt":
            continue
        if (use := switch(b, n)) and (hit := only(readings(b, n, use))):
            b.record([n], [hit], "pattern test copies a projected scalar")
