"""The Copy result of a standalone question mark on a named parameter.

A single source-level extraction can use a compiler binding and an
unnamed result slot. Require an exact whole statement with no later
use of that slot, both arms of Try::branch and the real early exit.
"""
from rv3_contact import on_site, resolved_use
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored
from rv3_link_question_statements import converted, output
from rv3_link_success import count
from rv3_link_try import OPTION, alternatives, extraction, operator, source
from rv3_link_try_inputs import exit_receipt, leaves
from rv3_link_updates import dot
from rv3_observe import only
from rv3_paths import check_path
from rv3_transfers import using


def statement(b, k):
    if b.body != b.owner or b.raw["kind"] != "Fn" or not (data := operator(b, k)):
        return
    c, arg, i = data
    n = using(b, i)
    if n is None:
        return
    a, z = c.site["span"]
    row = c.site["line"]
    site = b.site(n)
    if (not only(h for h in b.d.hir["stmt"] if h[0] == a and h[2:] == (row, row)
                 and z < h[1] and b.d.source[z:h[1]].strip() == b";")
            or b.d.source[z-1:z] != b"?" or site["span"] != [a, z-1] or site["span"] != site["callsite"]
            or site["macros"] or site["lowering"] or b.site(i) != site or b.site(arg) != c.site
            or not only(h for h in b.d.hir["question"] if h == (a, z, row, row, b.body))):
        return
    read = b.events[n]
    l = read["place"]["local"]
    v = b.v[l]
    start = only(j for j in b.kind["Parameter"] if b.events[j]["place"] == read["place"])
    if (read["k"] != "Copy" or read["move_out"] or not read["copy_type"] or read["fields"]
            or read["place"]["projection"] or not v["arg"] or not v["copy_type"] or b.defs[l]
            or v["guard_ref"] or v["ref"] or start is None or not b.reaches(start, n)
            or not b.events[arg]["copy_type"] or b.events[arg]["ordinal"] != 1
            or not all(b.events[j]["type"] == v["ty"] for j in (n, i, arg))
            or b.source(n) != b.root(l) or not resolved_use(b, l, site["span"], True)
            or not path_to(b, i, arg)):
        return
    arms = alternatives(b, c)
    if not arms:
        return
    yes, no, test = arms
    out = output(b, c, yes)
    fail = converted(b, c, yes, no)
    if not out or not fail or b.events[out[2]]["move_out"]:
        return
    r, put = out[2:]
    w = b.events[put]
    if (w["place"]["projection"] or w["fields"] or b.events[r]["fields"]
            or b.events[r]["ordinal"] or w["at"] != b.events[r]["at"]
            or not b.events[r]["copy_type"] or w["type"] != b.v[w["place"]["local"]]["ty"]
            or b.site(put)["lowering"] or b.site(put)["span"] != c.site["span"]):
        return
    return c, i, n, yes, no, test, out, fail, [start, n, i, arg, k, *test, *out[:2], *fail]


def arms_match(b, c, n, test, cue, edge):
    depth = count(b, n, test[1])
    if not cue or not edge or "On this path" in cue or "On this path" in edge:
        return False
    if cue == "When ? succeeds, ":
        kind = "option is None" if b.events[c.args[1]]["type"].startswith(OPTION) else "result is Err"
        return depth == 1 and edge == f"If the {kind}, "
    if cue == "After two ? operations succeed, ":
        return depth == 2 and edge == "When one ? succeeds and the next fails, "
    if cue == "After three ? operations succeed, ":
        return depth == 3 and edge == "When two ? operations succeed and the next fails, "
    return depth == 1 and cue.endswith(" succeeds, ") and edge == cue[:-len(" succeeds, ")] + " fails, "


def words(b, c, i, n, yes, no, test, out, fail, via):
    for t, (original, sent) in source(b, c, i, n):
        m = t.m
        key = m.binding
        if (not key or not dot(b, n, m) or not anchored(b, m) or key.name != b.source(n)
                or m.symbols[0].split("@")[0] != key.name or m.symbols[1]
                or b.d.chosen.get(m.handle) != key or (key.start, key.stop) not in b.d.tokens[m.handle]
                or b.d.by_definition.get((b.body, key.start, key.stop)) != key
                or not only(h for h in b.d.hir["definition"] if h[4] == b.body
                            and h[:2] == (key.start, key.stop) and h[-1] == key.name)
                or not all(on_site(b, j, m) for j in [*via[1:], *out])
                or not leaves(b, c, fail[-1], m)):
            continue
        take = extraction(b, yes, t)
        leave = exit_receipt(b, c, no[1], t)
        cue, edge = agreement(t, take), agreement(t, leave)
        if (not arms_match(b, c, yes[1], test, cue, edge)
                or not all(check_path(b, j, m, cue) for j in out)
                or agreement(t, original) != agreement(t, sent)):
            continue
        refs = [original, sent, take, leave]
        if all([hit[style] for hit in refs] == [[i, 1] for i in range(4)] and len(t.words[style-1]) == 4
               for style in (1, 2)):
            yield refs


def question_parameters(b):
    for k in b.kind["CallResult"]:
        if b.blocks[b.events[k]["at"][0]].get("lang") != "TryBranch" or not (flow := statement(b, k)):
            continue
        r, w = flow[6][2:]
        if not any(b.rows[j]["rule"] or b.reasons[j] for j in (r, w)) and (hits := only(words(b, *flow))):
            b.record([r, w], hits, "copied success result of a named question statement", via=flow[-1])
