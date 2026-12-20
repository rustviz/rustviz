"""Exact occurrence and pointer evidence shared by observation rules."""
from collections import defaultdict
from dataclasses import dataclass
import re

import rv3_readback as rb
from rv3_words import clauses, path
from rv3_inventory import check_failures, inventory, loc, unnamed_value


def only(items):
    it = iter(items)
    x = next(it, None)
    return x if next(it, None) is None else None


def quote(text):
    return re.escape(text)


def statement(text):
    prefix = ""
    while (m := path.match(text)):
        prefix += m[0]
        text = text[m.end():]
    return prefix, text


@dataclass
class Reading:
    target: int
    m: rb.Mark
    # Each style has its own sentence boundaries. Do not assume the
    # same number of sentences or the same order.
    words: list

    def match(self, explain, brief, *, context=None):
        refs = []
        for seq, pattern in zip(self.words, (explain, brief), strict=True):
            selectors = [pattern] if isinstance(pattern, str) else pattern
            for i in range(len(seq) + 1 - len(selectors)):
                interval = seq[i:i + len(selectors)]
                if all(re.fullmatch(rx, body) for (_, body), rx in zip(interval, selectors, strict=True)):
                    if context and not context(self.m, seq, i, len(interval)):
                        continue
                    refs.append([i, len(interval)])
                    break
            else:
                return None
        return (self.target, *refs)


def shared_columns(d):
    """Resolve a reused column only at a linked HIR definition or use.

    A single handle may represent several declarations in separate
    scopes. The header alone is then insufficient. Both the declaration
    and the particular use must have this code-panel link. Withhold
    resolution if two declarations or their uses occupy the same row.
    """
    entries = defaultdict(set)
    by_definition = defaultdict(list)
    for h, declared in getattr(d, "declared", {}).items():
        if h in d.chosen or len(declared)<2:
            continue
        for key in declared:
            if not key.local or (key.start,key.stop) not in d.tokens[h]:
                continue
            entries[h,key.line].add(key)
            by_definition[key.body,key.start,key.stop].append((h,key))
    if by_definition:
        for a,z,lo,hi,body,x,y,*_ in d.hir["use"]:
            for h,key in by_definition.get((body,x,y),()):
                if lo==hi and (a,z) in d.tokens[h]:
                    entries[h,lo].add(key)
    return {k:only(v) for k,v in entries.items() if len(v)==1}


def pointer_targets(d):
    from rv3_surfaces import bind_temporaries
    from rv3_link_iterators import resolve
    from rv3_link_shared_fields import shared_fields
    from dataclasses import replace
    d.temp_bindings = bind_temporaries(d)
    d.shared = shared_columns(d)
    d.shared.update(shared_fields(d, d.shared))
    targets = []
    for i, m in enumerate(d.marks):
        if m.id in d.conflicting_receivers:
            continue
        if m.role=="dot" and (key:=d.shared.get((m.handle,m.line))):
            if (m.end!=m.line or not m.endpoints or m.endpoints[0]!=m.handle
                    or m.binding and m.binding!=key):
                continue
            m = replace(m, binding=key)
        if not m.hit or not all(m.words) or "#extra-" in m.id or ":fn:result" in m.id:
            continue
        targets.append(Reading(i, m, [[statement(s) for s in clauses(w)] for w in m.words]))
    resolve(d, targets)
    for t in targets:
        if not t.m.binding and t.m.handle in d.temp_bindings:
            t.m = replace(t.m, binding=d.temp_bindings[t.m.handle])
        yield t


WRITERS = frozenset(("Assignment", "CallResult"))
READS = frozenset(("Copy", "Move"))
LEND = frozenset(("Borrow", "Reservation"))


