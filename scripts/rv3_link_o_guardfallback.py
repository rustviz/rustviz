"""Two distinct failure edges into the same wildcard match arm.

A function taking shared references returns a reference to an Option.
A lender may be released either on None or after a failed test of the
Some payload. The two clauses on that lender's dot need separate slots.
"""
from rv3_borrows import edge_matches, erased, issued, issue_store
from rv3_calls import call
from rv3_contact import resolved_use
from rv3_end_origins import switch
from rv3_inventory import loc
from rv3_link_address import address_chain, formal
from rv3_link_branch_ends import decision, names
from rv3_link_call_ends import continuous
from rv3_link_guards import origin as guard_view
from rv3_link_issuance import reference
from rv3_link_o_alternatives import explicit
from rv3_link_o_guardvalues import scrutinee
from rv3_link_o_testends import denotation
from rv3_link_o_testlanes import comparison
from rv3_link_possible import origin
from rv3_observe import only
from rv3_paths import outcomes
from rv3_transfers import payload


def checked(b, k):
    bb = b.blocks[k]
    return bb["real"] and bb["checked"] and not bb["cleanup"] and not bb.get("invalid")


def alternatives(b, k, variant):
    """Both edges of the very same test with the actual operand."""
    bb = b.blocks[k]
    if (not checked(b, k) or not bb.get("switch") or len(bb["targets"]) != 2
            or bb["targets"] != bb["checked_targets"] or len(bb["switch"]) != 1):
        return
    answers = {}
    steps = None
    for dest, offset in bb["targets"]:
        if offset or not checked(b, dest) or not (proof := decision(b, k, dest)):
            return
        case, via = proof
        if (steps and via != steps or case[0] != ("variant" if variant else "bool")
                or case[1] in answers):
            return
        steps = via
        answers[case[1]] = case
    yes, no = ("Some", "None") if variant else (True, False)
    if (set(answers) != {yes, no}
            or bb["switch"] != [["1", answers[yes][3]]] and variant
            or bb["switch"] != [["0", answers[no][3]]] and not variant
            or bb["otherwise"] != answers[no if variant else yes][3]):
        return
    read, definition = (b.events[j] for j in steps)
    if (read["k"] != "Move" or not read["move_out"] or read["place"] != definition["place"]
            or read["type"] != ("isize" if variant else "bool") or definition["k"] != "Assignment"
            or definition["successor"] is not None or definition["at"] != [k, bb["end"][1] - 1]
            or any(b.site(j)["macros"] or b.site(j)["lowering"] or b.site(j)["span"] != b.site(j)["callsite"]
                   for j in steps)):
        return
    if variant and [(v["index"], v["name"], v["tag"], v["arity"]) for v in definition["variants"]] != [
            (0, "None", "0", 0), (1, "Some", "1", 1)]:
        return
    return answers[yes], answers[no], steps


def arms(b, g):
    if g[6] or g[2] != g[3] or g[4] != b.owner:
        return
    lane = str(g[5]) + "."
    a, z = (b.d.legs.get((b.owner, lane + side)) for side in ("0", "1"))
    if (not a or not z or a[4:8] != z[4:8] or a[4:8] not in b.d.hir["match"]
            or g[7:11] != a[8:12] or not a[9] < g[0] < g[1] < a[0] < a[1] < z[8]
            or b.d.source[z[8]:z[9]] != b"_" or (b.owner, lane + "2") in b.d.legs
            or len([h for h in b.d.hir["leg"] if h[4:6] == g[4:6]]) != 2):
        return
    for pos, leg in enumerate((a, z)):
        if (leg[-1] != "match" or leg[:4] not in b.d.hir["arm"] or not only(
                h for h in b.d.hir["leg"] if h[4:7] == (*g[4:6], pos) and h[:4] + h[7:] == leg)):
            return
    return a, z


