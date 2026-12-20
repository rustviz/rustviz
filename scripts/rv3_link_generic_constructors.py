"""A zero-argument constructor whose written path includes a type argument.

For these standard library calls the arrow uses the short associated
function name. Verify the instantiated result and explicit type argument
as well as the resolved callee, the return edge and the exact receiver.
"""
from rv3_calls import call
from rv3_contact import column, on_site
from rv3_link_nested import ordinary
from rv3_link_prepared_refs import anchored, initializer
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import check_path, outcomes


def constructor(b, n):
    e = b.events[n]
    info = {
        "std::vec::Vec::<T>::new": ("std::vec::Vec", "new", "owns", True),
        "std::mem::MaybeUninit::<T>::uninit": ("std::mem::MaybeUninit", "uninit", "holds", False),
    }.get(e["callee"])
    if (not info or e["arity"] or e["unit"] or e["auto_ref"] or e["unsize_slice"] or e["fields"]
            or e["place"]["projection"] or e["ignored_let"] or b.site(n)["lowering"]):
        return
    path, method, verb, drop = info
    owner = path.split("::")[-1]
    l = e["place"]["local"]
    v = b.v[l]
    ty = e["type"]
    if (not b.root(l) or v["guard_ref"] or v["ref"] or v["copy_type"] or v["needs_drop"] != drop
            or e["repr"]["glue"] != drop or v["ty"] != ty or only(b.defs[l]) != n
            or not ty.startswith(path+"<") or not ty.endswith(">")):
        return
    inner = ty[len(path)+1:-1]
    # String may be written with its standard prelude spelling.
    arg = "String" if inner == "std::string::String" else inner
    c = call(b, n)
    if (not ordinary(b, c) or c.result != n or c.written[-2:] != (0, "call") or c.block.get("method")
            or c.args or c.function != method or not arg.isidentifier()
            or c.target() != f"{owner}::<{arg}>::{method}"
            or not c.written[0] <= c.written[6] < c.written[7] < c.written[1]
            or c.written[2:4] != c.written[8:10] or c.written[2] != c.site["line"]
            or any(x[4:6] == c.written[4:6] for x in b.d.hir["argument"])
            or only(j for j in b.kind["CallResult"] if b.site(j)["span"] == c.site["span"]) != n):
        return
    bb = c.block
    to = e["successor"]
    if (not bb["real"] or bb["cleanup"] or not bb["checked"] or bb["targets"] != bb["checked_targets"]
            or to[1] or not b.blocks[to[0]]["real"] or b.pred.get(tuple(to)) != {tuple(bb["end"])}
            or only(x for x in bb["targets"] if not b.blocks[x[0]]["cleanup"]) != to
            or outcomes(b, e["at"][0])):
        return
    return c, owner, verb


def receipt(b, n, c, owner, verb):
    l = b.events[n]["place"]["local"]
    fn = owner + "::" + c.function
    for t in b.lines[c.site["line"]]:
        m = t.m
        if (m.role != "arrow" or m.lane or m.line != m.end or m.endpoints[0] is not None
                or m.symbols[0] != fn or not m.endpoints[1] or not on_site(b, n, m)
                or not check_path(b, n, m, "")):
            continue
        key = b.binding(m, m.endpoints[1])
        h = initializer(b, n, key)
        if (not h or c.written[:4] != h[:4] or not h[2] == h[3] == key.line == m.line
                or column(b, l, m, 1) != key.name or m.symbols[1].partition("@")[0] != key.name):
            continue
        dest = only(u for u in b.lines[m.line] if u.m.role == "dot" and u.m.handle == m.endpoints[1])
        if (not dest or dest.m.lane or not dot(b, n, dest.m) or dest.m.binding != key
                or dest.m.symbols != (m.symbols[1], "") or not anchored(b, dest.m)
                or not check_path(b, n, dest.m, "")):
            continue
        context = lambda mark, words, pos, size: len(words) == size == 1 and not words[pos][0]
        arrow = t.match(quote(f"{key.name} receives the value returned by {fn}."),
                        quote(f"{key.name} gets {fn}’s result."), context=context)
        value = dest.match(quote(f"{key.name} now {verb} a {owner}."),
                           quote(f"{key.name} {verb} a {owner}."), context=context)
        if arrow and value:
            yield [arrow, value]


def generic_constructors(b):
    for n in b.kind["CallResult"]:
        if b.rows[n]["rule"] or b.reasons[n]:
            continue
        site = constructor(b, n)
        if site and (hits := only(receipt(b, n, *site))):
            b.record([n], hits, "receive the result of a constructor with an explicit type argument")
