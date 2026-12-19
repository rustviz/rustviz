"""A non-Copy value from ? sent to a named parameter of the enclosing call.

The carrier is the inner call on this argument, never the temporary
of an earlier argument. The three success readings refer to different
MIR points. Require the launch, the complete successful path and the
matching early exit on the other branch.
"""
from rv3_contact import on_site
from rv3_link_question_moves import branches, preparation
from rv3_link_question_statements import converted, free
from rv3_link_success import position
from rv3_link_try import alternatives, operator
from rv3_observe import only
from rv3_paths import check_path
from rv3_write_order import arguments, payloads


def destination(b, w, sent, formal, consumer):
    delivered = position(b, w)
    if not delivered:
        return
    last, outer, name = delivered
    e = b.events[sent]
    slot = e["ordinal"]
    if (last != sent or name != formal + " in " + consumer or consumer != outer.target()
            or not outer.written_position(slot) or e["place"] != b.events[w]["place"]
            or e["type"] != b.events[w]["type"] or e["fields"] or e["op"] != "Call"
            or outer.written[2] != outer.written[3] or outer.written[4] != b.owner):
        return
    owner = only(k for k, raw in b.d.bodies.items() if raw["name"] == outer.block["callee"])
    if owner is None:
        return
    var = b.d.bodies[owner]["vars"][slot]
    arg = only(p for p in b.d.hir["parameter"] if p[4:] == (owner, slot-1))
    if (not arg or var["ty"] != e["type"] or var["ref"] or var["copy_type"] or not var["needs_drop"]
            or not var.get("pattern") or var["pattern"] != var["source"]
            or list(arg[:2]) != var["source"]["span"] or b.d.source[arg[0]:arg[1]].decode() != formal
            or not only(p for p in b.d.hir["definition"] if p[:5] == arg[:5] and p[6] == formal)
            or not only(p for p in b.d.hir["binding"] if p == (*arg[:4], formal, "value"))):
        return
    return outer


def proofs(b):
    if not b.d.hir["question"]:
        return
    for t, path, source, formal, consumer in arguments(b, payloads(b)):
        maker, j, n, i, w, sent = path
        c, arg, _ = operator(b, j)
        plus, minus, test = alternatives(b, c)
        start = preparation(b, c, arg, maker, plus)
        if not start or not free(b, t, c.site["line"], source):
            continue
        m, r, put = start
        ids = [n, r, w, sent]
        if (put != w or not all(on_site(b, k, t.m) for k in ids)
                or b.events[n]["op"] != "Use" or b.events[r]["op"] != "Use"
                or b.events[r]["fields"] or b.events[w]["successor"]
                or only(a for a in b.d.hir["application"] if a[4] == b.owner and a[8] == t.m.line
                        and b.d.source[a[6]:a[7]].decode() == source) != m.written):
            continue
        outer = destination(b, w, sent, formal, consumer)
        tail = converted(b, c, plus, minus)
        if not outer or not tail:
            continue
        # A gap of precisely three actions requires intervening_success
        # in branches. This checks each action in order and both styles.
        read = branches(b, c, m, t, plus, minus, test, tail[-1])
        if not read:
            continue
        (launch, fail), cue = read
        if (launch[1:] != ([0, 1], [0, 1]) or fail[1:] != ([4, 1], [5, 1])
                or [len(seq) for seq in t.words] != [5, 6]
                or not all(check_path(b, k, t.m, cue) for k in ids)):
            continue
        cites = [(t.target, [1, 1], [1, 2]), (t.target, [2, 1], [3, 1]), (t.target, [3, 1], [4, 1])]
        yield ids, cites, [maker, arg, j, i, *test, *tail, outer.result]


def success_arguments(b):
    for ids, cites, via in proofs(b):
        if not any(b.rows[k]["rule"] or b.reasons[k] for k in ids):
            b.record(ids, cites, "question payload prepared and passed to the named argument",
                     via=via, unbound="fn")
