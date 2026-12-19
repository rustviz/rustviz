"""Two occurrences of the same result in a pair.

A handle can cover both calls. Distinguish them by the HIR argument
and member, the actual operand of that slot, and a complete pair of
ordinal return arrows or separately attached pattern receipts.
"""
from rv3_arguments import sole
from rv3_borrows import issue_store
from rv3_calls import call, logo
from rv3_contact import access_name, column, on_site, resolved_use
from rv3_lending import receiver_chain
from rv3_link_nested import ordinary
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_observe import READS, only, quote
from rv3_receipts import inputs
from rv3_transfers import using


def receivers(b, c, arg):
    for i in b.kind["Borrow"]:
        e = b.events[i]
        l = e["place"]["local"]
        if e["kind"] != "Shared" or b.site(i)["span"] != arg:
            continue
        path = e["place"]["projection"]
        if path:
            field = only(h for h in b.d.hir["field"] if h[4] == b.owner and list(h[:2]) == arg)
            if not field or path != [dict(field=field[-1])] or not resolved_use(b, l, list(field[6:8]), True):
                continue
        elif not resolved_use(b, l, arg, True):
            continue
        j = issue_store(b, i)
        chain = receiver_chain(b, i, j) if j is not None else None
        if not chain or chain[:2] != (c, 1) or len(chain[3]) != 1:
            continue
        d = b.events[chain[3][0]]
        if d["callee"] != "std::ops::Deref::deref" or b.site(chain[3][0])["span"] != c.site["span"]:
            continue
        for t in b.participants[l]:
            m = t.m
            src = access_name(b, i, m)
            if (not src or not dot(b, i, m) or m.lane or m.column != src or not anchored(b, m)
                    or m.symbols[0].partition("@")[0] != src or tuple(arg) not in b.d.tokens[m.handle]
                    or not on_site(b, c.result, m)):
                continue
            hit = t.match(quote(f"as_ptr borrows {src} immutably."),
                          quote(f"Immutable borrow of {src} for as_ptr."))
            if hit and hit[1][0] == hit[2][0] == 0 and not any(seq[0][0] for seq in t.words):
                yield chain[2], hit


def producer(b, i, pos, n, pointer):
    e = b.events[n]
    l = e["place"]["local"]
    j = b.definition(n)
    if (j is None or b.events[j]["k"] != "CallResult" or e["k"] != "Move" or not e["move_out"]
            or not b.scratch(l) or e["place"]["projection"] or e["fields"] or e["ordinal"] != pos
            or e["type"] != ("*const u8" if pointer else "std::string::String")
            or e["copy_type"] != pointer or b.v[l]["copy_type"] != pointer or b.v[l]["ty"] != e["type"]
            or e["repr"]["glue"] == pointer or b.events[j]["repr"] != e["repr"]
            or e["type"] != b.events[j]["type"] or b.site(i) != b.site(n) or sole(b, j, READS) != n
            or member(b, i, n) != tuple(b.site(j)["span"]) or b.v[l]["source"]["span"] != b.site(j)["span"]
            or not path_to(b, j, n)):
        return
    c = call(b, j)
    if not ordinary(b, c) or c.result != j or c.written[-2] != 1 or not c.argument(0):
        return
    arg = list(c.argument(0)[:2])
    if arg != c.block["arguments"][0]["span"] or c.site["lowering"]:
        return
    if pointer:
        if (c.block["callee"] != "core::str::<impl str>::as_ptr" or c.target() != "as_ptr"
                or c.written[-1] != "method" or set(c.args) != {1}):
            return
        r = only(receivers(b, c, arg))
        if r:
            return c, r[0], [r[1]]
    elif (c.block["callee"] == "std::convert::From::from" and c.target() == "String::from"
          and c.written[-1] == "call" and not c.args and b.d.source[arg[0]:arg[1]].startswith(b'"')):
        return c, [], []


def returned(b, i, c, pos):
    span = tuple(b.site(i)["span"])
    if (b.raw["kind"] != "Fn" or b.body != b.owner or not b.v[0]["copy_type"]
            or not only(h for h in b.d.hir["tail"] if h[:2] == span and h[2] == h[3])
            or not only(h for h in b.d.hir["body"] if h[4] == b.owner and h[0] < span[0] < span[1] < h[1])):
        return
    glyphs = [t.m for t in b.lines[c.written[8]] if logo(c, t.m) and not t.m.lane and t.m.end == t.m.line
              and t.m.symbols == ("as_ptr", "caller") and t.m.endpoints == (None, None)
              and t.m.words == ["as_ptr", "as_ptr"]]
    if len(glyphs) != 2 or glyphs[0].handle != glyphs[1].handle:
        return
    goal = ("first", "second")[pos] + " field of the return value"
    words = [f"The result of as_ptr goes into the {goal}.", f"The {goal} gets as_ptr’s result."]
    for t in b.lines[c.written[8]]:
        m = t.m
        if (m.role != "arrow" or m.words != words or m.endpoints != (None, None)
                or m.symbols != ("as_ptr", "caller") or m.end != m.line or m.lane
                or not on_site(b, i, m) or not on_site(b, c.result, m)):
            continue
        hit = t.match(*map(quote, words))
        if hit:
            yield hit