def length_test(b, g, k):
    """The guard compares a written length call with its usize literal."""
    split = alternatives(b, k, False)
    if not split:
        return
    yes, no, (read, w) = split
    e = b.events[w]
    if (e["op"] != "Operator" or tuple(b.site(read)["span"]) != g[:2] or b.site(read) != b.site(w)
            or not (via := comparison(b, read, w))):
        return
    result, arg = via
    op = only(v for v in b.d.hir["operation"] if v[4] == b.owner and v[:4] == g[:4] and v[-1] == "binary")
    m = b.events[arg]
    if (not op or op[6] != g[0] or op[11] != g[1] or e.get("usize") is None
            or b.d.source[op[10]:op[11]].decode() != str(e["usize"]) or m["k"] != "Move"
            or m["type"] != "usize" or not m["move_out"] or b.definition(arg) != result):
        return
    c = call(b, result)
    name = c.target()
    if (not checked(b, c.block["end"][0]) or c.block["targets"] != c.block["checked_targets"]
            or c.block.get("callee") != "std::string::String::len" or name != "len"
            or c.written[-2:] != (1, "method") or set(c.args) != {1}
            or b.events[result]["successor"] != [k, 0] or b.pred.get((k, 0)) != {tuple(c.block["end"])}):
        return
    move = c.args[1]
    u = b.events[move]
    a = b.definition(move)
    j = issued(b, a) if a is not None else None
    h = c.argument(0)
    if (not h or j is None or reference(b, j) != a or b.events[j]["kind"] != "Shared"
            or not b.events[a]["auto_ref"] or b.site(j) != c.block["arguments"][0]
            or list(h[:2]) != b.site(j)["span"] or u["k"] != "Move" or not u["copy_type"] or not u["move_out"]
            or u["place"] != b.events[j]["store"] or u["type"] != b.events[a]["type"]
            or erased(u["type"]) != "&std::string::String"):
        return
    return yes, no, b.source(w), [read, w, arg, result, move, a, j]


def binding(b, g, choice, steps, take, use):
    """Separate s, its guard view and the reborrow for s.len()."""
    v = only(v for v in b.kind["GuardView"] if g[7] <= b.site(v)["span"][0] < b.site(v)["span"][1] <= g[8])
    guard = guard_view(b, v) if v is not None else None
    if not guard or guard[2:] != (g, "", "", "Some", steps):
        return
    j, a = guard[:2]
    q, u = b.events[j], b.events[use]
    slot = q["place"]["local"]
    label = b.root(slot)
    st = b.events[take]
    w = issue_store(b, take)
    part = payload(b, take)
    if (not label or w is None or issued(b, w) != take or st["kind"] != "Shared" or st["store"] != q["place"]
            or st["fields"] != ["0"] or not part or part[0] != choice or part[1] != 1 or part[3:] != (0, [])
            or b.v[slot]["ty"] != "&std::string::String" or b.v[q["store"]["local"]]["ty"] != "&&std::string::String"
            or b.events[a]["auto_ref"] or b.events[w]["auto_ref"] or only(b.defs[slot]) != w
            or b.site(take) != b.site(j) or b.site(v) != b.site(j) or b.source(j) != label
            or b.d.source[g[7]:g[8]].decode() != "Some(" + label + ")"
            or not only(h for h in b.d.hir["binding"] if h[:2] == tuple(b.site(j)["span"])
                        and h[4:] == (label, "ref"))
            or u["place"] != dict(q["store"], projection=["deref", "deref"])
            or not b.reaches(w, j) or not b.reaches(a, use) or not resolved_use(b, slot, b.site(use)["span"], True)):
        return
    return [take, w, j, a, v]


def fallback(b, n, second, c, test, g):
    yes, no, stages = test
    k = yes[2]
    read, disc = stages
    value = b.events[c.result]
    d = b.events[disc]
    if (no[3] != b.events[n]["successor"][0] or outcomes(b, k)
            or d["input"] != dict(value["place"], projection=["deref"])
            or b.site(disc) != c.site or not b.reaches(c.result, disc)
            or value["successor"] != [k, 0] or b.pred.get((k, 0)) != {tuple(value["at"])}
            or not (legs := arms(b, g))):
        return
    arm, other = legs
    entry = b.blocks[yes[3]]
    body = only(entry["targets"])
    if (b.site(read)["span"] != [arm[4], c.site["span"][1]] or not body or body[1]
            or entry["end"] != [yes[3], 0] or entry["checked_targets"] != [body, [no[3], 0]]
            or b.pred.get((yes[3], 0)) != {tuple(b.events[n]["at"])} or b.pred.get(tuple(body)) != {(yes[3], 0)}
            or b.sites[loc(entry["end"])]["span"] != list(g[7:9])
            or b.sites[loc((no[3], 0))]["span"] != list(other[:2])):
        return
    e = b.events[second]
    guard = length_test(b, g, e["at"][0])
    if not guard:
        return
    passed, failed, text, via = guard
    neg = b.blocks[failed[3]]
    if (e["successor"] != [failed[3], 0] or neg["targets"] != [[no[3], 0]]
            or neg["checked_targets"] != neg["targets"] * 2
            or b.pred.get((no[3], 0)) != {tuple(b.events[n]["at"]), tuple(neg["end"])}
            or b.pred.get((failed[3], 0)) != {tuple(e["at"])}
            or b.sites[loc(neg["end"])]["span"] != list(g[7:9])
            or outcomes(b, body[0]) != [yes] or outcomes(b, failed[2]) != [yes]
            or outcomes(b, failed[3]) != [yes, failed] or outcomes(b, passed[3]) != [yes, passed]
            or b.events[via[3]]["at"][0] != body[0]):
        return
    part = dict(d["input"], projection=["deref", {"downcast": 1}, {"field": 0}])
    take = only(j for j in b.kind["Borrow"] if b.events[j]["place"] == part and b.events[j]["at"][0] == body[0])
    if (take is None or scrutinee(b, take, arm) != c.result
            or not (extra := binding(b, g, yes, stages, take, via[-1]))):
        return
    return text, [*stages, *extra, *via]


