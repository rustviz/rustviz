"""Mutate a compiler or attachment premise without touching the words."""
from observe_case import *
from rv3_closure_moves import fields, claims, inspect, repeated_panel


class Test:
    def __init__(self, stem, owner, kind, index, prefix=""):
        v = base / (prefix+sys.argv[1])
        d = self.d = rb.Drawing(v, v/(stem+".rs.z"))
        b = self.b = Body(d, d.bodies[owner], list(pointer_targets(d)))
        inspect(d)
        assert not d.issues, (stem, d.issues[:1])
        found = [(t, f, claim) for f in fields(b) for t in b.target
            if f.binding == t.m.binding for claim in claims(b, f, t.m)
                 if claim.kind == kind and claim.events[0] == index
                 and all(seq.count((claim.cue, word)) == 1
                         for seq, word in zip(t.words, (claim.explain, claim.brief), strict=True))]
        self.t, self.f, self.q = only(found)
        counts["positive"] += 1
        print(stem, owner, self.t.m.id, self.q, flush=True)

    def reject(self, container, key, value, label=None):
        before = container[key]
        assert before != value
        try:
            container[key] = value
            self.d.issues.clear()
            inspect(self.d)
            bad = {i["style"] for i in self.d.issues if i["issue"] == "capture transfer"
                   and i["mark"] == self.t.m.id and i["why"][1] in (self.q.explain, self.q.brief)}
            assert bad == {0,1}, (self.d.name, self.q, label, key, value, self.d.issues[:1])
            counts[label or key] += 1
        finally:
            container[key] = before

    def raw(self, i, outer=False):
        b = self.f.outer if outer else self.b
        raw = only(e for e in b.raw["events"] if e == b.events[i])
        assert raw
        return raw

    def event(self, i, **changes):
        raw = self.raw(i)
        for key, value in changes.items():
            self.reject(raw, key, value)

    def attach(self):
        m = self.t.m
        for prop, value in [("role","call"), ("column","other"), ("lane","99999.1"),
                            ("line",4321), ("end",4321), ("binding",None),
                            ("endpoints", ("none", None))]:
            self.reject(self.d.marks, self.t.target, replace(m, **{prop:value}), prop)
        self.reject(self.d.tokens, m.handle, set(), "token")
        self.reject(self.d.chosen, m.handle, replace(m.binding, body=-1), "binding")
        self.reject(self.b.v[1], "arg", False)
        self.reject(self.b.v[1], "ty", "another environment")
        if not self.b.v[1]["ref"]:
            self.reject(self.b.v[1], "closure", 0)
        build = self.f.outer.events[self.f.build]
        self.reject(build["aggregate"], "owner", 0)
        self.reject(build["aggregate"], "arity", 33)
        self.reject(self.b.v[1], "names", [])


def passed(file, body, read):
    a = Test(file, body, "argument", read)
    a.attach()
    b = a.b
    i, j, k = a.q.events
    start = b.events[i]
    a.event(i, type="()", place=dict(local=1,projection=[dict(field=47)]), ordinal=1,
            copy_type=not start["copy_type"], move_out=[] if start["move_out"] else [1])
    a.reject(b.site(i), "callsite", [0,1])
    a.event(j, type="()", constant=True, op="Cast")
    scratch = b.v[b.events[j]["place"]["local"]]
    a.reject(scratch,"ty","()")
    a.reject(scratch,"copy_type",not scratch["copy_type"])
    a.event(k, place=dict(local=b.events[j]["place"]["local"],projection=["deref"]),
            op="Aggregate", ordinal=0, type="()", copy_type=not start["copy_type"], move_out=[])
    a.event(a.q.via, callee="other", arity=42, successor=[0,0])
    data = b.blocks[b.events[k]["at"][0]]
    a.reject(data, "call_source", "OverloadedOperator")
    a.reject(data, "callee", "other")
    a.reject(data["arguments"][b.events[k]["ordinal"]-1], "span", [0,1], "other argument")
    return a


