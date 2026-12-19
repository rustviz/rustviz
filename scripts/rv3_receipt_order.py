"""Read the introduction, use and release of a moved reference.

This is an independent SVG order check. It never contributes ledger
credits. In particular a text match alone cannot identify a binding.
"""
from rv3_borrows import erased, issue_store
from rv3_calls import call
from rv3_contact import column, on_site, check_path
from rv3_observe import Body, only, pointer_targets
from rv3_transfers import noncopy, payload, using


ISSUE = "reference used before receipt"


def receiver(b, store, loan):
    """Tie the reservation to the activated first argument and its return."""
    e = b.events[loan]
    if (e["kind"] != "Mut { kind: TwoPhaseBorrow }" or e["loan"] is None
            or e["store"]["projection"] or e["place"]["projection"] != ["deref"]):
        return
    definition = issue_store(b, loan)
    if definition is None or not b.reaches(store, loan):
        return
    active = b.raw["loans"][e["loan"]]["activate"]
    if active is None:
        return
    arg = only(i for i in b.peers(active, "Move") if b.events[i]["place"] == e["store"])
    if arg is None or not b.reaches(definition, arg) or not noncopy(b.events[arg]):
        return
    c = call(b, arg)
    if (not c or not c.block["method"] or c.block["call_source"] != "Normal"
            or c.args.get(1) != arg or c.site["macros"] or not c.target()
            or not c.argument(0) or list(c.argument(0)[:2]) != b.site(loan)["span"]):
        return
    dst = b.events[c.result].get("successor") if c.result is not None else None
    if not dst or b.blocks[dst[0]]["cleanup"]:
        return
    end = only(i for i in b.peers(active, "LoanEnd") if b.events[i]["loan"] == e["loan"]
               and b.events[i]["place"] == e["place"] and not b.events[i]["imaginary"]
               and b.events[i]["successor"] == dst)
    if end is not None:
        return definition, arg, end, c.target()


def token(b, m, store, use):
    """The same spelling recurs in different arms and matches."""
    key = m.binding
    if not key or key.body != b.body or key.local != b.events[store]["place"]["local"]:
        return
    if (not m.hit or not b.d.on_branch(m) or column(b, key.local, m) != key.name
            or m.endpoints != (m.handle, None) or m.line != m.end):
        return
    span = (key.start, key.stop)
    used = tuple(b.site(use)["span"])
    return (list(span) == b.site(store)["span"]
            and span in b.d.tokens[m.handle] and used in b.d.tokens[m.handle]
            and only(r for r in b.d.hir["definition"]
                     if r[4] == b.owner and r[:2] == span and r[-1] == key.name)
            and only(r for r in b.d.hir["use"] if r[4] == b.owner and r[:2] == used
                     and r[5:7] == span and r[-1] == key.name))


def readings(b):
    for j in b.kind["Reservation"]:
        e = b.events[j]
        l = e["place"]["local"]
        holder = b.v[l]
        store = only(b.defs[l])
        if (store is None or not holder["ref"] or holder["immutable_ref"] or not holder["user"]
                or b.events[store]["place"]["projection"] or b.site(store)["macros"]
                or b.site(j)["macros"] or b.events[store]["at"][0] != e["at"][0]
                or not b.events[store]["at"][1] < e["at"][1]):
            continue
        move = using(b, store)
        if move is None or not noncopy(b.events[move]):
            continue
        read = b.events[move]
        what = payload(b, move)
        if (not what or what[0][:2] != ("variant", "Some") or what[1] != 0
                or what[2]["arity"] != 1 or what[3] != 0 or what[4]):
            continue
        var = read["place"]["local"]
        orig = b.root(var)
        name = b.root(l)
        last = only(n for n in b.peers(e["at"], "ReferenceLastUse")
                    if b.events[n]["place"] == b.events[store]["place"] and not b.events[n]["also_defines"])
        if (not orig or not name or last is None
                or b.v[var]["ty"] != "std::option::Option<" + holder["ty"] + ">"):
            continue
        consumed = receiver(b, store, j)
        if not consumed:
            continue
        definition, arg, end, method = consumed
        if not all(erased(b.events[i]["type"]) == holder["ty"] for i in (store, move, definition, arg)):
            continue
        ids = store, move, j, last, definition, arg, end
        t = only(t for t in b.participants[l] if t.m.role == "dot" and token(b, t.m, store, j)
                 and all(on_site(b, n, t.m) for n in ids))
        if not t:
            continue
        yield t, ids, (
            (f"{name} now holds a mutable reference.", f"{name} gets a mutable reference."),
            (f"{name} receives the value moved from the Some part of {orig}.",
             f"store the value moved from the Some part of {orig} in {name}."),
            (f"{method} borrows *{name} mutably until the call returns.",
             f"mutable borrow of *{name} for {method} until return."),
            (f"this is the last direct use of the current reference in {name}.",
             f"last direct use of the current reference in {name}."),
        )


