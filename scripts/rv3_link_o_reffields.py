"""A written field address through a reference, such as &mut r.inner.v.

The declaration's member table can stop at &T. Resolve each field of
the actual MIR access against the corresponding HIR field expression,
starting at the exact use of the reference. The two sources must give
the same complete path on the lender's column. Do not infer a lifetime
or a return from the initial borrow.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued, issue_store
from rv3_calls import call
from rv3_contact import access_name, column, field_at, on_site, resolved_use
from rv3_inventory import region_points
from rv3_link_address import reaches_call
from rv3_link_issuance import at_lender, paired, reference
from rv3_link_o_boxonly import contrary
from rv3_link_o_destinations import child
from rv3_link_o_projections import binding, creation, receive
from rv3_link_payloads import agreement
from rv3_link_phases import input_call
from rv3_link_ref_inputs import inside, phrases
from rv3_observe import LEND, only, quote
from rv3_paths import written_row


def access(b, i):
    e = b.events[i]
    p, dst = e["place"], e["store"]
    path = p["projection"]
    if (path[:1] != ["deref"] or len(path) <= 1 or dst["projection"]
            or len(e["fields"]) != len(path) - 1):
        return
    l, k = p["local"], dst["local"]
    src, dest = b.v[l], b.v[k]
    bb = b.blocks[e["at"][0]]
    s = b.site(i)
    shared = e["kind"] == "Shared"
    if (l == k or not b.root(l) or not src["ref"] or src["guard_ref"] or not src["user"]
            or src["immutable_ref"] != src["copy_type"] or src["immutable_ref"] and not shared
            or not src["ty"].startswith("&") or src["ty"].startswith("&mut ") == src["immutable_ref"]
            or not bb["real"] or bb["cleanup"] or s["macros"] or s["callsite"] != s["span"]
            or dest["guard_ref"] or not dest["ty"].startswith("&") or dest["ty"].startswith("&mut ") == shared
            or only(b.peers(e["at"], LEND)) != i or contrary(b, i)):
        return
    a = issue_store(b, i)
    if (a is None or issued(b, a) != i or b.site(a) != s or b.events[a]["successor"] is not None):
        return
    if e["loan"] is None:
        if not src["immutable_ref"] or any(x["at"] == e["at"] for x in b.raw["loans"]):
            return
        regions = b.raw["inferred"]
    else:
        if "activate" in b.raw["loans"][e["loan"]]:
            return
        regions = b.raw["indexed"]
    if tuple(e["at"]) not in region_points(regions.get(str(e["region"]), "")):
        return
    x, y = s["span"]
    if not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == (x, y)):
        return
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and x < h[0] < h[1] < y)
    if (not use or use[-1] != b.root(l) or not resolved_use(b, l, list(use[:2]), True)
            or b.d.source[x:use[0]].split() != ([b"&"] if shared else [b"&mut"])):
        return
    key = b.d.by_definition.get((b.body, *use[5:7]))
    decl = binding(b, key, l)
    if not decl or decl[5] != ("ref" if src["immutable_ref"] else "mutref"):
        return
    span = use[:2]
    indices = ()
    for step, name in zip(path[1:], e["fields"], strict=True):
        if (not isinstance(step, dict) or set(step) != {"field"} or step["field"] < 0
                or not name or name.isdecimal() and str(step["field"]) != name):
            return
        indices += (step["field"],)
        part = only(h for h in b.d.hir["field"] if h[4] == b.owner and h[6:8] == span
                    and h[0] == use[0] and span[1] < h[1] <= y)
        if (not part or str(part[-1]) != name
                or indices in b.d.members[key] and field_at(b.d.members[key], indices) != name):
            return
        span = part[:2]
    if span[1] == y:
        return a, key, use


def lender(b, i, m, key, endpoint=None):
    h = m.handle if endpoint is None else m.endpoints[endpoint]
    if (b.binding(m, h) != key or m.line != m.end or not at_lender(b, i, m)
            or m.line != written_row(b, i)):
        return
    label = column(b, key.local, m, endpoint, field=True)
    symbol, dot, field = m.symbols[0].partition(".")
    if (label and label == symbol.partition("@")[0] + dot + field
            and label == access_name(b, i, m, endpoint)):
        return label


def supplied(b, i, a):
    """Also match a second borrow when the caption identifies its call."""
    if b.events[i]["kind"] != "Shared":
        return
    pair = child(b, i, a)
    if not pair:
        return
    j, stage = pair
    n = sole(b, stage, {"Move"})
    if (n is None or b.events[stage]["auto_ref"] != b.events[a]["auto_ref"] or not b.events[n]["move_out"]
            or not b.events[n]["copy_type"] or not inside(b, i, j) or not inside(b, j, n)
            or b.site(i) != b.site(j) or not b.reaches(a, j)):
        return
    if b.events[stage]["auto_ref"]:
        c = input_call(b, stage, n)
        if (not c or c.written[-1] not in ("call", "method")
                or bool(c.block.get("method")) != (c.written[-1] == "method")):
            return
    else:
        # The reborrow can feed the builtin String to str conversion.
        # This caption describes just that first step, not the eventual
        # consumer of the slice.
        c = call(b, n)
        e = b.events[n]
        if (not c or c.args != {1: n} or c.block.get("call_source") != "OverloadedOperator"
                or not c.block.get("method") or c.block["callee"] != "std::ops::Deref::deref"
                or c.site != b.site(i) or c.block["arguments"][0]["span"] != c.site["span"]
                or e["ordinal"] != 1 or b.definition(n) != stage or e["type"] != b.events[stage]["type"]
                or erased(e["type"]) != "&std::string::String"):
            return
        result = b.events[c.result]
        r = result["place"]["local"]
        if (result["arity"] != 1 or result["place"]["projection"] or not b.scratch(r)
                or result["callee"] != c.block["callee"] or erased(result["type"]) != "&str"
                or b.v[r]["ty"] != "&str" or not b.v[r]["immutable_ref"]):
            return
    if not reaches_call(b, i, c) or not inside(b, i, c.result):
        return
    return c, b.events[n]["ordinal"], (i, a, j, stage, n)


def adjusted(b, m, chain, label):
    c, pos, seq = chain
    if not b.events[seq[1]]["auto_ref"]:
        yield (quote("Rust takes an immutable reference to " + label +
                     " and makes an immutable reborrow for the conversion."),
               quote(label + " borrowed (immutable), then reborrowed for the conversion (immutable)."))
    elif (c.argument(pos - 1)[2:4] == (m.line, m.line)
          and (c.written[2] != c.written[3] or on_site(b, c.result, m))):
        yield from phrases(b, *chain, label)


def start(b, i, a, key):
    e = b.events[i]
    if reference(b, i) != a:
        return
    kind = "immutable" if e["kind"] == "Shared" else "mutable"
    chain = supplied(b, i, a)
    for t in b.participants[key.local]:
        m = t.m
        if (m.role != "dot" or m.endpoints != (m.handle, None)
                or not (label := lender(b, i, m, key))):
            continue
        forms = "[Tt]he " + quote(kind + " borrow of " + label + " starts here."), quote(
            label + " borrowed (" + kind + ").")
        hit = paired(b, i, t, *forms)
        if agreement(t, hit) not in (None, "On this path, "):
            b.record([i], [hit], "borrow of a field through a reference", via=[a])
            return
        if not chain:
            continue
        c, _, seq = chain
        for words in adjusted(b, m, chain, label):
            hit = paired(b, i, t, *words)
            if agreement(t, hit) not in (None, "On this path, "):
                b.record([i], [hit], "field address and reborrow for a call",
                         via=[a, *seq[2:], c.result])
                return


def projected(b, i, m, source, token, written):
    if written and token[5:7] == (source.start, source.stop) and (name := lender(b, i, m, source, 0)):
        return name, None, [], "a dereferenced field"


def run(b):
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (data := access(b, i)):
            continue
        a, key, use = data
        k = b.events[i]["store"]["local"]
        if b.scratch(k):
            start(b, i, a, key)
        elif k and (case := creation(b, i)) and case[3:] == (use, True):
            receive(b, i, *case, project=projected)
