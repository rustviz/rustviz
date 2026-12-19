"""An input to a fresh variant, then a binding of that exact payload.

The preparation belongs to the constructor expression. The receipt
belongs to the successful pattern. They can be on different rows.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import anchors, on_site, qualifier, resolved_use
from rv3_link_branch_products import record
from rv3_link_nested import ordinary
from rv3_link_patterns import path_to, positional
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored, clause
from rv3_link_updates import dot
from rv3_observe import READS, only, quote
from rv3_paths import check_path, outcomes
from rv3_receipts import binding_end
from rv3_transfers import consequence, noncopy, payload, using


def selected(b, a, n):
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    i = only(b.defs[l])
    if i is None or not b.scratch(l) or not b.events[i].get("aggregate"):
        return
    q = positional(b, i)
    data = payload(b, n)
    if (not q or not data or q.shape["kind"] != "enum" or q.shape["arity"] != 1
            or q.shape["destructor"] or set(q.operands) != {0} or q.shape["constants"]
            or b.v[l]["source"] != b.site(i) or b.site(i)["span"] != b.site(i)["callsite"]):
        return
    case, offset, arm, pos, rest = data
    tag = q.shape["name"]
    index = q.shape["variant"]
    ty = erased(e["type"])
    owner = erased(b.events[i]["type"])
    if (tag, index, q.shape["adt"]) == ("Some", 1, "Option"):
        if owner != f"std::option::Option<{ty}>":
            return
    elif (tag, index, q.shape["adt"]) == ("Ok", 0, "Result"):
        if owner != f"std::result::Result<{ty}, {ty}>":
            return
    else:
        return
    if (only(x for x in b.events[case[-1]]["variants"] if x["index"] == index) != arm
            or offset or pos or rest or arm["index"] != index or arm["name"] != tag or arm["arity"] != 1
            or arm["destructor"] or p["projection"] != [dict(downcast=index), dict(field=0)]
            or e["fields"] != ["0"] or not b.reaches(i, n) or not b.reaches(i, case[-1])
            or not path_to(b, i, n, case)):
        return
    j = q.operands[0]
    h = b.definition(j)
    r = b.events[j]
    w = b.events[a]
    k = w["place"]["local"]
    v = b.v[k]
    if (h is None or not k or not b.root(k) or v["ty"] != ty or not v["user"] or v["guard_ref"]
            or w["place"]["projection"] or w["fields"] or w["unsize_slice"] or w["successor"]
            or erased(w["type"]) != ty or erased(r["type"]) != ty or r["k"] != "Move"
            or not r["move_out"] or r["copy_type"] != v["copy_type"] or r["fields"]
            or b.events[h]["type"] != r["type"] or b.events[h]["place"] != r["place"]
            or any(b.events[u]["repr"] != e["repr"] for u in (h, j, a))
            or sole(b, h, READS) != j or not path_to(b, h, j)
            or b.site(h)["macros"] or b.site(h)["callsite"] != q.members[0] or b.site(j) != b.site(i)
            or b.site(a) != b.site(n) or b.site(n)["span"] != b.site(n)["callsite"]
            or b.site(n)["macros"] or b.site(a) != v["source"]):
        return
    if ty == "std::string::String":
        if not noncopy(e) or not v["needs_drop"] or v["ref"] or v["copy_type"] or arm["parts"] != [p]:
            return
        noun = "a String"
    elif v["ref"] and not v["needs_drop"] and not arm["parts"]:
        if (v["immutable_ref"] and v["copy_type"] and e["k"] == "Copy" and e["copy_type"]
                and ty.startswith("&") and not ty.startswith("&mut ") and not e["move_out"]):
            noun = "an immutable reference"
        elif not v["immutable_ref"] and not v["copy_type"] and noncopy(e) and ty.startswith("&mut "):
            noun = "a mutable reference"
        else:
            return
    else:
        return
    return q, j, h, k, tag, noun, case[-1]


def pattern(b, q, n, k, tag, name, m):
    pat = b.v[k].get("pattern")
    if (not pat or pat["macros"] or pat["span"] != pat["callsite"] or not anchored(b, m)
            or not dot(b, n, m) or m.column != name or m.symbols[0].partition("@")[0] != name
            or m.symbols[1] or m.binding.local != k or m.binding.body != b.body
            or (m.binding.start, m.binding.stop) != tuple(b.site(n)["span"])
            or b.d.by_definition.get((b.body, m.binding.start, m.binding.stop)) != m.binding
            or (m.binding.start, m.binding.stop) not in b.d.tokens.get(m.handle, ())
            or pat["span"] != [m.binding.start - len(tag) - 1, m.binding.stop + 1]
            or b.d.source[slice(*pat["span"])].decode() != f"{tag}({name})"
            or not only(h for h in b.d.hir["definition"] if h[4] == b.owner
                        and h[:2] == (m.binding.start, m.binding.stop) and h[-1] == name)):
        return
    span = tuple(b.site(q.event)["span"])
    loc = tuple(pat["span"])
    tests = [h for h in b.d.hir["test"] if h[4] == b.owner and h[6:8] == loc and h[10:12] == span]
    lets = [h for h in b.d.hir["initializer"] if h[4] == b.owner and h[10:12] == loc and h[:2] == span]
    legs = [h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "match" and h[11:13] == loc
            and h[7] < span[0] < span[1] < loc[0] < loc[1] < h[0]]
    if len(lets + tests + legs) != 1:
        return
    if lets:
        end = binding_end(b, q.event, m.binding)
        if (end and end > m.line and b.d.decls.get(m.binding) == lets[0][6:10]
                and b.d.source[span[1]:lets[0][7]].strip().startswith(b"else")):
            return end
    elif tests:
        return m.line
    else:
        leg = legs[0]
        if (only(h for h in b.d.hir["match"] if h == leg[7:11])
                and b.d.source[leg[7]:span[0]].strip() == b"match"
                and not any(h[4:7] == leg[4:7] for h in b.d.hir["guard"])):
            return m.line


def held(b, n, t, name, noun, end):
    if end > t.m.line:
        if noun != "a String":
            return
        ex = br = f"{name} owns a String once the let ends on L{end}."
    elif noun == "a String":
        ex, br = f"{name} now owns a String.", f"{name} owns a String."
    else:
        ex, br = f"{name} now holds {noun}.", f"{name} gets {noun}."
    return t.match(quote(ex), quote(br), context=qualifier(b, n, distinguish=True))


def prepared(b, q, j, h, k, t, name, cue, end):
    c = call(b, h)
    if (not ordinary(b, c) or c.result != h or b.site(h)["span"] != q.members[0]
            or list(outcomes(b, b.events[h]["at"][0]))):
        return
    fn = c.target()
    if end > t.m.line:
        ex = quote(f"{name} receives the result of {fn} once the let ends on L{end}.")
        br = quote(f"{name} gets the result of {fn} at binding (L{end}).")
    else:
        ex = quote(f"{name} receives the result of {fn}.")
        br = "[Ss]" + quote(f"tore the result of {fn} in {name}.")
    take = clause(t, cue, ex, br)
    if not take:
        return
    for s, root in anchors(b, k):
        m = s.m
        if (root != name or m.binding != t.m.binding or m.handle != t.m.handle or m.symbols != t.m.symbols
                or not dot(b, h, m) or not dot(b, j, m) or m.lane or not anchored(b, m)):
            continue
        ready = s.match([quote(f"This prepares the result of {fn} in a temporary."),
                         quote(f"The assignment to {name} uses that value.")],
                        quote(f"The result of {fn} prepared in a temporary for {name}."), context=qualifier(b, h))
        if agreement(s, ready) == "":
            yield [ready, take], []


def origin(b, q, z, j, m):
    # In an && chain the RHS is evaluated on the true edge before the
    # body of the if. Resolve that test and this exact branch stroke.
    if not m.lane:
        return dot(b, z, m) and dot(b, j, m) and not list(outcomes(b, b.events[z]["at"][0]))
    chosen = only(outcomes(b, b.events[z]["at"][0]))
    if (not chosen or chosen[:2] != ("bool", True) or m.role != "dot" or m.line != m.end
            or m.endpoints != (m.handle, None) or not on_site(b, z, m, anchor=False)
            or not on_site(b, j, m, anchor=False)):
        return
    leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "if"
               and h[6] == 0 and m.lane == f"{h[5]}.{h[6]}")
    if not leg:
        return
    op = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[:2] == leg[11:13]
              and h[-1] == "binary" and b.d.source[h[7]:h[10]].strip() == b"&&")
    return (op and only(h for h in b.d.hir["test"] if h[4] == b.owner and h[:2] == op[10:12]
                        and list(h[10:12]) == b.site(q.event)["span"])
            and any(s.hit and s.handle == m.handle and s.lane == m.lane and s.role == "branch_line"
                    and s.line == m.line == s.end for s, _ in b.d.strokes))


def local(b, q, j, h, t, name, cue):
    z = using(b, h)
    if z is None or b.site(z) != b.site(h) or b.site(h)["macros"]:
        return
    r = b.events[z]
    l = r["place"]["local"]
    if (not b.root(l) or r["place"]["projection"] or r["fields"] or not noncopy(r)
            or not noncopy(b.events[j]) or r["repr"] != b.events[j]["repr"]
            or erased(r["type"]) != erased(b.events[j]["type"]) or erased(r["type"]) != b.v[l]["ty"]
            or b.v[l]["copy_type"] or b.v[l]["guard_ref"]
            or not resolved_use(b, l, q.members[0], True)):
        return
    for s, src in anchors(b, l):
        m = s.m
        if (not origin(b, q, z, j, m) or not anchored(b, m) or m.column != src
                or m.binding.local != l or m.binding.body != b.body
                or m.symbols[0].partition("@")[0] != src or tuple(q.members[0]) not in b.d.tokens[m.handle]):
            continue
        lose = consequence(b, z, src, name, m.line)
        if not lose or lose[0] != s.target:
            continue
        ready = s.match(["[Tt]" + quote(f"his moves {src} into a temporary."),
                         quote(f"The assignment to {name} uses that value.")],
                        quote(f"{src} moves into a temporary for {name}."),
                        context=qualifier(b, z))
        take = clause(t, cue, quote(f"{name} receives the value moved from {src}."),
                      "[Ss]" + quote(f"tore the value moved from {src} in {name}."))
        path = agreement(s, ready)
        if (take and path is not None and path == agreement(s, lose) and bool(path) == bool(m.lane)
                and check_path(b, j, m, path) and check_path(b, h, m, path)):
            yield [lose, ready, take], [z]


def proofs(b, a, n, q, j, h, k, tag, noun, disc):
    for t, name in anchors(b, k):
        end = pattern(b, q, n, k, tag, name, t.m)
        if not end:
            continue
        state = held(b, n, t, name, noun, end)
        cue = agreement(t, state)
        if not cue or cue == "On this path, " or not check_path(b, a, t.m, cue):
            continue
        made = b.events[h]["k"] == "CallResult"
        route = prepared(b, q, j, h, k, t, name, cue, end) if made else local(b, q, j, h, t, name, cue)
        for hits, extra in route:
            ids = [*extra, h, j, q.event, a]
            via = [disc]
            if noncopy(b.events[n]) and t.m.line == end:
                what = "String in" if (tag, noun) == ("Some", "a String") else tag + " part of"
                text = "[Mm]" + quote(f"ove from the {what} a temporary value.")
                loss = clause(t, cue, text, text)
                if not loss:
                    continue
                hits.append(loss)
                ids.append(n)
            else:
                # A receipt alone does not name a separate Copy or
                # Move out of the variant. Keep the read as support.
                via.append(n)
            if extra and noun == "a String" and not list(outcomes(b, b.events[h]["at"][0])):
                # The plain named transfer belongs to the existing
                # pattern rule. Here only the construction is new.
                via.extend(u for u in ids if u != q.event)
                ids = [q.event]
            yield ids, [state, *hits], via


def variant_receipts(b):
    for a in b.kind["Assignment"]:
        n = using(b, a)
        if n is None or len(b.events[n]["place"]["projection"]) != 2:
            continue
        route = selected(b, a, n)
        if route and (proof := only(proofs(b, a, n, *route))):
            ids, hits, via = proof
            record(b, ids, hits, "private variant prepared for a pattern binding", via)