def fused(b, t, ids, words, style):
    """A sole definition and its moved operand can be one sentence.
    A heading can continue into the immediately following sentences,
    only if all three describe this same arm and this same holder.
    """
    store, move, loan, last = ids[:4]
    name = b.root(b.events[store]["place"]["local"])
    origin = b.root(b.events[move]["place"]["local"])
    receipt = words[0][style][:-1] + f" moved from the Some part of {origin}."
    terminal = (f"this is the last direct use of the reference in {name}.",
                f"last direct use of {name}.")[style]
    seq = t.words[style]
    i = only(j for j, (p, s) in enumerate(seq) if s == receipt)
    if i is None or i+3 > len(seq):
        return
    head = seq[i][0]
    if not head or not all(check_path(b, n, t.m, head) for n in ids):
        return
    label, body = seq[i+1]
    cue, use = seq[i+2]
    if label == cue == head:
        expected = terminal, words[2][style]
    elif (label == cue == "" and i == 0
          and all(check_path(b, n, t.m, "") for n in (loan, last))):
        expected = terminal[0].upper()+terminal[1:], words[2][style]
        if style:
            expected = expected[0], expected[1][0].upper()+expected[1][1:]
    else:
        return
    if ((body, use) == expected
            and all(sum(s == w for _, s in seq) == 1 for w in expected)):
        return head, bool(label)


def validate(b):
    for t, ids, words in readings(b):
        united = [fused(b, t, ids, words, style) for style in (0, 1)]
        if united[0] and united[0] == united[1]:
            b.d.stats["combined reference receipt before use"] += 2
            continue
        for style, seq in enumerate(t.words):
            if united[style]:
                b.d.flag(t.m, ISSUE, [b.body, ids, "inconsistent receipt forms"], style)
                continue
            order = [only(k for k, (prefix, body) in enumerate(seq)
                          if body == pair[style] and prefix and check_path(b, i, t.m, prefix))
                     for i, pair in zip(ids[:4], words, strict=True)]
            if (None in order or max(order[:2]) >= min(order[2:])
                    or len({seq[i][0] for i in order}) != 1):
                b.d.flag(t.m, ISSUE, [b.body, ids, order], style)
            else:
                b.d.stats["reference received before use"] += 1


def inspect(d):
    owners = [r for r in d.bodies.values() if not r["hidden_owner"]
              and any(e["k"] == "Reservation" and e["place"]["projection"] == ["deref"]
                      for e in r["events"])]
    if not owners:
        return
    targets = list(pointer_targets(d))
    for raw in owners:
        validate(Body(d, raw, targets))

def after_receipt(b, n, t, explain, brief):
    """One arm heading on a whole reference initialization and the
    immediate reborrow. Cite the whole pair, including the heading.
    """
    from rv3_borrows import issued
    from rv3_contact import indefinite
    from rv3_link_issuance import paired
    from rv3_observe import quote
    e = b.events[n]
    local = e["place"]["local"]
    intro = only(b.defs[local])
    if (e["place"]["projection"] != ["deref"] or intro is None
            or not b.v[local]["ref"] or not b.v[local]["user"] or b.v[local]["guard_ref"]
            or b.events[intro]["k"] != "Assignment" or b.events[intro]["place"]["projection"]
            or b.events[intro]["at"] != [e["at"][0], e["at"][1]-1]
            or not b.reaches(intro, n) or not on_site(b, intro, t.m)
            or not token(b, t.m, intro, n)):
        return
    first = issued(b, intro)
    if first is None or b.events[first]["store"] != b.events[intro]["place"]:
        return
    what = indefinite(b.v[local]) + "."
    stem = t.m.column
    hit = paired(b, n, t, [quote(stem+" now holds "+what), explain],
                 [quote(stem+" gets "+what), brief])
    if hit and all(seq[i][0] and not seq[i+1][0]
                   and check_path(b, intro, t.m, seq[i][0])
                   and check_path(b, first, t.m, seq[i][0])
                   for seq, (i, _) in zip(t.words, hit[1:], strict=True)):
        return hit, (first, intro)