passed("clos1_capture_events", 5, 8)
passed("closure_whole_struct_capture", 8, 2)
passed("shapes/v13_s45_closure_returns_local", 4, 7)
a = passed("rv3_closure_review", 25, 7)
for test in [a, Test("rv3_closure_review", 25, "return", 5)]:
    sw = test.b.blocks[0]
    test.reject(sw, "tested", dict(local=1,projection=[]))
    test.reject(sw, "switch", [["0",1]])
    test.reject(sw, "otherwise", 2)
    test.event(2, place=dict(local=1,projection=[dict(field=1)]), copy_type=False)
    test.event(3, ordinal=1, op="Call")
    test.event(1, type="i32", op="Cast")

for stem, body, end in [("clos1_capture_events", 5, 14),
                        ("book/c13_02_fnonce_move_return", 4, 3),
                        ("closure_arg_move_captures", 11, 5)]:
    a = Test(stem, body, "empty on return", end)
    a.attach()
    a.reject(a.b.v[1], "drop_fields", [0,1])
    a.event(a.q.via, move_out=[], copy_type=True)
    a.event(end, replace=True, tracked=False, absent=[], initialized=[a.f.place])
    e = a.b.events[end]
    if e["arrivals"]:
        a.event(end, arrivals=[])
        for leg in e["arrivals"]:
            part = only(item for item in leg["parts"] if item["place"] == a.f.place)
            a.reject(part, "init", True)
            a.reject(part, "absent", False)
    a.reject(a.b.blocks[e["normal"][0]], "targets", [[0,0]], "not a return")

for stem in ["rv3_issues/1762_ref_valued_field_borrows",
             "combos/ed2024_move_closure_copy_field_leaves_noncopy_sibling"]:
    a = Test(stem, 9, "return", 2)
    a.attach()
    a.event(2, type="()", copy_type=False)
    a.event(1, type="()")
    a.reject(a.b.v[0], "ty", "()")
    f = a.f
    other = dict(local=f.binding.local, projection=[dict(field=1)])
    a.reject(a.d.members[f.binding], (0,), "other", "field name")
    if f.borrowed:
        # Shared loan of h.s into a private reference used by the aggregate.
        op = a.raw(1, outer=True)
        a.reject(op, "region", 123456)
        a.reject(op, "kind", "Mut")
        a.reject(a.raw(2, outer=True), "op", "CopyForDeref")
        a.reject(f.outer.v[3], "immutable_ref", False)
    else:
        op = a.raw(2, outer=True)
        a.reject(op, "copy_type", False)
        a.reject(op, "move_out", [1])
        a.reject(a.d.tokens, a.t.m.handle, {(f.binding.start,f.binding.stop)}, "no root use")
    a.reject(op, "place", other)
    a.reject(op, "fields", ["other"])

# A second surface on this row can show the same words only if its
# own call and the primary dot still agree.
a = Test("generated/seed97001_002622", 19, "return", 2, "generated-")
mirror = only(t for t in a.b.target if t.m.role == "call" and t.m.words == a.t.m.words)
assert mirror
dot = a.t
a.t = mirror
icon = only(x for x in a.d.panel.iter() if x.get("data-rv-id") == mirror.m.id)
for coord in "xy":
    a.reject(icon.attrib, coord, "9926", "different centre")
for t in [mirror, dot]:
    for prop, value in [("lane","99999.1"), ("line",4321), ("end",4321), ("hit",None),
                        ("endpoints", ("none", None)), ("column","other")]:
        if t is mirror and prop == "hit":
            # A hidden call cannot be a pointer target. Test the proof
            # directly too, even though no words can reach inspect().
            assert repeated_panel(a.f, t.m) == dot.m
            hidden = replace(t.m, hit=None)
            assert not repeated_panel(a.f, hidden)
            old = a.d.marks[t.target]
            try:
                a.d.marks[t.target] = hidden
                assert not any(u.target == t.target for u in pointer_targets(a.d))
                counts["hidden call"] += 1
            finally:
                a.d.marks[t.target] = old
            continue
        a.reject(a.d.marks, t.target, replace(t.m, **{prop:value}), "repeat "+prop)
a.reject(a.raw(214, outer=True), "kind", "Mut", "other borrow")
a.reject(a.raw(216, outer=True), "callee", "other", "other call")
a.reject(a.raw(217, outer=True), "move_out", [], "other input")
summary()