class Body:
    """Compiler-side identity, placement candidates and independent links."""
    def __init__(self, drawing, raw, targets):
        self.d = drawing
        self.raw = raw
        self.body = raw["body"]
        # A closure gets its own MIR body and shares the outer item's
        # HIR owner. Follow DefIds from AggregateKind::Closure only.
        self.owner = self.body
        ancestors = set()
        while drawing.bodies[self.owner]["kind"]=="Closure" and self.owner not in ancestors:
            ancestors.add(self.owner)
            enclosing = only({key for key,body in drawing.bodies.items()
                              for e in body["events"] if e.get("aggregate")
                              and e["aggregate"].get("owner")==self.owner})
            if enclosing is None:
                break
            self.owner = enclosing
        self.v = raw["vars"]
        self.sites = raw["sites"]
        self.blocks = raw["blocks"]
        self.by_target = {t.target:t for t in targets}
        self.target = targets
        self.rows = list(inventory(raw))
        self.at = defaultdict(list)
        self.kind = defaultdict(list)
        self.defs = defaultdict(list)
        self.users = defaultdict(list)
        self.pred = defaultdict(set)
        self.events = [r["raw"] for r in self.rows]
        self.reasons = defaultdict(list)
        self.participants = defaultdict(list)
        self.lines = defaultdict(list)
        self.visits = {}
        self.forced = {}
        self.conditions = {}
        self.cyclic = {}
        self.overlays = defaultdict(list)
        self.successors = {}
        self.applications = defaultdict(list)
        for app in drawing.hir["application"]:
            if app[4] == self.owner:
                self.applications[app[:2]].append(app)
        self.unplaced = []
        self.addressed = {h:k for h,k in {**drawing.chosen, **getattr(drawing,"temp_bindings",{})}.items()
                          if k.body==self.body}
        self.conclusions = []
        self.placements = []
        self.refused = []
        for view in targets:
            m = view.m
            if m.binding:
                if m.binding.body != self.body:
                    continue
                self.participants[m.binding.local].append(view)
            self.lines[m.line].append(view)
            if m.role in ("arrow", "fn"):
                for index,h in enumerate(m.endpoints):
                    if key:=self.binding(m,h):
                        self.overlays[index,key.local].append(view)
        for n, row in enumerate(self.rows):
            assert n == row["index"]
            p = self.events[n]
            slot = p["place"]["local"]
            point = loc(p["at"])
            self.at[point].append(n)
            if row["lane"] != "normal":
                continue
            self.kind[p["k"]].append(n)
            if p["k"] in WRITERS:
                self.defs[slot].append(n)
            if p["k"] in READS | LEND | {"ScopeEnd", "DropSite"}:
                self.users[slot].append(n)
        for n, row in enumerate(self.rows):
            if row["rule"] or self.events[n]["k"] not in WRITERS | READS:
                continue
            site = self.at[loc(self.events[n]["at"])]
            if unnamed_value(raw, row, (self.rows[q] for q in site)):
                row.update(rule="C9", detail="all unnamed, no glue, region, pointer or unresolved substitution")
        check_failures(self)
        for b in self.blocks:
            if not b["real"] or b["cleanup"]:
                continue
            for target in b["targets"]:
                if not self.blocks[target[0]]["cleanup"]:
                    self.pred[tuple(target)].add(tuple(b["end"]))
        # Replays of the same drawing can change any compiler premise.
        # rv3_paths.backward depends only on (stop, switch) and this
        # complete predecessor relation. Reuse just those graph queries
        # when the relation is identical. Decode the actual tests, read
        # each operand and prove the words and placement anew every time.
        graph = {pt: frozenset(edges) for pt, edges in self.pred.items()}
        prior = getattr(drawing, "backward_edges", None)
        if prior and prior[:2] == (self.body, graph):
            self.forced = prior[2]
        else:
            drawing.backward_edges = self.body, graph, self.forced

    def site(self, n):
        return self.sites[loc(self.events[n]["at"])]

    def source(self, n, key="callsite"):
        a, z = self.site(n)[key]
        return self.d.source[a:z].decode()

    def peers(self, at, kinds, slot=None):
        if isinstance(kinds, str):
            kinds = (kinds,)
        for n in self.at.get(loc(at), ()):
            e = self.events[n]
            if (self.rows[n]["lane"] == "normal" and e["k"] in kinds
                    and (slot is None or e["place"] == slot)):
                yield n

    def binding(self, m, h):
        if m.role=="dot" and m.end==m.line and m.endpoints and m.endpoints[0]==h:
            key=getattr(self.d,"loop_declarations",{}).get((h,m.line))
            if key:
                return key if key.body==self.body else None
        if h in self.addressed:
            return self.addressed[h]
        if m.end==m.line:
            key = getattr(self.d,"shared",{}).get((h,m.line))
            if key and key.body==self.body:
                return key
        # An independent drawing proof may tie a repeated handle to
        # one exact HIR definition on this dot, where neither the
        # header nor the use has an unambiguous code-token link.
        if (m.role=="dot" and m.line==m.end and m.endpoints==(h,None)
                and m.handle==h and h not in self.d.chosen):
            key=getattr(self.d,"dot_definitions",{}).get((h,m.line,m.lane))
            if key and key==m.binding and key.body==self.body:
                return key

    def scratch(self, l):
        if not 0 < l < len(self.v):
            return False
        v = self.v[l]
        return not (v["arg"] or v["user"] or v.get("static") or v.get("names") or v.get("guard_ref"))

    def root(self, l):
        return only(q["name"] for q in self.v[l].get("names", ()) if not q["place"]["projection"])

    def reaches(self, origin, end):
        """A single exact definition on every normal history of the use.

        Traversal starts at the use cut, stops at the definition, checks
        the success edge, and rejects any intervening conflicting access.
        Each row in a chain must pass on its own.
        """
        key = origin, end
        if key not in self.visits:
            self.visits[key] = self._reaches(origin, end)
        return self.visits[key]

    def _reaches(self, origin, end, *, sibling=None):
        p = self.events[origin]
        slot = p["place"]
        start = tuple(p["at"])
        stop = tuple(self.events[end]["at"])
        if start == stop:
            return False
        todo = [stop]
        seen = set()
        arrived = False
        while todo:
            pt = todo.pop()
            if pt in seen:
                continue
            seen.add(pt)
            b, i = pt
            before = [(b, i - 1)] if i else self.pred.get(pt, ())
            if not before or pt == (0, 0):
                return False
            for prev in before:
                if prev == start:
                    if p.get("successor") and list(pt) != p["successor"]:
                        return False
                    arrived = True
                    continue
                for j in self.at.get(loc(prev), ()):
                    e = self.events[j]
                    if e["place"]["local"] != slot["local"]:
                        continue
                    # A read of a single component has a narrower
                    # interference test than a read of the whole. The
                    # caller has to prove each disjoint tuple sibling.
                    if sibling is not None:
                        if not sibling(j):
                            return False
                        continue
                    if e["k"] in WRITERS | {"Move", "ScopeEnd", "DropSite"}:
                        return False
                    if e["k"] in LEND and e["kind"] != "Shared":
                        return False
                todo.append(prev)
        return arrived

    def definition(self, n):
        p = self.events[n]["place"]
        l = p["local"]
        if p["projection"] or not self.scratch(l):
            return None
        j = only(self.defs[l])
        if j is not None and self.events[j]["place"] == p and self.reaches(j, n):
            return j
        return None

    def record(self, indices, citations, reason, **premises):
        """One conclusion can entail multiple *specific* occurrences."""
        indices = tuple(dict.fromkeys(i for i in indices if i is not None))
        assert indices and citations and all(citations), (self.d.name, indices, reason)
        from rv3_placement import locations
        witness = locations(self,indices,citations,**premises)
        if witness is None:
            self.refused.append([indices,citations,reason])
            return
        self.placements.append(witness)
        k = len(self.conclusions)
        for n in indices:
            if not self.rows[n]["rule"]:
                self.reasons[n].append(k)
        self.conclusions.append([indices, citations, reason])

    def prove(self):
        if self.body in self.d.static_decls:
            from rv3_statics import statics
            statics(self)
        if self.d.static_decls:
            from rv3_static_access import accesses
            accesses(self)
        from rv3_replacements import replacements
        replacements(self)
        from rv3_link_iterators import merged
        merged(self)
        from rv3_link_iterable_expressions import vector_inputs, branch_inputs
        vector_inputs(self)
        branch_inputs(self)
        from rv3_destruction import drops
        drops(self)
        from rv3_invocations import invocations
        invocations(self)
        from rv3_scopes import scopes
        scopes(self)
        from rv3_boundaries import boundaries
        boundaries(self)
        from rv3_borrows import borrows
        borrows(self)
        from rv3_end_origins import distinguish
        distinguish(self)
        from rv3_pointers import pointers
        pointers(self)
        from rv3_results import results
        results(self)
        from rv3_receipts import receipts
        receipts(self)
        from rv3_transfers import transfers
        transfers(self)
        from rv3_literals import literals
        literals(self)
        from rv3_unpack import unpack
        unpack(self)
        from rv3_writes import writes
        writes(self)
        from rv3_patterns import patterns
        patterns(self)
        from rv3_arguments import arguments
        arguments(self)
        from rv3_lending import lending
        lending(self)
        from rv3_assertions import assertions
        assertions(self)
        from rv3_captures import captures
        captures(self)
        from rv3_returns import returns
        returns(self)
        from rv3_receivers import receivers
        receivers(self)
        from rv3_field_receivers import fields
        fields(self)
        from rv3_chains import chains
        chains(self)
        from rv3_indexing import indexing
        indexing(self)
        from rv3_guards import guards
        guards(self)
        from rv3_construction import construction
        construction(self)
        from rv3_components import components
        components(self)
        from rv3_products import products
        products(self)
        from rv3_tests import tests
        tests(self)
        from rv3_reborrows import reborrows
        reborrows(self)
        from rv3_members import members
        members(self)
        from rv3_link_issuance import starts
        starts(self)
        from rv3_link_phases import mutable_calls
        mutable_calls(self)
        from rv3_link_shared import shared
        shared(self)
        from rv3_scope_exits import repeated_exits
        repeated_exits(self)
        from rv3_closure_moves import captured_arguments
        captured_arguments(self)
        from rv3_link_address import address_inputs
        address_inputs(self)
        from rv3_link_patterns import patterns
        patterns(self)
        from rv3_link_exits import exits
        exits(self)
        from rv3_link_captured import captured
        captured(self)
        from rv3_link_index import indices
        indices(self)
        from rv3_link_deref import dereferences
        dereferences(self)
        from rv3_link_destructure import destructure
        destructure(self)
        from rv3_link_joins import joins
        joins(self)
        from rv3_link_arguments import arguments
        arguments(self)
        from rv3_link_replacements import whole_replacements
        whole_replacements(self)
        from rv3_link_branch_ends import branch_ends
        branch_ends(self)
        from rv3_link_guards import guard_views
        guard_views(self)
        from rv3_link_payloads import returned_payloads
        returned_payloads(self)
        from rv3_link_elements import vector_inputs
        vector_inputs(self)
        from rv3_link_nested import nested_results
        nested_results(self)
        from rv3_link_variants import variants
        variants(self)
        from rv3_link_initializers import initializers
        initializers(self)
        from rv3_link_try import named_questions
        named_questions(self)
        from rv3_link_consumed import consumed
        consumed(self)
        from rv3_link_jumps import jumps
        jumps(self)
        from rv3_link_possible import possible
        possible(self)
        from rv3_link_call_ends import call_ends
        call_ends(self)
        from rv3_link_ref_inputs import ref_inputs
        ref_inputs(self)
        from rv3_link_tuple_payloads import tuple_payloads
        tuple_payloads(self)
        from rv3_link_success import success_bindings
        success_bindings(self)
        from rv3_link_try_inputs import questions
        questions(self)
        from rv3_link_builtin import builtin
        builtin(self)
        from rv3_link_copies import copies
        copies(self)
        from rv3_link_subscripts import subscripts
        subscripts(self)
        from rv3_link_call_refs import call_refs
        call_refs(self)
        from rv3_link_selected import assignments
        assignments(self)
        from rv3_link_methods import methods
        methods(self)
        from rv3_link_environments import environments
        environments(self)
        from rv3_link_branch_products import branch_products
        branch_products(self)
        from rv3_link_caller_edges import caller_edges
        caller_edges(self)
        from rv3_link_numbered import numbered
        numbered(self)
        from rv3_link_parameter_patterns import parameters as parameter_patterns
        parameter_patterns(self)
        from rv3_link_cancel import fallible_calls
        fallible_calls(self)
        from rv3_link_literal_inputs import literal_inputs
        literal_inputs(self)
        from rv3_link_closure_receipts import closure_receipts
        closure_receipts(self)
        from rv3_link_constructed import constructed
        constructed(self)
        from rv3_link_break_products import break_products
        break_products(self)
        from rv3_link_result_fields import result_fields
        result_fields(self)
        from rv3_link_call_writes import call_writes
        call_writes(self)
        from rv3_link_updates import updates
        updates(self)
        from rv3_link_whole_returns import whole_returns
        whole_returns(self)
        from rv3_link_guard_slots import guard_slots
        guard_slots(self)
        from rv3_link_capture_writes import capture_writes
        capture_writes(self)
        from rv3_link_active_inputs import active_inputs
        active_inputs(self)
        from rv3_link_scoped_inputs import scoped_inputs
        scoped_inputs(self)
        from rv3_link_conditional_moves import conditional_moves
        conditional_moves(self)
        from rv3_link_arm_fields import arm_fields
        arm_fields(self)
        from rv3_link_call_pairs import call_pairs
        call_pairs(self)
        from rv3_link_field_glyphs import field_glyphs
        field_glyphs(self)
        from rv3_link_move_calls import move_calls
        move_calls(self)
        from rv3_link_inner_values import inner_values
        inner_values(self)
        from rv3_link_vector_moves import vector_moves
        vector_moves(self)
        from rv3_link_referents import referents
        referents(self)
        from rv3_link_capture_methods import capture_methods
        capture_methods(self)
        from rv3_link_destructured_fields import destructured_fields
        destructured_fields(self)
        from rv3_link_selected_products import selected_products
        selected_products(self)
        from rv3_link_index_receivers import index_receivers
        index_receivers(self)
        from rv3_link_guard_methods import guard_methods
        guard_methods(self)
        from rv3_link_staged_receipts import staged_receipts
        staged_receipts(self)
        from rv3_link_tuple_paths import tuple_paths
        tuple_paths(self)
        from rv3_link_prepared_refs import prepared_refs
        prepared_refs(self)
        from rv3_link_named_moves import named_moves
        named_moves(self)
        from rv3_link_callable_inputs import callable_inputs
        callable_inputs(self)
        from rv3_link_index_copies import index_copies
        index_copies(self)
        from rv3_link_vector_results import vector_results
        vector_results(self)
        from rv3_link_let_moves import let_moves
        let_moves(self)
        from rv3_link_unpacked_calls import unpacked_calls
        unpacked_calls(self)
        from rv3_link_iterator_fields import iterator_fields
        iterator_fields(self)
        from rv3_link_supplied_refs import supplied_refs
        supplied_refs(self)
        from rv3_link_vector_refs import vector_refs
        vector_refs(self)
        from rv3_link_unpacked_copies import unpacked_copies
        unpacked_copies(self)
        from rv3_link_yielded_fields import yielded_fields
        yielded_fields(self)
        from rv3_link_whole_writes import whole_writes
        whole_writes(self)
        from rv3_link_index_comparisons import index_comparisons
        index_comparisons(self)
        from rv3_link_private_moves import private_moves
        private_moves(self)
        from rv3_link_last_fields import last_fields
        last_fields(self)
        from rv3_link_loop_inputs import loop_inputs
        loop_inputs(self)
        from rv3_link_selected_refs import selected_refs
        selected_refs(self)
        from rv3_link_boxed_objects import boxed_objects
        boxed_objects(self)
        from rv3_link_caller_stores import caller_stores
        caller_stores(self)
        from rv3_link_projected_stores import projected_stores
        projected_stores(self)
        from rv3_link_box_contents import box_contents
        box_contents(self)
        from rv3_link_use_edges import use_edges
        use_edges(self)
        from rv3_link_operand_moves import operand_moves
        operand_moves(self)
        from rv3_link_call_reassignments import call_reassignments
        call_reassignments(self)
        from rv3_link_ref_deliveries import ref_deliveries
        ref_deliveries(self)
        from rv3_link_scrutinee_refs import scrutinee_refs
        scrutinee_refs(self)
        from rv3_link_box_results import box_results
        box_results(self)
        from rv3_link_box_members import box_members
        box_members(self)
        from rv3_link_call_products import call_products
        call_products(self)
        from rv3_link_variant_receipts import variant_receipts
        variant_receipts(self)
        from rv3_link_str_inputs import str_inputs
        str_inputs(self)
        from rv3_link_tuple_stores import tuple_stores
        tuple_stores(self)
        from rv3_link_iterable_results import iterable_results
        iterable_results(self)
        from rv3_link_question_statements import question_statements
        question_statements(self)
        from rv3_link_question_moves import question_moves
        question_moves(self)
        from rv3_link_shared_receivers import shared_receivers
        shared_receivers(self)
        from rv3_link_product_reservations import product_reservations
        product_reservations(self)
        from rv3_link_field_joins import field_joins
        field_joins(self)
        from rv3_link_closure_results import closure_results
        closure_results(self)
        from rv3_link_macro_fields import macro_fields
        macro_fields(self)
        from rv3_link_temporary_fields import temporary_fields
        temporary_fields(self)
        from rv3_link_pattern_tests import pattern_tests
        pattern_tests(self)
        from rv3_link_capture_stores import capture_stores
        capture_stores(self)
        from rv3_link_array_patterns import array_patterns
        array_patterns(self)
        from rv3_link_result_relays import result_relays
        result_relays(self)
        from rv3_link_option_references import option_references
        option_references(self)
        from rv3_link_arm_assignments import arm_assignments
        arm_assignments(self)
        from rv3_link_reused_fields import reused_fields
        reused_fields(self)
        from rv3_link_result_inputs import result_inputs
        result_inputs(self)
        from rv3_link_paired_results import paired_results
        paired_results(self)
        from rv3_link_joined_values import joined_values
        joined_values(self)
        from rv3_link_variant_refs import variant_refs
        variant_refs(self)
        from rv3_link_item_calls import item_calls
        item_calls(self)
        from rv3_link_tuple_references import tuple_references
        tuple_references(self)
        from rv3_link_assertion_pairs import assertion_pairs
        assertion_pairs(self)
        from rv3_link_variant_resources import variant_resources
        variant_resources(self)
        from rv3_link_boxed_links import boxed_links
        boxed_links(self)
        from rv3_link_field_drops import field_drops
        field_drops(self)
        from rv3_link_inner_losses import inner_losses
        inner_losses(self)
        from rv3_link_string_calls import string_calls
        string_calls(self)
        from rv3_link_array_arms import array_arms
        array_arms(self)
        from rv3_link_tuple_arguments import tuple_arguments
        tuple_arguments(self)
        from rv3_link_once_returns import once_returns
        once_returns(self)
        from rv3_link_once_fields import once_fields
        once_fields(self)
        from rv3_link_enum_loans import enum_loans
        enum_loans(self)
        from rv3_link_index_replacements import index_replacements
        index_replacements(self)
        from rv3_link_index_results import index_results
        index_results(self)
        from rv3_link_indexed_receivers import indexed_receivers
        indexed_receivers(self)
        from rv3_link_field_exits import field_exits
        field_exits(self)
        from rv3_link_question_parameters import question_parameters
        question_parameters(self)
        from rv3_link_reference_stores import reference_stores
        reference_stores(self)
        from rv3_link_selected_copies import selected_copies
        selected_copies(self)
        from rv3_link_closure_integers import closure_integers
        closure_integers(self)
        from rv3_link_reference_swaps import reference_swaps
        reference_swaps(self)
        from rv3_link_reborrow_arguments import reborrow_arguments
        reborrow_arguments(self)
        from rv3_link_operator_inputs import operator_inputs
        operator_inputs(self)
        from rv3_link_delayed_transfers import delayed_transfers
        delayed_transfers(self)
        from rv3_link_delayed_fields import delayed_fields
        delayed_fields(self)
        from rv3_link_split_reservations import split_reservations
        split_reservations(self)
        from rv3_link_method_relays import method_relays
        method_relays(self)
        from rv3_link_option_relays import option_relays
        option_relays(self)
        from rv3_link_enclosed_lengths import enclosed_lengths
        enclosed_lengths(self)
        from rv3_link_nested_deliveries import nested_deliveries
        nested_deliveries(self)
        from rv3_link_indexed_returns import indexed_returns
        indexed_returns(self)
        from rv3_link_guard_writes import guard_writes
        guard_writes(self)
        from rv3_link_formatted_derefs import formatted_derefs
        formatted_derefs(self)
        from rv3_link_restored_moves import restored_moves
        restored_moves(self)
        from rv3_link_alternative_bindings import alternative_bindings
        alternative_bindings(self)
        from rv3_link_conditional_members import conditional_members
        conditional_members(self)
        from rv3_link_literal_comparisons import literal_comparisons
        literal_comparisons(self)
        from rv3_link_loop_questions import loop_questions
        loop_questions(self)
        from rv3_link_field_parameters import field_parameters
        field_parameters(self)
        from rv3_link_return_constants import return_constants
        return_constants(self)
        from rv3_link_nested_landings import nested_landings
        nested_landings(self)
        from rv3_link_question_fields import question_fields
        question_fields(self)
        from rv3_link_staged_siblings import staged_siblings
        staged_siblings(self)
        from rv3_link_string_coercions import string_coercions
        string_coercions(self)
        from rv3_link_alternative_tuples import alternative_tuples
        alternative_tuples(self)
        from rv3_link_success_arguments import success_arguments
        success_arguments(self)
        from rv3_link_repeated_references import repeated_references
        repeated_references(self)
        from rv3_link_question_inspections import question_inspections
        question_inspections(self)
        from rv3_link_unsized_references import unsized_references
        unsized_references(self)
        from rv3_link_referent_products import referent_products
        referent_products(self)
        from rv3_link_selected_references import selected_references
        selected_references(self)
        from rv3_link_resumed_write import resumed_write
        resumed_write(self)
        from rv3_link_empty_boxes import empty_boxes
        empty_boxes(self)
        from rv3_link_unpacked_pairs import unpacked_pairs
        unpacked_pairs(self)
        from rv3_link_tandem_derefs import tandem_derefs
        tandem_derefs(self)
        from rv3_link_pushed_pairs import pushed_pairs
        pushed_pairs(self)
        from rv3_link_conditional_pushes import conditional_pushes
        conditional_pushes(self)
        from rv3_link_closure_payloads import closure_payloads
        closure_payloads(self)
        from rv3_link_indexed_tails import indexed_tails
        indexed_tails(self)
        from rv3_link_arm_initializers import arm_initializers
        arm_initializers(self)
        from rv3_link_captured_outputs import captured_outputs
        captured_outputs(self)
        from rv3_link_captured_copies import captured_copies
        captured_copies(self)
        from rv3_link_capture_arms import capture_arms
        capture_arms(self)
        from rv3_link_ref_choices import ref_choices
        ref_choices(self)
        from rv3_link_generic_constructors import generic_constructors
        generic_constructors(self)
        from rv3_link_qualified_constructors import qualified_constructors
        qualified_constructors(self)
        from rv3_link_projected_returns import projected_returns
        projected_returns(self)
        from rv3_link_static_returns import static_returns
        static_returns(self)
        from rv3_link_skipped_uses import skipped_uses
        skipped_uses(self)
        from rv3_link_guarded_moves import guarded_moves
        guarded_moves(self)
        from rv3_link_closure_returns import assignments
        assignments(self)
        from rv3_link_forwarded_call import forwarded
        forwarded(self, {"CallResult", "Assignment"})
        from rv3_link_returned_writes import returned_writes
        returned_writes(self)
        from rv3_link_converted_arguments import converted_arguments
        converted_arguments(self)
        # Opus links worker: every scripts/rv3_link_o_*.py exposes run(b)
        import glob as _glob, importlib as _il, os as _os
        for _f in sorted(_glob.glob(_os.path.join(_os.path.dirname(_os.path.abspath(__file__)), "rv3_link_o_*.py"))):
            _il.import_module(_os.path.basename(_f)[:-3]).run(self)
        from rv3_link_constructed_members import constructed_members
        constructed_members(self)
        from rv3_placement import separate
        separate(self)
