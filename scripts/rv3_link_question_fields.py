"""A named ? supplies a Copy field of a tuple.

Follow the normal edge from the Continue payload through the private
result slot and the exact tuple operand. An enclosing block can put
the receipt on a later row. Its last expression must be this question.
"""
from rv3_arguments import sole
from rv3_contact import lane
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored
from rv3_link_question_parameters import words
from rv3_link_question_statements import converted
from rv3_link_success import forward
from rv3_link_try import alternatives, operator
from rv3_members import position
from rv3_observe import LEND, READS, only
from rv3_paths import check_path
from rv3_receipts import binding_end
from rv3_transfers import tuple_fields, using


def copied(b, k):
    """A named parameter, its four ordered clauses and a private copy."""
    if b.body != b.owner or b.raw["kind"] != "Fn" or not (data := operator(b, k)):
        return
    c, arg, i = data
    n = using(b, i)
    if n is None:
        return
    a, z = c.site["span"]
    p = b.events[n]["place"]
    l = p["local"]
    v = b.v[l]
    start = only(q for q in b.kind["Parameter"] if b.events[q]["place"] == p)
    if (not v["arg"] or b.defs[l] or v["ref"] or not v["copy_type"]
            or start is None or not b.reaches(start, n) or b.source(n) != b.root(l)
            or not all(b.events[q]["type"] == v["ty"] for q in (n, i, arg))
            or b.site(n)["span"] != [a, z-1] or b.d.source[z-1:z] != b"?"
            or b.site(n)["lowering"] or b.site(i) != b.site(n) or b.site(arg) != c.site
            or not path_to(b, i, arg) or not (arms := alternatives(b, c))):
        return
    yes, no, test = arms
    step = forward(b, c, yes)
    fail = converted(b, c, yes, no)
    if not step or not fail:
        return
    r, w = step
    slot = b.events[w]
    x = slot["place"]["local"]
    var = b.v[x]
    out = [yes[1], yes[0], r, w]
    if (not b.scratch(x) or only(b.defs[x]) != w or not var["copy_type"] or var["ref"]
            or var["needs_drop"] or slot["unsize_slice"] or slot["successor"]
            or b.site(w)["lowering"] or b.events[r]["fields"]
            or not all(b.site(j) == b.site(w) and b.events[j]["type"] == var["ty"] for j in out)):
        return
    via = [start, n, i, arg, k, *test, *out[:2], *fail]
    refs = only(words(b, c, i, n, yes, no, test, out, fail, via))
    if refs:
        return r, w, refs, via


def field(b, w):
    p = b.events[w]["place"]
    v = b.v[p["local"]]
    j = sole(b, w, READS | LEND)
    if j is None:
        return
    e = b.events[j]
    if (e["k"] != "Move" or not e["move_out"] or not e["copy_type"] or e["place"] != p
            or e["fields"] or e["type"] != v["ty"] or e["op"] != "Aggregate"
            or b.definition(j) != w or not b.reaches(w, j) or not path_to(b, w, j)):
        return
    a = only(b.peers(e["at"], "Assignment"))
    span = member(b, a, j) if a is not None else None
    src = v["source"]
    if (not span or b.site(a) != b.site(j) or src["macros"] or src["lowering"]
            or not src["span"] == src["callsite"] == list(span)):
        return
    d = b.events[a]
    dest = d["place"]["local"]
    shape = d["aggregate"]
    pair = tuple_fields(d["type"])
    pos = e["ordinal"]
    if (shape["kind"] != "tuple" or shape["arity"] != 2 or not pair or pair[pos] != e["type"]
            or not b.root(dest) or only(b.defs[dest]) != a or d["fields"]
            or not b.v[dest]["user"] or b.v[dest]["ty"] != d["type"]):
        return
    site = b.site(w)
    x, y = site["span"]
    h = b.d.hir
    init = only(z for z in h["initializer"] if z[4] == b.owner and list(z[:2]) == b.site(a)["span"])
    if (not init or init[3] != init[9] or not init[0] < span[0] <= x < y <= span[1] < init[1]
            or not only(z for z in h["question"] if z[4] == b.owner and init[0] < z[0] < z[1] < init[1])):
        return
    if (x, y) != span:
        block = only(z for z in h["block"] if z[:2] == span)
        if (not block or not span[0] < x < y < span[1] or block[3] != init[3]
                or not only(z for z in h["tail"] if z == (x, y, site["line"], site["line"]))):
            return
    return j, a, init


def receipts(b, w, j, a, init):
    l = b.events[a]["place"]["local"]
    pos = b.events[j]["ordinal"]
    here, end = b.site(w)["line"], init[9]
    cue = "When ? succeeds, "
    goal = f"{b.root(l)}.{pos}"
    give = (f"this provides the success value from ? for {goal}.", f"the success value from ? supplies {goal}.")
    got = (f"{goal} receives the success value from ?.", f"store the success value from ? in {goal}.")
    state = (f"{goal} now holds a copy.", f"{goal} gets a copy.")

    def marks(first):
        for t in b.participants[l]:
            m = t.m
            key = m.binding
            if (not key or m.role != "dot" or m.line != m.end or m.line != first
                    or m.endpoints != (m.handle, None) or not lane(b, a, m) or not anchored(b, m)
                    or m.column != goal or position(b, a, [(a, pos)], m) != goal
                    or not only(x for x in b.d.hir["definition"] if x[4] == b.owner
                                and x[:2] == init[10:12] and x[-1] == key.name)
                    or b.d.by_definition.get((b.body, key.start, key.stop)) != key
                    or m.symbols[1] or m.symbols[0].split(".")[-1] != str(pos)
                    or b.d.decls.get(key) != init[6:10] or (key.start, key.stop) != init[10:12]
                    or binding_end(b, a, key) != end or not all(check_path(b, n, m, cue) for n in (w, j, a))):
                continue
            yield t

    def match(t, clauses):
        width = len(clauses)
        if all(seq == [(head, pair[s]) for head, pair in clauses] for s, seq in enumerate(t.words)):
            return t.target, [0, width], [0, width]

    upper = (got[0], "S" + got[1][1:])
    if here == end:
        if init[8] == end:
            clauses = [(cue, got), ("", state), ("", ("T" + give[0][1:], "T" + give[1][1:]))]
        else:
            clauses = [("", upper), ("", state), (cue, give)]
        for t in marks(end):
            if hit := match(t, clauses):
                yield [hit]
    elif init[8] <= here < end:
        for t in marks(here):
            supply = match(t, [(cue, give)])
            for u in marks(end):
                saved = match(u, [("", state), ("", upper)])
                if supply and saved and t.m.handle == u.m.handle and t.m.binding == u.m.binding:
                    yield [supply, saved]


def proofs(b):
    for k in b.kind["CallResult"]:
        if b.blocks[b.events[k]["at"][0]].get("lang") != "TryBranch" or not (step := copied(b, k)):
            continue
        r, w, refs, via = step
        result = field(b, w)
        if result and (hits := only(receipts(b, w, *result))):
            j, a, init = result
            yield [r, w, j], refs + hits, via + [a], init[9]


def question_fields(b):
    for ids, refs, via, end in proofs(b):
        if not any(b.rows[i]["rule"] or b.reasons[i] for i in ids):
            b.record(ids, refs, "success copy delivered to this tuple field", via=via,
                     rows={end: "binding at the end of this initializer"})
