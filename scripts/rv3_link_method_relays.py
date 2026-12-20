"""One returned shared reference is reborrowed by an enclosing method.

Check both operations on the same trigger, including the input naming
the inner call. This proves the transfer of that call's result. It does
not claim the return value is derived from any particular parameter.
"""
from rv3_arguments import sole
from rv3_borrows import issued
from rv3_contact import column, on_site
from rv3_link_address import address_chain, formal
from rv3_link_call_refs import returned
from rv3_link_deref import includes
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference
from rv3_link_nested import ordinary
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import check_path
from rv3_result_order import consumer


def single(b, c, *, nested=False):
    """A second invocation with the same label and row is ambiguous."""
    if nested and c.written and c.written[2] < c.written[3]:
        if (c.site["macros"] or c.block.get("call_source") != "Normal" or b.events[c.result].get("callable")
                or not list(c.written[:2]) == c.site["span"] == c.site["callsite"] or c.target() not in c.names()):
            return False
    elif not ordinary(b, c):
        return False
    return (c.function == c.target() and not c.block["cleanup"] and c.block["real"]
            and c.block["callee"] == b.events[c.result]["callee"]
            and only(h for h in b.d.hir["application"] if h[4] == b.owner and h[8] == c.written[8]
                     and b.d.source[h[6]:h[7]].decode().split("::")[-1] == c.function) == c.written)


def route(b, i):
    info = returned(b, i)
    if not info:
        return
    c, j, a = info
    if (not single(b, c) or b.events[j]["kind"] != "Shared" or reference(b, j) != a
            or b.events[i]["fields"] or b.events[i]["unsize_slice"] or b.events[a]["unsize_slice"]):
        return
    flow = consumer(b, c)
    if not flow:
        return
    outer, pos, adjusted = flow
    if (not adjusted or outer.written[-1] != "method" or not outer.block.get("method")
            or pos not in (1, 2) or not single(b, outer, nested=True) or outer.function == c.function
            or not outer.argument(pos-1) or outer.argument(pos-1)[:5] != c.written[:5]
            or not outer.written[0] <= c.written[0] < c.written[1] < outer.written[1]):
        return
    m = outer.args[pos]
    e = b.events[m]
    if (not e["copy_type"] or e["fields"] or e["ordinal"] != pos or e["place"] != b.events[j]["store"]
            or e["type"] != b.events[a]["type"] or not includes(b, j, m)
            or b.pred.get(tuple(b.events[i]["successor"])) != {tuple(b.events[i]["at"])}):
        return
    return c, outer, [j, a, m]


def incoming(b, c, pos):
    """The visible lender, the input adjustment, and the parameter."""
    n = c.args[pos]
    a = b.definition(n)
    if a is None or sole(b, a) != n:
        return
    j = issued(b, a)
    if j is None or reference(b, j) != a or not same_loan(b, b.events[j]):
        return
    r = b.events[j]
    l = r["place"]["local"]
    arg = c.argument(pos-1)
    method = c.written[-1] == "method"
    if (r["kind"] != "Shared" or r["fields"] or not includes(b, j, n)
            or not b.events[n]["move_out"] or not b.events[n]["copy_type"] or b.events[n]["fields"]
            or not b.events[n]["type"] == b.events[a]["type"] or b.events[n]["place"] != r["store"]
            or not arg or not list(arg[:2]) == b.site(j)["span"] == b.site(j)["callsite"]
            or b.site(j)["macros"] or b.site(j) != b.site(a) or b.events[a]["unsize_slice"]
            or c.block["arguments"][pos-1]["span"] != b.site(j)["span"]):
        return
    target = c.function
    if method:
        if pos != 1 or len(c.args) != 1 or c.block["callee"] != "std::string::String::as_str":
            return
    else:
        name = formal(b, c, pos)
        if not name:
            return
        target = name + " in " + c.function
    if b.root(l):
        path = r["place"]["projection"]
        if (b.source(j) != b.root(l) or path != (["deref"] if b.v[l]["ref"] else [])
                or not path and not method or b.v[l]["guard_ref"]):
            return
        return l, [j, a, n], arg[:2], target, "*" if path else ""
    if method or not b.scratch(l):
        return
    start = only(b.defs[l])
    first = issued(b, start) if start is not None else None
    proof = address_chain(b, first) if first is not None else None
    if (not proof or proof[0].result != c.result or proof[1] != pos or proof[2] != (first, start, j, a, n)
            or not same_loan(b, b.events[first]) or not includes(b, first, n)):
        return
    h = b.events[first]["place"]["local"]
    if b.source(first) == "&"+b.root(h) and not b.v[h]["guard_ref"]:
        return h, list(proof[2]), (arg[0]+1, arg[1]), target, "&"


