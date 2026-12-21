"""Collect construction links only after checking the whole visible target.

A local match must not survive a conflicting extra sentence, another
path cue, or an unrelated unverified claim between a member transfer
and its owner. Never manufacture a citation for adjacent information.
"""
from collections import defaultdict

from rv3_placement import locations


class Window:
    def __init__(self, body):
        self.b = body
        self.pending = []
        self.used = defaultdict(set)

    def __getattr__(self, key):
        return getattr(self.b, key)

    def include(self, citations):
        for k, *spans in citations:
            for style, (start, width) in enumerate(spans):
                self.used[k, style].update(range(start, start + width))

    def record(self, indices, citations, reason, **placement):
        indices = tuple(dict.fromkeys(indices))
        if not locations(self.b, indices, citations, **placement):
            self.b.refused.append([indices, citations, reason])
            return
        self.include(citations)
        self.pending.append((indices, citations, reason, placement))

    def accounted(self, k):
        t = self.b.by_target[k]
        rest = []
        for style, seq in enumerate(t.words):
            if len(set(seq)) != len(seq):
                return False
            rest.append([word for j, word in enumerate(seq) if j not in self.used[k, style]])
        if len(rest[0]) != len(rest[1]):
            return False
        return all(aside(self, t, x, y) for x, y in zip(*rest, strict=True))

    def commit(self):
        if not self.pending:
            return
        for _, citations, _ in self.b.conclusions:
            self.include(citations)
        ok = {k: self.accounted(k) for k in {r[0] for _, refs, *_ in self.pending for r in refs}}
        for ids, refs, reason, placement in self.pending:
            if not all(ok[k] for k, *_ in refs):
                continue
            remaining = [n for n in ids if not self.b.rows[n]["rule"] and not self.b.reasons[n]]
            if remaining:
                via = [*placement.pop("via", ()), *(n for n in ids if n not in remaining)]
                self.b.record(remaining, refs, reason, via=via, **placement)


def aside(b, t, x, y):
    """Exhaustive non-construction adjuncts with matching subject and
    both exact forms. None of these sentences earns a link here.
    """
    if x[0] or y[0]:
        return False
    a, z = x[1], y[1]
    m = t.m
    name = m.symbols[0].partition("@")[0]
    if not name:
        return False
    if m.role == "fn":
        return (a == f"println! borrows {name}’s result immutably for formatting."
                and z == f"println! borrows {name}’s result immutably.")
    if (m.role != "dot" or not m.binding or m.binding.body != b.body
            or b.root(m.binding.local) != name):
        return False
    value = b.v[m.binding.local]
    if a == "This String value isn’t Copy.":
        return (z == f"{name} has a non-Copy type." and not value["copy_type"]
                and value["ty"] == "std::string::String")
    if a == f"{name} now holds an array.":
        return z == f"{name} holds an array." and value["ty"].startswith("[")
    for part in constants(b, t, name):
        subject = part.replace("the ", "The ", 1) if part.startswith("the ") else part
        if (a == f"{subject} now holds the assigned value." and z == f"{subject} gets its value."
                or a == f"{subject} receives a constant." and z == f"Store a constant in {part}."):
            return True
    return False


def constants(b, t, name):
    """Recognize a constant only at an operand of this exact product.
    A numeric suffix alone cannot distinguish an adjacent field or a
    field number that does not exist in this type.
    """
    from rv3_link_constructed_members import constructed, destination, literal_field, member, named_product
    from rv3_link_patterns import positional
    from rv3_transfers import using
    for ids, refs, _, place in b.pending:
        if not any(r[0] == t.target for r in refs):
            continue
        for i in place.get("via", ()):
            e = b.events[i]
            if e["k"] != "Assignment" or e["place"] != dict(local=t.m.binding.local, projection=[]):
                continue
            q = named_product(b, i)
            if not q and e["op"] == "Use":
                # The compiler may first materialize a replacement and
                # move it to this local following the prior destruction.
                read = using(b, i)
                if read is not None and read in ids and b.definition(read) in ids:
                    q = positional(b, b.definition(read))
            if not q:
                continue
            for slot in q.shape["constants"]:
                if dest := destination(q, slot, name):
                    yield dest
            for slot in q.operands:
                x = member(b, q, slot)
                dest = destination(q, slot, name)
                if x and dest and (leaf := literal_field(b, x)):
                    yield f"{dest}.{leaf[1]}"
                if not x or not dest or not constructed(b, x):
                    continue
                leaf = positional(b, x.writer)
                if (leaf and leaf.shape["kind"] == "struct" and leaf.shape["fields"] == ["0"]
                        and leaf.shape["constants"] == [0]):
                    yield f"the first field of {dest}" if dest.startswith("the ") else dest + ".0"