def binding(b, i, c, pos, pointer, reads):
    n = reads[pos]
    e = b.events[n]
    proj = dict(field=pos) if pointer else dict(constant_index=dict(offset=pos, min_length=2, from_end=False))
    a = only(b.peers(e["at"], "Assignment"))
    if (a is None or using(b, a) != n or e["place"]["projection"] != [proj]
            or e["fields"] != ([str(pos)] if pointer else []) or e["copy_type"] != pointer
            or e["k"] != ("Copy" if pointer else "Move") or bool(e["move_out"]) == pointer
            or e["ordinal"] != 0 or e["type"] != b.events[c.result]["type"] or b.site(n) != b.site(a)
            or b.site(a)["macros"] or not path_to(b, i, n)
            or not b._reaches(i, n, sibling=lambda k: k in reads[:pos])):
        return
    w = b.events[a]
    l = w["place"]["local"]
    v = b.v[l]
    span = tuple(b.site(a)["span"])
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == tuple(b.site(i)["span"]))
    if (not init or not v.get("pattern") or list(init[10:12]) != v["pattern"]["span"]
            or not v["user"] or v["copy_type"] != pointer or v["ty"] != w["type"] or e["type"] != w["type"]
            or w["place"]["projection"] or only(b.defs[l]) != a or v["source"] != b.site(a)):
        return
    defs = sorted(h for h in b.d.hir["definition"] if h[4] == b.owner and init[10] < h[0] < h[1] < init[11])
    if len(defs) != 2 or defs[pos][:2] != span or not init[11] < init[0]:
        return
    x, y = (b"(", b")") if pointer else (b"[", b"]")
    raw = b.d.source[init[10]:init[11]]
    if b"".join(raw.split()) != x + b",".join(d[-1].encode() for d in defs) + y:
        return
    for t in b.participants[l]:
        m = t.m
        name = column(b, l, m)
        if (not name or name != defs[pos][-1] or name != m.column or m.lane or not dot(b, a, m)
                or not on_site(b, i, m) or not on_site(b, c.result, m) or not anchored(b, m)
                or m.symbols[0].partition("@")[0] != name or (m.binding.start, m.binding.stop) != span
                or b.d.decls.get(m.binding) != init[6:10]):
            continue
        fn = c.target()
        glyph = only(u for u in b.lines[m.line] if logo(c, u.m) and u.m.endpoints == (None, m.handle)
                     and u.m.symbols == (fn, m.symbols[0]) and not u.m.lane and u.m.end == m.line
                     and u.m.words == [fn, fn] and b.binding(u.m, m.handle) == m.binding)
        if not glyph:
            continue
        state = 'holds a raw pointer' if pointer else 'owns a String'
        left = [f"{name} now {state}.", f"{name} receives the result of {fn}."]
        right = [f"{name} {state}.", f"Store the result of {fn} in {name}."]
        if not pointer:
            item = f"Move from element {pos} of a temporary array."
            left.append(item)
            right.append(item)
        left.extend([f"This prepares the result of {fn} in a temporary.", f"The assignment to {name} uses that value."])
        right.append(f"The result of {fn} prepared in a temporary for {name}.")
        if m.words == [" ".join(left), " ".join(right)]:
            hit = t.match(list(map(quote, left)), list(map(quote, right)))
            if hit:
                yield a, hit


def paired_results(b):
    for i in b.kind["Assignment"]:
        e = b.events[i]
        pointer = e["type"] == "(*const u8, *const u8)"
        l = e["place"]["local"]
        if (not pointer and e["type"] != "[std::string::String; 2]" or e["op"] != "Aggregate"
                or e["aggregate"] != dict(kind="tuple" if pointer else "array", arity=2, constants=[])
                or e["place"]["projection"] or e["fields"] or b.v[l]["ty"] != e["type"]
                or e["successor"] or b.v[l]["copy_type"] != pointer
                or only(b.defs[l]) != i or b.site(i)["lowering"] or b.site(i)["macros"]
                or (l == 0 and not pointer) or (l != 0 and not b.scratch(l))):
            continue
        span = b.site(i)["span"]
        if any(owner == b.owner and leg[0] <= span[0] < span[1] <= leg[1] for (owner, _), leg in b.d.legs.items()):
            continue
        ops = inputs(b, i)
        if not ops or set(ops) != {0, 1}:
            continue
        pair = [producer(b, i, p, ops[p], pointer) for p in range(2)]
        if not all(pair) or not path_to(b, pair[0][0].result, pair[1][0].result):
            continue
        if pair[0][0].written[1] >= pair[1][0].written[0]:
            continue
        reads = [k for k in b.users[l] if b.events[k]["k"] in READS]
        if l and (len(reads) != 2 or not path_to(b, *reads) or b.v[l]["source"]["span"] != span):
            continue
        claim = [i]
        via, hits = [], []
        for p, (c, seq, src) in enumerate(pair):
            claim.extend([c.result, ops[p]])
            via.extend(seq)
            hits.extend(src)
            if not l:
                hit = only(returned(b, i, c, p))
                if not hit:
                    break
            else:
                target = only(binding(b, i, c, p, pointer, reads))
                if not target:
                    break
                a, hit = target
                claim.append(a)
                # The pointer receipt names the result and the store.
                # It does not explicitly name the intermediate copy.
                (via if pointer else claim).append(reads[p])
            hits.append(hit)
        else:
            if len({h[0] for h in hits}) != len(hits):
                continue
            ids = [k for k in claim if not b.rows[k]["rule"] and not b.reasons[k]]
            if ids:
                b.record(ids, hits, "pair of results matched by member and destination",
                         via=[*claim, *via], unbound="arrow")
