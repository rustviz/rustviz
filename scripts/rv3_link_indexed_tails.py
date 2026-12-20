"""The tail copies an indexed scalar, possibly through one or more fields.

Read the subscript through both the return arrow and the receipt.
Require a unique marked expression, every bound and index on its
normal edge, and the exact ordered field selection in HIR and MIR.
"""
import re

from rv3_contact import anchors, column, on_site, resolved_use
from rv3_link_builtin import checked, direct
from rv3_link_reused_fields import read
from rv3_link_subscripts import element, selected
from rv3_link_updates import dot
from rv3_observe import only
from rv3_paths import check_path, outcomes, written_row
from rv3_receipts import inputs
from rv3_transfers import using


def layout(b, l, fields, indices):
    """Cross-check each field number against the aggregate MIR names."""
    v = b.v[l]
    if v["ref"]:
        # The slice parameter has no local initializer. In addition to
        # the named projection on the read itself, require consistent
        # field numbering on all constructors for this element type.
        if not (v["immutable_ref"] and v["arg"] and v["ty"].startswith("&[") and v["ty"].endswith("]")
                and len(fields) == 1):
            return
        ty = v["ty"][2:-1]
        names = {tuple(g["fields"]) for body in b.d.bodies.values() for e in body["events"]
                 if e.get("type") == ty and (g := e.get("aggregate")) and g["kind"] == "struct"}
        order = only(names)
        if order and indices[0] < len(order) and order[indices[0]] == fields[0]:
            return True
        return
    a = only(b.defs[l])
    if (a is None or b.events[a]["type"] != v["ty"] or b.events[a]["place"] != dict(local=l, projection=[])
            or b.events[a].get("aggregate") != dict(kind="array", arity=1, constants=[])):
        return
    position = 0
    for name, number in zip(fields, indices, strict=True):
        n = (inputs(b, a) or {}).get(position)
        if n is None or (a := b.definition(n)) is None:
            return
        g = b.events[a].get("aggregate")
        if (not g or g["kind"] != "struct" or g["adt"] != b.events[a]["type"] or number >= len(g["fields"]) or g["fields"][number] != name
                or b.events[n]["type"] != b.events[a]["type"]):
            return
        position = number
    return True


def subfield(b, n, span, steps):
    e = b.events[n]
    l = e["place"]["local"]
    v = b.v[l]
    if (not steps or not isinstance(steps[0], dict) or set(steps[0]) != {"index"}
            or len(steps) != 1+len(e["fields"]) or v["guard_ref"]):
        return
    names = e["fields"]
    positions = []
    for step, name in zip(steps[:0:-1], reversed(names), strict=True):
        field = only(u for u in b.d.hir["field"] if u[4] == b.owner and u[:2] == span)
        if (not field or field[-1] != name or not field[0] == field[6] < field[7] < field[1]
                or not isinstance(step, dict) or set(step) != {"field"} or step["field"] < 0):
            return
        positions.insert(0, step["field"])
        span = field[6:8]
    op = only(u for u in b.d.hir["operation"] if u[4] == b.owner and u[:2] == span and u[-1] == "index")
    if (not op or op[2] != op[3] or op[2] != written_row(b, n)
            or not op[0] == op[6] < op[7] < op[10] < op[11] < op[1]
            or not resolved_use(b, l, list(op[6:8]), True) or not layout(b, l, names, positions)
            or not v["ref"] and not re.fullmatch(r"\[.+; 1\]", v["ty"])):
        return
    j = checked(b, n, op, steps[0]["index"], None if v["ref"] else 1, base=l)
    if j is not None and b.events[j]["usize"] == 0:
        return b.root(l)+"[…]."+".".join(names)


def access(b, i, n):
    e, w = b.events[n], b.events[i]
    p = e["place"]
    l, path = p["local"], p["projection"]
    v, dest = b.v[l], b.v[0]
    s = tuple(b.site(n)["span"])
    if (e["k"] != "Copy" or not e["copy_type"] or e["move_out"] or not b.root(l) or not path
            or e["repr"] != dict(glue=False, plain=True) or w["repr"] != e["repr"]
            or w["place"] != dict(local=0, projection=[]) or w["fields"] or w["auto_ref"] or w["unsize_slice"]
            or w["successor"] is not None or not dest["copy_type"] or dest["ref"] or dest["needs_drop"]
            or not dest["ty"] == w["type"] == e["type"] or not direct(b, n, s) or b.site(i) != b.site(n)
            or (path[0] == "deref") != v["ref"] or b.site(n)["lowering"] or b.blocks[e["at"][0]]["targets"]
            or b.blocks[e["at"][0]]["cleanup"] or not b.blocks[e["at"][0]]["real"]
            or outcomes(b, e["at"][0]) or not only(t for t in b.d.hir["tail"] if t[:2] == s)):
        return
    if e["fields"]:
        return subfield(b, n, s, path[int(v["ref"]):])
    if not v["ref"] and (chain := selected(b, n, s)):
        return element(b, l, chain[1], b.root(l))


def evidence(b, n, subject):
    e = b.events[n]
    l = e["place"]["local"]
    name = b.root(l)
    line = written_row(b, n)
    arrow = [f"Copy from {subject} to the return value."]
    full = [f"The caller receives a copy of {subject} on return."]
    brief = [f"Give the caller a copy of {subject}."]
    if b.v[l]["ref"]:
        end = only(b.peers(e["at"], "ReferenceLastUse", dict(local=l, projection=[])))
        if end is None or b.events[end]["also_defines"]:
            return
        full.append(f"This is the last direct use of the caller’s reference in {name}.")
        brief.append(f"Last direct use of parameter {name}.")
    for t in b.overlays[0, l]:
        m = t.m
        if (m.role != "arrow" or m.lane or m.line != m.end or m.endpoints[1] is not None
                or m.symbols[1] != "caller" or m.symbols[0].partition("@")[0] != name or column(b, l, m, 0) != name
                or not on_site(b, n, m) or not check_path(b, n, m, "") or not (hit := read(t, "", arrow, arrow))):
            continue
        h = m.endpoints[0]
        key = b.binding(m, h)
        if not key:
            continue
        use = only(u for u in b.d.hir["use"] if u[4:7] == (b.owner, key.start, key.stop) and u[2] == line)
        if (not use or use[-1] != name or use[0] != b.site(n)["span"][0]
                or use[:2] not in b.d.tokens[h] or use[5:7] not in b.d.tokens[h]):
            continue
        for r, label in anchors(b, l):
            d = r.m
            if (d.binding == key and d.handle == h and label == name and d.symbols == (m.symbols[0], "")
                    and dot(b, n, d) and not d.lane and check_path(b, n, d, "")
                    and (receipt := read(r, "", full, brief))):
                return [hit, receipt]


def indexed_tails(b):
    i = only(b.defs[0])
    if b.raw["kind"] != "Fn" or i is None or b.rows[i]["rule"] or b.reasons[i]:
        return
    n = using(b, i)
    if n is not None and (subject := access(b, i, n)) and (proof := evidence(b, n, subject)):
        b.record([i, n], proof, "copy from the checked subscript to the caller")
