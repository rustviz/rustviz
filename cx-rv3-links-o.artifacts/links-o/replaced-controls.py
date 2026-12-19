"""Every old-value claim is attached to the exact replacing instruction."""
from observe_case import Trial, only, replace, summary
from rv3_link_o_replaced import run, writer


def trial(file, body, n):
    a = Trial(run, file, body, n)
    b = a.b
    i = a.claim[0][0]
    e = b.events[i]
    p = e["place"]
    k = writer(b, i)
    w = b.events[k]
    a.detach(0)
    pos = a.claim[1][0][0]
    m = a.d.marks[pos]
    for change in (dict(role="line"), dict(endpoints=("other", None)), dict(end=m.end + 1)):
        a.reject([(a.d.marks, pos, replace(m, **change))], next(iter(change)))
    a.change(i, "normal", [e["normal"][0], 1])
    a.change(i, "replace", False)
    a.change(i, "glue", False)
    a.change(k, "place", dict(local=0, projection=[]))
    a.change(k, "successor", [0, 0])
    a.change(k, "repr", dict(w["repr"], glue=False))
    a.reject([(a.d.hir, "use", [])], "missing HIR use")
    a.reject([(a.d.hir, "operation", [])], "no assignment")
    a.reject([(b.site(i), "callsite", [0, 1])], "different callsite")
    a.reject([(b.site(k), "span", [0, 1])], "different assignment span")
    a.reject([(a.d.marks, pos, replace(m, words=[s + " " + s for s in m.words]))], "duplicate")
    if w["fields"]:
        a.change(k, "fields", ["other"])
        a.reject([(a.d.hir, "field", [])], "wrong HIR field")
    if len(a.claim[0]) == 2:
        event = b.events[a.claim[0][1]]
        data = only(r for r in a.raw["runtime"] if r["runtime"] == event["runtime"])
        step = only(x for x in a.raw["runtime_graph"] if x["bb"] == data["runtime"][0])
        a.reject([(a.raw["vars"][p["local"]], "ref", False)], "no referent write")
        a.change(i, "tracked", True)
        a.reject([(a.raw["vars"][p["local"]], "immutable_ref", True)], "shared reference")
        a.reject([(data, "place", dict(local=0, projection=[]))], "wrong runtime place")
        a.reject([(data, "fields", ["other"])], "wrong field")
        a.reject([(data, "guard", dict(flag=97))], "guarded")
        a.reject([(data, "type", "u32")], "wrong old type")
        a.reject([(data, "glue", False)], "no runtime glue")
        a.reject([(step, "op", "goto")], "erased runtime")
        a.wording(m.column, "other", 0)
    else:
        a.change(i, "tracked", False)
        a.change(i, "drop_live", False)
        a.change(i, "glue_paths", [])
        a.reject([(a.raw, "runtime_graph", [*a.raw["runtime_graph"],
                                            dict(bb=20001, at=e["at"], cleanup=False, op="call", targets=[])])],
                 "unexpected elaboration")
        if p["projection"]:
            a.change(i, "absent", [])
            a.change(i, "initialized", [p])
            a.change(i, "arrivals", [])
        else:
            a.change(i, "arrivals", [])
        a.wording("destructor", "constructor", 0)
    return a


a = trial("assign_unmodelled_place", 7, 4)
a.wording("self.name", "self.id", 0)
a = trial("combos/destr_assign_updates_disjoint_fields_through_mut_ref", 11, 53)
a.wording("p.a", "p.b", 0)
trial("field_write_through_local_ref", 9, 30)
trial("combos/destr_assign_into_moved_struct_fields", 6, 17).wording("p.a", "p.b", 0)
trial("box_contents_write_after_move_928", 3, 6).wording("*e", "e", 0)
a = trial("box_list_while_let_2018", 6, 62)
a.wording("On each pass, ", "On this path, ", 0)
a.wording("an Option", "a String", 0)
trial("combos/fsm_loop_consume_and_reinit_state", 13, 43)
summary()
