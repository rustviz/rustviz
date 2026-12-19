"""The variant receipt cannot cover an unnamed tuple with any unproved field."""
from dataclasses import replace

from observe_case import Trial, summary
from rv3_link_tuple_payloads import fields, tuple_payloads


def trial(name, owner, event):
    x = Trial(tuple_payloads, name, owner, event)
    b = x.b
    j, sent = x.claim[0]
    i = b.placements[b.reasons[event][0]]["via"][0]
    shape = b.events[i]["aggregate"]
    for pos in set([0, 1, len(x.claim[1]) - 2]):
        x.detach(pos)
    nr = x.claim[1][0][0]
    m = x.d.marks[nr]
    x.reject([(x.d.marks, nr, replace(m, role="fn"))], "role")
    x.reject([(x.d.marks, nr, replace(m, endpoints=(m.handle, m.handle)))], "wrong endpoints")
    x.reject([(x.d.hir, "initializer", [])], "not this binding")
    x.reject([(x.d.hir, "product_expr", [])], "not a written tuple")
    x.reject([(x.d.hir, "member_expr", [])], "no fields")
    if shape["fields"] == ["0"]:
        x.reject([(x.d.hir, "argument", [])], "wrong positional argument")
    x.change(i, "aggregate", dict(shape, name="Other"))
    x.change(i, "aggregate", dict(shape, fields=["other"]))
    x.change(i, "type", "bool")
    x.change(j, "aggregate", dict(b.events[j]["aggregate"], arity=9))
    x.change(j, "type", "bool")
    x.change(sent, "ordinal", 1)
    x.change(sent, "type", "bool")
    x.change(sent, "move_out", [])
    x.change(sent, "copy_type", not b.events[sent]["copy_type"])
    for n, _ in fields(b, j):
        if n is None:
            x.reject([(x.d.hir, "literal", [])], "unresolved constant slot")
            continue
        a = b.definition(n)
        x.change(n, "copy_type", not b.events[n]["copy_type"])
        x.change(n, "ordinal", 1 - b.events[n]["ordinal"])
        x.change(n, "move_out", [])
        x.change(a, "op", "Cast")
        x.reject([(b.site(a), "span", [1, 2])], "wrong field expression")
    x.wording("first field", "second field", 0)
    x.wording("variant", "branch", 0)
    return x


x = trial("aggregate_alias_1657", 5, 12)
x.change(3, "place", dict(local=0, projection=[]))
x.change(1, "kind", "fake")
x = trial("aggregate_alias_1657", 13, 14)
x.wording("Case payload", "Other payload")
x.wording("*b", "*a", 0)
x = trial("aggregate_reborrow_1657", 10, 9)
x.wording("from original", "from previous", 1)
x.wording("moved", "copied", 1)
x.change(4, "move_out", [])
x = trial("aggregate_operand_loans_1657", 18, 28)
x.wording("L26", "L25")
x.wording("flag is true", "flag is false", 0)
x = trial("aggregate_operand_loans_1657", 18, 47)
x.wording("else branch", "then arm")
x = trial("holder_tuple_literal_1459", 6, 12)
x.wording("requires mut on k", "requires mut on h")
x = trial("rv3_call_holders", 13, 10)
x.wording("second field", "third field")
x = trial("known_bugs/1750_mixed_arm_holder", 3, 14)
x.wording("cond is true", "cond is false", 0)
x = Trial(tuple_payloads, "known_bugs/1750_mixed_arm_holder", 3, 13)
x.wording("cond is true", "cond is false", 0)
x.detach(0)
x = Trial(tuple_payloads, "aggregate_alias_1657", 13, 12)
x.wording("second field", "first field")
x.detach(1)
summary()
