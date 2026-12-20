"""An explicit address of a subscript returned to the caller.

The receiver clause states the adjusted input. The return arrow can
state a use of the indexing result only if the unique reborrow chain
leads to the entire return place on that same expression.
"""
import re

from rv3_arguments import sole
from rv3_borrows import erased, issued, issue_store
from rv3_calls import call
from rv3_contact import column, on_site, resolved_use
from rv3_link_branch_products import record
from rv3_link_deref import includes
from rv3_link_index import subscript
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference
from rv3_link_patterns import path_to
from rv3_observe import LEND, only
from rv3_paths import check_path
from rv3_transfers import using


def address(b, q, span):
    a, z = span
    if (not a < q.op[0] < z == q.op[1]
            or b.d.source[a:q.op[0]].strip() != (b"&mut" if q.mutable else b"&")
            or not only(r for r in b.d.hir["address"] if r[4] == b.owner and r[:2] == span)):
        return False
    if only(h for h in b.d.hir["tail"] if h[:2] == span):
        return True
    return bool(only(h for h in b.d.hir["stmt"] if h[0] < a < z < h[1]
                     and b.d.source[h[0]:a].strip() == b"return" and b.d.source[z:h[1]] == b";"))


def chain(b, q):
    v = b.v[0]
    e = b.events[q.result]
    edge = e["successor"]
    if (not edge or b.pred.get(tuple(edge)) != {tuple(e["at"])}
            or not v["ref"] or v["ty"] != erased(e["type"]) or v["immutable_ref"] == q.mutable
            or len(b.defs[0]) != 1):
        return
    block = b.blocks[edge[0]]
    if not block["real"] or block["cleanup"] or block["targets"] or block["checked_targets"]:
        return
    now, seen, loans, steps = q.result, set(), [q.loan], []
    while now not in seen:
        seen.add(now)
        i = sole(b, now, {"Borrow"})
        if i is None:
            return
        r, site = b.events[i], b.site(i)
        w = issue_store(b, i)
        if (w is None or issued(b, w) != i or only(b.peers(r["at"], LEND)) != i
                or r["at"][0] != edge[0] or r["kind"] != b.events[q.loan]["kind"]
                or r["place"] != dict(b.events[now]["place"], projection=["deref"]) or r["fields"]
                or r["store"]["projection"] or not path_to(b, now, i)
                or site != b.site(w) or site["span"] != site["callsite"] or site["macros"]
                or not address(b, q, tuple(site["span"])) or not same_loan(b, r)
                or (r["loan"] is not None) != q.mutable or not includes(b, i, w)
                or any(not includes(b, j, i) for j in loans)):
            return
        if q.mutable:
            if b.raw["loans"][r["loan"]].get("activate"):
                return
        elif any(t["at"] == r["at"] for t in b.raw["loans"]):
            return
        write = b.events[w]
        if (not write["auto_ref"] or write["unsize_slice"] or write["successor"] is not None
                or erased(write["type"]) != v["ty"] or write["fields"]):
            return
        steps.extend([i, w])
        if not r["store"]["local"]:
            if b.defs[0] == [w]:
                return steps
            return
        if reference(b, i) != w:
            return
        loans.append(i)
        now = w


def operand(b, q, source):
    c = call(b, q.result)
    arg = c.args.get(2)
    key = q.op[10:12]
    text = b.d.source[slice(*key)].decode()
    if set(c.args) - {1, 2} or not c.block["real"] or c.block["cleanup"]:
        return False
    if arg is None:
        return text.isdecimal() and only(h for h in b.d.hir["literal"]
                                         if h[4] == b.owner and h[:2] == key)
    w = b.definition(arg)
    if w is None or b.events[arg]["ordinal"] != 2 or b.source(w) != text:
        return False
    stage = b.events[w]
    if source == "&str":
        shape = stage.get("aggregate")
        return (shape and shape["kind"] == "struct" and shape["adt"] == "RangeFrom"
                and shape["fields"] == ["start"] and shape["constants"] == [0]
                and stage["type"] == "std::ops::RangeFrom<usize>" and text.endswith("..")
                and text[:-2].isdecimal())
    n = using(b, w)
    if n is not None:
        e = b.events[n]
        return (e["k"] == "Copy" and e["copy_type"] and not e["move_out"]
                and e["type"] == stage["type"] == "usize" and not e["place"]["projection"]
                and b.root(e["place"]["local"]) == text
                and resolved_use(b, e["place"]["local"], list(key), True))


