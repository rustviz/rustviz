"""The scrutinee glyph names the comparisons that reborrow its result.

Resolve the comparison input through the temporary holding the &str.
For a pair of alternatives the second comparison must be reached by
the false edge of the first and both successes must go to the same arm.
"""
import re

from rv3_arguments import sole
from rv3_borrows import erased, issue_store, issued
from rv3_calls import call, logo
from rv3_contact import on_site
from rv3_link_deref import includes
from rv3_link_nested import ordinary
from rv3_link_patterns import path_to
from rv3_link_reused_fields import read
from rv3_observe import only
from rv3_paths import check_path, direct_outcome, outcomes


def receiver(b, c):
    if (not ordinary(b, c) or c.written[-2:] != (1, "method") or set(c.args) != {1}
            or not c.block.get("method") or c.target() != "as_str"
            or c.block["callee"] != "std::string::String::as_str"
            or b.d.source[slice(*c.written[6:8])] != b"as_str"):
        return
    j = c.args[1]
    i = b.definition(j)
    q = issued(b, i) if i is not None else None
    arg = c.argument(0)
    e = b.events[j]
    if (not arg or q is None or b.events[q]["kind"] != "Shared" or sole(b, i) != j
            or e["k"] != "Move" or not e["move_out"] or not e["copy_type"]
            or e["type"] != b.events[i]["type"] or erased(e["type"]) != "&std::string::String"
            or not includes(b, q, c.result) or b.site(j) != c.site
            or b.site(q) != b.site(i) or list(arg[:2]) != b.site(i)["span"]):
        return
    l = b.events[q]["place"]["local"]
    ty = b.v[l]["ty"]
    if ty not in ("std::string::String", "&std::string::String", "std::boxed::Box<std::string::String>"):
        return
    projection = [] if ty == "std::string::String" else ["deref"]
    if b.events[q]["place"]["projection"] != projection:
        return
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and h[:2] == arg[:2])
    start, stop = b.v[l]["source"]["span"]
    if (use and use[-1] == b.root(l) and start <= use[5] < use[6] == stop
            and b.d.source[start:use[5]].strip() in (b"", b"mut")
            and b.d.source[slice(*use[:2])] == b.d.source[use[5]:stop] == use[-1].encode()
            and only(h for h in b.d.hir["definition"] if h[4] == b.owner
                     and h[:2] == use[5:7] and h[-1] == use[-1])
            and only(h for h, spans in b.d.tokens.items() if {arg[:2], use[5:7]} <= spans)):
        return q, i, j


def tests(b, c, uses):
    d = b.d
    a, z = c.written[:2]
    arm = only(h for h in d.hir["leg"] if h[4] == b.owner and h[-1] == "match" and h[6] == 0
               and h[7] < a < z < h[11] and d.source[h[7]:a].strip() == b"match"
               and d.source[z:h[11]].strip() == b"{")
    if not arm:
        return
    area = arm[11:13]
    parts = sorted(r for r in d.hir["or_part"] if r[0] == b.owner and r[4:6] == area)
    if not parts:
        if len(uses) == 1 and tuple(b.site(uses[0])["span"]) == area:
            return [area]
        return
    spans = [r[8:10] for r in parts]
    if (len(uses) == len(parts) == 2 and parts[0][:2] == parts[1][:2]
            and parts[0][2:4] == (0, 2) and parts[1][2:4] == (1, 2)
            and (spans[0][0], spans[1][1]) == area and spans[0][1] < spans[1][0]
            and d.source[spans[0][1]:spans[1][0]].strip() == b"|"
            and spans == [tuple(b.site(q)["span"]) for q in uses]):
        return spans


