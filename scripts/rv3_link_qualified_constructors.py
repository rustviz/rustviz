"""Constructor paths qualified by the defining module.

The return arrow bears the entire written path and shows the short
associated name. Match both to the resolved call. For an explicit
shared argument, verify its own arrow and both source captions too.
"""
from rv3_borrows import erased, issued
from rv3_calls import call
from rv3_contact import column, on_site
from rv3_link_deref import includes
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference, subject
from rv3_link_nested import ordinary
from rv3_link_prepared_refs import anchored, initializer
from rv3_link_supplied_refs import moved
from rv3_link_updates import dot
from rv3_observe import only
from rv3_paths import check_path, outcomes


def explicit(b, c):
    i = c.result
    e = b.events[i]
    if c.written[-2:] != (1, "call") or e["arity"] != 1:
        return
    arg = c.argument(0)
    s, = c.block["arguments"]
    if (not arg or s["macros"] or not list(arg[:2]) == s["span"] == s["callsite"]
            or arg[2:4] != c.written[2:4] or not c.written[7] < arg[0] < arg[1] < c.written[1]
            or len([h for h in b.d.hir["argument"] if h[4:6] == c.written[4:6]]) != 1):
        return
    if not c.args:
        if (e["repr"]["plain"] and only(h for h in b.d.hir["literal"] if h[:5] == arg[:5])
                and b.d.source[slice(*arg[:2])].isdigit()):
            return ()
        return
    if set(c.args) != {1} or e["repr"]["plain"] or not only(
            h for h in b.d.hir["address"] if h[:5] == arg[:5]):
        return
    j = c.args[1]
    r = b.events[j]
    a = b.definition(j)
    if (a is None or not moved(b, a, j) or not r["copy_type"] or b.site(j) != c.site
            or b.site(a) != s or b.events[a]["auto_ref"] or b.events[a]["op"] != "Ref"
            or erased(e["type"]) != "std::cell::Cell<"+erased(r["type"])+">"):
        return
    n = issued(b, a)
    if n is None:
        return
    q = b.events[n]
    l = q["place"]["local"]
    if (q["k"] == "Borrow" and q["kind"] == "Shared" and q["loan"] is not None and same_loan(b, q)
            and b.site(n) == s and not q["place"]["projection"] and not q["fields"]
            and b.root(l) and not b.v[l]["guard_ref"] and reference(b, n) == a and includes(b, n, i)
            and "&"+b.v[l]["ty"] == erased(r["type"])):
        return n, a, j


def resolved(b, i):
    e = b.events[i]
    l = e["place"]["local"]
    v = b.v[l]
    if (not e["callee"] or not e["callee"].endswith("::new") or e["unit"] or e["auto_ref"]
            or e["fields"] or e["place"]["projection"] or e["ignored_let"] or e["unsize_slice"]
            or not b.root(l) or v["ref"] or v["guard_ref"] or v["copy_type"] or only(b.defs[l]) != i
            or erased(e["type"]) != v["ty"] or v["needs_drop"] != e["repr"]["glue"]):
        return
    c = call(b, i)
    if (not ordinary(b, c) or c.result != i or c.site["lowering"] or c.block.get("method")
            or c.written[-1] != "call" or c.written[2:4] != c.written[8:10]
            or c.written[2] != c.site["line"] or c.written[0] != c.written[6]
            or not c.block["real"] or c.block["cleanup"] or not c.block["checked"]
            or c.block["targets"] != c.block["checked_targets"] or outcomes(b, e["at"][0])
            or only(x for x in c.block["targets"] if not b.blocks[x[0]]["cleanup"]) != e["successor"]
            or b.pred.get(tuple(e["successor"])) != {tuple(e["at"])}
            or only(j for j in b.kind["CallResult"] if b.site(j)["span"] == c.site["span"]) != i):
        return
    if e["callee"] == "std::cell::Cell::<T>::new":
        if (c.target() == "std::cell::Cell::new" and v["ty"].startswith("std::cell::Cell<")
                and not v["needs_drop"] and (args := explicit(b, c)) is not None):
            return c, "Cell", args
    elif (e["callee"] == c.target() == v["ty"]+"::new" and "::" in v["ty"] and not e["arity"]
          and not c.args and all(part.isidentifier() for part in v["ty"].split("::"))
          and not any(h[4:6] == c.written[4:6] for h in b.d.hir["argument"])):
        return c, v["ty"].split("::")[-1], ()


def clause(b, n, t, left, right):
    m = t.m
    if (m.line == m.end and not m.lane and on_site(b, n, m) and check_path(b, n, m, "")
            and t.words[0] == [("", left)] and t.words[1] == [("", right)]):
        return t.target, [0, 1], [0, 1]


def lending(b, n, dest):
    l = b.events[n]["place"]["local"]
    tags = b.lines[dest.line]
    for t in b.participants[l]:
        m = t.m
        if not dot(b, n, m) or m.line != dest.line or not anchored(b, m) or m.symbols[1]:
            continue
        name = subject(b, n, m)
        if not name or name != m.symbols[0].partition("@")[0]:
            continue
        sent = only(u for u in tags if u.m.role == "call" and u.m.handle == m.handle)
        edge = only(u for u in tags if u.m.role == "arrow" and u.m.endpoints == (m.handle, dest.handle))
        if (not sent or not edge or sent.m.binding != m.binding or sent.m.symbols != m.symbols
                or sent.m.endpoints != m.endpoints or subject(b, n, sent.m, roles=("call",)) != name
                or edge.m.symbols != (m.symbols[0], dest.symbols[0])
                or b.binding(edge.m, m.handle) != m.binding or b.binding(edge.m, dest.handle) != dest.binding):
            continue
        hits = [clause(b, n, u, f"Cell::new borrows {name} immutably.",
                       f"Immutable borrow of {name} for Cell::new.") for u in (t, sent, edge)]
        if all(hits):
            yield hits


def receipts(b, c, owner, args):
    i = c.result
    l = b.events[i]["place"]["local"]
    fn = owner+"::new"
    for t in b.lines[c.site["line"]]:
        m = t.m
        if m.role != "arrow" or m.endpoints[0] is not None or m.symbols[0] != c.target() or not m.endpoints[1]:
            continue
        key = b.binding(m, m.endpoints[1])
        h = initializer(b, i, key)
        if (not h or h[:4] != c.written[:4] or not h[2] == h[3] == key.line == m.line
                or column(b, l, m, 1) != key.name or m.symbols[1].partition("@")[0] != key.name):
            continue
        u = only(v for v in b.lines[m.line] if v.m.handle == m.endpoints[1] and v.m.role == "dot")
        if (not u or not dot(b, i, u.m) or not anchored(b, u.m) or u.m.binding != key
                or u.m.symbols != (m.symbols[1], "")):
            continue
        edge = clause(b, i, t, f"{key.name} receives the value returned by {fn}.",
                      f"{key.name} gets {fn}’s result.")
        hold = clause(b, i, u, f"{key.name} now owns a {owner}.", f"{key.name} owns a {owner}.")
        if edge and hold:
            if not args:
                yield [edge, hold]
            elif refs := only(lending(b, args[0], u.m)):
                yield [edge, hold, *refs]


def qualified_constructors(b):
    for i in b.kind["CallResult"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        data = resolved(b, i)
        if not data:
            continue
        c, owner, args = data
        if args and any(b.rows[j]["rule"] or b.reasons[j] for j in args[1:]):
            continue
        hits = only(receipts(b, *data))
        if hits:
            b.record([i, *args[1:]], hits, "qualified constructor and its supplied argument", via=args[:1])
