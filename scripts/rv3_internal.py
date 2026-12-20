"""Compiler-generated slots covered by the 2026-12-19 carve-out amendments.

Use raw operations and their consumers. A producer and an operand at
one point remain distinct. No word, drawing evidence or prior coverage
status is available here.
"""
from collections import defaultdict

from rv3_inventory import loc, macro_chain


def only(items):
    it = iter(items)
    value = next(it, None)
    return value if next(it, None) is None else None


def whole(slot):
    return dict(local=slot, projection=[])


def prior(a, b):
    return a["at"][0] == b["at"][0] and a["at"][1] < b["at"][1]


class Adjustments:
    def __init__(self, body, rows, writers, users, outputs, issues, tuples, payloads, stage_reads, internal_loans, internal):
        self.body = body
        self.v = body["vars"]
        self.blocks = body["blocks"]
        self.sites = body["sites"]
        self.writers = writers
        self.users = users
        self.outputs = outputs
        self.issues = issues
        self.tuples = tuples
        self.payloads = payloads
        self.at = defaultdict(list)
        for e in rows:
            if e.get("at") is not None:
                self.at[loc(e["at"])].append(e)
        self.const = self.unique_records("const_refs")
        self.arrays = self.unique_records("shared_array_coercions")
        self.extra = {}
        if any(v.get("resume") for v in self.v):
            for block in self.blocks:
                if block.get("lang") == "FuturePoll" and (poll := outputs.get(loc(block["end"]))):
                    self.polling(poll)
        self.internal = internal
        self.vec = self.unique_records("vec_storage")
        self.inputs = self.unique_records("constant_inputs")
        self.skipped = {}
        if any(v.get("skip") for v in self.v):
            for e in outputs.values():
                if e.get("op") == "Aggregate":
                    self.hidden_tuple(e)
                elif e.get("op") == "Ref" and e.get("auto_ref"):
                    self.hidden_receiver(e)
        for slot, choice in self.payloads.items():
            self.question(slot, choice, stage_reads, internal_loans)

    def unique_records(self, key):
        records = defaultdict(list)
        for x in self.body.get(key, ()):
            records[loc(x["at"])].append(x)
        return {at: only(values) for at, values in records.items()}

    def private(self, l):
        if not 0 < l < len(self.v):
            return False
        v = self.v[l]
        return not (v["arg"] or v["static"] or v["user"] or v.get("names")
                    or v.get("guard_ref") or v.get("skip"))

    def definition(self, l):
        p = only(self.writers[l])
        if p is not None and self.outputs[p]["place"] == whole(l):
            return self.outputs[p]

    def reads(self, at):
        return [x for x in self.at[at] if x["k"] in ("Copy", "Move")]

    def single_use(self, l):
        p = only(self.users[l])
        if p is None:
            return None
        return only(x for x in self.at[p] if x["place"]["local"] == l
                    and x["k"] in ("Copy", "Move", "Borrow", "Reservation"))

    def reference(self, l, shared=True):
        return (self.private(l) and self.v[l]["ref"] and not self.v[l]["needs_drop"]
                and self.v[l]["immutable_ref"] == shared)

    def constant_ref(self, e):
        """The actual operand must be a promoted reference or a literal.
        In particular a MIR constant used to address a static is ineligible.
        """
        if (not e or e["k"] != "Assignment" or e["op"] != "Use" or not e["constant"]
                or e["place"]["projection"] or not self.private(e["place"]["local"])):
            return None
        info = self.const.get(loc(e["at"]))
        if info and not info["static"] and info["place"] == e["place"]:
            if info["origin"] in ("value", "promoted"):
                return info["origin"]

    def shared_source(self, out, *, auto=False):
        if not out or out["op"] != "Ref" or (auto and not out.get("auto_ref")):
            return None
        issue = self.issues.get(loc(out["at"]))
        if (not issue or issue["k"] != "Borrow" or issue["kind"] != "Shared"
                or issue["loan"] is not None or issue["store"] != out["place"]
                or issue["place"]["projection"] != ["deref"]
                or any(v["at"] == issue["at"] for v in self.body["loans"])):
            return None
        src = issue["place"]["local"]
        if self.reference(src) and self.single_use(src) == issue:
            source = self.definition(src)
            if (source and prior(source, out)
                    and self.sites[loc(source["at"])]["span"] == self.sites[loc(out["at"])]["span"]):
                return source

    def literal_argument(self, use):
        """A closure call packs adjusted arguments in one private tuple.
        Exempt only the extra forwarding of a literal into that tuple.
        """
        if (use["k"] != "Move" or use["op"] not in ("Aggregate", "Use")
                or not use["copy_type"] or use["place"]["projection"]):
            return None
        slot = use["place"]["local"]
        if not self.reference(slot) or self.single_use(slot) != use:
            return None
        assignment = self.definition(slot)
        if not assignment or not prior(assignment, use):
            return None
        first = self.shared_source(assignment, auto=True)
        if not self.constant_ref(self.shared_source(first, auto=True)):
            return None
        at = loc(use["at"])
        dst = self.outputs.get(at)
        if not dst or dst["k"] != "Assignment" or dst["op"] != use["op"]:
            return None
        to = dst["place"]["local"]
        if use["op"] == "Aggregate" and to in self.tuples and self.private(to):
            packed = self.single_use(to)
            if (packed and packed["k"] == "Move" and packed["op"] == "Call"
                    and packed["place"] == whole(to) and packed["ordinal"] == 2
                    and (dst.get("aggregate") or {}).get("kind") == "tuple"
                    and 0 <= use["ordinal"] < dst["aggregate"]["arity"]):
                return "C8", "adjusted literal reference packed for rust-call at " + loc(packed["at"])
        if (use["op"] == "Use" and self.reads(at) == [use] and dst["place"]["projection"] == ["deref"]
                and self.v[to]["ref"] and not self.v[to]["immutable_ref"] and not self.private(to)
                and any(q["k"] == "ReferentWrite" and q["place"] == dst["place"] for q in self.at[at])):
            return "C3", "literal reference forwarded to an independently required indirect write at " + at

    def slice_argument(self, e, l):
        if (e["k"] not in ("Move", "Assignment") or e["place"]["projection"]
                or not self.reference(l)):
            return None
        cast = self.definition(l)
        if not cast or cast["op"] != "Cast" or not cast.get("unsize_ref"):
            return None
        at = loc(cast["at"])
        types = self.arrays.get(at)
        take = only(self.reads(at))
        if (not types or not take or take["k"] != "Move" or take["op"] != "Cast"
                or not take["copy_type"] or take["place"] != types["source"] or take["ordinal"] != 0
                or take["place"]["projection"] or types["place"] != cast["place"]):
            return None
        src = take["place"]["local"]
        if not self.reference(src) or self.single_use(src) != take:
            return None
        ref = self.definition(src)
        if (not self.constant_ref(self.shared_source(ref, auto=True)) or not prior(ref, cast)
                or self.sites[loc(ref["at"])]["span"] != self.sites[at]["span"]):
            return None
        use = self.single_use(l)
        if (not use or use["k"] != "Move" or use["op"] != "Call" or not use["copy_type"]
                or use["place"] != cast["place"] or not prior(cast, use)):
            return None
        block = self.blocks[use["at"][0]]
        args = block.get("arguments", ())
        call = self.outputs.get(loc(use["at"]))
        if (not call or call["k"] != "CallResult" or block["end"] != use["at"]
                or not 0 < use["ordinal"] <= len(args)
                or args[use["ordinal"]-1]["span"] != self.sites[at]["span"]):
            return None
        if e == cast:
            return "C3", "literal array reference adjusted to slice for argument at " + loc(use["at"])
        # Only the immediate compiler transfer, never a reference
        # returned to the caller or a named recipient.
        to = call["place"]["local"]
        if e == use and self.private(to) and not self.v[to]["ref"] and not call["place"]["projection"]:
            return "C3", "private slice argument from literal array coercion at " + at

    def literal_store(self, e, l):
        """Staging stores only. An issued loan, subsequent transfer or
        dereferenced destination at this same location is a separate row.
        """
        if (e["k"] != "Assignment" or e["op"] not in ("Use","Ref")
                or not self.private(l) or e["place"] != whole(l) or not self.v[l]["ref"]):
            return None
        at = loc(e["at"])
        use = self.single_use(l)
        if not use:
            return None
        point = loc(use["at"])
        sink = self.outputs.get(point)
        if not sink:
            return None
        if self.reference(l):
            if len(self.writers[l]) > 1:
                # Each edge into the merge must supply this exact slot
                # with a literal. Reject a path carrying another value.
                if (use["k"] != "Borrow" or use["place"] != whole(l)
                        or use["kind"] != "Shared" or use["store"] != sink["place"]
                        or sink["op"] != "Ref" or not self.sites[point]["macros"]
                        or not self.reference(sink["place"]["local"])):
                    return None
                inputs = [self.outputs[p] for p in self.writers[l]]
                origins = {x["at"][0] for x in inputs}
                join = use["at"][0]
                edges = {bb for bb,data in enumerate(self.blocks) if [join,0] in data["targets"]}
                if (len(origins) != len(inputs) or origins != edges
                        or any(self.blocks[k]["targets"] != [[join,0]] for k in origins)):
                    return None
                if all(q["place"] == whole(l)
                       and (self.constant_ref(q) or self.constant_ref(self.shared_source(q)))
                       for q in inputs):
                    return "C3", "only literal references merge into a macro operand at " + point
            elif prior(e, use):
                origin = self.constant_ref(self.shared_source(e))
                if not origin:
                    return None
                if (use["k"] == "Move" and use["op"] == "Aggregate" and use["copy_type"]
                        and use["place"] == whole(l) and self.sites[point]["macros"]
                        and (sink.get("aggregate") or {}).get("kind") == "array"
                        and self.private(sink["place"]["local"])):
                    return "C3", "private literal reference staged for a macro array at " + point
                if (origin == "promoted" and use["k"] == "Borrow" and use["kind"] == "Shared"
                        and use["place"] == dict(local=l, projection=["deref"])
                        and not use["store"]["projection"] and self.v[use["store"]["local"]]["user"]
                        and use["store"] == sink["place"] and sink["op"] == "Ref"
                        and self.sites[at]["span"] == self.sites[point]["span"]):
                    return "C3", "private address of a promoted constant before the named reborrow at " + point
        if (self.reference(l, shared=False) and prior(e, use) and self.definition(l) == e
                and use["k"] in ("Borrow","Reservation") and use["place"] == dict(local=l, projection=["deref"])
                and use["store"] == sink["place"] and not sink["place"]["projection"]
                and sink.get("auto_ref") and sink["op"] == "Ref"
                and self.reference(sink["place"]["local"], shared=False)):
            if self.constant_ref(e) == "promoted":
                return "C3", "promoted literal slot before a separate mutable reborrow at " + point
            issue = self.issues.get(at)
            if (not issue or not e.get("auto_ref") or issue["k"] != "Borrow"
                    or issue["kind"] != "Mut { kind: Default }" or issue["store"] != e["place"]
                    or issue["place"]["projection"] or use["k"] != "Reservation"):
                return None
            operand = issue["place"]["local"]
            value = self.definition(operand)
            if (self.private(operand) and self.single_use(operand) == issue and value
                    and prior(value,e) and value["op"] == "Use" and value["constant"]
                    and value.get("repr") == dict(plain=True,glue=False) and self.v[operand]["copy_type"]
                    and not self.v[operand]["ref"] and not self.v[operand]["needs_drop"]):
                return "C3", "address of an anonymous literal before reservation at " + point

    def normal_targets(self, bb):
        return [tuple(t) for t in self.blocks[bb]["targets"] if not self.blocks[t[0]]["cleanup"]]

    def interval(self, start, end):
        """A unique normal path with no entry between the two points."""
        first, last = start["at"][0], end["at"][0]
        if first == last:
            return None
        path = []
        visited = set()
        current = first
        while current != last:
            if current in visited or not self.blocks[current]["real"] or self.blocks[current]["cleanup"]:
                return None
            visited.add(current)
            path.append(current)
            nxt = only(self.normal_targets(current))
            if nxt is None or nxt[1] != 0:
                return None
            dest = nxt[0]
            entries = {j for j, block in enumerate(self.blocks) if block["real"] and not block["cleanup"]
                       and any(t[0] == dest for t in block["targets"])}
            if dest == 0 or entries != {current}:
                return None
            current = dest
        return path + [last]

    def later_argument(self, start, end, args):
        chain = self.interval(start, end)
        if not chain:
            return False
        for operand in self.reads(loc(end["at"])):
            n = operand["ordinal"]
            if (operand["op"] != "Call" or not end["ordinal"] < n <= len(args)
                    or operand["place"]["projection"]):
                continue
            written = self.definition(operand["place"]["local"])
            if not written or written["at"][0] not in chain:
                continue
            if (written["at"][0] == chain[0] and not prior(start, written)
                    or written["at"][0] == chain[-1] and not prior(written, end)):
                continue
            # This later input really was evaluated during the
            # reservation. No inference from adjacent source lines.
            a,z = args[n-1]["callsite"]
            x,y = self.sites[loc(written["at"])]["callsite"]
            if a <= x < y <= z:
                return True
        return False

    def deferred_autoref(self, e, l):
        """Only the move of the additional adjustment, not the argument
        borrow, its reservation or activation, or the called operation.
        """
        if (e["k"] != "Move" or e["op"] != "Call" or e["place"] != whole(l)
                or not self.private(l) or self.single_use(l) != e):
            return None
        bb = e["at"][0]
        block = self.blocks[bb]
        args = block.get("arguments", ())
        n = e["ordinal"]
        if (not 0 < n < len(args) or not block.get("callee")
                or block["end"] != e["at"] or block.get("call_source") != "Normal"):
            return None
        out = self.definition(l)
        if not out or out["op"] != "Ref" or not out.get("auto_ref") or out["at"][0] == bb:
            return None
        at = loc(out["at"])
        adj = self.issues.get(at)
        if (not adj or adj["store"] != e["place"] or adj["place"]["projection"] != ["deref"]
                or self.sites[at]["span"] != args[n-1]["span"]):
            return None
        source = adj["place"]["local"]
        shared = adj["kind"] == "Shared"
        if (not self.reference(source, shared) or not self.reference(l, shared)
                or self.single_use(source) != adj):
            return None
        orig = self.definition(source)
        if (not orig or orig["op"] != "Ref" or not prior(orig, out)
                or self.sites[loc(orig["at"])]["span"] != args[n-1]["span"]):
            return None
        external = self.issues.get(loc(orig["at"]))
        if not external or external["k"] != "Borrow" or external["store"] != orig["place"]:
            return None
        loan = adj["loan"]
        if shared:
            if (adj["k"] != "Borrow" or loan is not None or adj["region"] is None
                    or any(x["at"] == adj["at"] for x in self.body["loans"])):
                return None
        else:
            if (adj["k"] != "Reservation" or adj["kind"] != "Mut { kind: TwoPhaseBorrow }"
                    or loan is None or not 0 <= loan < len(self.body["loans"])):
                return None
            proof = self.body["loans"][loan]
            if (any(proof[key] != adj[key] for key in ("place","store","kind","loan","at"))
                    or proof.get("activate") != e["at"]
                    or not any(x["k"] == "Activation" and x["loan"] == loan
                               and x["place"] == adj["place"] for x in self.at[loc(e["at"])])):
                return None
        # Any continuation of this loan on normal return is still
        # ambiguous. A diverging call has no normal outgoing edge.
        targets = self.normal_targets(bb)
        result = self.outputs.get(loc(e["at"]))
        if targets:
            if (not result or result["k"] != "CallResult" or not result.get("successor")
                    or targets != [tuple(result["successor"])]):
                return None
        elif result or "panic" not in block or block["targets"] != block["checked_targets"]:
            return None
        for target in targets:
            if not any(x["k"] == "LoanEnd" and x["place"] == adj["place"]
                       and x["loan"] == loan and tuple(x["successor"]) == target
                       and (loan is not None or (x["issue"] == adj["at"] and x["region"] == adj["region"]))
                       for x in self.at[loc(e["at"])]):
                return None
        if self.later_argument(out, e, args):
            return "C8", "private adjustment forwarded across argument evaluation from " + at

    def plain(self, slot):
        v = self.v[slot]
        return v["copy_type"] and not v["ref"] and not v["needs_drop"]

    def normal_call(self, e, lang, sugar):
        block = self.blocks[e["at"][0]]
        successors = self.normal_targets(e["at"][0])
        return (e["k"] == "CallResult" and e["op"] == "Call" and e["arity"] == 1
                and block.get("call_source") == "Normal" and block.get("lang") in lang
                and block["end"] == e["at"] and block["real"] and not block["cleanup"]
                and len(block.get("arguments", ())) == 1 and e["callee"] == block["callee"]
                and e.get("successor") and successors == [tuple(e["successor"])]
                and sugar in self.sites[loc(e["at"])]["lowering"])

    def edge(self, origin, dest):
        # Exclude false edges (for borrow checking only), and joins
        # reached from a different arm.
        return (self.blocks[dest]["real"] and not self.blocks[dest]["cleanup"]
                and dest != 0 and [j for j, other in enumerate(self.blocks)
                                    if other["real"] and not other["cleanup"]
                                    and [dest, 0] in other["targets"]] == [origin])

    def question_edge(self, read, branch):
        """The discriminant of this Try::branch result must select this
        arm. Check the actual tag for the variant that was projected.
        """
        src = read["place"]["local"]
        out = self.definition(src)
        if (not self.private(src) or not out or not self.normal_call(
                out, {"TryBranch"}, "Desugaring(QuestionMark)")):
            return False
        switch, pos = out["successor"]
        block = self.blocks[switch]
        test = block.get("tested")
        if (pos or not self.edge(out["at"][0], switch) or not test
                or test["projection"] or not self.private(test["local"])):
            return False
        discr = self.definition(test["local"])
        choice = self.single_use(test["local"])
        if (not discr or discr["op"] != "Discriminant" or discr["input"] != out["place"]
                or not choice or choice["k"] != "Move" or choice["op"] != "SwitchInt"
                or choice["place"] != test or choice["at"] != block["end"] or not prior(discr, choice)):
            return False
        variants = discr["variants"] or ()
        arms = block.get("switch", ())
        if (len(variants) != 2 or len(arms) != 2 or len({dest for tag, dest in arms}) != 2
                or {tag for tag, dest in arms} != {v["tag"] for v in variants}
                or {v["index"] for v in variants} != {0, 1}
                or any([dest, 0] not in block["targets"] for tag, dest in arms)):
            return False
        variant = only(x for x in variants if x["index"] == branch)
        dest = only(k for tag,k in arms if tag == variant["tag"])
        if (variant["arity"] != 1 or variant["destructor"] or dest is None
                or dest in block["invalid"] or not self.edge(switch, dest)):
            return False
        target = read["at"][0]
        if dest == target:
            return True
        # A Break arm can enter through an empty FalseEdge block.
        entry = self.blocks[dest]
        return (branch == 1 and entry["end"] == [dest, 0] and entry["targets"] == [[target, 0]]
                and self.edge(dest, target))

    def value_use(self, slot):
        """One value use. A moved residual can also have vacuous MIR
        Drop sites, independently checked for C7 and never excluded here.
        """
        values = []
        for at in self.users[slot]:
            u = only(x for x in self.at[at] if x["place"]["local"] == slot and
                     x["k"] in ("Copy", "Move", "Borrow", "Reservation", "FakeLoan", "DropSite"))
            if u is None or u["place"] != whole(slot):
                return None
            if u["k"] != "DropSite":
                values.append(u)
            elif u["initialized"] or u["drop_live"] or u["place"] not in u["absent"]:
                return None
        return only(values)

    def question(self, slot, branch, stage_reads, internal_loans):
        first = self.definition(slot)
        v = self.v[slot]
        if (not first or first["op"] != "Use" or first["constant"] or v["arg"]
                or v["static"] or v["ref"] or v.get("skip") or not v["user"]):
            return
        read = only(self.reads(loc(first["at"])))
        if (not read or read["op"] != "Use" or read["ordinal"] != 0 or read["type"] != v["ty"]
                or read["place"]["projection"] != [{"downcast": branch}, {"field": 0}]
                or not self.question_edge(read, branch)):
            return
        use = self.value_use(slot)
        if (not use or use["k"] != read["k"] or use["op"] != "Use"
                or use["ordinal"] != 0 or not prior(first, use)):
            return
        p = loc(use["at"])
        out = self.outputs.get(p)
        if (not out or out["op"] != "Use" or out["constant"] or self.reads(p) != [use]
                or not self.private(dst := out["place"]["local"]) or self.definition(dst) != out
                or first["type"] != out["type"] or out["type"] != use["type"]
                or use["type"] != read["type"] or self.v[dst]["ref"]):
            return
        plain = (self.plain(slot) and self.plain(dst) and read["k"] == "Copy"
                 and read["copy_type"] and use["copy_type"] and
                 all(x["repr"] == dict(plain=True, glue=False) for x in (first, read, use, out)))
        if branch == 1:
            self.residual(read, use, out, dst, plain)
        elif plain and p in stage_reads:
            self.extra[id(read)] = "Continue payload copied before built-in operator staging at " + p
        elif plain and self.internal_result(out, dst, internal_loans):
            for x in (out, use):
                self.extra[id(x)] = "private plain Copy forwarded from Continue at " + loc(read["at"])

    def internal_result(self, out, dst, internal_loans):
        if not self.users[dst]:
            return True
        use = self.single_use(dst)
        if not use or use["place"] != whole(dst) or not prior(out, use):
            return False
        block = self.blocks[use["at"][0]]
        if use["k"] == "Move" and use["op"] == "SwitchInt" and use["copy_type"]:
            return use["at"] == block["end"] and block.get("tested") == use["place"]
        return (use["k"] == "Borrow" and use["kind"] == "Shared" and use["loan"] in internal_loans
                and any(x.startswith("Desugaring(FormatLiteral ") for x in self.sites[loc(use["at"])]["lowering"]))

    def residual(self, read, use, out, dst, plain):
        call_arg = self.value_use(dst)
        sugar = "Desugaring(QuestionMark)"
        if (not call_arg or call_arg["k"] != "Move" or call_arg["op"] != "Call"
                or call_arg["ordinal"] != 1 or not prior(out, call_arg)
                or call_arg["type"] != out["type"] or use["copy_type"] != call_arg["copy_type"]
                or any(sugar not in self.sites[loc(x["at"])]["lowering"] for x in (read, out))):
            return
        at = loc(call_arg["at"])
        call = self.outputs.get(at)
        if (not call or self.reads(at) != [call_arg] or
                not self.normal_call(call, {"FromResidual", "ResidualIntoTryType"}, sugar)):
            return
        if plain:
            self.extra[id(read)] = "plain Break payload copied before residual conversion at " + at
        elif read["k"] != "Move" or read["copy_type"] or use["copy_type"]:
            return
        # No exclusion for the nontrivial payload itself, its move
        # from Break, the resulting conversion, or its destination.
        self.extra[id(call_arg)] = "private residual passed to compiler conversion from " + loc(out["at"])

    def try_output(self, e, l):
        if (not self.private(l) or e["place"] != whole(l) or not self.plain(l)
                or e["ordinal"] != 1 or not e["copy_type"] or self.single_use(l) != e):
            return None
        at = loc(e["at"])
        out = self.outputs.get(at)
        made = self.definition(l)
        sugar = "Desugaring(TryBlock)"
        if (out and made and self.normal_call(out, {"FromOutput"}, sugar) and prior(made, e)
                and made["op"] == "Aggregate" and made["unit"] and not made["unit_literal"]
                and made["aggregate"] == dict(arity=0, kind="tuple", constants=[])
                and sugar in self.sites[loc(made["at"])]["lowering"] and self.reads(at) == [e]):
            return "C8", "generated unit argument of try block success at " + at

    def skipped_binding(self, l):
        v = self.v[l]
        return (l and v.get("skip") and v.get("pattern") and v["user"] and not v["arg"]
                and not v["static"] and not v["ref"] and len(v.get("names", ())) == 1
                and v["names"][0]["place"] == whole(l))

    def hidden_receiver(self, out):
        """An extra receiver slot must serve only a skipped binding.
        Require a constant second operand, an unused unit result and
        a two-phase reservation activated and released at this call.
        """
        l = out["place"]["local"]
        if not self.reference(l, shared=False) or self.definition(l) != out:
            return
        issue = self.issues.get(loc(out["at"]))
        if (not issue or issue["k"] != "Reservation" or issue["store"] != whole(l)
                or issue["kind"] != "Mut { kind: TwoPhaseBorrow }" or issue["place"]["projection"]
                or not self.skipped_binding(src := issue["place"]["local"])):
            return
        use = self.single_use(l)
        if (not use or use["k"] != "Move" or use["op"] != "Call" or use["ordinal"] != 1
                or not prior(out, use) or use["place"] != whole(l)):
            return
        p = loc(use["at"])
        block = self.blocks[use["at"][0]]
        result = self.outputs.get(p)
        if (not result or result["k"] != "CallResult" or not result["unit"] or result["arity"] != 2
                or not self.private(dst := result["place"]["local"]) or self.definition(dst) != result
                or self.users[dst] or self.reads(p) != [use] or len(block.get("arguments", ())) != 2
                or not block.get("method") or block.get("call_source") != "Normal"
                or block["end"] != use["at"] or not result.get("successor")
                or self.normal_targets(use["at"][0]) != [tuple(result["successor"])]
                or block["arguments"][0]["span"] != self.sites[loc(out["at"])]["span"]
                or self.v[src]["ty"] != "std::string::String"
                or result["callee"] != block["callee"] or result["callee"] != "std::string::String::push"):
            return
        if self.inputs.get(p) != dict(at=use["at"], ordinal=2, type="char"):
            return
        loan = issue["loan"]
        if loan is None or not 0 <= loan < len(self.body["loans"]):
            return
        proof = self.body["loans"][loan]
        if (any(proof[key] != issue[key] for key in ("place", "store", "kind", "loan", "at"))
                or proof["activate"] != use["at"]):
            return
        events = [x for x in self.at[p] if x["place"] == issue["place"] and x.get("loan") == loan]
        if (any(x["k"] == "Activation" for x in events) and
                any(x["k"] == "LoanEnd" and not x["imaginary"] and x["successor"] == result["successor"]
                    for x in events)):
            for x in (out, use):
                self.skipped[id(x)] = "private receiver of a mutation of a skipped binding at " + p

    def tuple_uses(self, l):
        """Account for all operands including projections. Keep drop
        sites and every runtime drop as separate obligations.
        """
        if any(e["place"]["local"] == l and not e["cleanup"] for e in self.body["runtime"]):
            return []
        uses = []
        for p in self.users[l]:
            x = only(e for e in self.at[p] if e["place"]["local"] == l and e["k"]
                     in ("Move", "Copy", "Borrow", "Reservation", "FakeLoan", "DropSite"))
            if not x:
                return []
            if x["k"] == "DropSite" and x["place"] == whole(l) and not x["replace"]:
                continue
            if x["k"] != "Move":
                return []
            uses.append(x)
        return uses

    def hidden_tuple(self, out):
        l = out["place"]["local"]
        if (out["aggregate"] != dict(kind="tuple", arity=2, constants=[])
                or not self.private(l) or self.definition(l) != out or self.v[l].get("product_fields") != 2):
            return
        at = loc(out["at"])
        inputs = self.reads(at)
        moves = self.tuple_uses(l)
        if len(inputs) != 2 or len(moves) != 2:
            return
        calls = []
        bindings = []
        for ordinal in range(2):
            arg = only(e for e in inputs if e["ordinal"] == ordinal)
            take = only(e for e in moves if e["place"]["projection"] == [{"field": ordinal}])
            if (not arg or arg["k"] != "Move" or arg["op"] != "Aggregate" or arg["place"]["projection"]
                    or not self.private(src := arg["place"]["local"]) or self.tuple_uses(src) != [arg]
                    or not take or take["op"] != "Use" or take["ordinal"] != 0):
                return
            call = self.definition(src)
            if (not call or call["k"] != "CallResult" or call["arity"] != 1
                    or call["callee"] != "std::convert::From::from" or call["type"] != "std::string::String"
                    or call["type"] != arg["type"] or arg["type"] != take["type"]
                    or self.reads(loc(call["at"]))):
                return
            const = self.inputs.get(loc(call["at"]))
            if not const or const["ordinal"] != 1 or const["type"] != "&str":
                return
            block = self.blocks[call["at"][0]]
            if (block["end"] != call["at"] or block.get("callee") != call["callee"]
                    or block.get("call_source") != "Normal" or len(block.get("arguments", ())) != 1
                    or not call["successor"] or self.normal_targets(call["at"][0]) != [tuple(call["successor"])]):
                return
            p = loc(take["at"])
            dst = self.outputs.get(p)
            if (not dst or dst["op"] != "Use" or self.reads(p) != [take] or dst["type"] != take["type"]
                    or not self.skipped_binding(slot := dst["place"]["local"]) or self.definition(slot) != dst
                    or self.v[slot]["source"]["span"] != self.sites[p]["span"]):
                return
            calls.append(call)
            bindings.append(slot)
        # One declaration, both fields, no intervening join.
        if (len(set(bindings)) != 2 or self.v[bindings[0]]["pattern"] != self.v[bindings[1]]["pattern"]
                or not self.interval(calls[0], calls[1]) or not self.interval(calls[1], out)
                or not prior(moves[0], moves[1]) or not self.interval(out, moves[0])):
            return
        for e in [out, *inputs, *moves, *calls]:
            self.skipped[id(e)] = "private tuple distributed only to skipped bindings at " + at

    def projected_update(self, result, out):
        """The left operand and updated place are identical, including
        every dereference, field and index. Do not exempt either one.
        """
        target = out["place"]["local"]
        v = self.v[target]
        path = out["place"]["projection"]
        if (not path or v["static"] or v.get("skip") or not (v["user"] or v["arg"])
                or v["immutable_ref"] or not all(x == "deref" or isinstance(x, dict)
                and len(x) == 1 and ("field" in x or "index" in x) for x in path)):
            return False
        if v["ref"]:
            if (path[0] != "deref" or not only(q for q in self.at[loc(out["at"])]
                    if q["k"] == "ReferentWrite" and q["place"] == out["place"])):
                return False
        elif path[0] == "deref" and not v["ty"].startswith("std::boxed::Box<"):
            return False
        left = only(q for q in self.reads(loc(result["at"])) if q["ordinal"] == 0)
        return (left and left["k"] == "Copy" and left["copy_type"] and left["op"] == "Operator"
                and all(left[k] == out[k] for k in ("place", "type", "fields")))

    def checked_sum(self, e, l):
        if (not self.private(l) or not self.plain(l) or self.v[l].get("product_fields") != 2
                or e["place"]["projection"] != [{"field": 0}] or e["ordinal"] != 0
                or not e["copy_type"] or len(self.users[l]) != 2):
            return None
        result = self.definition(l)
        if (not result or result["k"] != "Assignment" or result["op"] != "Operator"
                or result["operator"] != "AddWithOverflow" or result["type"] != self.v[l]["ty"]
                or result["type"] != "(" + e["type"] + ", bool)"):
            return None
        bb = result["at"][0]
        source = self.blocks[bb]
        end = loc(source["end"])
        if (source.get("overflow") != dict(normal=e["at"], op="Add")
                or self.normal_targets(bb) != [tuple(e["at"])] or e["at"][1] != 0
                or not self.edge(bb, e["at"][0])):
            return None
        flag = only(x for x in self.reads(end) if x["ordinal"] == 0)
        if (not flag or flag["k"] != "Move" or flag["op"] != "ArithmeticCheck"
                or flag["type"] != "bool" or not flag["copy_type"] or not prior(result, flag)
                or flag["place"] != dict(local=l, projection=[{"field": 1}])):
            return None
        # Preserve the operands, result write and separate write through
        # a reference. Only the compiler's tuple extraction qualifies.
        at = loc(e["at"])
        out = self.outputs.get(at)
        if (not out or out["op"] != "Use" or self.reads(at) != [e] or out["constant"]
                or out["type"] != e["type"] or out["place"]["local"] == l):
            return None
        target = out["place"]["local"]
        if out["place"]["projection"] == ["deref"] and self.v[target]["ref"]:
            if (self.v[target]["immutable_ref"]
                    or not only(q for q in self.at[at] if q["k"] == "ReferentWrite"
                                and q["place"] == out["place"])):
                return None
        elif out["place"]["projection"]:
            if not self.projected_update(result, out):
                return None
        elif not self.v[target]["user"] or self.v[target].get("skip"):
            return None
        return "C8", "field zero of private sum after overflow test at " + end

    def closure(self, e, l):
        if (not self.private(l) or e["place"] != whole(l) or self.v[l].get("closure") is None
                or e["loan"] is None or not 0 <= e["loan"] < len(self.body["loans"])):
            return None
        made = self.definition(l)
        if (not made or made["op"] != "Aggregate" or (made["aggregate"] or {}).get("kind") != "closure"
                or made["aggregate"].get("owner") != self.v[l]["closure"]):
            return None
        proof = self.body["loans"][e["loan"]]
        issue = self.issues.get(loc(proof["at"]))
        if (not issue or issue["k"] != "Borrow" or issue["kind"] != "Shared"
                or issue["place"] != e["place"] or self.single_use(l) != issue or not prior(made, issue)
                or any(proof[key] != issue[key] for key in ("place", "store", "kind", "loan", "at"))
                or issue["store"]["projection"] or not self.reference(dst := issue["store"]["local"])):
            return None
        adjustment = self.definition(dst)
        use = self.single_use(dst)
        if (not adjustment or adjustment["op"] != "Ref" or not adjustment.get("auto_ref")
                or adjustment["at"] != issue["at"] or not use or use["k"] != "Move"
                or use["place"] != whole(dst) or use["op"] != "Call" or use["ordinal"] != 1
                or not prior(issue, use)):
            return None
        p = loc(use["at"])
        result = self.outputs.get(p)
        block = self.blocks[use["at"][0]]
        if (not result or result["k"] != "CallResult" or result["arity"] != 2
                or result["callee"] != "std::ops::Fn::call" or result["callee"] != block.get("callee")
                or block.get("call_source") != "Normal" or not block.get("method")
                or block["end"] != use["at"] or len(block.get("arguments", ())) != 2
                or not result["successor"] or self.normal_targets(use["at"][0]) != [tuple(result["successor"])]
                or not self.sites[loc(made["at"])]["span"] == self.sites[loc(issue["at"])]["span"]
                == block["arguments"][0]["span"]):
            return None
        packed = only(x for x in self.reads(p) if x["ordinal"] == 2)
        if (not packed or packed["k"] != "Move" or packed["op"] != "Call"
                or packed["place"]["projection"] or packed["place"]["local"] not in self.tuples):
            return None
        end = only(x for x in self.at[p] if x["k"] == "LoanEnd" and x["loan"] == issue["loan"]
                   and x["place"] == issue["place"] and not x["imaginary"] and x["successor"] == result["successor"])
        if end and e in (issue, end):
            return "C8", "implicit shared receiver of immediately invoked closure at " + p

    def await_input(self, helper, name):
        at = loc(helper["at"])
        block = self.blocks[helper["at"][0]]
        source = only(self.reads(at))
        if (helper["k"] != "CallResult" or helper["callee"] != name or helper["arity"] != 1
                or block.get("callee") != name or block["end"] != helper["at"]
                or block.get("call_source") != "Normal" or not helper.get("successor")
                or self.normal_targets(helper["at"][0]) != [tuple(helper["successor"])]
                or not self.private(helper["place"]["local"]) or "Desugaring(Await)" not in self.sites[at]["lowering"]
                or not source or source["k"] != "Move" or source["op"] != "Call" or source["ordinal"] != 1
                or source["place"]["projection"] or not self.private(slot := source["place"]["local"])
                or self.single_use(slot) != source):
            return None
        return self.definition(slot)

    def polling(self, poll):
        """Follow both inputs back from this rustc FuturePoll call. Do
        not classify any operation on the student's future or result.
        """
        at = loc(poll["at"])
        bb = poll["at"][0]
        block = self.blocks[bb]
        if (poll["k"] != "CallResult" or poll["arity"] != 2 or not poll.get("successor")
                or block.get("lang") != "FuturePoll" or block["end"] != poll["at"]
                or not self.private(poll["place"]["local"]) or self.definition(poll["place"]["local"]) != poll
                or block["callee"] != poll["callee"] or "Desugaring(Await)" not in self.sites[at]["lowering"]
                or self.normal_targets(bb) != [tuple(poll["successor"])]):
            return
        parts = self.reads(at)
        if len(parts) != 2:
            return
        args = []
        for n in (1, 2):
            part = only(x for x in parts if x["ordinal"] == n)
            if (not part or part["k"] != "Move" or part["op"] != "Call" or part["place"]["projection"]
                    or not self.private(l := part["place"]["local"]) or self.single_use(l) != part
                    or not (produced := self.definition(l))):
                return
            args.append(produced)
        pin, adjustment = args
        if adjustment["op"] != "Ref" or not adjustment.get("auto_ref") or not prior(adjustment, poll):
            return
        issue = self.issues.get(loc(adjustment["at"]))
        if (not issue or issue["k"] != "Reservation" or issue["kind"] != "Mut { kind: TwoPhaseBorrow }"
                or issue["store"] != adjustment["place"] or issue["place"]["projection"] != ["deref"]
                or not self.reference(cx := issue["place"]["local"], shared=False) or self.single_use(cx) != issue
                or not (context := self.definition(cx))):
            return
        pinned = self.await_input(pin, "std::pin::Pin::<Ptr>::new_unchecked")
        copy = self.await_input(context, "std::future::get_context")
        if (not pinned or pinned["op"] != "Ref" or not pinned.get("auto_ref") or not prior(pinned, pin)
                or not self.reference(pinned["place"]["local"], shared=False)
                or not copy or copy["op"] != "Use" or not prior(copy, context)
                or pin["successor"] != [context["at"][0], 0] or context["successor"] != [bb, 0]
                or not self.interval(pin, poll)):
            return
        read = only(self.reads(loc(copy["at"])))
        if (not read or read["k"] != "Copy" or read["op"] != "Use" or not read["copy_type"]
                or read["place"]["projection"] or not self.v[read["place"]["local"]].get("resume")
                or read["type"] != "std::future::ResumeTy"
                or any("Desugaring(Await)" not in self.sites[loc(x["at"])]["lowering"]
                       for x in (copy, pinned, adjustment))):
            return
        for x in (pin, context):
            self.extra[id(x)] = "private helper result used only for await poll at " + at
        self.resume(poll, read["place"])

    def resume(self, poll, dest):
        test_bb, offset = poll["successor"]
        block = self.blocks[test_bb]
        test = block.get("tested")
        if (offset or not test or test["projection"] or not self.private(test["local"])
                or not self.edge(poll["at"][0], test_bb)):
            return
        discr = self.definition(test["local"])
        operand = self.single_use(test["local"])
        if (not discr or discr["op"] != "Discriminant" or discr["input"] != poll["place"]
                or not operand or operand["k"] != "Move" or operand["op"] != "SwitchInt"
                or operand["place"] != test or operand["at"] != block["end"] or not prior(discr, operand)):
            return
        pending = only(x for x in (discr["variants"] or ()) if x["arity"] == 0 and x["empty"])
        if not pending or len(discr["variants"]) != 2:
            return
        suspend = only(bb for tag, bb in block["switch"] if tag == pending["tag"])
        if suspend is None or not self.edge(test_bb, suspend):
            return
        point = self.blocks[suspend]["end"]
        data = only(x for x in self.body.get("resume_points", ()) if x["at"] == point)
        if (not data or data["resume"] not in self.blocks[suspend]["targets"] or data["resume"][1]
                or not self.edge(suspend, data["resume"][0]) or data["place"]["projection"]
                or not self.private(slot := data["place"]["local"]) or self.writers[slot]
                or self.v[slot]["ty"] != "std::future::ResumeTy"):
            return
        take = self.single_use(slot)
        if (not take or take["k"] != "Move" or take["op"] != "Use" or take["place"] != data["place"]
                or take["at"][0] != data["resume"][0] or take["type"] != self.v[slot]["ty"]):
            return
        at = loc(take["at"])
        out = self.outputs.get(at)
        if (out and out["op"] == "Use" and out["place"] == dest and not out["constant"]
                and self.reads(at) == [take] and "Desugaring(Await)" in self.sites[at]["lowering"]
                and "Desugaring(Await)" in self.sites[loc(point)]["lowering"]):
            self.extra[id(take)] = "private resume argument on Pending edge after yield at " + loc(point)

    def vec_forward(self, e, l):
        """Only an extra compiler adjustment into a one-element macro
        array, between a written call and a separately owed Vec transfer.
        rustc confirms both the std macro and its box conversion.
        """
        if (not self.vec or not self.reference(l) or not e["copy_type"] or e["ordinal"] != 0
                or e["place"] != whole(l) or self.single_use(l) != e):
            return None
        staged = self.definition(l)
        if (not staged or staged["op"] != "Ref" or not staged.get("auto_ref") or not prior(staged, e)):
            return None
        q = self.issues.get(loc(staged["at"]))
        if (not q or q["k"] != "Borrow" or q["kind"] != "Shared" or q["loan"] is not None
                or q["place"]["projection"] != ["deref"] or q["store"] != staged["place"]
                or not self.reference(src := q["place"]["local"]) or self.single_use(src) != q):
            return None
        call = self.definition(src)
        if (not call or call["k"] != "CallResult" or call["callee"] != "std::string::String::as_str"
                or call["successor"] != staged["at"] or not self.interval(call, staged)
                or self.sites[loc(call["at"])]["span"] != self.sites[loc(staged["at"])]["span"]
                or self.sites[loc(call["at"])]["macros"]):
            return None
        at = loc(e["at"])
        array = self.outputs.get(at)
        if (not array or array["op"] != "Aggregate" or self.reads(at) != [e]
                or array["aggregate"] != dict(kind="array", arity=1, constants=[])
                or array["place"]["projection"] != ["deref", {"field": 1}, {"field": 0}, {"field": 0}]
                or (buf := array["place"]["local"]) not in self.internal or not self.private(buf)
                or len(self.writers[buf]) != 2):
            return None
        start = only(self.outputs[p] for p in self.writers[buf] if p != at)
        first = only(self.tuple_uses(buf))
        if (not start or start["k"] != "CallResult" or start["place"] != whole(buf)
                or start["callee"] != "std::boxed::Box::<T>::new_uninit" or not self.interval(start, call)
                or not first or first["op"] != "Use" or first["place"] != whole(buf) or not prior(array, first)):
            return None
        store = self.outputs.get(loc(first["at"]))
        if (not store or store["op"] != "Use" or (slot := store["place"]["local"]) not in self.internal
                or not self.private(slot) or self.definition(slot) != store):
            return None
        move = only(self.tuple_uses(slot))
        if (not move or move["place"] != whole(slot) or move["op"] != "Call" or move["ordinal"] != 1
                or not self.interval(store, move)):
            return None
        end = loc(move["at"])
        vec = self.outputs.get(end)
        if (not self.vec.get(end) or not vec or vec["k"] != "CallResult"
                or vec["arity"] != 1 or self.reads(end) != [move]
                or vec["callee"] != "std::boxed::box_assume_init_into_vec_unsafe"):
            return None
        shared = macro_chain(self.sites[at])
        for x in (start, first, move):
            shared &= macro_chain(self.sites[loc(x["at"])])
        if shared:
            return "C8", "private reborrow forwarded into vec macro storage at " + at

    def classify(self, e):
        k, l = e["k"], e["place"]["local"]
        if id(e) in self.skipped:
            return "C5", self.skipped[id(e)]
        if id(e) in self.extra:
            return "C8", self.extra[id(e)]
        if k == "Move" and e.get("op") == "Call":
            if detail := self.deferred_autoref(e, l) or self.try_output(e, l):
                return detail
        if k == "Move" and e["op"] == "Use":
            if detail := self.checked_sum(e, l):
                return detail
        if k in ("Borrow", "LoanEnd"):
            return self.closure(e, l)
        if k == "Move" and e["op"] == "Aggregate":
            if detail := self.vec_forward(e, l):
                return detail
        if k in ("Assignment", "Move"):
            return self.slice_argument(e, l) or self.literal_argument(e) or self.literal_store(e, l)