def comparison(b, n, q):
    loan = b.events[q]
    origin = b.events[n]["place"]["local"]
    i = issue_store(b, q)
    if (i is None or issued(b, i) != q or not b.reaches(n, q)
            or loan["kind"] != "Shared" or loan["fields"]
            or loan["place"] != dict(local=origin, projection=["deref"])
            or erased(b.events[i]["type"]) != "&str"):
        return
    j = sole(b, i)
    eq = call(b, j) if j is not None else None
    if (not eq or eq.written or eq.block.get("call_source") != "MatchCmp"
            or eq.block["callee"] != "std::cmp::PartialEq::eq" or not eq.block.get("method")
            or eq.args != {1: j} or eq.site["macros"] or eq.site["lowering"]
            or eq.site["span"] != eq.site["callsite"] or not includes(b, q, eq.result)
            or not all(b.site(v) == eq.site for v in (q, i, j))):
        return
    e = b.events[j]
    result = b.events[eq.result]
    if (e["k"] != "Copy" or not e["copy_type"] or e["move_out"] or e["fields"]
            or b.definition(j) != i or e["place"] != loan["store"] or e["type"] != b.events[i]["type"]
            or result["type"] != "bool" or result["arity"] != 2 or result["place"]["projection"]):
        return
    switch = sole(b, eq.result)
    if switch is None or b.definition(switch) != eq.result:
        return
    x = b.events[switch]
    k = x["at"][0]
    u = b.blocks[k]
    yes = u.get("otherwise")
    if (x["k"] == "Move" and x["move_out"] and x["copy_type"]
            and x["op"] == "SwitchInt" and x["ordinal"] == 0 and x["type"] == "bool"
            and x["place"] == u.get("tested") == result["place"] and u["end"] == x["at"]
            and result["successor"] == [k, 0] and u.get("switch") and yes is not None
            and direct_outcome(b, k, yes) == ("bool", True, k, yes, None)):
        return i, j, eq.result, switch, yes


def glyph(b, c, steps, literals):
    n = c.result
    for t in b.target:
        m = t.m
        if (not logo(c, m) or m.symbols != ("as_str", "") or m.endpoints != (None, None)
                or not m.hit or m.lane or m.line != m.end or not on_site(b, n, m)
                or only(h for h in b.d.hir["application"] if h[4] == b.owner and h[8] == m.line
                        and h[6:8] in b.d.tokens[m.handle]) != c.written or not t.words[0]):
            continue
        head = t.words[0][0][0]
        if (head == "On this path, " or bool(head) != bool(outcomes(b, b.events[n]["at"][0]))
                or not all(check_path(b, q, m, head) for q in steps)):
            continue
        if len(literals) == 1 and not head and "\\" in literals[0]:
            hit = read(t, "", ["eq reborrows as_str’s result immutably."],
                       ["Immutable reborrow of as_str’s result for eq."])
        else:
            full = []
            brief = []
            for pos, text in enumerate(literals):
                article = "the" if head and pos == 0 else "The"
                full.append(f"{article} comparison with {text}, if reached, reborrows as_str’s result.")
                brief.append(f"{article} test against {text} reborrows as_str’s result.")
            hit = read(t, head, full, brief)
        if hit:
            yield hit


def proofs(b):
    if not any("as_str’s result" in t.m.words[1] for t in b.target if t.m.role == "fn"):
        return
    for n in b.kind["CallResult"]:
        e = b.events[n]
        p = e["place"]
        l = p["local"]
        if (e["callee"] != "std::string::String::as_str" or erased(e["type"]) != "&str"
                or p["projection"] or not b.scratch(l) or not b.v[l]["immutable_ref"]
                or b.v[l]["ty"] != "&str" or only(b.defs[l]) != n):
            continue
        c = call(b, n)
        via = receiver(b, c)
        if not via:
            continue
        uses = sorted(b.users[l], key=lambda j: b.site(j)["span"])
        if not uses or not all(b.events[q]["k"] == "Borrow" for q in uses):
            continue
        spans = tests(b, c, uses)
        if not spans or not path_to(b, n, uses[0]):
            continue
        literals = [b.d.source[a:z].decode() for a, z in spans]
        if (len(set(literals)) != len(spans)
                or not all(re.fullmatch(r'"(?:[^"\\\n]|\\.)*"', s) for s in literals)):
            continue
        matches = [comparison(b, n, q) for q in uses]
        if not all(matches):
            continue
        if len(uses) == 2:
            switch = b.events[matches[0][3]]["at"][0]
            later = b.events[uses[1]]["at"][0]
            if (matches[0][4] != matches[1][4]
                    or ("bool", False, switch, later, None) not in outcomes(b, later)):
                continue
        steps = [n] + [v for i, j, *_ in matches for v in (i, j)]
        support = [*via, *uses, *(v for _, _, z, switch, _ in matches for v in (z, switch))]
        receipt = only(glyph(b, c, steps, literals))
        if receipt:
            # The scrutinee identifies the returned reference. Only
            # a co-located test can also state the reborrow into its
            # temporary. Neither wording says that eq copies it.
            mark = b.by_target[receipt[0]].m
            ids = [n]
            for store, operand, *_ in matches:
                if len(matches) == 1 and on_site(b, store, mark):
                    ids.append(store)
                else:
                    support.append(store)
                support.append(operand)
            yield ids, [receipt], support, uses


def literal_comparisons(b):
    for ids, citations, via, _ in proofs(b):
        b.record(ids, citations, "string match compares the reborrowed call result", via=via, unbound="fn")
