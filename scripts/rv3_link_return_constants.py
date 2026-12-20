"""A returned product is built from literal fields and optional calls.

Require one exact path to every leaf, including the field position
of a nested tuple struct. The return sign has to describe all the
constants in both styles. A separate call arrow proves each other
input before we can credit the store to the return place.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import on_site
from rv3_link_nested import ordinary
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_reused_fields import read
from rv3_observe import only
from rv3_paths import check_path, outcomes, written_row
from rv3_receipts import inputs
from rv3_results import result_names
from rv3_returns import return_arrow, returned_slot, unlabelled
from rv3_transfers import noncopy


def syntax(b, i, agg):
    d = b.d
    site = b.site(i)
    span = tuple(site["span"])
    k = agg["kind"]
    size = agg["arity"]
    e = b.events[i]
    if (not size or k not in ("tuple", "array", "struct", "enum") or site["macros"]
            or site["lowering"] or site["callsite"] != site["span"]
            or e["place"]["projection"] or e["fields"]
            or erased(e["type"]) != b.v[e["place"]["local"]]["ty"]):
        return
    children = None
    keys = list(range(size))
    if k in ("struct", "enum"):
        names = agg["fields"]
        if (agg["adt"] != e["type"].split("<")[0].split("::")[-1]
                or len(names) != size or len(set(names)) != size):
            return
        if k == "struct":
            if agg["adt"] != agg["name"] or agg["variant"] != 0:
                return
        elif ((agg["adt"], agg["name"], agg["variant"], names) != ("Result", "Ok", 0, ["0"])
              or not e["type"].startswith("std::result::Result<")):
            return
        if names == list(map(str, keys)):
            h = only(h for h in d.hir["application"] if h[4] == b.owner and h[:2] == span)
            if (not h or h[-2:] != (size, "call") or not h[0] == h[6] < h[7] < h[1]
                    or d.source[slice(*h[6:8])].decode().split("::")[-1] != agg["name"]):
                return
            children = [r for r in d.hir["argument"] if r[4:6] == h[4:6]]
        else:
            keys = names
    if children is None:
        h = only(h for h in d.hir["product_expr"] if h[4] == b.owner and h[:2] == span)
        if not h or h[6:] != (k, size):
            return
        children = [r for r in d.hir["member_expr"] if r[4:6] == h[4:6]]
    if (h[2] != h[3] or len(children) != size or {r[6] for r in children} != set(keys)
            or any(r[2:4] != h[2:4] or not span[0] < r[0] < r[1] < span[1] for r in children)):
        return
    paths = {r[6]: r for r in children}
    ordered = [paths[k] for k in keys]
    if all(x[1] < y[0] for x, y in zip(ordered, ordered[1:])):
        return ordered


def supplied(b, i, j, span):
    n = b.definition(j)
    e = b.events[j]
    if (n is None or not noncopy(e) or e["place"]["projection"] or e["fields"]
            or e["at"] != b.events[i]["at"] or b.site(j) != b.site(i)
            or member(b, i, j) != span or sole(b, n) != j or not path_to(b, n, j)):
        return
    src = b.events[n]
    if (src["place"] == e["place"] and src["type"] == e["type"] and src["repr"] == e["repr"]
            and not b.v[e["place"]["local"]]["copy_type"] and tuple(b.site(n)["span"]) == span):
        return n


def result(b, n, goal):
    c = call(b, n)
    if (not ordinary(b, c) or c.result != n or c.site["lowering"] or c.written[-1] != "call"
            or c.block.get("method") or c.target() not in result_names(b, c)
            or b.events[n]["callee"] != c.block["callee"] or b.events[n]["arity"] != c.written[-2]
            or c.block["targets"][:1] != [b.events[n]["successor"]]):
        return
    for t in unlabelled(b, n):
        m = t.m
        if (not m.hit or m.lane or m.line != m.end or m.handle or m.column
                or not on_site(b, n, m) or return_arrow(b, c, t) != c.target()):
            continue
        hit = read(t, "", [f"The value returned by {c.target()} moves to {goal}."],
                   [f"Move from {c.target()}’s result to {goal}."])
        if hit:
            yield hit


def tree(b, i, label="the return value", outer=True):
    e = b.events[i]
    slots = inputs(b, i)
    if slots is None:
        return
    agg = e["aggregate"]
    parts = syntax(b, i, agg)
    if (not parts or sorted(agg["constants"]) != sorted(set(range(len(parts))) - slots.keys())
            or not outer and slots):
        return
    ids = [i]
    constants = []
    arrows = []
    via = []
    for pos, part in enumerate(parts):
        goal = returned_slot(agg, pos, label)
        if not goal:
            return
        if pos in agg["constants"]:
            if not only(h for h in b.d.hir["literal"] if h[:5] == part[:5]):
                return
            constants.append(goal)
            continue
        j = slots[pos]
        n = supplied(b, i, j, part[:2])
        if n is None:
            return
        if b.events[n]["k"] == "CallResult":
            hit = only(result(b, n, goal))
            if not hit:
                return
            arrows.append(hit)
            via.extend((n, j))
        else:
            inner = tree(b, n, goal, False)
            if not inner:
                return
            ids.extend([*inner[0], j])
            constants.extend(inner[1])
    if constants and len(set(constants)) == len(constants):
        return ids, constants, arrows, via


def proofs(b):
    if b.body != b.owner or b.raw["kind"] not in ("Fn", "AssocFn"):
        return
    for i in b.defs[0]:
        if b.events[i].get("op") != "Aggregate" or b.rows[i]["rule"] or b.reasons[i]:
            continue
        line = written_row(b, i)
        x, y = b.site(i)["span"]
        if (not only(h for h in b.d.hir["body"] if h[4] == b.body and h[0] <= x < y <= h[1])
                or (x, y, line, line) not in b.d.hir["tail"]
                or only(k for k in b.defs[0] if written_row(b, k) == line) != i):
            continue
        t = only(t for t in b.lines[line] if t.m.symbols == ("↩", ""))
        if not t:
            continue
        m = t.m
        if (not m.hit or m.role != "fn" or m.lane or m.end != line or m.binding or m.column
                or m.handle is not None or m.endpoints != (None, None) or not t.words[0]):
            continue
        head = t.words[0][0][0]
        data = tree(b, i)
        if not data:
            continue
        ids, constants, arrows, via = data
        if (head == "On this path, " or (head and arrows) or any(b.reasons[k] or b.rows[k]["rule"] for k in ids)
                or any(not on_site(b, k, m) or bool(head) != bool(outcomes(b, b.events[k]["at"][0]))
                       or not check_path(b, k, m, head) for k in ids+via)):
            continue
        full = []
        brief = []
        for idx, name in enumerate(constants):
            first = head and idx == 0
            cap = name if first else name[0].upper() + name[1:]
            full.append(cap + " receives a constant.")
            brief.append(("s" if first else "S") + "tore a constant in " + name + ".")
        hit = read(t, head, full, brief)
        if hit:
            yield ids, [hit, *arrows], via


def return_constants(b):
    for ids, refs, via in proofs(b):
        roles = {pos: b.by_target[pos].m.role for pos, *_ in refs}
        b.record(ids, refs, "construct return value from these exact fields", via=via, unbound=roles)
