"""Visible results of vec! and individual calls stored in its elements.

Follow the actual boxed array consumed by the builder, all the way from
each HIR member to its own ordinal. A result named in element 0 does
not identify an adjacent invocation, even of the same function.
"""
from rv3_arguments import sole
from rv3_borrows import erased, macro_call
from rv3_calls import call
from rv3_contact import anchors, on_site, qualifier, resolved_use
from rv3_link_nested import ordinary, producer
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored, initializer
from rv3_link_updates import dot
from rv3_members import position
from rv3_observe import only, quote
from rv3_paths import check_path, written_row
from rv3_results import result_names
from rv3_transfers import noncopy, using
from rv3_vectors import elements
from rv3_writes import written


def item_call(b, stage, n, j, span):
    w, r = b.events[j], b.events[n]
    c = call(b, j)
    if (not c or c.result != j or not noncopy(r) or r["place"] != w["place"] or r["fields"]
            or w["place"]["projection"] or b.definition(n) != j or b.site(n) != b.site(stage)
            or w["type"] != "std::string::String" or b.v[w["place"]["local"]]["ty"] != w["type"]
            or not path_to(b, j, n)):
        return
    if ordinary(b, c) and c.written[:2] == span:
        signatures = {"String::from": ("std::convert::From::from", 1),
                      "String::new": ("std::string::String::new", 0)}
        if signatures.get(c.target()) == (w["callee"], w["arity"]):
            return c.target(), []
    # For format! the value leaves the expansion via must_use. Check
    # that this is exactly the String returned by std::fmt::format.
    mac = macro_call(b, j)
    if (not mac or mac[1:] != ("format", span) or "format!" not in result_names(b, c)
            or set(c.args) != {1} or not b.d.source[slice(*span)].startswith(b"format!")):
        return
    move = c.args[1]
    writer = b.definition(move)
    f = call(b, writer) if writer is not None else None
    if (f and f.result == writer and f.block["callee"] == "std::fmt::format"
            and sole(b, writer) == move and noncopy(b.events[move])
            and macro_call(b, writer) == mac == macro_call(b, move)
            and b.events[writer]["type"] == b.events[move]["type"] == w["type"]):
        return "format!", [writer, move]


def returned(b, j, mac):
    result = b.events[j]
    if (result["place"] != dict(local=0, projection=[]) or b.raw["kind"] != "Fn"
            or b.v[0]["ty"] != erased(result["type"]) or b.v[0]["copy_type"]):
        return
    r = written_row(b, j)
    if only(k for k in b.defs[0] if written_row(b, k) == r) != j:
        return
    marks = [t for t in b.lines[r] if t.m.line == t.m.end and t.m.endpoints == (None, None)
             and not t.m.binding and not t.m.column and on_site(b, j, t.m)]
    glyph = only(t for t in marks if t.m.role == "fn" and t.m.symbols == ("vec!", ""))
    start = mac[2][0]
    if glyph:
        if (not glyph.m.handle or (start, start + 4) not in b.d.tokens[glyph.m.handle]
                or b.d.source[start:start + 4] != b"vec!"):
            return
    arrows = [t for t in marks if t.m.role == "arrow" and t.m.symbols == ("return", "caller")]
    if arrows:
        t = only(arrows)
        if not t or glyph and (glyph.m.words != ["vec!", "vec!"] or glyph.m.lane != t.m.lane):
            return
        hit = t.match("[Tt]" + quote("his function returns the Vec that vec! builds."),
                      "[Tt]" + quote("he new Vec is returned."), context=qualifier(b, j))
    elif glyph:
        t = glyph
        hit = t.match(quote("The call to vec! supplies this function’s return value."),
                      quote("vec!’s result is returned."), context=qualifier(b, j))
    else:
        return
    cue = agreement(t, hit)
    if cue in (None, "On this path, "):
        return
    marker = glyph and only(u for u in marks if u.m.role == "fn" and u.m.symbols == ("↩", "")
                            and u.m.lane == t.m.lane and not u.m.handle)
    return t, hit, cue, marker


