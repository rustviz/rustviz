"""An assignment in an arm or the right operand of a let chain.

The first read supplies an unnamed right-hand side. On success the
second read moves that one slot to the written place. In particular
a Copy source remains usable even though the private slot is moved.
"""
from rv3_arguments import sole
from rv3_borrows import mut_required
from rv3_contact import column, on_site
from rv3_inventory import loc
from rv3_link_let_moves import chain, located
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored
from rv3_link_whole_writes import edge
from rv3_observe import LEND, READS, only
from rv3_paths import check_path
from rv3_transfers import noncopy, using
from rv3_writes import written


def route(b, i):
    j = using(b, i)
    if j is None or b.events[j]["k"] != "Move" or not b.events[j]["move_out"]:
        return
    w = b.events[i]
    p = w["place"]
    k = p["local"]
    u = b.events[j]
    l = u["place"]["local"]
    if (p["projection"] or not b.root(k) or not b.scratch(l) or b.v[k]["ref"]
            or u["place"]["projection"] or b.site(i) != b.site(j) or b.body != b.owner):
        return
    a = only(b.defs[l])
    if a is None or b.definition(j) != a or b.events[a]["k"] != "Assignment":
        return
    n = using(b, a)
    if n is None or b.site(a) != b.site(n) or b.events[a]["place"] != u["place"]:
        return
    r = b.events[n]
    f = r["place"]["local"]
    ty = w["type"]
    if (not b.root(f) or f == k or r["place"]["projection"]
            or any(b.v[v]["ty"] != ty or b.v[v]["copy_type"] != r["copy_type"] for v in (l, k, f))
            or u["copy_type"] != r["copy_type"] or sole(b, a, READS | LEND) != j
            or any(b.events[q]["fields"] or b.events[q]["type"] != ty or b.events[q]["repr"] != w["repr"]
                   for q in (a, n, j, i))
            or any(b.events[q]["unsize_slice"] or b.events[q]["successor"] is not None
                   or list(b.peers(b.events[q]["at"], READS | LEND)) != [v] for q, v in ((a, n), (i, j)))
            or not path_to(b, a, j)):
        return
    h = written(b, i)
    if (not h or h[-1] != "assign" or h[2] != h[3] or not h[0] == h[6] < h[7] < h[10] < h[11] == h[1]
            or not b.d.source[h[7]:h[10]].strip() == b"="
            or any(site["macros"] or site["span"] != site["callsite"] or tuple(site["span"]) != span
                   for site, span in ((b.site(n), h[10:12]), (b.v[l]["source"], h[10:12]),
                                      (b.site(i), h[:2] if r["copy_type"] else h[6:8])))):
        return
    if r["copy_type"]:
        left, right = b.events[a]["at"]
        if (r["k"] != "Copy" or r["move_out"] or ty != "i32" or w["repr"]["glue"]
                or w["at"] != [left, right + 1]):
            return
        old = []
    else:
        old = edge(b, a, i)
        if not old or not noncopy(r) or not noncopy(u) or not w["repr"]["glue"]:
            return
    return (n, a, j, i), h, old


def endpoint(b, m, local, pos, span):
    handle = m.endpoints[pos]
    key = b.binding(m, handle)
    if (not key or key.local != local or key.name != b.root(local)
            or m.symbols[pos].partition("@")[0] != key.name or column(b, local, m, pos) != key.name
            or not {(key.start, key.stop), span} <= b.d.tokens[handle]
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or b.d.source[slice(*span)].decode() != key.name):
        return
    u = only(q for q in b.d.hir["use"] if q[4] == b.owner and q[:2] == span)
    if u and u[5:7] == (key.start, key.stop) and u[-1] == key.name:
        return key


def words(t, cue, pairs):
    for s, seq in enumerate(t.words):
        if seq != [(cue if j == 0 else "", pair[s]) for j, pair in enumerate(pairs)]:
            return
    return t.target, [0, len(pairs)], [0, len(pairs)]


def point(b, path, key, arrow, pos, leg, cue):
    q = path[0] if not pos else path[-1]
    for t in b.participants[key.local]:
        m = t.m
        if (m.handle == arrow.endpoints[pos] and m.binding == key and m.column == key.name
                and m.symbols == (arrow.symbols[pos], "") and m.line == arrow.line and anchored(b, m)
                and located(b, q, m, leg) and all(check_path(b, j, m, cue) for j in path)):
            yield t


