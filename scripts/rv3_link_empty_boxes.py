"""Move the contents of a Box to a call and close the Box on that row.

There is no interval between the move and the end of the Box. Require
the retained allocation destructor, the absent pointee and the explicit
"without dropping its contents" clause on that particular owner's dot.
"""
from rv3_borrows import erased
from rv3_box_layout import payload_size
from rv3_calls import call
from rv3_contact import action, column, on_site, qualifier
from rv3_destruction import box_drop
from rv3_link_box_contents import delivered, source
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_result_inputs import box, first, stage
from rv3_link_reused_fields import STRING, new_string, read
from rv3_link_updates import dot
from rv3_observe import only
from rv3_paths import check_path
from rv3_results import parameter
from rv3_transfers import arrow_phrase, noncopy, payload, using


def acquisition(b, start, ty):
    w = b.events[start]
    if w["k"] == "CallResult":
        c = call(b, start)
        if (ty != STRING or not c or not box(b, c, ty) or set(c.args) != {1}
                or not (arg := c.argument(0))):
            return
        j = c.args[1]
        a = stage(b, j, arg[:2])
        if (a is not None and b.events[a]["k"] == "CallResult" and b.events[a]["type"] == ty
                and new_string(b, a, arg[:2]) and b.site(j) == c.site):
            return None, [a, j]
        return
    n = using(b, start)
    if n is None or not (selected := payload(b, n)):
        return
    case, pos, variant, index, tail = selected
    u = b.events[n]
    p = u["place"]
    base = p["local"]
    src = b.root(base)
    if (not src or not noncopy(u) or not ty.isidentifier() or u["type"] != w["type"]
            or tail or variant["destructor"] or variant["arity"] not in (1, 2)
            or not 0 <= index < variant["arity"] or u["fields"] != [str(index)]
            or index not in variant["glue"] or variant["parts"].count(p) != 1
            or p["projection"][:pos] not in ([], ["deref"]) or b.site(n) != b.site(start)
            or b.v[base]["ty"] != (w["type"] if pos else ty)):
        return
    subject = ("*" if pos else "") + src
    label = "the " + variant["name"] + " part of " + subject
    if variant["arity"] == 2:
        part = ("first", "second")[index]
        label = f"the {part} field of {variant['name']}(…) in {subject}"
    return label, [n, case[4]]


def chain(b, i):
    n = using(b, i)
    if n is None:
        return
    u = b.events[n]
    p = u["place"]
    l = p["local"]
    if p["projection"] != ["deref"] or not noncopy(u) or u["fields"] or not b.root(l):
        return
    name = b.root(l)
    v = b.v[l]
    w = b.events[i]
    k = w["place"]["local"]
    ty = erased(u["type"])
    root = dict(local=l, projection=[])
    if (not v["user"] or v["guard_ref"] or v["ref"] or v["copy_type"] or not v["needs_drop"]
            or v["ty"] != "std::boxed::Box<" + ty + ">" or b.owner != b.body
            or not b.scratch(k) or b.v[k]["ty"] != ty or b.v[k]["copy_type"] or not b.v[k]["needs_drop"]
            or w["type"] != u["type"] or w["repr"] != u["repr"] or not w["repr"]["glue"]
            or w["place"]["projection"] or w["fields"] or w["successor"] is not None or w["unsize_slice"]
            or b.source(n) != "*" + name or b.site(i) != b.site(n) or b.site(n)["lowering"]
            or b.site(n)["macros"] or b.site(n)["span"] != b.site(n)["callsite"]):
        return
    start = only(b.defs[l])
    drop = only(j for j in b.users[l] if b.events[j]["k"] == "DropSite")
    end = only(j for j in b.users[l] if b.events[j]["k"] == "ScopeEnd")
    if (None in (start, drop, end) or set(b.users[l]) != {n, drop, end}
            or any(b.events[j]["place"] != root for j in (start, drop, end))
            or erased(b.events[start]["type"]) != v["ty"] or not b.reaches(start, n)
            or not path_to(b, start, n) or not path_to(b, drop, end)):
        return
    e = b.events[drop]
    if (e["replace"] or not e["glue"] or not e["tracked"] or not e["drop_live"]
            or e["absent"] != [p] or e["initialized"] != [root]
            or list(b.peers(e["at"], "RuntimeDrop"))
            or any(r["at"] == e["at"] and not r["cleanup"] for r in b.raw["runtime"])):
        return
    size = payload_size(b, root)
    if type(size) is not int or size <= 0:
        return
    graph = [node for node in b.raw["runtime_graph"] if node["at"] == e["at"] and not node["cleanup"]]
    if any(x["op"] == "drop" for x in graph):
        return
    got = acquisition(b, start, ty)
    if got:
        label, via = got
        return n, l, k, name, start, drop, end, [g for g in graph if g["op"] == "box"], label, via