def source_name(b, q, m):
    issue = b.events[q.loan]
    p = issue["place"]
    l, steps = p["local"], p["projection"]
    v = b.v[l]
    label = column(b, l, m, field=True)
    k = m.binding
    if (not label or not v["arg"] or not v["ref"] or not v["user"] or v["guard_ref"]
            or not same_loan(b, issue) or (issue["loan"] is not None) != q.mutable
            or v["immutable_ref"] == q.mutable or v["ty"].startswith("&mut ") != q.mutable
            or b.site(q.loan) != b.site(q.stage) or b.site(q.moved) != b.site(q.result)
            or b.events[q.moved]["ordinal"] != 1 or b.events[q.moved]["fields"]
            or b.source(q.loan) != label or re.sub(r"@[^.]+", "", m.symbols[0]) != label
            or m.endpoints != (m.handle, None)
            or b.d.chosen.get(m.handle) != k or b.d.by_definition.get((b.body, k.start, k.stop)) != k):
        return
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and u[0] == q.op[0]
               and u[1] <= q.op[7] and u[5:7] == (k.start, k.stop))
    if (not use or not resolved_use(b, l, list(use[:2]), True)
            or not only(h for h, key in b.d.chosen.items() if key == k and b.d.columns.get(h) == k.name
                        and {(k.start, k.stop), use[:2]} <= b.d.tokens[h])):
        return
    first = erased(b.events[q.stage]["type"])
    result = b.v[0]["ty"]
    if not operand(b, q, first):
        return
    if q.mutable:
        if (not issue["fields"] and label == k.name and steps == ["deref"] and use[:2] == q.op[6:8]
                and first == v["ty"] == "&mut std::vec::Vec<"+result[5:]+">"):
            return "*"+label, label
        return
    field = only(h for h in b.d.hir["field"] if h[4] == b.owner and h[:2] == q.op[6:8]
                 and h[6:8] == use[:2])
    if (not field or issue["fields"] != [field[-1]] or label != k.name+"."+str(field[-1])
            or len(steps) < 2 or steps[0] != "deref" or not isinstance(steps[1], dict)
            or set(steps[1]) != {"field"} or steps[1]["field"] < 0):
        return
    if steps[2:] == ["deref"] and first == result == "&str":
        return "*"+label, "*"+label
    if not steps[2:] and first == "&std::vec::Vec<"+result[1:]+">":
        return label, label


def captions(b, q, steps, t):
    m = t.m
    if m.role != "dot" or not (labels := source_name(b, q, m)):
        return
    src, into = labels
    l = b.events[q.loan]["place"]["local"]
    u = only(x for x in b.lines[m.line] if x.m.role == "call" and x.m.handle == m.handle)
    v = only(x for x in b.overlays[0, l] if x.m.role == "arrow" and x.m.line == m.line
             and x.m.endpoints == m.endpoints and x.m.symbols == (m.symbols[0], "caller"))
    if (not u or not v or u.m.endpoints != m.endpoints or u.m.binding != m.binding
            or u.m.symbols != m.symbols or m.symbols[1] or u.words != t.words
            or column(b, l, u.m, field=True) != m.column or column(b, l, v.m, 0, field=True) != m.column):
        return
    for mark in (m, u.m, v.m):
        if (mark.lane or mark.line != mark.end or not all(on_site(b, n, mark)
                and check_path(b, n, mark, "") for n in (*q.inputs(), q.result, *steps))):
            return
    rows = []
    if q.mutable:
        last = only(b.peers(b.events[q.loan]["at"], "ReferenceLastUse", dict(local=l, projection=[])))
        if last is None or b.events[last]["also_defines"] or b.site(last) != b.site(q.loan):
            return
        rows.append((f"This is the last direct use of the caller’s reference in {m.column}.",
                     f"Last direct use of parameter {m.column}."))
    adv, noun, phrase = ("mutably", "Mutable", "a mutable") if q.mutable else (
        "immutably", "Immutable", "an immutable")
    rows.append((f"Rust borrows {src} {adv} for {q.text}.", f"{noun} borrow of {src} for {q.text}."))
    if any(stream != [("", r[j]) for r in rows] for j, stream in enumerate(t.words)):
        return
    name = f"{phrase} reference into {into}."
    # Both parts describe the same receipt. Check the stated
    # reborrow against the expression of this precise Index call.
    if tuple(v.m.words) != (
            f"This function returns {name} Rust reborrows the reference to {q.text} returned by indexing.",
            f"Return {name} Reborrow of the reference to {q.text}."):
        return
    pos = [len(rows)-1, 1]
    return [(t.target, pos, pos), (u.target, pos, pos), (v.target, [0, 2], [0, 2])]


def indexed_returns(b):
    for n in b.kind["CallResult"]:
        q = subscript(b, n)
        if not q or not (steps := chain(b, q)):
            continue
        l = b.events[q.loan]["place"]["local"]
        refs = only(h for t in b.participants[l] if t.m.line == q.op[2]
                    and (h := captions(b, q, steps, t)))
        if refs:
            # Mutable receiver inputs have a dedicated reading. For
            # fields require the exact named input as well as the arrow.
            inputs = [] if q.mutable else [q.stage, q.moved]
            record(b, [*inputs, q.result, steps[-1]], refs,
                   "indexed result reborrowed into the return place", [*q.inputs(), *steps[:-1]])
