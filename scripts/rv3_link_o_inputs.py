"""Last reference use by a MIR rvalue, including a reused column.

RawPtr and Discriminant carry a place input on the assignment itself.
Neither needs a separate Move or Copy of the reference. For a shared
header, tie a *single* HIR use inside this instruction to its binding
and to a column token before accepting the physical dot.
"""
import re

from rv3_borrows import erased, issued, issue_store
from rv3_contact import on_site, qualifier
from rv3_inventory import region_points
from rv3_link_branch_ends import unique
from rv3_observe import LEND, READS, only, quote
from rv3_paths import written_row


def token(b, i, m):
    """Verify the source use and the binding independently of the header."""
    l = b.events[i]["place"]["local"]
    key, h = m.binding, m.handle
    if (not key or key.body != b.body or key.local != l or key.name != b.root(l)
            or key not in b.d.declared[h] or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or m.column != b.d.columns.get(h) or not re.fullmatch(quote(key.name) + r"[₀-₉]*", m.column)):
        return
    if not only(d for d in b.d.hir["definition"] if d[4] == b.owner
                and d[:2] == (key.start, key.stop) and d[-1] == key.name):
        return
    site = b.site(i)
    x, y = site["span"]
    if site["macros"] or site["callsite"] != site["span"]:
        return
    u = only(u for u in b.d.hir["use"] if u[4] == b.owner and x <= u[0] < u[1] <= y)
    if (not u or u[5:7] != (key.start, key.stop) or u[-1] != key.name
            or not {u[:2], u[5:7]}.intersection(b.d.tokens[h])):
        return
    occupant = b.binding(m, h)
    if occupant:
        return u if occupant == key else None
    # No single assignment of this whole header. The selected definition
    # must be the only member accessed on the physical row.
    group = b.d.declared[h]
    definitions = {(d.start, d.stop) for d in group if d.body == b.body}
    if (len(group) > 1 and only(v for v in b.d.hir["use"] if v[4] == b.owner and v[5:7] in definitions
                                and v[2] == v[3] == m.line) == u):
        return u


def direct(b, i, a, u):
    """Check the built-in operand, not any read of the result later."""
    e = b.events[i]
    w = b.events[a]
    v = b.v[e["place"]["local"]]
    p = w.get("input")
    d = w["place"]
    if (not p or p["local"] != e["place"]["local"] or p["projection"] not in ([], ["deref"])
            or d["local"] == p["local"] or d["projection"] or w["successor"] is not None
            or erased(w["type"]) != b.v[d["local"]]["ty"]):
        return
    if w["op"] == "Discriminant":
        block = b.blocks[w["at"][0]]
        r = only(b.peers(block["end"], READS, d))
        tags = {x["tag"] for x in (w["variants"] or [])}
        if (p["projection"] == ["deref"] and w["variants"] and block.get("switch")
                and all(tag in tags for tag, _ in block["switch"])
                and block["tested"] == d and b.site(i)["span"] == list(u[:2])
                and r is not None and b.events[r]["op"] == "SwitchInt" and b.events[r]["copy_type"]
                and not b.events[r]["ordinal"] and b.events[r]["type"] == w["type"]
                and b.definition(r) == a):
            return [a, r]
    if w["op"] != "RawPtr":
        return
    ty = erased(w["type"])
    prefix = "*mut " if ty.startswith("*mut ") else "*const "
    src = v["ty"]
    if p["projection"]:
        if v["immutable_ref"] and prefix == "*mut ":
            return
        src = src[1:] if v["immutable_ref"] else src[5:]
    elif prefix == "*mut " and not only(h for h in b.d.hir["editable"] if h[:2] == u[5:7] and h[-1]):
        return
    span = tuple(b.site(i)["span"])
    if (ty == prefix + src and (span == u[:2] or
            only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == span))):
        return [a]


def shared_issue(b, i, a, u):
    """A reborrow or reservation via this exact reference on a shared axis."""
    e = b.events[i]
    n = only(b.peers(e["at"], LEND))
    if n is None or issue_store(b, n) != a:
        return
    q = b.events[n]
    v = b.v[e["place"]["local"]]
    if (q["place"] != dict(local=e["place"]["local"], projection=["deref"])
            or q["fields"] or q["store"]["projection"] or b.site(i)["span"] != list(u[:2])
            or q["loan"] is None or not b.events[a]["auto_ref"] or b.events[a]["successor"] is not None):
        return
    via = [n, a]
    if q["k"] == "Reservation":
        call = b.blocks[q["at"][0]]["end"]
        dest = b.v[q["store"]["local"]]
        act = only(j for j in b.peers(call, "Activation", q["place"]) if b.events[j]["loan"] == q["loan"])
        arg = only(b.peers(call, "Move", q["store"]))
        if (q["kind"] != "Mut { kind: TwoPhaseBorrow }" or b.raw["loans"][q["loan"]].get("activate") != call
                or act is None or arg is None or b.definition(arg) != a or b.events[arg]["op"] != "Call"
                or b.events[arg]["ordinal"] != 1 or b.events[arg]["type"] != b.events[a]["type"]
                or not dest["ref"] or dest["immutable_ref"] or dest["copy_type"]
                or dest["ty"] != erased(b.events[a]["type"])):
            return
        via.extend([act, arg])
    elif issued(b, a) != n:
        return
    shared = q["kind"] == "Shared"
    ty = v["ty"][1:] if v["immutable_ref"] else v["ty"][5:]
    if ((shared or not v["immutable_ref"]) and erased(b.events[a]["type"]) == ("&" if shared else "&mut ") + ty
            and tuple(e["at"]) in region_points(b.raw["indexed"].get(str(q["region"]), ""))):
        return via


def run(b):
    for i in b.kind["ReferenceLastUse"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        e = b.events[i]
        l = e["place"]["local"]
        v = b.v[l]
        if (not v["ref"] or v["guard_ref"] or not v["ty"].startswith("&") or e["place"]["projection"]
                or v["ty"].startswith("&mut ") == v["immutable_ref"] or e["also_defines"]
                or any(j != i and b.events[j]["place"] == e["place"] and written_row(b, j) == written_row(b, i)
                       for j in b.kind["ReferenceLastUse"])):
            continue
        a = only(b.peers(e["at"], "Assignment"))
        if a is None:
            continue
        for t in b.participants[l]:
            m = t.m
            if (m.role != "dot" or m.end != m.line or m.endpoints != (m.handle, None)
                    or not on_site(b, i, m) or not (u := token(b, i, m))):
                continue
            if b.events[a]["op"] == "Ref" and not b.binding(m, m.handle):
                via = shared_issue(b, i, a, u)
            else:
                via = direct(b, i, a, u)
            if not via:
                continue
            for part in ("the current reference in ", "the reference in ", ""):
                suffix = quote(part + m.column + ".")
                short = quote(m.column + ".") if part == "the reference in " else suffix
                hit = t.match("[Tt]his is the last direct use of " + suffix,
                              "[Ll]ast direct use of " + short, context=qualifier(b, i))
                if hit and unique(t, hit):
                    b.record([i], [hit], "last direct use at a resolved rvalue input", via=via)
                    break
            if b.reasons[i]:
                break
