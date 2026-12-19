"""A tracked reborrow disappears when its base reference is overwritten
or its storage dies. This is a LoanEnd inside the inferred region. The
two sentences must say both what stops and what is still live.
"""
import re

from rv3_borrows import erased, issued, issue_store
from rv3_boundaries import edges
from rv3_contact import access_name, companion, on_site
from rv3_inventory import region_points
from rv3_link_branch_ends import unique
from rv3_observe import only, quote
from rv3_paths import check_path, written_row
from rv3_receipts import inputs
from rv3_transfers import noncopy, using
from rv3_writes import written


def tracked(b, i, n):
    """All real arrivals have reached this Ref without a prior loan end.

    The exported borrow-set difference is at the kill, whereas the
    region row *includes* both ends of that edge. Do not use this as
    evidence for an ordinary NLL expiry.
    """
    q, e = b.events[i], b.events[n]
    loan = e["loan"]
    start = tuple(q["at"])
    cut = {tuple(at) for at, num in b.raw["region_exits"] if num == loan}
    points = set(region_points(b.raw["indexed"].get(str(q["region"]), "")))
    if (loan is None or loan != q["loan"] or e["imaginary"] or e["place"] != q["place"]
            or tuple(e["successor"]) not in points or tuple(e["successor"]) in cut
            or e["successor"] != [e["at"][0], e["at"][1] + 1] or edges(b, e["at"]) != [tuple(e["successor"])]):
        return False
    prior = {tuple(b.events[j]["successor"]) for j in b.kind["LoanEnd"]
             if b.events[j]["loan"] == loan and j != n}
    seen = set()
    todo = [tuple(e["at"])]
    while todo:
        pt = todo.pop()
        if pt in seen:
            continue
        k, r = pt
        seen.add(pt)
        block = b.blocks[k]
        if pt not in points or not block["real"] or block["cleanup"] or r > block["end"][1]:
            return False
        if pt == start:
            continue
        if pt in cut or pt in prior or pt == (0, 0):
            return False
        if r:
            todo.append((k, r - 1))
        else:
            prev = [p for p in b.pred.get(pt, ()) if pt in edges(b, list(p))]
            if not prev:
                return False
            todo.extend(prev)
    return start in seen


def origin(b, n):
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    v = b.v[l]
    if (e["loan"] is None or p["projection"][:1] != ["deref"] or not b.root(l)
            or not v["ref"] or v["immutable_ref"] or v["guard_ref"] or not v["ty"].startswith("&mut ")):
        return
    i = only(j for j in b.kind["Borrow"] + b.kind["Reservation"] if b.events[j]["loan"] == e["loan"])
    if i is None or not tracked(b, i, n):
        return
    q = b.events[i]
    a = issue_store(b, i)
    if a is None or q["store"]["projection"] or q["store"]["local"] == l:
        return
    w = b.events[a]
    ref = b.v[q["store"]["local"]]
    if (w["successor"] is not None or not ref["ref"] or ref["ty"] != erased(w["type"])
            or q["place"]["projection"] == ["deref"]
            and ref["ty"] != ("&" if q["kind"] == "Shared" else "&mut ") + v["ty"][5:]):
        return
    if q["k"] == "Borrow" and issued(b, a) == i:
        return [i, a]
    if q["k"] != "Reservation" or q["kind"] != "Mut { kind: TwoPhaseBorrow }" or ref["immutable_ref"]:
        return
    at = b.raw["loans"][q["loan"]].get("activate")
    if not at:
        return
    act = only(j for j in b.peers(at, "Activation", p) if b.events[j]["loan"] == q["loan"])
    send = only(b.peers(at, "Move", q["store"]))
    if act is not None and send is not None:
        use = b.events[send]
        if not noncopy(use) or use["type"] != w["type"] or b.definition(send) != a:
            return
        if use["op"] == "Call" and use["ordinal"] == 1 and at == b.blocks[at[0]]["end"]:
            return [i, a, act, send]
        pack = only(b.peers(at, "Assignment"))
        if (use["op"] == "Aggregate" and use["ordinal"] == 0 and pack is not None
                and inputs(b, pack) == {0: send} and b.events[pack]["aggregate"]["name"] == "Some"
                and erased(b.events[pack]["type"]) == "std::option::Option<" + ref["ty"] + ">"):
            return [i, a, act, send, pack]


