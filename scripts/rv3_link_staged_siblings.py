"""A String staged in the first field before a fallible second field.

Check the exact field on success and the actual destruction of that
temporary on the other edge. No claim here for the drop, the enclosing
products, or the copy out of the question expression.
"""
from rv3_arguments import sole
from rv3_contact import lane
from rv3_link_conditional_moves import moves
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored
from rv3_link_question_fields import proofs as questions
from rv3_link_try import alternatives, operator
from rv3_link_updates import dot
from rv3_literals import location
from rv3_members import position
from rv3_observe import LEND, READS, only, quote
from rv3_paths import check_path, lowered, outcomes
from rv3_receipts import inputs
from rv3_transfers import noncopy, tuple_fields, using


def element(b, i, k):
    """One non-Copy field. A braced tuple struct has a numeric HIR slot."""
    w = b.events[i]
    ty = w["type"]
    agg = w["aggregate"]
    if (agg["arity"] != 1 or agg["constants"] or inputs(b, i) != {0: k}
            or b.site(k) != b.site(i) or w["place"]["projection"]
            or not noncopy(b.events[k]) or b.events[k]["type"] != "std::string::String"):
        return
    if agg["kind"] == "tuple" and ty == "(std::string::String,)":
        return member(b, i, k)
    if (agg["kind"] not in ("enum", "struct") or agg["destructor"] or agg["fields"] != ["0"]):
        return
    if (ty == "std::option::Option<std::string::String>"
            and (agg["kind"], agg["adt"], agg["variant"], agg["name"]) == ("enum", "Option", 1, "Some")):
        return member(b, i, k)
    if (agg["kind"] != "struct" or agg["variant"] or not agg["adt"] == ty == agg["name"]
            or b.site(i)["macros"] or b.site(i)["span"] != b.site(i)["callsite"]):
        return
    expr = only(x for x in b.d.hir["product_expr"] if x[4] == b.owner and list(x[:2]) == b.site(i)["span"])
    if expr and expr[6:] == ("struct", 1):
        u = only(x for x in b.d.hir["member_expr"] if x[4:6] == expr[4:6])
        if u and u[6] == 0 and expr[0] < u[0] < u[1] < expr[1]:
            return u[:2]


def prepared(b, a, j, i, before):
    e = b.events[j]
    p = e["place"]
    l = p["local"]
    v = b.v[l]
    w = b.events[i]
    span = member(b, a, j)
    s = v["source"]
    parts = inputs(b, i)
    if (not span or not parts or set(parts) != {0} or not b.scratch(l) or not noncopy(e)
            or p["projection"] or e["fields"] or w["place"] != p or not v["needs_drop"]
            or not v["ty"] == w["type"] == e["type"] == tuple_fields(b.events[a]["type"])[0]
            or b.site(a) != b.site(j) or sole(b, i, READS | LEND) != j
            or not b.reaches(i, before) or not b.reaches(i, j)
            or s["macros"] or not s["span"] == s["callsite"] == list(span)):
        return
    x, y = b.site(i)["span"]
    if (x, y) != span:
        if (not span[0] < x < y < span[1] or not only(h for h in b.d.hir["block"] if h[:2] == span)
                or not only(h for h in b.d.hir["tail"] if h[:2] == (x, y))):
            return
    k = parts[0]
    tok = element(b, i, k)
    start = b.definition(k)
    if (not tok or start is None or b.events[start]["k"] != "Assignment"
            or tuple(b.site(start)["span"]) != tok or sole(b, start, READS | LEND) != k
            or b.events[start]["place"] != b.events[k]["place"] or b.events[k]["fields"]
            or not b.scratch(b.events[k]["place"]["local"]) or not path_to(b, start, k)):
        return
    proof = only(moves(b, start))
    if not proof:
        return
    n, t, src, cue, loss = proof
    tails = ("This String value isn’t Copy.", f"{src} has a non-Copy type.")
    if (not cue and dot(b, k, t.m) and anchored(b, t.m) and tok in b.d.tokens[t.m.handle]
            and t.m.symbols[0].partition("@")[0] == src
            and all(seq[ix:] in ([], [("", word)]) for seq, word, ix in zip(t.words, tails, (4, 3), strict=True))
            and b.events[n]["type"] == b.events[k]["type"]):
        return [n, start, k, j], t, src, loss