def local(b, j, mac):
    result = b.events[j]
    p = result["place"]
    if p["projection"] or not p["local"]:
        return
    direct = b.root(p["local"])
    if direct:
        l = p["local"]
        init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == mac[2])
        if not init or b.v[l]["source"]["span"] != list(init[10:12]):
            return
    else:
        n = sole(b, j, {"Move"})
        if n is None:
            return
        r = b.events[n]
        i = only(b.peers(r["at"], "Assignment"))
        if (i is None or using(b, i) != n or not noncopy(r) or r["fields"]
                or r["type"] != result["type"] or r["place"] != p or b.definition(n) != j
                or b.site(i) != b.site(n) or not path_to(b, j, n)):
            return
        w = b.events[i]
        l = w["place"]["local"]
        edit = written(b, i)
        if (not b.root(l) or w["place"]["projection"] or w["fields"] or erased(w["type"]) != b.v[l]["ty"]
                or not edit or edit[-1] != "assign" or edit[10:12] != mac[2]
                or b.site(i)["span"] != list(edit[6:8]) or not resolved_use(b, l, list(edit[6:8]), True)):
            return
    if b.v[l]["ty"] != erased(result["type"]) or b.v[l]["copy_type"] or b.v[l]["guard_ref"]:
        return
    for t, dst in anchors(b, l):
        m = t.m
        if not dot(b, j, m) or not anchored(b, m):
            continue
        key = m.binding
        if direct:
            if b.d.decls.get(key) != init[6:10] or (key.start, key.stop) != init[10:12]:
                continue
            hit = t.match(quote(f"{dst} now owns the Vec that vec! creates."),
                          quote(f"{dst} owns the vec! result."), context=qualifier(b, j))
            rest = []
        else:
            if not dot(b, i, m) or edit[6:8] not in b.d.tokens[m.handle]:
                continue
            hit = t.match(quote(f"{dst} now holds a value moved from vec!’s result."),
                          quote(f"{dst} gets a value from vec! (moved)."), context=qualifier(b, j))
            finish = t.match(quote(f"The Vec from vec! goes into {dst}."),
                             quote(f"vec! supplies the Vec for {dst}."), context=qualifier(b, i))
            if not hit or not finish or agreement(t, finish) != agreement(t, hit):
                continue
            # Both styles may place the individual receipts between
            # the two clauses for the vector itself.
            if not all(a < z and all(not prefix and dst + "[" in words for prefix, words in seq[a + 1:z])
                       for seq, (a, _), (z, _) in zip(t.words, hit[1:], finish[1:], strict=True)):
                continue
            rest = [n, i]
        cue = agreement(t, hit)
        if cue not in (None, "On this path, ") and (direct or check_path(b, i, m, cue)):
            return t, [hit] if direct else [hit, finish], cue, dst, rest


def field(b, j, mac):
    n = sole(b, j, {"Move"})
    if n is None:
        return
    r = b.events[n]
    i = only(b.peers(r["at"], "Assignment"))
    if (i is None or not noncopy(r) or r["op"] != "Aggregate" or b.definition(n) != j
            or r["place"] != b.events[j]["place"] or r["type"] != b.events[j]["type"]
            or b.site(n) != b.site(i) or member(b, i, n) != mac[2] or not path_to(b, j, n)):
        return
    v = b.events[i]["place"]["local"]
    if not b.root(v):
        return
    for t in b.participants[v]:
        m = t.m
        if (not dot(b, j, m) or not dot(b, i, m) or not anchored(b, m)
                or not initializer(b, i, m.binding)):
            continue
        dst = position(b, i, [(i, r["ordinal"])], m)
        if not dst or dst != m.column:
            continue
        hit = t.match(quote(f"{dst} now holds a value moved from vec!’s result."),
                      quote(f"{dst} gets a value from vec! (moved)."), context=qualifier(b, j))
        cue = agreement(t, hit)
        if cue not in (None, "On this path, "):
            return t, [hit], cue, dst, [n, i]


def item(b, t, cue, dst, part):
    stage, idx, n, a, span = part
    called = item_call(b, stage, n, a, span)
    if not called or not on_site(b, a, t.m) or not on_site(b, n, t.m):
        return
    fn, via = called
    if dst:
        target = f"{dst}[{idx}]"
        ex = quote(target)
    else:
        target = f"element {idx} of the return value"
        ex = "[Ee]" + quote(target[1:])
    hit = t.match(ex + quote(f" receives the result of {fn}."),
                  "[Ss]" + quote(f"tore the result of {fn} in {target}."), context=qualifier(b, n))
    if agreement(t, hit) == cue and check_path(b, a, t.m, cue):
        return [a, n], hit, via


def vector_results(b):
    for j in b.kind["CallResult"]:
        if b.events[j].get("callee") != "std::boxed::box_assume_init_into_vec_unsafe":
            continue
        c = call(b, j)
        if not c or producer(b, c) != "vec!":
            continue
        mac = macro_call(b, j)
        parts = list(elements(b, c))
        if not parts or not b.d.source[slice(*mac[2])].startswith(b"vec!"):
            continue
        stage = parts[0][0]
        result = returned(b, j, mac)
        if result:
            t, receipt, cue, out = result
            roles = {t.target: t.m.role}
            if not b.rows[j]["rule"] and not b.reasons[j]:
                b.record([j], [receipt], "vec! supplies the return value", via=[stage], unbound=roles)
            if not out:
                continue
            roles = {**roles, out.target: "fn"}
            dst, rest, receipts = None, [], [receipt]
        else:
            goal = field(b, j, mac)
            if not goal:
                goal = local(b, j, mac)
                if not goal:
                    continue
                _, receipts, _, _, passed = goal
                if passed:
                    ids = [j, *passed]
                    if all(not b.rows[k]["rule"] and not b.reasons[k] for k in ids):
                        b.record(ids, receipts, "new vector moved to the assigned binding", via=[stage])
            out, receipts, cue, dst, rest = goal
            roles = {}
        for part in parts:
            proof = item(b, out, cue, dst, part)
            if not proof:
                continue
            ids, hit, extra = proof
            if all(not b.rows[x]["rule"] and not b.reasons[x] for x in ids):
                b.record(ids, [*receipts, hit], "call result stored at vector element " + str(part[1]),
                         via=[stage, j, *rest, *extra], unbound=roles)
