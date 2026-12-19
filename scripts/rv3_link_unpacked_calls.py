"""Fields of a call result transferred by destructuring assignment.

The compiler binds each field privately, then writes each destination
through a second temporary. Follow both relays. A visible result that
retains fields must also state which part moved out.
"""
from rv3_borrows import erased, mut_required
from rv3_link_branch_products import condition
from rv3_link_destructure import deliveries, landing
from rv3_link_destructured_fields import use
from rv3_link_patterns import path_to
from rv3_link_payloads import returned
from rv3_link_prepared_refs import clause
from rv3_link_result_fields import reaches, slot
from rv3_link_updates import dot
from rv3_literals import location
from rv3_observe import READS, only, quote
from rv3_paths import written_row
from rv3_products import field_of
from rv3_transfers import noncopy, tuple_fields


def named(b, c, i, name):
    """Resolve the member name and type on the actual returned struct."""
    callee = only(raw for raw in b.d.bodies.values() if raw["name"] == c.block["callee"])
    if not callee:
        return
    value = b.events[c.result]
    v = b.v[value["place"]["local"]]
    result = only(q for q in callee["events"] if q.get("aggregate") and q["place"] == dict(local=0, projection=[]))
    if not result or result["op"] != "Aggregate" or erased(result["type"]) != v["ty"]:
        return
    shape = result["aggregate"]
    if (shape["kind"] != "struct" or shape["destructor"] or shape["variant"] != 0
            or shape["arity"] != v.get("product_fields") or len(shape["fields"]) != shape["arity"]
            or not 0 <= i < shape["arity"] or shape["fields"][i] != name or shape["fields"].count(name) != 1
            or i in shape["constants"]):
        return
    read = only(q for q in callee["events"] if q["k"] in READS and q["at"] == result["at"]
                and q.get("op") == "Aggregate" and q["ordinal"] == i)
    if read and noncopy(read):
        return erased(read["type"])


def component(b, c, goal):
    n = goal.read
    read = b.events[n]
    l = read["place"]["local"]
    v = b.v[l]
    proj = read["place"]["projection"]
    ty = erased(read["type"])
    if (not noncopy(read) or not proj or not isinstance(proj[0], dict) or "field" not in proj[0]
            or not read["fields"] or not path_to(b, c.result, n) or not path_to(b, n, goal.final)
            or any(b.site(j) != b.site(n) or b.events[j]["type"] != read["type"]
                   or b.events[j]["repr"] != read["repr"] for j in goal.steps)
            or any(b.events[j]["fields"] or b.events[j]["place"]["projection"] for j in goal.steps[1:])):
        return
    for j in goal.steps[1::2]:
        e = b.events[j]
        dst = b.v[e["place"]["local"]]
        if (e["unsize_slice"] or e["successor"] is not None or dst["copy_type"]
                or dst["ty"] != ty or dst["needs_drop"] != e["repr"]["glue"]):
            return
    i = proj[0]["field"]
    field = read["fields"][0]
    if c.written[:4] == goal.initializer[:4]:
        part = slot(b, c, n)
        if not part or not reaches(b, c, n, i):
            return
        if field.isdecimal():
            pair = tuple_fields(v["ty"])
            if not pair or len(pair) != v["product_fields"] or pair[i] != ty:
                return
        elif named(b, c, i, field) != ty:
            return
        return part
    # An assignment like (s, _) = f().pair selects a tuple *inside*
    # one struct field. Both projections must agree with the expression.
    if (field.isdecimal() or len(proj) != 2 or len(read["fields"]) != 2
            or not b.reaches(c.result, n) or not only(h for h in b.d.hir["field"]
                if h[4] == b.owner and h[:4] == goal.initializer[:4]
                and h[6:10] == c.written[:4] and h[10] == field)):
        return
    outer = named(b, c, i, field)
    pair = outer and tuple_fields(outer)
    pos = read["fields"][1]
    if (pair and pos in ("0", "1") and proj[1] == dict(field=int(pos)) and pair[int(pos)] == ty):
        return i, field_of(field_of("", field), pos)


def transfer(t, cue, what, dest):
    return clause(t, cue, "[Tt]" + quote(f"his assignment moves {what} to {dest}."),
                  "[Mm]" + quote(f"ove {what} to {dest}."))


