"""A reference to *p delivered to the caller by returning p.

The bare identifier can lower to one Ref in _0, including a change
from &mut T to &T. In the two-Ref case insist on a separate, explicit
description of the new borrow through the first &mut *p.
"""
from rv3_arguments import sole
from rv3_borrows import issued, issue_store
from rv3_contact import access_name, column, on_site, qualifier, resolved_use
from rv3_inventory import region_points
from rv3_link_issuance import reference
from rv3_link_o_boxonly import contrary
from rv3_link_payloads import agreement
from rv3_observe import LEND, only, quote
from rv3_paths import joint, outcomes, written_row


def delivered(b, i):
    """Prove the actual assignment to the result slot."""
    e = b.events[i]
    place = e["place"]
    l = place["local"]
    ret, src = b.v[0], b.v[l]
    bb = b.blocks[e["at"][0]]
    s = b.site(i)
    if (b.raw["kind"] != "Fn" or e["store"] != dict(local=0, projection=[]) or not l
            or place["projection"] != ["deref"] or e["fields"] or not bb["real"] or bb["cleanup"]
            or s["macros"] or s["lowering"] or s["callsite"] != s["span"]
            or not src["ref"] or src["guard_ref"] or ret["user"] or not ret["ref"]
            or only(b.peers(e["at"], LEND)) != i or contrary(b, i)):
        return
    write = issue_store(b, i)
    if (write is None or issued(b, write) != i or not b.events[write]["auto_ref"]
            or b.events[write]["successor"] is not None or b.site(write) != s):
        return
    shared = e["kind"] == "Shared"
    if src["immutable_ref"] != src["copy_type"] or src["immutable_ref"] and not shared:
        return
    expected = src["ty"]
    if not src["immutable_ref"]:
        if not expected.startswith("&mut "):
            return
        if shared:
            expected = "&" + expected[5:]
    if expected != ret["ty"]:
        return
    if e["loan"] is None:
        if not src["immutable_ref"] or any(z["at"] == e["at"] for z in b.raw["loans"]):
            return
        regions = b.raw["inferred"]
    else:
        if "activate" in b.raw["loans"][e["loan"]]:
            return
        regions = b.raw["indexed"]
    if tuple(e["at"]) in region_points(regions.get(str(e["region"]), "")):
        return write


def source(b, i):
    """Find the original reference, without crossing a call or assignment."""
    e = b.events[i]
    l = e["place"]["local"]
    if b.root(l):
        return i, []
    a = only(b.defs[l])
    if a is None or not b.scratch(l) or (j := issued(b, a)) is None:
        return
    q = b.events[j]
    p = q["place"]
    v = b.v[p["local"]]
    if (q["kind"] != "Mut { kind: Default }" or q["kind"] != e["kind"]
            or q["loan"] == e["loan"] or p["projection"] != ["deref"] or q["fields"]
            or not v["ref"] or v["immutable_ref"] or v["ty"] != b.v[l]["ty"]
            or not b.root(p["local"]) or v["guard_ref"] or not b.events[a]["auto_ref"]
            or reference(b, j) != a or b.rows[j]["rule"] or b.reasons[j]
            or b.site(j) != b.site(i) or sole(b, a, {"Borrow"}) != i or not b.reaches(a, i)
            or e["at"] != [q["at"][0], q["at"][1] + 1]
            or tuple(e["at"]) not in region_points(b.raw["indexed"].get(str(q["region"]), ""))):
        return
    return j, [a]


def token(b, j, m):
    l = b.events[j]["place"]["local"]
    label = column(b, l, m, 0)
    if (not label or not m.symbols[0] or m.symbols[0].partition("@")[0] != label
            or access_name(b, j, m, 0) != "*" + label):
        return
    handle = m.endpoints[0]
    key = b.binding(m, handle)
    origin = key.start, key.stop
    span = b.site(j)["span"]
    tokens = b.d.tokens.get(handle, ())
    if (b.d.by_definition.get((b.body, *origin)) != key or key.name != b.root(l)
            or tuple(span) not in tokens or origin not in tokens or not resolved_use(b, l, span, True)
            or not only(h for h in b.d.hir["definition"] if h[4] == b.owner and h[:2] == origin
                        and h[-1] == key.name)
            or not only(u for u in b.d.hir["use"] if u[4] == b.owner and u[:2] == tuple(span)
                        and u[5:7] == origin and u[-1] == key.name)):
        return
    return label


def evidence(b, i, j):
    p = b.events[j]["place"]
    l = p["local"]
    if any(k != j and b.events[k]["k"] in LEND and b.events[k]["place"] == p
           and written_row(b, j) == written_row(b, k) for k in b.users[l]):
        return
    cases = outcomes(b, b.events[i]["at"][0])
    for t in b.overlays[0, l]:
        m = t.m
        if (m.role != "arrow" or m.line != m.end or m.lane or m.endpoints[1] is not None
                or m.symbols[1] != "caller" or not on_site(b, i, m) or not (name := token(b, j, m))):
            continue
        if j == i:
            shared = b.events[i]["kind"] == "Shared"
            article, kind = ("an", "immutable") if shared else ("a", "mutable")
            phrase = "return value receives " + article + " " + kind + " reference to *" + name + "."
            full = "[Tt]he " + quote(phrase)
            brief = quote("*" + name + " borrowed for the return value (" + kind + ").")
        else:
            full = quote("This function returns a mutable reference by reborrowing &mut *" + name + ".")
            brief = quote("The function returns a mutable reborrow of &mut *" + name + ".")
        hit = t.match(full, brief, context=qualifier(b, i))
        head = agreement(t, hit)
        if cases:
            if not head or not head.startswith("When ") or not head.endswith(", "):
                continue
            terms = head[5:-2].split(" and ")
            if len(terms) != len(cases) or not joint(b, cases, terms):
                continue
        elif head != "":
            continue
        yield hit


def run(b):
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"] or b.reasons[i] or b.events[i]["store"]["local"]:
            continue
        put = delivered(b, i)
        if put is None or not (part := source(b, i)):
            continue
        j, via = part
        hit = only(evidence(b, i, j))
        if hit:
            mode = "direct reference into return slot" if i == j else "mutable reborrow of a fresh reference for caller"
            b.record([j, i], [hit], mode, via=[*via, put])