def witness(b, i, n, second, test, g):
    if (not (chain := address_chain(b, i)) or not (src := origin(b, i, n))
            or not continuous(b, i, n) or not continuous(b, i, second)
            or any("" not in names(b, i, j) for j in (n, second))):
        return
    c, slot, path = chain
    val = b.events[c.result]
    h = c.argument(slot - 1)
    if (not h or list(h[:2]) != b.site(i)["span"] or b.site(i) != c.block["arguments"][slot - 1]
            or not formal(b, c, slot) or set(c.args) != {1, 2} or c.written[-2:] != (2, "call")
            or not checked(b, val["at"][0]) or c.block["targets"] != c.block["checked_targets"]
            or c.block.get("call_source") != "Normal" or val["arity"] != 2 or val["callable"]
            or not b.events[src[1]]["auto_ref"] or b.events[path[-1]]["type"] != b.events[path[-2]]["type"]
            or erased(val["type"]) != "&std::option::Option<std::string::String>"
            or b.v[b.events[i]["store"]["local"]]["ty"] != erased(val["type"])
            or not (landing := fallback(b, n, second, c, test, g))):
        return
    text, via = landing
    key = b.events[i]["place"]["local"]
    for t in b.participants[key]:
        m = t.m
        if (m.role != "dot" or not m.hit or m.endpoints != (m.handle, None) or m.line != g[2] or m.end != m.line
                or m.lane != str(g[5]) + ".1" or b.d.stroke_lanes.get(m.id) != m.lane or not b.d.on_branch(m)
                or not (label := denotation(b, i, m)) or not explicit(b, i, m)
                or b.d.chosen.get(m.handle) != m.binding or (m.binding.start, m.binding.stop) not in b.d.tokens[m.handle]):
            continue
        heads = ("When Rust matches None, ", "When matching Some and (" + text + ") is false, ")
        stem = "the immutable borrow of " + label + " ends"
        if t.words == [[(head, stem + tail) for head in heads] for tail in (" here.", ".")]:
            yield t.target, [*path, c.result, *via]


def run(b):
    if not b.d.hir["guard"]:
        return
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if (b.rows[n]["rule"] or b.reasons[n] or e["loan"] is None or not switch(b, n)
                or e["successor"][1] or e["place"]["projection"] or not b.root(e["place"]["local"])
                or not (test := alternatives(b, e["at"][0], True)) or test[1][3] != e["successor"][0]):
            continue
        i = only(j for j in b.kind["Borrow"] if edge_matches(b, j, n))
        if i is None:
            continue
        for second in b.kind["LoanEnd"]:
            if (n == second or b.rows[second]["rule"] or b.reasons[second] or not edge_matches(b, i, second)
                    or not switch(b, second)):
                continue
            g = only(h for h in b.d.hir["guard"] if h[4] == b.owner and h[:2] == tuple(b.site(second)["span"]))
            if g and (result := only(witness(b, i, n, second, test, g))):
                target, via = result
                for pos, (idx, other) in enumerate(((n, second), (second, n))):
                    b.record([idx], [(target, [pos, 1], [pos, 1])],
                             "loan ends on None before the guard" if not pos else "loan ends on Some and a failed guard",
                             via=[*via, other])
                break
