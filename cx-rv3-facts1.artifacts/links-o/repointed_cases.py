"""Require silence if the product reverses the two last-use captions."""
import sys

from svg_replays import base, read
from rv3_link_o_repointed import pair, witnesses
from rv3_observe import only


def chronological():
    b = read(base / sys.argv[1], "nrfix2_twophase_repoint", 7)
    ns = [127, 138]
    l = b.events[127]["place"]["local"]
    assert b.root(l) == "p" and pair(b, *ns, l) and b.source(132) == "p = &mut d"
    assert b.reaches(124, 127) and not b.reaches(124, 138) and b.reaches(132, 138)
    t = only(t for t in b.participants[l] if t.m.line == 24 and t.m.role == "dot"
             and t.m.column == "p" and t.m.hit and "current reference in p." in t.m.words[0])
    order = []
    for seq, before, after, edit in zip(
        t.words, ("This is the last direct use of the reference in p.", "Last direct use of p."),
        ("This is the last direct use of the current reference in p.", "Last direct use of the current reference in p."),
        ("p receives a mutable reference to d.", "Store a mutable reference to d in p."), strict=True
    ):
        assert seq.count(("", before)) == seq.count(("", after)) == seq.count(("", edit)) == 1
        a, z = seq.index(("", before)), seq.index(("", after))
        order.append(a < z)
        if z < a:
            assert z < seq.index(("", edit)) < a
    if all(order):
        return True
    assert not any(order) and not list(witnesses(b, ns, l, 24))
    assert not any(b.reasons[n] or b.rows[n]["rule"] for n in ns)
    print("withheld both reversed p captions in both styles")
    return False
