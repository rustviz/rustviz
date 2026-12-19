#!/usr/bin/env python3
# Apply env-guarded predicate mutants (RVM=Mxx) to a COPY of rustviz-plugin/src/text_oracle/v2.
# usage: patch_mutants.py DIR   (DIR = .../text_oracle/v2 of the copy)
import sys, os
D = sys.argv[1]
def rep(path, old, new, count=1):
    p = os.path.join(D, path); s = open(p).read()
    n = s.count(old)
    assert n >= 1, (path, old[:80])
    if count == 1: assert n == 1, (path, n, old[:80])
    s = s.replace(old, new); open(p, 'w').write(s)
M = 'crate::text_oracle::v2::rvm'
# helper
p = os.path.join(D, 'mod.rs'); s = open(p).read()
s += '\n#[allow(dead_code)]\npub(crate) fn rvm(id: &str) -> bool { std::env::var("RVM").is_ok_and(|v| v.split(\',\').any(|x| x == id)) }\n'
open(p, 'w').write(s)
# M01 consequences: "until you assign it a new value" regardless of mut
rep('verify/consequences.rs', 'mutable: decl.mutability.is_mut(),', f'mutable: {M}("M01") || decl.mutability.is_mut(),')
# M02 consequences: Consumed for moves that are replacements (`x = x`-style) reported as not replaced
rep('verify/consequences.rs', 'let replaced = dest.is_some_and(|d| d.as_local() == Some(local));', f'let replaced = !{M}("M02") && dest.is_some_and(|d| d.as_local() == Some(local));')
# M03 consequences: resource flag always true ("resource" for non-drop types)
rep('verify/consequences.rs', 'resource: ty.needs_drop(self.tcx, typing) && !ty.has_param(),', f'resource: {M}("M03") || (ty.needs_drop(self.tcx, typing) && !ty.has_param()),')
# M04 state: free owner classified writable regardless of mut (classification only; recheck at check_permissions stays)
rep('verify/state.rs', 'writable:c.mir.local_decls[l].mutability.is_mut(),', f'writable:{M}("M04")||{M}("M05")||c.mir.local_decls[l].mutability.is_mut(),')
# M05 = M04 + recheck of writable removed
rep('verify/state.rs', 'if free.writable && !c.mir.local_decls[l].mutability.is_mut(){return false}', f'if !{M}("M05") && free.writable && !c.mir.local_decls[l].mutability.is_mut(){{return false}}')
# M06 state: free owner classified movable regardless of later use (classification only)
rep('verify/state.rs', 'movable:Self::final_value(c,l,&extra_sites) &&', f'movable:{M}("M06")||{M}("M07")||Self::final_value(c,l,&extra_sites) &&')
# M07 = M06 + recheck "live after claimed move" removed
rep('verify/state.rs', 'if free.movable {\n                        c.live.seek_after_primary_effect(point);', f'if free.movable && !{M}("M07") {{\n                        c.live.seek_after_primary_effect(point);')
# M08 state: final_value always true
rep('verify/state.rs', 'fn final_value(c:&Compiler<\'_, \'tcx>,l:Local,points:&BTreeSet<Location>)->bool{\n', f'fn final_value(c:&Compiler<\'_, \'tcx>,l:Local,points:&BTreeSet<Location>)->bool{{\n        if {M}("M08"){{return true}}\n')
# M09 state: last_before_drop true whenever there is any point
rep('verify/state.rs', '        if points.is_empty(){return false}\n        for &start in points {', f'        if points.is_empty(){{return false}}\n        if {M}("M09"){{return true}}\n        for &start in points {{')
# M10 state check_permissions: outstanding-borrow-in-gap recheck disabled
rep('verify/state.rs', '                    if self.loans.get().iter().any(|k|c.bwf.borrow_set.location_map().get_index(k.index())\n                        .is_none_or(|(_,b)|b.borrowed_place().local==l)){', f'                    if !{M}("M10") && self.loans.get().iter().any(|k|c.bwf.borrow_set.location_map().get_index(k.index())\n                        .is_none_or(|(_,b)|b.borrowed_place().local==l)){{')
# M11 state check_permissions: "crossed a competing mark" disabled
rep('verify/state.rs', '                return deny(gaps,"crossed a competing mark",at)', f'                if !{M}("M11") {{ return deny(gaps,"crossed a competing mark",at) }}')
# M12 arms: wrong negation of `<`  ( !(x<k)  rendered as x > k )
rep('verify/arms.rs', '(BinOp::Lt, false) | (BinOp::Ge, true) => ">=",', f'(BinOp::Lt, false) | (BinOp::Ge, true) => if {M}("M12") {{">"}} else {{">="}},')
# M13 arms: equality negation swapped (== shown for the false leg)
rep('verify/arms.rs', '(BinOp::Eq, false) | (BinOp::Ne, true) => "!=",', f'(BinOp::Eq, false) | (BinOp::Ne, true) => if {M}("M13") {{"=="}} else {{"!="}},')
# M14 recheck: missing-path-condition recheck disabled (fail-open test)
rep('verify/recheck.rs', '            if self.condition_chain(p,last,cue,&switches).is_some(){return true}', f'            if {M}("M14") || self.condition_chain(p,last,cue,&switches).is_some(){{return true}}')
# M15 recheck scope_drops: scope resource always "dropped"
rep('verify/recheck.rs', '                *scope_resource =\n                    Some(ty.needs_drop(self.tcx, self.mir.typing_env(self.tcx)) && !ty.has_param());', f'                *scope_resource =\n                    Some({M}("M15") || (ty.needs_drop(self.tcx, self.mir.typing_env(self.tcx)) && !ty.has_param()));')
# M16 recheck scope_drops: accept a scope end even when the slot is touched again
rep('verify/recheck.rs', '                    .is_some_and(|s| s.contains(&cursor))\n                {\n                    break;\n                }', f'                    .is_some_and(|s| s.contains(&cursor)) && !{M}("M16")\n                {{\n                    break;\n                }}')
# M17 referent unique_reference: ignore escape (exposed) check
rep('verify/referent.rs', 'if self.exposed.contains(&l) || !self.mir.local_decls[l].ty.is_ref(){return None}', f'if (!{M}("M17") && self.exposed.contains(&l)) || !self.mir.local_decls[l].ty.is_ref(){{return None}}')
# M18 referent unique_reference: accept several reaching definitions (keep the last one)
rep('verify/referent.rs', 'if unique.replace(prev).is_some_and(|d|d!=prev){return None}', f'if unique.replace(prev).is_some_and(|d|d!=prev) && !{M}("M18"){{return None}}')
# M19 iteration: setup_dominates always true
rep('verify/iteration.rs', '    pub(super) fn setup_dominates(&self, setup: Location, next: Location) -> bool {\n', f'    pub(super) fn setup_dominates(&self, setup: Location, next: Location) -> bool {{\n        if {M}("M19") {{ return true; }}\n')
# M20 runtime: a variant (discriminant) test counted as a drop flag
rep('verify/runtime.rs', '                            variant = true;\n', f'                            variant = true;\n                            if {M}("M20") {{ flag = true; }}\n')
# M21 runtime: "required" ignores entries not covered (conditional drop reported unconditional only when tests exist)
rep('verify/runtime.rs', '        let required = entries.iter().all(|b| must.contains(b));', f'        let required = entries.iter().all(|b| must.contains(b)) || ({M}("M21") && !tests.is_empty());')
# M22 consequences: count moves inside macro expansions of the student's binding as not from expansion (macro_name dropped)
rep('verify/consequences.rs', 'let macro_name = self.expansion_site(at).map(|m| m.mac);', f'let macro_name = if {M}("M22") {{ None }} else {{ self.expansion_site(at).map(|m| m.mac) }};')
# M23 consequences: skip the reachability filter (moves on unreachable code get "can't use" sentences)
rep('verify/consequences.rs', '        for (at, local) in reads.0 {\n            if !self.reachable.contains(&at) || self.mir[at.block].is_cleanup {', f'        for (at, local) in reads.0 {{\n            if (!{M}("M23") && !self.reachable.contains(&at)) || self.mir[at.block].is_cleanup {{')
# M24 unstated_ends (scope-end dots): accept guard ref bindings and macro-declared bindings
rep('verify/consequences.rs', "if !decl.is_user_variable() || decl.is_ref_for_guard() || decl.source_info.span.from_expansion(){continue}", f"if !decl.is_user_variable() || (!{M}(\"M24\") && (decl.is_ref_for_guard() || decl.source_info.span.from_expansion())){{continue}}")
# M25 check_permissions: claimed loan-free points need not be reachable
rep('verify/state.rs', '                    if !c.reachable.contains(&point){return false}', f'                    if !{M}("M25") && !c.reachable.contains(&point){{return false}}')
print('ok')