def reassignment(b, t, ns, local):
    """The two different last uses must straddle the actual reset.
    Require the reset in the hover, even when its words are repeated.
    """
    from rv3_borrows import issued
    from rv3_contact import indefinite, resolved_use, qualifier
    from rv3_link_o_repointed import version
    from rv3_link_payloads import agreement
    from rv3_observe import quote
    from rv3_writes import written
    holder = b.root(local)
    route = version(b, ns[1], local)
    if not route or not holder:
        return
    store, src = route[:2]
    edit = written(b, store)
    if (not edit or edit[-1] != "assign" or not on_site(b, store, t.m)
            or b.events[src]["k"] != "Move" or b.events[src]["place"]["projection"]
            or b.events[store]["place"] != dict(local=local, projection=[])):
        return
    dest = b.v[local]
    before = quote("current reference in "+holder+" before reassignment.")
    old = t.match("[Tt]his is the last direct use of the "+before,
                  "[Ll]ast direct use of the "+before, context=qualifier(b, ns[0]))
    end = t.match(quote("This is the last direct use of the reference in "+holder+"."),
                  quote("Last direct use of "+holder+"."), context=qualifier(b, ns[1]))
    if (agreement(t, old) is None or agreement(t, end) != ""
            or any(sum("last direct use" in w.lower() for _, w in seq) != 2 for seq in t.words)):
        return
    slot = b.definition(src)
    if slot is None or tuple(b.site(slot)["span"]) != edit[10:12]:
        return
    loan = issued(b, slot)
    if loan is None:
        return
    subject = b.events[loan]["place"]
    ref = subject["local"]
    if (subject["projection"] != ["deref"]
            or (b.events[loan]["kind"] == "Shared") != dest["immutable_ref"]):
        return
    receipt = indefinite(dest)
    if b.v[ref]["user"]:
        if (not b.root(ref) or not b.v[ref]["immutable_ref"] or not dest["immutable_ref"]
                or not resolved_use(b, ref, list(edit[10:12]), True)):
            return
        receipt = "an immutable reborrow through "+b.root(ref)
    elif not b.scratch(ref):
        return
    for seq, (a, _), (z, _), verb in zip(t.words, old[1:], end[1:], ("now holds", "gets"), strict=True):
        line = holder+" "+verb+" "+receipt+"."
        if (a >= z or seq[a+1:z].count(("", line)) != 1
                or not check_path(b, store, t.m, "")):
            return
    return [old, end]


def paired_receiver(b, i, t, hit, end):
    """A shared receiver on both a dot and a method trigger.

    Require both complete readings, the identical lane, the exact method
    operand and a receiver token tied to just one binding. Some call
    glyphs have no binding of their own. The same symbol must then be
    present on the resolved dot, and on the code-panel receiver.
    """
    from rv3_link_shared_receivers import source, receipt, phases, duration, same_row, uninterrupted
    ph = phases(b, i)
    m = t.m
    if (m.role != "dot" or not ph or not ph.method() or end is None or ph.end != end
            or b.site(ph.move) != ph.invoke.site or not source(b, ph, m)
            or same_row(b, i) != [i] or not uninterrupted(b, ph)
            or duration(b, ph) != "until return" or b.events[i]["fields"]
            or b.events[ph.move]["fields"] or ph.invoke.written[2] != ph.invoke.written[3]):
        return
    # The dedicated two-sentence reading also accounts for the direct
    # limit. An independent method sentence needs both of its own
    # occurrences, even when surrounded by binding or scope clauses.
    a = only(x for x in b.lines[m.line] if x.m.role == "call" and x.m.handle == m.handle)
    if (not a or a.m.end != m.line or a.m.symbols != m.symbols or not m.symbols[0]
            or a.m.binding not in (None, m.binding) or a.m.column != m.column
            or a.m.lane != m.lane or a.m.endpoints != m.endpoints
            or not all(on_site(b, j, a.m) for j in ph.cuts())
            or a.words != t.words or a.m.words != m.words):
        return
    # The browser merges both texts. A changed method name on one
    # glyph can introduce a second, contradictory statement even if
    # the original sentence still matches. Check the unmerged labels.
    glyphs = []
    for mark in (m, a.m):
        e = only(node for node in b.d.panel.iter() if node.get("data-rv-id") == mark.id)
        if e is None:
            return
        glyphs.append([e.get(key) for key in ("data-tooltip-text", "data-tooltip-brief")])
    if glyphs[0] != list(m.words):
        return
    for j, tail in enumerate((" until the call returns.", " until return.")):
        start, count = hit[j+1]
        cue, words = t.words[j][start]
        if count != 1 or not words.endswith(tail) or glyphs[1][j] != cue + words[:-len(tail)] + ".":
            return
    if pair := receipt(b, ph, t):
        return pair[0], True
    # Only a binding-resolved trigger can serve as the placement
    # witness. Even an unbound call must agree verbatim, as above.
    return [hit] if a.m.binding is None else [hit, (a.target, *hit[1:])], False