def temporary(b, c, n, h, part, what, dest):
    l = b.events[n]["place"]["local"]
    key = b.d.temp_bindings[h]
    if (key.start, key.stop, key.line) != c.written[:3]:
        return
    for t in b.participants[l]:
        m = t.m
        if (m.handle != h or not location(b, t, l) or not dot(b, n, m)
                or m.symbols != (m.column, "") or m.lane):
            continue
        text = part + c.target() + "’s result moved out."
        loss = [quote(text[0].upper() + text[1:]), quote("You can’t use the whole temporary.")]
        gone = clause(t, "", loss, loss)
        action = transfer(t, "", what, dest)
        if gone and action:
            yield [gone, action]


def captions(b, c, goal, part, handles):
    n, i = goal.read, goal.final
    what = part + "the result of " + c.target()
    span = tuple(b.site(i)["span"])
    for t, name in deliveries(b, goal):
        m = t.m
        if (not dot(b, i, m) or not use(b, m, span) or not mut_required(b, m, b.events[i]["place"])
                or m.symbols[0].partition("@")[0] != name or m.symbols[1]
                or not t.words[0] or not t.words[1]):
            continue
        cue = t.words[0][0][0]
        if (cue != t.words[1][0][0] or cue == "On this path, " or bool(m.lane) != bool(cue)
                or not all(condition(b, j, m, cue) for j in (c.result, n, i))):
            continue
        receive = clause(t, cue, quote(f"{name} receives {what}."),
                         "[Ss]" + quote(f"tore {what} in {name}."))
        if not receive:
            continue
        if handles:
            if not cue and len(handles) == 1:
                for hits in temporary(b, c, n, handles[0], part, what, name):
                    yield [receive, *hits]
        elif action := transfer(t, cue, what, name):
            yield [receive, action]


def complete(b, j, rows):
    """Require every non-Copy move, including the other side of a pair."""
    l = b.events[j]["place"]["local"]
    reads = {n for n in b.users[l] if b.events[n]["k"] in READS}
    moves = {g.read for g, *_ in rows}
    taken = {pos for _, pos, *_ in rows}
    if len(taken) != len(rows) or not moves <= reads:
        return False
    for n in reads - moves:
        # A separate copy of the other tuple component receives no
        # credit here. Check its identity before treating it as disjoint.
        e = b.events[n]
        c = returned(b, n)
        part = c and slot(b, c, n)
        pair = tuple_fields(b.v[l]["ty"])
        if (e["k"] != "Copy" or not part or c.result != j or part[0] in taken or not pair
                or part[0] >= len(pair) or erased(e["type"]) != pair[part[0]]):
            return False
        taken.add(part[0])
    return bool(rows[0][3]) or len(taken) == b.v[l].get("product_fields")


def unpacked_calls(b):
    groups = {}
    for i in b.kind["Assignment"]:
        g = landing(b, i)
        if not g or not (c := returned(b, g.read)):
            continue
        row = written_row(b, g.read)
        if (g.initializer[2] != row or g.initializer[3] != row or c.written[2:4] != (row, row)
                or b.events[c.result].get("callable") or c.site["span"] != c.site["callsite"]
                or not (part := component(b, c, g))):
            continue
        l = b.events[g.read]["place"]["local"]
        handles = [h for h, key in b.d.temp_bindings.items() if (key.body, key.local) == (b.body, l)]
        hits = only(captions(b, c, g, part[1], handles))
        if hits:
            groups.setdefault(c.result, []).append((g, part[0], hits, bool(handles)))
    for j, rows in groups.items():
        if not complete(b, j, rows):
            continue
        steps = [n for g, *_ in rows for n in g.steps]
        refs = [hit for _, _, hits, _ in rows for hit in hits]
        if len(steps) != len(set(steps)) or len({hits[0][0] for _, _, hits, _ in rows}) != len(rows):
            continue
        visible = rows[0][3]
        if not visible:
            steps.insert(0, j)
        if any(not b.rows[n]["rule"] and not b.reasons[n] for n in steps):
            b.record(steps, refs, "returned fields assigned through hidden pattern bindings",
                     via=[j] if visible else [])