def named(b, t, c, outer, data):
    m = t.m
    l, ids, token, target, prefix = data
    key = m.binding
    if (not key or (key.body, key.local) != (b.body, l) or not anchored(b, m)
            or column(b, l, m) != b.root(l) or m.symbols[1] or m.symbols[0].partition("@")[0] != key.name
            or m.endpoints != (m.handle, None) or m.line != m.end or token not in b.d.tokens[m.handle]
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or not only(h for h in b.d.hir["use"] if h[:2] == token and h[4] == b.owner
                        and h[5:7] == (key.start, key.stop) and h[-1] == key.name)
            or not outer.written[2] <= m.line <= outer.written[3]
            or not all(on_site(b, k, m) for k in (ids[0], c.result))
            or m.role == "dot" and not dot(b, ids[0], m) or m.role == "call" and m.lane):
        return
    src = prefix+key.name
    if c.written[-1] == "method":
        action = "reborrow" if prefix else "borrow"
        ex = target+" "+action+"s "+src+" immutably."
        br = "[Ii]" + quote(f"mmutable {action} of {src} for {target}.")
    else:
        ex = f"{target} receives an immutable reborrow of {src}."
        br = "[Ii]" + quote(f"mmutable reborrow of {src} for {target}.")
    label = c.function+"’s result"
    if prefix != "&":
        label += " for "+src
    sent = outer.function + " reborrows " + label + " immutably."
    brief = "Immutable reborrow of " + label + " for " + outer.function + "."
    def path(mark, seq, k, size):
        cue = seq[k][0]
        return (not seq[k+1][0] and cue != "On this path, " and " and " not in cue
                and all(check_path(b, j, mark, cue) for j in (ids[0], c.result, outer.result)))
    hit = t.match([quote(ex), quote(sent)], [br, quote(brief)], context=path)
    if not hit or agreement(t, hit) is None:
        return
    # A release upon the inner return cannot follow the reborrow.
    for style, (k, size) in enumerate(hit[1:]):
        ending = (" ends when "+c.function+" returns.", " ends on return from "+c.function+".")[style]
        if any(s.endswith(ending) or "last direct use" in s.lower() for _, s in t.words[style][k+size:]):
            return
    return hit


def pair(b, c, outer, data):
    if not data:
        return
    l = data[0]
    triggers = [t for t in b.participants[l] if t.m.role == "call" and t.m.line == c.written[2]]
    t = only(triggers)
    if not t:
        return
    primary = named(b, t, c, outer, data)
    if not primary:
        return
    u = only(u for u in b.participants[l] if u.m.role == "dot" and u.m.line == t.m.line and u.m.hit
             and u.m.handle == t.m.handle and u.m.symbols == t.m.symbols and u.m.binding == t.m.binding)
    if not u:
        return
    if t.m.words == u.m.words:
        other = named(b, u, c, outer, data)
        if other and other[1:] == primary[1:]:
            return [primary, other], data[1]
    elif (c.written[-1] == "method" and not data[4] and dot(b, data[1][0], u.m)
          and u.m.column == t.m.column and not any(c.function in word for word in u.m.words)
          and any(h and h == agreement(t, primary) for h, _ in u.words[0])
          and any(h and h == agreement(t, primary) for h, _ in u.words[1])):
        return [primary], data[1]


def method_relays(b):
    for i in b.kind["CallResult"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        link = route(b, i)
        if not link:
            continue
        c, outer, via = link
        result = only(q for pos in c.args if pos and (q := pair(b, c, outer, incoming(b, c, pos))))
        if result:
            hits, chain = result
            b.record([i], hits, "returned shared reference reborrowed by an enclosing method",
                     via=[*chain, *via, outer.result])