def release(b, t, name, drop, allocations, label, cue, shared):
    # The readback for a handle shared by two declarations can put
    # the incoming receipt on the constructor arrow alone.
    ex, br = [], []
    if label:
        ex.append(f"{name} now holds a value moved from {label}.")
        br.append(f"{name} gets a value moved from {label}.")
        ex.append(f"The move carries the contents of {label} into *{name}.")
        br.append(f"The contents of {label} carried into *{name} by move.")
    elif not shared:
        ex.append(f"{name} now owns a Box.")
        br.append(f"{name} owns a Box.")
    proof = box_drop(b, drop, name, t.match, [], [], allocations)
    if not proof or proof[1:] != ([len(ex), 2], [len(br), 2]):
        return
    for words, seq in zip((ex, br), t.words, strict=True):
        words.extend(text for _, text in seq[len(words):len(words)+2])
    ex.append(f"{name} goes out of scope.")
    br.append(f"{name} leaves scope.")
    return read(t, cue, ex, br)


def evidence(b, i, n, l, k, name, start, drop, end, allocations, label, steps):
    for t in b.overlays[0, l]:
        m = t.m
        if source(b, n, l, m) != name:
            continue
        h = m.endpoints[0]
        key = b.binding(m, h)
        shared = h not in b.addressed
        if (not key or shared and b.d.shared.get((h, m.line)) != key
                or key.name != name or b.v[l]["source"]["macros"]
                or b.d.by_definition.get((b.body, key.start, key.stop)) != key
                or [key.start, key.stop] != b.v[l]["source"]["span"]):
            continue
        for goal, (a,), (result,), _ in delivered(b, i, n, k, m):
            c = call(b, result)
            # One physical transfer. The private slot is written
            # once, used once and passed at the very next instruction.
            block, index = b.events[i]["at"]
            if (not c or not c.written or c.args != {1: a} or c.written[-2:] != (1, "call")
                    or b.defs[k] != [i] or b.users[k] != [a] or b.events[a]["at"] != [block, index+1]
                    or not c.block["checked"] or c.block["targets"] != c.block["checked_targets"]
                    or c.block["cleanup"] or not c.block["real"]):
                continue
            if c.block["callee"] == "std::mem::drop":
                if goal != "drop" or c.target() != goal:
                    continue
            elif (not first(b, c, b.events[n]["type"])
                  or goal != parameter(c, 1) + " in " + c.target()):
                continue
            hit = t.match(*arrow_phrase(b, n, "*" + name, goal), context=qualifier(b, n))
            cue = agreement(t, hit)
            if (cue in (None, "On this path, ") or not path_to(b, a, drop)
                    or not all(on_site(b, j, m) and check_path(b, j, m, cue)
                               for j in (start, i, n, a, result, drop, end))):
                continue
            text = ("move" if cue else "Move") + f" from *{name} to {goal}."
            ex, br = [text], [text]
            t = action(b,t,key)
            if any(len(seq) > 1 for seq in t.words):
                ty = b.events[n]["type"].split("::")[-1]
                ex.append(f"This {ty} value isn’t Copy.")
                br.append(f"*{name} has a non-Copy type.")
            sent = read(t, cue, ex, br)
            if not sent:
                continue
            kept = only(ref for z in b.participants[l] if z.m.handle == h and z.m.binding == key
                        and z.m.symbols == (m.symbols[0], "") and not z.m.lane and z.m.line == m.line
                        and not b.d.stroke_lanes.get(z.m.id) and column(b, l, z.m) == name
                        and dot(b, drop, z.m) and check_path(b, drop, z.m, cue)
                        and (ref := release(b, action(b,z,key), name, drop, allocations, label, cue, shared)))
            if kept:
                yield [i, n, a], [sent, kept], [*steps, start, result, drop, end]


def proofs(b):
    for i in b.kind["Assignment"]:
        if data := chain(b, i):
            if proof := only(evidence(b, i, *data)):
                yield proof


def empty_boxes(b):
    for keys, refs, via in proofs(b):
        b.record(keys, refs, "boxed contents moved into a call before the empty Box is freed", via=via)
