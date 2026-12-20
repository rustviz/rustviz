"""A temporary String lends its contents to push_str.

The dot must put the conversion, reborrow and destruction in that
order. Check the explicit reference, both adjustments, their actual
consumers and the normal return before destruction.
"""
from rv3_arguments import sole
from rv3_borrows import edge_matches, erased, issued
from rv3_calls import call
from rv3_contact import on_site
from rv3_inventory import region_points
from rv3_link_call_refs import reborrow
from rv3_link_issuance import reference
from rv3_link_nested import ordinary
from rv3_link_patterns import path_to
from rv3_link_reused_fields import read
from rv3_literals import location
from rv3_observe import only
from rv3_paths import check_path, outcomes


STRING = "std::string::String"


def argument(b, c, pos, ty):
    n = c.args[pos]
    e = b.events[n]
    w = b.definition(n)
    if (w is None or b.events[w]["k"] != "Assignment" or e["k"] != "Move"
            or not e["move_out"] or not e["copy_type"] or e["fields"]
            or e["type"] != b.events[w]["type"] or erased(e["type"]) != ty
            or b.events[w]["place"] != e["place"] or b.site(n) != c.site
            or sole(b, w) != n or not path_to(b, w, n)):
        return
    r = issued(b, w)
    if r is None or reference(b, r) != w or b.events[r]["kind"] != "Shared":
        return
    return r, w, n


def conversion(b, k):
    c = call(b, k)
    if (not c or c.result != k or c.block.get("call_source") != "OverloadedOperator"
            or not c.block.get("method") or c.block["callee"] != "std::ops::Deref::deref"
            or set(c.args) != {1} or c.block["arguments"] != [c.site]
            or c.site["macros"] or c.site["lowering"] or c.site["span"] != c.site["callsite"]
            or c.block["targets"][:1] != [b.events[k]["successor"]]
            or erased(b.events[k]["type"]) != "&str"):
        return
    adjusted = argument(b, c, 1, "&"+STRING)
    result = reborrow(b, c)
    if not adjusted or not result:
        return
    q, adjust, n = adjusted
    p = b.events[q]["place"]
    i = only(b.defs[p["local"]])
    if (i is None or p["projection"] != ["deref"] or b.events[i]["k"] != "Assignment"
            or b.events[q]["loan"] is not None or b.events[adjust]["auto_ref"]
            or b.events[i]["auto_ref"] or erased(b.events[i]["type"]) != "&"+STRING
            or sole(b, i) != q or not path_to(b, i, q)):
        return
    issue = issued(b, i)
    if (issue is None or reference(b, issue) != i or b.events[issue]["loan"] is None
            or b.events[issue]["kind"] != "Shared" or b.events[issue]["place"]["projection"]):
        return
    _, slice_loan, store = result
    if not all(b.site(x) == c.site for x in (issue, i, q, adjust, slice_loan, store)):
        return
    return issue, i, q, adjust, n, slice_loan, store


def consumer(b, k, store):
    n = sole(b, store, {"Move"})
    m = call(b, n) if n is not None else None
    if (not ordinary(b, m) or m.block["callee"] != "std::string::String::push_str"
            or not m.block.get("method") or m.written[-1] != "method" or m.site["lowering"]
            or m.target() != "push_str" or set(m.args) != {1, 2} or m.args[2] != n
            or m.written_position(2) != (1, 1) or m.block["arguments"][1] != b.site(k)
            or m.block["targets"][:1] != [b.events[m.result]["successor"]]
            or not b.events[m.result]["unit"] or not path_to(b, k, m.result)):
        return
    sent = argument(b, m, 2, "&str")
    if sent and sent[1] == store:
        return n, m.result


def temporary(b, issue, push):
    p = b.events[issue]["place"]
    l = p["local"]
    root = only(b.defs[l])
    drop = only(n for n in b.users[l] if b.events[n]["k"] == "DropSite")
    v = b.v[l]
    if (root is None or drop is None or not b.scratch(l) or not v["needs_drop"] or v["copy_type"]
            or v["ty"] != STRING or sole(b, root) != issue or not b.reaches(root, drop)
            or not path_to(b, root, issue) or not path_to(b, push, drop)):
        return
    producer = call(b, root)
    site = b.site(issue)
    x, y = site["span"]
    if (not producer or producer.result != root or b.events[root]["type"] != STRING
            or b.events[root]["place"] != p or b.site(root) != v["source"]
            or producer.site["callsite"] != [x+1, y] or b.d.source[x:x+1] != b"&"
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == (x, y))
            or producer.block["targets"][:1] != [b.events[root]["successor"]]):
        return
    # The call may be expanded from format!. The binding covers its
    # written invocation. No claim about the producer is made here.
    end = only(n for n in b.peers(b.events[push]["at"], "LoanEnd", p)
               if b.events[n]["successor"] == b.events[push]["successor"] and edge_matches(b, issue, n))
    d = b.events[drop]
    if (end is None or d["place"] != p or not d["drop_live"] or d["replace"] or d["absent"]
            or not d["tracked"] or not d["glue"] or d["initialized"] != [p] or d["glue_paths"] != [p]
            or not only(x for x in b.raw["runtime"] if x["at"] == d["at"] and x["place"] == p
                        and x["glue"] and not x["cleanup"] and x["guard"] is None)):
        return
    return root, end, drop


def caption(b, ids, via):
    root = via[0]
    l = b.events[root]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (not m.hit or not location(b, t, l) or m.endpoints != (m.handle, None)
                or m.symbols[0].partition("@")[0] != m.column or m.symbols[1]
                or m.binding.name != m.column or m.lane or not t.words[0]
                or [m.binding.start, m.binding.stop] != b.site(root)["callsite"] or m.binding.line != m.line):
            continue
        cue = t.words[0][0][0]
        if (cue == "On this path, " or bool(cue) != bool(outcomes(b, b.events[root]["at"][0]))
                or not all(on_site(b, n, m) and check_path(b, n, m, cue) for n in ids + via)):
            continue
        hit = read(t, cue, ["Rust uses Deref to coerce &String to &str.",
                            "push_str reborrows the resulting slice immutably.",
                            "Rust drops this temporary here."],
                   [("c" if cue else "C")+"oercion from &String to &str via Deref.",
                    "Immutable reborrow of the resulting slice for push_str.", "This temporary dropped."])
        if hit:
            yield hit


def proofs(b):
    for k in b.kind["CallResult"]:
        if b.events[k]["callee"] != "std::ops::Deref::deref":
            continue
        chain = conversion(b, k)
        if not chain:
            continue
        issue, i, q, adjust, n, slice_loan, store = chain
        result = consumer(b, k, store)
        if not result:
            continue
        sent, push = result
        source = temporary(b, issue, push)
        if not source:
            continue
        root, end, drop = source
        ids = [i, k, n]
        via = [root, issue, q, adjust, slice_loan, store, sent, push, end, drop]
        live = b.raw["indexed"].get(str(b.events[issue]["region"]), "")
        if not {tuple(b.events[j]["at"]) for j in ids + [q, slice_loan, push]} <= set(region_points(live)):
            continue
        hit = only(caption(b, ids, via))
        if hit:
            yield ids, [hit], via


def string_coercions(b):
    for ids, refs, via in proofs(b):
        if not any(b.reasons[n] or b.rows[n]["rule"] for n in ids):
            b.record(ids, refs, "temporary String coerced and reborrowed for push_str", via=via)