def failure(b, i, j, question, test, leave):
    p = b.events[j]["place"]
    d = only(q for q in b.users[p["local"]] if b.events[q]["k"] == "DropSite" and b.events[q]["drop_live"])
    if d is None:
        return
    e = b.events[d]
    good = only(outcomes(b, b.events[j]["at"][0]))
    bad = only(outcomes(b, e["at"][0]))
    if (not good or not bad or good[:2] != ("variant", "Continue") or bad[:2] != ("variant", "Break")
            or not good[4] == bad[4] == test or good[2] != bad[2] or not lowered(b, bad, "QuestionMark")
            or not path_to(b, leave, d) or not b.reaches(i, d) or e["place"] != p
            or e["replace"] or e["absent"] or not e["tracked"] or not e["glue"]
            or e["initialized"] != [p] or e["glue_paths"] != [p]
            or not only(x for x in b.raw["runtime"] if x["at"] == e["at"] and x["place"] == p
                        and x["glue"] and not x["cleanup"] and x["guard"] is None)):
        return
    cue = "When ? takes the early exit, "
    for u in b.participants[p["local"]]:
        m = u.m
        if (not location(b, u, p["local"]) or m.endpoints != (m.handle, None)
                or m.symbols[0].partition("@")[0] != m.column or m.line != b.site(question)["line"] or not check_path(b, d, m, cue)
                or not lane(b, question, m)
                or [m.binding.start, m.binding.stop] != b.v[p["local"]]["source"]["span"]):
            continue
        hit = u.match(quote("Rust drops this temporary here."), quote("this temporary dropped."))
        if hit and all(seq[x][0] == cue and x + 1 == len(seq)
                       for seq, (x, _) in zip(u.words, hit[1:], strict=True)):
            yield d, hit

def received(b, a, i, j, src, t, question, end):
    here = b.site(question)["line"]
    path = [(a, 0), (i, 0)]
    l = b.events[a]["place"]["local"]
    key = only(k for k in b.d.by_definition.values() if k.body == b.body and k.local == l)
    if not key:
        return
    cue = "When ? succeeds, "
    for u in b.participants[l]:
        m = u.m
        goal = position(b, a, path, m)
        if (not goal or m.binding != key or m.line != here or m.end != here or m.role != "dot"
                or m.endpoints != (m.handle, None) or not lane(b, a, m) or not anchored(b, m)
                or m.symbols[0].split(".")[-1] != m.column.split(".")[-1]
                or not check_path(b, j, m, cue)):
            continue
        option = b.events[i]["aggregate"]["kind"] == "enum"
        if m.column != (key.name + ".0" if option else goal):
            continue
        offer = t.match([quote(f"Rust moves {src}."), quote(f"its value goes to {goal}.")],
                        quote(f"Move {src} for a possible assignment to {goal}."))
        if (not offer or offer[1:] != ([2, 2], [2, 1])
                or t.words[0][2][0] or t.words[1][2][0] or t.words[0][3][0] != "If the assignment completes, "):
            continue
        lead = goal[0].upper() + goal[1:] if option else goal
        text = f"{lead} receives the value moved from {src}"
        head = cue if b.site(a)["line"] == end else ""
        if here < end:
            close = only(i for i, p in b.d.physical.items() if p == end)
            if close is None:
                continue
            pairs = [("", text + f" once the let ends on L{close}.",
                      f"{lead} gets the value moved from {src} at binding (L{close}).")]
        else:
            pairs = []
            if option:
                pairs.append((head, f"{m.column} now holds an Option.", f"{m.column} holds an Option."))
                head = ""
            verb = "store" if head else "Store"
            pairs.append((head, text + ".", f"{verb} the value moved from {src} in {goal}."))
        if all(seq == [(p[0], p[s]) for p in pairs] for s, seq in enumerate(u.words, 1)):
            yield [offer, (u.target, [0, len(pairs)], [0, len(pairs)])]


def proofs(b):
    for ids, refs, via, end in questions(b):
        a = only(b.peers(b.events[ids[2]]["at"], "Assignment"))
        question = only(q for q in via if b.events[q]["k"] == "CallResult"
                        and b.blocks[b.events[q]["at"][0]].get("lang") == "TryBranch")
        leave = only(q for q in via if b.events[q]["k"] == "CallResult" and q != question)
        if a is None or question is None or leave is None:
            continue
        c, _, writer = operator(b, question)
        _, _, test = alternatives(b, c)
        j = inputs(b, a).get(0)
        if j is None or b.events[ids[2]]["ordinal"] != 1:
            continue
        i = b.definition(j)
        if i is None or not (route := prepared(b, a, j, i, using(b, writer))):
            continue
        steps, t, src, loss = route
        dropped = only(failure(b, i, j, question, test[1], leave))
        delivery = only(received(b, a, i, j, src, t, question, end))
        if (dropped and delivery and loss[1:] == ([0, 2], [0, 2])):
            yield steps, [loss, *delivery, dropped[1], *refs], [i, dropped[0], *via, *ids], end


def staged_siblings(b):
    for ids, refs, via, end in proofs(b):
        if not any(b.rows[n]["rule"] or b.reasons[n] for n in ids):
            b.record(ids, refs, "first field staged before a fallible sibling", via=via,
                     rows={end: "receipt at the end of the tuple initializer"})