def loss(b, n):
    e = b.events[n]
    l = e["place"]["local"]
    root = dict(local=l, projection=[])
    site = b.site(n)
    if site["macros"] or site["span"] != site["callsite"]:
        return
    sc = only(b.peers(e["at"], "ScopeEnd", root))
    a = only(b.peers(e["at"], "Assignment", root))
    if site.get("ends_slot") == l and sc is not None and a is None:
        return None, [sc]
    if sc is not None or a is None or site.get("ends_slot") is not None:
        return
    edit = written(b, a)
    w = b.events[a]
    u = using(b, a)
    if (not edit or edit[-1] != "assign" or u is None or w["successor"] is not None
            or erased(w["type"]) != b.v[l]["ty"]):
        return
    r = b.events[u]
    if noncopy(r) and erased(r["type"]) == b.v[l]["ty"] and r["place"]["local"] != l:
        return edit, [a, u]


def at_binding(b, n, m, edit, i):
    """Resolve the killed slot. Shared headers need the exact declaration
    and a single compatible ending slot on this row."""
    l = b.events[n]["place"]["local"]
    key = m.binding
    h = m.handle
    if (not key or key.local != l or key.body != b.body or key.name != b.root(l)
            or key not in b.d.declared[h] or m.column != b.d.columns.get(h)
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or not only(d for d in b.d.hir["definition"] if d[4] == b.owner
                        and d[:2] == (key.start, key.stop) and d[-1] == key.name)):
        return
    resolved = b.binding(m, h)
    if edit and not only(u for u in b.d.hir["use"] if u[4] == b.owner and u[:2] == edit[6:8]
                         and u[5:7] == (key.start, key.stop) and u[-1] == key.name):
        return
    if not re.fullmatch(quote(key.name) + r"[₀-₉]*", m.column):
        if (not edit and resolved == key and access_name(b, i, m) == m.column
                and b.events[i]["place"]["projection"][:1] == ["deref"]):
            return companion(b, m)
        return
    if resolved:
        return m.column if resolved == key else None
    if edit or (key.start, key.stop) not in b.d.tokens[h]:
        return
    members = {k.local for k in b.d.declared[h] if k.body == b.body}
    if only(b.events[j]["place"]["local"] for j in b.kind["ScopeEnd"] if
            b.events[j]["place"]["local"] in members and written_row(b, j) == m.line) == l:
        return m.column


def evidence(b, n, t, edit, label):
    name = quote(label)
    if edit:
        full = "[Rr]eassigning " + name + r" ends tracking of this loan through the old reference\."
        short = "[Tt]racking through the old " + name + r" ends\."
    else:
        full = "Rust stops tracking this loan through " + name + r" when it goes out of scope\."
        short = "[Ll]oan tracking through " + name + r" ends\."
    live = quote("The reborrow’s lifetime continues.")

    def heading(seq, k):
        return next((p for p, _ in reversed(seq[:k+1]) if p), "")

    def path(m, seq, k, width):
        prefix = heading(seq, k)
        return not seq[k+1][0] and prefix != "On this path, " and check_path(b, n, m, prefix)

    hit = t.match([full, live], [short, live], context=path)
    if (hit and unique(t, hit)
            and heading(t.words[0], hit[1][0]) == heading(t.words[1], hit[2][0])):
        return hit


def run(b):
    for n in b.kind["LoanEnd"]:
        if b.rows[n]["rule"] or b.reasons[n]:
            continue
        e = b.events[n]
        l = e["place"]["local"]
        if (not b.root(l) or not any("ends tracking of this loan" in t.m.words[0]
                                     or "stops tracking this loan" in t.m.words[0] for t in b.participants[l])):
            continue
        if not (steps := origin(b, n)) or not (killed := loss(b, n)):
            continue
        if any(j != n and b.events[j]["place"]["local"] == l and not b.rows[j]["rule"]
               and written_row(b, j) == written_row(b, n) and loss(b, j) for j in b.kind["LoanEnd"]):
            continue
        edit, proof = killed
        for t in b.participants[l]:
            m = t.m
            if (m.role != "dot" or m.endpoints != (m.handle, None) or m.line != m.end
                    or not on_site(b, n, m) or not (label := at_binding(b, n, m, edit, steps[0]))):
                continue
            hit = evidence(b, n, t, edit, label)
            if hit:
                reason = "loan tracking ends at reassignment" if edit else "loan tracking ends at storage death"
                b.record([n], [hit], reason, via=[*steps, *proof])
                break