def still_usable(b, path, key):
    """The copy and delivery are adjacent statements in one checked block.

    Require a plain initialized binding, a Copy read of that very local
    and no lifetime end, competing effect or loan through the delivery.
    The only Move reads the private slot already checked by route().
    """
    n, a, j, i = path
    f = key.local
    v = b.v[f]
    e = b.events[n]
    start = only(b.defs[f])
    bb, at = e["at"]
    block = b.blocks[bb]
    if (not v["user"] or v["ref"] or v["guard_ref"] or v["static"]
            or not v["copy_type"] or v["ty"] != "i32" or v["needs_drop"]
            or e["k"] != "Copy" or not e["copy_type"] or e["move_out"]
            or e["place"] != dict(local=f, projection=[]) or not e["repr"]["plain"]
            or not block["real"] or not block["checked"] or block["cleanup"]
            or block["end"][0] != bb or block["end"][1] <= at + 1
            or b.events[i]["at"] != [bb, at + 1] or b.events[i]["place"]["local"] == f
            or set(b.at[loc(e["at"])]) != {n, a} or set(b.at[loc([bb, at + 1])]) != {j, i}
            or any(b.site(k).get("ends_slot") is not None for k in (n, i))
            or any(q["place"]["local"] == f for q in b.raw["loans"])
            or any(b.events[q]["k"] in LEND for q in b.users[f])):
        return False
    token = key.start, key.stop
    return (start is not None and b.events[start]["k"] == "Assignment"
            and b.events[start]["place"] == e["place"] and b.events[start]["type"] == "i32"
            and b.site(start) == v["source"] and b.reaches(start, n)
            and tuple(v["source"]["span"]) == tuple(v["source"]["callsite"]) == token
            and not v["source"]["macros"]
            and only(x for x in b.d.hir["definition"] if x[4] == b.owner
                     and x[:2] == token and x[-1] == key.name) is not None
            and only(x for x in b.d.hir["binding"] if x[:2] == token
                     and x[4:6] == (key.name, "value")) is not None)


def captions(b, path, h, old):
    n, a, j, i = path
    f = b.events[n]["place"]["local"]
    k = b.events[i]["place"]["local"]
    ty = b.events[i]["type"]
    for t in b.overlays[1, k]:
        m = t.m
        if (m.role != "arrow" or m.line != m.end or m.line != h[2] or m.lane
                or not all(on_site(b, q, m) for q in path) or not t.words[0]):
            continue
        cue = t.words[0][0][0]
        left = endpoint(b, m, f, 0, h[10:12])
        right = endpoint(b, m, k, 1, h[6:8])
        if (not left or not right or not cue or cue == "On this path, "
                or not all(check_path(b, q, m, cue) for q in path)):
            continue
        # Find the successful let part even when the assignment is
        # further qualified by a test within the && block. The full
        # condition on this transfer is checked independently above.
        leg = chain(b, n, h, "When Rust matches Some, ")
        dst = only(point(b, path, right, m, 1, leg, cue))
        if not dst:
            continue
        x, y = left.name, right.name
        if not old:
            if not leg or not cue.startswith("When matching Some and "):
                continue
            full = f"copy from {x} to {y}."
            sent = words(t, cue, [(full, full),
                                  (f"{x}’s type is Copy, so you can still use {x}.",
                                   f"{x} is Copy: still usable.")])
            if sent:
                if not still_usable(b, path, left):
                    continue
            elif t.words == [
                    [(cue, full), ("", f"i32 implements Copy, so the copy leaves {x} initialized.")],
                    [(cue, full), ("", f"{x} has a Copy type."), ("", "The original stays initialized.")]]:
                sent = t.target, [0, 2], [0, 3]
            else:
                continue
            received = words(dst, cue, [(f"{y} now holds an i32.", f"{y} holds an i32."),
                                        (f"{y} receives a copy of {x}.", f"Store a copy of {x} in {y}.")])
            if received:
                yield [sent, received]
            continue
        label = f"move from {x} to {y}."
        sent = words(t, cue, [(label, label)])
        src = only(point(b, path, left, m, 0, leg, cue))
        if not sent or not src:
            continue
        loss = [(f"{x}’s value has moved.", f"{x} moved."), (f"You can’t use {x}.", "Unusable.")]
        receipt = (f"{y} receives the value moved from {x}.", f"Store the value moved from {x} in {y}.")
        if len(old) == 1 and not leg:
            got = [(f"{y} now holds a value of type {ty}.", f"{y} holds a value of type {ty}."), receipt]
        elif len(old) == 2 and leg and ty == "std::string::String" and mut_required(b, dst.m, b.events[i]["place"]):
            loss[0] = (f"{x}’s resource has moved.", f"{x} moved.")
            loss.append(("This String value isn’t Copy.", f"{x} has a non-Copy type."))
            got = [(f"Rust drops the old value in {y} before replacing it.", f"old value in {y} dropped."),
                   receipt, (f"{y} now owns the replacement String (requires mut on {y}).",
                             f"{y} owns the replacement String (requires mut on {y}).")]
        else:
            continue
        lost = words(src, cue, loss)
        received = words(dst, cue, got)
        if lost and received:
            yield [sent, lost, received]


def arm_assignments(b):
    for i in b.kind["Assignment"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        data = route(b, i)
        if data:
            path, h, old = data
            if any(b.rows[q]["rule"] or b.reasons[q] for q in path):
                continue
            refs = only(captions(b, path, h, old))
            if refs:
                b.record(path, refs, "named assignment through the right-hand temporary", via=old)
