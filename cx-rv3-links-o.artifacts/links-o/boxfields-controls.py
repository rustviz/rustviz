"""Drop flags, Box pointers and the complete retained field partition."""
from observe_case import Trial, only, replace, summary
from rv3_link_o_boxfields import run


def trial(program, owner, index):
    x = Trial(run, program, owner, index, expect="Box destructor and every retained field on separate dots")
    ids, marks, _ = x.claim
    site = ids[0]
    b = x.b
    e = b.events[site]
    slot = e["place"]["local"]
    assert len(ids) == len(marks) >= 2
    x.change(site, "replace", True)
    x.change(site, "drop_live", False)
    x.change(site, "tracked", False)
    x.change(site, "glue", False)
    x.change(site, "normal", [e["normal"][0], 1])
    x.change(site, "initialized", [])
    x.change(site, "absent", [e["place"]])
    x.reject([(x.raw["vars"][slot], "ty", "P")], "not Box")
    k = x.d.marks[marks[0][0]].binding
    x.reject([(x.d.hir, "definition", [r for r in x.d.hir["definition"] if r[:2] != (k.start, k.stop)])],
             "root definition")
    graph = {r["bb"]: r for r in x.raw["runtime_graph"]}
    box = only(r for r in graph.values() if r["at"] == e["at"] and r["op"] == "box" and not r["cleanup"])
    call = box["box"]
    x.reject([(box, "op", "call")], "other call")
    x.reject([(box, "at", [0, 0])], "different static owner")
    x.reject([(box, "targets", [box["bb"]])], "loop at destructor")
    x.reject([(call, "method", "T::drop")], "destructor identity")
    x.reject([(call, "place", {"local": 0, "projection": []})], "wrong Box")
    x.reject([(call, "receiver", slot)], "old receiver")
    x.reject([(call, "borrow", [box["bb"] + 1, 0])], "wrong borrow")
    for pos, (n, (target, *_)) in enumerate(zip(ids, marks, strict=True)):
        m = x.d.marks[target]
        x.detach(pos)
        x.reject([(x.d.marks, target, replace(m, role="call"))], "role")
        x.reject([(x.d.marks, target, replace(m, end=m.end + 1))], "extent")
        if not pos:
            x.wording("destructor", "constructor", pos)
            continue
        x.wording(m.column, m.column + "_other", pos)
        data = only(r for r in x.raw["runtime"] if r["runtime"] == b.events[n]["runtime"])
        if index == site:
            x.reject([(x.raw, "runtime", [r for r in x.raw["runtime"] if r != data])], "retained child missing")
        node = graph[data["runtime"][0]]
        x.reject([(node, "op", "goto")], "missing drop")
        x.reject([(node, "targets", box["targets"])], "bypass destructor")
        if len(ids) == 3 and pos == 1:
            x.reject([(node, "targets", [box["bb"]])], "skips sibling")
        x.reject([(data, "glue", False)], "no field glue")
        x.reject([(data, "fields", ["other"])], "field name")
        x.reject([(data, "pointer", None)], "no pointer")
        pointer = data["pointer"]
        step = only(pointer["path"])
        x.reject([(step, "op", "Copy")], "not extracted from Box")
        x.reject([(step, "at", [box["bb"], 0])], "late pointer")
        x.reject([(step["input"], "local", 0)], "different Box pointer")
        x.reject([(pointer["place"], "projection", ["deref"])], "wrong projection")
        x.reject([(data["place"], "projection", ["deref", {"field": 8}])], "wrong runtime field")
        if gate := data["guard"]:
            x.reject([(gate, "flag", slot)], "borrowed flag")
            x.reject([(graph[gate["switch"]], "flag", None)], "no flag")
            x.reject([(gate, "on", gate["off"])], "inverted drop decision")
            x.reject([(data, "guard", None)], "missing guard")
    return x


trial("box_field_move", 8, 14)
x = trial("box_field_move_branch", 7, 20)
x.wording("b.name", "b.tag", 1)
x.wording("b.tag", "b.name", 2)
trial("box_field_move_branch", 7, 29)
trial("box_payload_whole_move_898", 4, 356)
x = trial("box_list_while_let_2018", 6, 85)
x.wording("On each pass, ", "On this path, ", 0)
x.wording("On each pass, ", "", 1)
summary()
