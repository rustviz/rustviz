"""Break delivery and let-chain writes require both ends and the replacement path."""
from observe_case import Trial, replace, summary
from rv3_link_whole_writes import edge, issued, route, whole_writes


def trial(f, owner, put, mode, cue=None):
    # The inventory derives the referent event from the store.
    edit = dict(effect=None)

    def run(b):
        if edit["effect"]:
            i, changes = edit["effect"]
            b.events[i] = dict(b.events[i], **changes)
        whole_writes(b)

    t = Trial(run, f, owner, put)
    b = t.b
    path, h, src, label, heading, _ = route(b, put)
    n, a, j, k = path
    via = edge(b, a, k)
    d = via[0]
    assert path == t.claim[0][:4]
    for pos, (ix, *_) in enumerate(t.claim[1]):
        m = t.d.marks[ix]
        t.detach(pos)
        t.reject([(t.d.marks, ix, replace(m, role="call"))], "role")
        t.reject([(t.d.marks, ix, replace(m, symbols=("other", "")))], "symbols")
        if cue:
            assert cue in heading
            t.wording(cue, "another test", pos)
    t.wording("moved", "copied", 0)
    t.reject([(t.d.tokens, src.m.handle, set())], "missing input token")
    labels = ["operation", "use"]
    if mode in ("first", "replace"):
        labels += ["jump", "cycle"]
        t.reject([(t.d.hir, "exits", [])], "no exit")
        t.wording("value moved from", "borrow of", 1)
        if mode == "first":
            t.change(d, "absent", [])
            t.change(d, "drop_live", True)
            t.wording("a String", "an i32", 1)
        else:
            t.wording("requires mut", "no mut", 1)
            t.change(d, "initialized", [])
    else:
        labels += ["test", "leg", "block"]
        t.wording("from " + label + " to", "from " + label + " through", 1)
        if mode == "owner":
            t.wording("value moved from", "borrow of", 2)
        else:
            t.wording("r.name" if mode == "field" else ("*b" if mode == "box" else "*r"), "other", 2)
        if mode in ("field", "ref"):
            l = b.events[k]["place"]["local"]
            init, = [i for i in b.defs[l] if not b.events[i]["place"]["projection"]]
            loan = issued(b, init)
            t.change(loan, "kind", "Shared")
            t.change(loan, "store", dict(local=0, projection=[]))
            t.change(loan, "place", dict(local=0, projection=[]))
            t.wording("through r", "through z", 3)
            ref = t.claim[0][-1]
            assert b.events[ref]["k"] == "ReferentWrite"
            t.reject([(edit, "effect", (ref, dict(successor=[0, 0])))], "other successor")
            t.reject([(edit, "effect", (ref, dict(place=dict(local=0, projection=[]))))], "other referent")
            t.reject([(b.v[l], "immutable_ref", True)], "immutable base")
            labels.append("address")
            if mode == "field":
                labels.append("field")
                t.change(k, "fields", ["other"])
    for name in labels:
        t.reject([(t.d.hir, name, [])], "no " + name)
        t.reject([(t.d.hir, name, t.d.hir[name] * 2)], "ambiguous " + name)
    for i in path:
        t.change(i, "type", "Other")
        t.change(i, "op", "Cast")
        t.change(i, "place", dict(local=0, projection=[]))
        t.change(i, "repr", dict(glue=False, plain=True))
        if i in (n, j):
            t.change(i, "copy_type", True)
            t.change(i, "ordinal", 1)
            t.change(i, "move_out", [])
        else:
            t.change(i, "constant", True)
            t.change(i, "successor", [1, 0])
    t.change(d, "normal", [0, 0])
    t.change(d, "replace", False)
    t.change(d, "glue", False)
    t.change(d, "place", dict(local=0, projection=[]))
    if len(via) == 2:
        t.reject([(t.raw, "runtime", [])], "absent runtime")


trial("arm_join_boundaries_1966", 15, 21, "first", "flag is true")
trial("loop_break_value_receivers", 4, 7, "replace")
trial("loop_break_reassign_drop", 3, 60, "replace", "i == 3")
trial("loop_break_reassign_drop", 4, 60, "replace", "(i < 3) is false")
trial("edition2024/chain_assign_then_move_603", 4, 12, "owner", "matches Some")
trial("edition2024/if_let_chain_box_write", 3, 14, "box", "matches Some")
trial("edition2024/if_let_chain_deref_write", 3, 14, "ref", "matches Some")
trial("edition2024/if_let_chain_field_write", 5, 17, "field", "matches Some")
summary()
