"""An owned struct with a field supplied by vec! or format!.

The root names the actual field and the macro. Its own field column
describes the transfer. Tie both to the same let and the same MIR
operand. The root receipt does not stand in for any sibling operand.
"""
from rv3_arguments import sole
from rv3_borrows import macro_call
from rv3_calls import call
from rv3_contact import column, field_at
from rv3_link_branch_products import record
from rv3_link_nested import producer
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored, initializer
from rv3_link_updates import dot, say
from rv3_link_vector_results import item_call
from rv3_members import position
from rv3_observe import only, quote
from rv3_receipts import article, inputs, stored
from rv3_transfers import noncopy


def operand(b, i, n):
    r = b.events[n]
    j = b.definition(n)
    if (j is None or not noncopy(r) or r["fields"] or b.site(n) != b.site(i)
            or sole(b, j) != n or not path_to(b, j, n)):
        return
    c = call(b, j)
    mac = macro_call(b, j)
    e = b.events[j]
    span = member(b, i, n)
    v = b.v[r["place"]["local"]]
    if (not c or c.result != j or not mac or mac[2] != span or e["place"] != r["place"]
            or e["type"] != r["type"] or v["ty"] != e["type"] or v["copy_type"]
            or not v["needs_drop"] or not e["repr"]["glue"]):
        return
    if mac[1] == "format":
        made = item_call(b, i, n, j, span)
        if made and made[0] == "format!":
            return j, made[0], made[1]
    elif (mac[1] == "vec" and b.d.source[slice(*span)].startswith(b"vec!") and producer(b, c) == "vec!"
          and e["callee"] in ("std::boxed::box_assume_init_into_vec_unsafe", "std::vec::Vec::<T>::new")):
        if not e["arity"] and b.d.source[slice(*span)] != b"vec![]":
            return
        return j, "vec!", list(c.args.values())


def receipts(b, i, n, j, fn):
    e = b.events[i]
    l = e["place"]["local"]
    shape = e["aggregate"]
    pos = b.events[n]["ordinal"]
    field = shape["fields"][pos]
    for t in b.participants[l]:
        m = t.m
        root = column(b, l, m)
        if (not root or m.column != root or not dot(b, i, m) or not stored(b, i, m)
                or not anchored(b, m) or m.symbols[0].partition("@")[0] != root or m.symbols[1]
                or not (init := initializer(b, i, m.binding)) or list(init[:2]) != b.site(i)["span"]
                or field_at(b.d.members[m.binding], (pos,)) != field):
            continue
        head = f"owns {article(shape['adt'])} with {field}"
        got = say(b, i, t, quote(f"{root} now {head} set by the {fn} expression."),
                  quote(f"{root} {head} from the {fn} expression."))
        if not got:
            continue
        name = root + "." + field
        for u in b.participants[l]:
            r = u.m
            if (r.binding != m.binding or r.column != name or m.lane != r.lane
                    or r.symbols[0] != m.symbols[0] + "." + field or r.symbols[1]
                    or position(b, i, [(i, pos)], r) != name or not all(dot(b, k, r) for k in (i, n, j))):
                continue
            if fn == "vec!":
                hit = say(b, j, u, quote(f"{name} now holds a value moved from vec!’s result."),
                          quote(f"{name} gets a value from vec! (moved)."))
            else:
                hit = say(b, j, u, quote(f"{name} now owns a String moved from format!’s result."),
                          quote(f"{name} gets a String from format! (moved)."))
            if hit and agreement(u, hit) == agreement(t, got):
                yield got, hit


def macro_fields(b):
    for i in b.kind["Assignment"]:
        e = b.events[i]
        shape = e.get("aggregate")
        p = e["place"]
        if (not shape or shape["kind"] != "struct" or shape["name"] != shape["adt"] or shape["variant"]
                or not b.root(p["local"]) or p["projection"] or b.v[p["local"]]["copy_type"]
                or e["successor"] is not None or e["unsize_slice"] or e["fields"]):
            continue
        for n in (inputs(b, i) or {}).values():
            if not (source := operand(b, i, n)):
                continue
            j, fn, via = source
            proof = only(receipts(b, i, n, j, fn))
            if proof:
                record(b, [i], list(proof), "owned struct initialized with a macro result", [j, n, *via])
                if fn == "vec!" and not b.events[j]["arity"]:
                    record(b, [j, n], list(proof), "empty vec result moved into the specified field", [i])
