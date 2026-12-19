"""Build an isolated fault-injected checker. Zero switches in production.
A kill needs a passing clean pin and a failing assertion with the same
binary and exactly one fault active. Driver errors aren't kills."""
from pathlib import Path
import os,sys,subprocess as sp,re,shutil
b=Path(os.environ['B']); a=Path(os.environ['A'])
root=b/'predicate-src'
# A scratch copy, no VCS. Keep the cached target across runs.
for dir in ('rustviz-plugin','rustviz-lib','rustviz-cli','rustviz','mdbook-rustviz','playground','xtask'):
 shutil.copytree(dir,root/dir,dirs_exist_ok=True,ignore=shutil.ignore_patterns('target','node_modules','.git'))
for f in ['Cargo.toml','rust-toolchain.toml','Cargo.lock']:
 shutil.copy2(f,root/f)
base=root/'rustviz-plugin/src/text_oracle/v2'
rows={}
def change(k,file,expr,replacement,pin):
 p=base/(file+'.rs')
 s=p.read_text()
 check='std::env::var("RV3_CHECKER_FAULT").as_deref()==Ok("'+k+'")'
 match=re.search(expr,s)
 assert match is not None,(k,expr)
 p.write_text(s[:match.start()]+replacement.replace('FAULT','('+check+')').replace('OLD',match[0])+s[match.end():])
 rows[k]=pin
choice='possible_loan_requires_different_incoming_states'
change('path','verify',r'c\.qualify_paths\(&mut out\);','if !FAULT { OLD }','conditions_include_the_whole_route_to_the_move')
change('dominance','verify',r'if p == START_BLOCK\.start_location\(\) \|\| !region\.contains\(&loc\(p\)\) \{\s*return false;\s*\}',
 'if p==START_BLOCK.start_location() || !region.contains(&loc(p)){if FAULT {continue} return false;} ',choice)
change('predecessor','verify/state',r'!self\.in_scope\(k, x, true\) && !c\.live_since\(issue, None, loan\.region, x\)','FAULT || (OLD)',choice)
change('live_out','verify',r'if self\.live\.get\(\)\.contains\(l\) \{','if !FAULT && self.live.get().contains(l){','only_the_final_operand_read_can_be_last')
change('loan','verify',r'return self\.kind\(k\);','return self.kind(if FAULT {k ^ 1}else{k});','formatting_arguments_have_distinct_shared_loans')
change('operand','verify/transfer',r'argument: i \+ 1,','argument: if FAULT {(i^1)+1}else{i+1},','two_reborrows_of_one_rc_keep_the_correct_consumers_and_arguments')
change('macro_consumers','classify',r'if reads.is_empty\(\) \|\| writes != \[at\] \{','if FAULT || reads.is_empty() || writes!=[at] {','classify_only_internal_macro_results')
change('two_phase','classify',r'json!\("Reservation"\)','if FAULT{json!("Borrow")}else{OLD}','aggregate_activation_and_component_receipt_keep_their_own_slots')
change('boundary','classify',r'json!\("CallerBoundary"\)','if FAULT{json!("BorrowEnd")}else{OLD}','folded_caller_field_reads_keep_both_successors')
change('deref_mut','verify/aggregate',r'!candidate','(!candidate)^FAULT','rc_has_no_deref_mut_and_the_drop_trait_is_not_an_ordinary_call')
change('static','verify/transfer',r'r\.is_static\(\)','(OLD ^ FAULT)','captures_retain_their_mode')
change('activation','verify/missing',r'let slot = bd.assigned_place\(\);','let slot=if FAULT{bd.borrowed_place()}else{bd.assigned_place()};','reservation_activation_and_end_can_be_three_distinct_operations')
change('join','verify/state',r'if incoming.len\(\) >= 2 \{','if FAULT || incoming.len()>=2 {','a_never_typed_arm_does_not_feed_an_uninitialized_value_to_the_join')
change('destructor_path','verify/runtime',r'set.iter\(\).any\(\|&x\| x != other && !safe.contains\(&x\)\)','(FAULT ^ OLD)','moved_variant_payload_is_not_an_additional_drop')
change('possible','verify/state',r'return Some\(Access::BoxContents \{ possible \}\);','return Some(Access::BoxContents { possible: possible ^ FAULT });','contents_missing_in_only_one_entry_to_else')
change('definition','verify/delivery',r'let selected = \*selection\?.get\(defs.len\(\)\)\?;','let selected=*selection?.get(defs.len()+usize::from(FAULT))?;','conditional_reborrow_follows_both_reaching_definitions')
change('binding_definition','verify/delivery',r'let chosen = \*selection\?.get\(defs.len\(\)\)\?;','let chosen=*selection?.get(defs.len()+usize::from(FAULT))?;','selected_definitions_do_not_exchange_inputs_after_the_merge')
change('restriction','verify/state',r'restriction = Some\(Access::SharedLoan\)','restriction = Some(if FAULT{Access::Read}else{Access::SharedLoan})','shared_permission_prohibits_mutation_moves_and_replacement')
change('declared_region','verify/signature',r'if !tied \|\|','if (FAULT ^ !tied) ||','signature_for_library_receiver_and_lifetime_parameterized_result')
change('revisit','verify/interval',r'cyclic: cyclic\(&forward, &run\),','cyclic: !FAULT && cyclic(&forward,&run),','fixed_point_samples_recurrent_read_and_exclusive_loan')
change('temp_source','verify/companions',r'if !column.contains\(&source.source.id\)','if FAULT ^ !column.contains(&source.source.id)','assert_companion_temporary_drops_only_after_success')
change('hidden_return','verify/detached',r'!self.before_return\(at\)','(FAULT ^ OLD)','hidden_callee_parameter_drop_is_bound_to_its_call')
change('caller_cut','verify/demand',r'if !\(before \|\| during\) \|\| scope.before.contains\(&\(b, l\)\)','if !(before || during) || (FAULT ^ scope.before.contains(&(b,l)))','caller_reference_in_array_is_not_a_local_loan')
change('local_demand','verify/demand',r'let region_after = region.contains\(&loc\(to\)\);','let region_after = FAULT ^ region.contains(&loc(to));','reference_demand_and_inferred_region_are_distinct')
change('capture_slot','verify/environment',r'closure: exact.then_some\(\(field, name\)\)','closure: exact.then_some((if FAULT{field^1}else{field},name))','capture_and_fnmut_write_belong_to_different_bodies')
change('or_pattern','verify/state',r'if !seen.contains\(&\(issue, true\)\)','if !seen.contains(&(issue,!FAULT))','skipped_or_pattern_is_static_only')
change('operator_flag','verify/output',r'\|\| target.start_location\(\) != take','|| (FAULT ^ (target.start_location() != take))','closure_sum_returns_the_value_component')
change('residual','verify/success',r'if g.source != PlaceId::new\(self.tcx, slot\)','if FAULT ^ (g.source != PlaceId::new(self.tcx,slot))','two_question_marks_prepare_before_the_call')
change('arm_count','verify/path',r'if edges.len\(\) > 1','if !FAULT && edges.len() > 1','a_shared_test_reached_by_disjunction_needs_both_routes')
change('path_prefix','verify/path',r'if earlier.is_empty\(\)','if FAULT || earlier.is_empty()','two_tests_can_select_the_same_variant')
change('field','verify/state',r'let part = c.named\(p\);','let part=if FAULT{None}else{c.named(p)};','a_tuple_slot_can_be_read_after_the_other_moves')
change('location','verify/binding',r'loan.issue==format!\("\{bb:\?\}"\)','(FAULT ^ (OLD))','a_clone_receiver_binds_the_original_ref_operation')
change('join_history','verify/state',r'if !seen.contains\(&\(at, true\)\)','if !seen.contains(&(at,!FAULT))','replacing_the_reference_field_kills_a_present_loan')
change('recipient','verify/transfer',r'first.successor_within_block\(\) != \*issue','(FAULT ^ (OLD))','shared_endings_name_the_fields_that_received_the_reborrows')
change('loop_exit','verify/path',r'if scopes.next\(\).is_some\(\) \|\| scope.hi\(\) > point.lo\(\)','if scopes.next().is_some() || (FAULT ^ (scope.hi()>point.lo()))','unique_loop_exit_is_not_a_fresh_test_on_the_suffix')
change('guard_label','verify/path',r'if same==1 \{','OLD let label=if FAULT{"other".to_owned()}else{label};','written_guard_and_literal_keep_their_complete_paths')
change('arm_coverage','verify/path',r'\|\| !self\.forces_test\(leg.block,at.block\)','|| (FAULT ^ !self.forces_test(leg.block,at.block))','written_guard_and_literal_keep_their_complete_paths')
change('future_field','verify/detached',r'ops\.iter\(\)\.nth\(field.index\(\)\)','ops.iter().nth(field.index() ^ usize::from(FAULT))','the_future_body_is_a_distinct_drop_domain')
change('future_producer','svg',r'if !on_destination \|\| !creations\.contains','if !on_destination || FAULT || !creations.contains','the_future_body_is_a_distinct_drop_domain')
change('scope_association','svg',r'let anchor=\(id!=head && !mixed.contains\(&p.node\(\)\)\)','let anchor=(id!=head && (FAULT ^ !mixed.contains(&p.node())))','shared_arm_is_proved_separately_for_every_sentence')
awaited='polling_uses_a_separate_frame_and_the_actual_ready_payload'
nested='a_second_capture_proves_both_parent_environments'
change('nested_root','verify/inline',r'parent.get_root_variable\(\)!=cap.get_root_variable\(\)','(FAULT ^ (OLD))',nested)
change('nested_slot','verify/inline',r'let parent=self.tcx.closure_captures\(outer\).get\(slot.index\(\)\)\?;', 'let parent=self.tcx.closure_captures(outer).get(slot.index() ^ usize::from(FAULT))?;',nested)
change('poll_variant','verify/delivery',r'!self.tcx.is_lang_item\(adt.variant\(\*variant\).def_id,LangItem::PollReady\)','(FAULT ^ (OLD))',awaited)
change('poll_discr','verify/delivery',r'\|\| q!=destination \|\| targets.target_for_value','|| (FAULT ^ (q!=destination)) || targets.target_for_value',awaited)
change('poll_relay','verify/delivery',r'\|\| self.definitions.get\(&l\)\?.as_slice\(\)!=\[read\] \|\| self.names','|| (FAULT ^ (self.definitions.get(&l)?.as_slice()!=[read])) || self.names',awaited)
change('poll_scope','verify',r'p.execution.poll=Some\(frame.clone\(\)\);','if !FAULT{ OLD }',awaited)
change('await_input','verify/delivery',r'self.tcx.is_lang_item\(id,rustc_hir::LangItem::IntoFutureIntoFuture\)','(FAULT ^ (OLD))',awaited)
change('hidden_wrapper','classify/skipped',r'if visible\(at\) \{','if !FAULT && visible(at) {','explicit_skip_cannot_hide_either_visible_endpoint')
change('hidden_let','classify/skipped',r'if lines.contains\(&line\) \{','if FAULT || lines.contains(&line) {','skip_is_a_source_comment_on_a_binding')
change('aggregate_holder','verify/binding',r'Rvalue::Aggregate\(_,inputs\)=>inputs.iter\(\).any\(\|x\|x.place\(\)==Some\(\*dst\)\)','Rvalue::Aggregate(_,inputs)=>!FAULT && inputs.iter().any(|x|x.place()==Some(*dst))','explicit_skip_cannot_hide_either_visible_endpoint')
change('cleanup_loan','verify/state',r'if without\.loan_live_at\.get\(&point\)\.is_some_and\(\|set\|set\.contains\(&idx\)\)','if !FAULT && without.loan_live_at.get(&point).is_some_and(|set|set.contains(&idx))','cleanup_is_relevant_when_it_keeps_the_loan_live')
change('macro_panic','classify',r'if !matches!\(arg,1\|2\)','if FAULT || !matches!(arg,1|2)','assertion_failure_report_is_internal_but_both_operands_are_real')
exec((a/'opus.py').read_text())
change('guard_binding','verify/binding',r'!self\.mir\.local_decls\[l\]\.is_ref_for_guard\(\)','FAULT || OLD','reference_limits_and_guard_views_are_distinct')
change('leg_liveness','verify/missing',r'\|\| !self\.dead_on_entry\(to,l\)\{continue\}', '|| (self.dead_on_entry(to,l)==FAULT){continue}','reference_limits_and_guard_views_are_distinct')
change('wrong_write_source','verify/referent',r'if !q\.is_indirect\(\)\{return self\.named\(\*q\)\}', 'if !q.is_indirect(){return self.named(if FAULT {Place::from(Local::from_usize(1))}else{*q})}','a_write_ends_a_direct_use_and_changes_the_referent')
change('write_loan_index','verify/referent',r'\.get_index_of\(&issue\)\?;', '.get_index_of(&issue)? + usize::from(FAULT);','a_write_ends_a_direct_use_and_changes_the_referent')
change('guard_type','verify/referent',r'if !proof\.exclusive \|\|','if FAULT || !proof.exclusive ||','writes_via_the_loop_entry_and_guard_have_owner_dots')
change('loop_setup','verify/referent',r'if yielded==\*product','if !FAULT && yielded==*product','writes_via_the_loop_entry_and_guard_have_owner_dots')
change('capture_glue','verify/runtime',r'ty::Closure\(id,args\) if q.local.index\(\)==1','ty::Closure(id,args) if !FAULT && q.local.index()==1','joined_thread_drops_the_owned_capture_inside_the_closure')
# A distinct experiment, mutating the product at the facts boundary.
# Deleting a row must be detected even if the checker reports no lie.
product=root/'rustviz-plugin/src/facts/mod.rs'
source=product.read_text()
needle='let facts = body::body_facts(tcx, bwf, func.clone(), bindings);'
assert source.count(needle)==1
product.write_text(source.replace(needle,needle.replace('let facts','let mut facts')+"""
            if std::env::var("RV3_DROP_FACT").as_deref()==Ok("Move"){
                for row in &mut facts.rows{
                    row.facts.retain(|ev| !matches!(ev.fact,schema::Fact::Move{..}));
                }
            }"""))
change('returned_target','verify/transfer',r'if !self\.returns_intact\(cursor\)\{return None\}\s*return Some\(\(BorrowUse::Returned',
 'if FAULT ^ !self.returns_intact(cursor){return None} return Some((BorrowUse::Returned','a_selected_return_is_a_reborrow_through_each_mutable_parameter')
change('part_after','verify/state',r'if self\.dead\.get\(\)\.contains\(root\.local\) \|\| self\.init\.get\(\)\.contains\(path\)',
 'if self.dead.get().contains(root.local) || (FAULT ^ self.init.get().contains(path))','the_let_else_dot_explains_the_source_after_success')
change('through_base','verify/binding',r'h\.id\.local!=loan\.source\.id\.local',
 '(FAULT ^ (OLD))','shared_reborrow_and_constant_index')
change('scope_binding','verify/consequences',r'\(bound!=empty\)\.then_some\(bound\)','(bound!=empty).then_some(FAULT ^ bound)','fallible_initializer_has_two_distinct_storage_ends')
change('loop_lowering','verify/transfer',r'let for_loop = i == 0','let for_loop = !FAULT && i == 0','a_for_loop_names_the_input_and_items_without_hidden_next_calls')
change('guard_copy','verify/missing',r'let copy=self.tcx.type_is_copy_modulo_regions','let copy=FAULT ^ self.tcx.type_is_copy_modulo_regions','guard_of_a_temporary_is_stated_on_the_pattern_binding')
change('input_branch_live','verify/demand',r'!self.dead_on_entry\(other,l\)','!FAULT && OLD','branch_exit_validates_the_input_and_the_current_reference_separately')
change('operand_hir','verify/arguments',r'let pat=body.params\[i\].pat;', 'let pat=body.params[if FAULT{0}else{i}].pat;', 'local_parameter_names_follow_the_declaration')
change('two_phase_intervening','verify/state',r'if use_of.1\{return None\}', 'if use_of.1 && !FAULT{return None}', 'a_nested_read_requires_the_reservation_explanation')
change('residual_family','verify/success',r'family=match \(input.ty', 'family=if FAULT{"Option"}else{match (input.ty','a_fallible_call_proves_success_and_error_separately')
s=base/'verify/success.rs'
s.write_text(s.read_text().replace('_=>"Try"\n        };','_=>"Try"\n        }};'))
change('field_predecessor','verify/state',r'if self.md.loc_map\[p\].iter\(\).any\(\|&m\|self.md.moves\[m\].path==path\)', 'if !FAULT && self.md.loc_map[p].iter().any(|&m|self.md.moves[m].path==path)', 'an_open_struct_drop_distinguishes_the_skipped_field_from_what_is_dropped')
change('literal_lexer','verify/aggregate',r'let literal=!c.span.is_dummy\(\)', 'let literal=!FAULT && !c.span.is_dummy()', 'a_constant_str_can_be_reborrowed_into_the_variable')
change('move_path_coverage','verify/state',r'&& coverage && !extra_sites.is_empty\(\)', '&& (coverage || FAULT) && !extra_sites.is_empty()', 'a_break_operand_needs_a_cut_inside_the_stroke')
change('drop_obligation','verify/state',r'if !regions.is_empty\(\) && input.var_dropped_at', 'if !FAULT && !regions.is_empty() && input.var_dropped_at', 'empty_drop_mentions_only_the_borrow_that_dropck_needs')
change('borrowed_iterator_escape','classify',r'if inside_loop\(mir,span,at\)', 'if FAULT || inside_loop(mir,span,at)', 'an_iterator_item_can_keep_a_reference_in_the_map')
change('named_return_type','verify/selection',r'holder.id!=PlaceId::local\(x.local\) \|\| holder.ty!=Category::SharedRef', 'FAULT || OLD', 'a_named_immutable_return_copies_only_the_reference')
change('unread_for_let','verify/missing',r'Some\(StatementKind::FakeRead\(r\)\) if matches!\(r\.0,FakeReadCause::ForLet\(None\)\)', 'OLD && !FAULT', 'for_let_check_is_not_a_student_read')
change('assigned_whole','verify/missing',r'if arrivals.contains\(&\(l,at\)\)', 'if FAULT || arrivals.contains(&(l,at))', 'whole_stores_on_folded_arms_keep_their_two_definitions')
change('parameter_return','verify/binding',r'&& uses.returns.contains\(&at\) &&\s+self.reachable.contains\(&at\)', '&& !FAULT OLD', 'parameter_scope_does_not_claim_the_loan_ends')
change('raw_pointer_target','verify/referent',r'ty::RawPtr\(_,m\) if m.is_mut\(\)=>true', 'ty::RawPtr(_,m) if m.is_mut() && !FAULT=>true','a_raw_pointer_write_does_not_prove_an_alias')
change("scrutinee_successor","verify/missing",r"if !self.real_edge\(\*split,at\) \|\| self.exposed.contains","if FAULT || !self.real_edge(*split,at) || self.exposed.contains","the_selected_pattern_can_be_the_last_use_of_an_item")
change('through_loan','verify/state',r'p.execution.shared_target=Some\(k.index\(\)\);','if !FAULT{OLD}','an_immutable_reborrow_blocks_writing_through_a_mutable_reference')
change('through_fork','verify/state',r'p.execution.shared_target.is_none\(\) && run.contains\(b\)','!FAULT && OLD','the_restriction_on_an_option_at_the_fork_does_not_extend_past_the_merge')
change('fallthrough_gap','verify/state',r'if !matches!\(p.domain.witness,MarkWitness::DrawnSpan\{from:Cut::OnEdge\(\.\.\)\|Cut::AfterNormal\(_\)', 'if FAULT || !matches!(p.domain.witness,MarkWitness::DrawnSpan{from:Cut::OnEdge(..)|Cut::AfterNormal(_)', 'a_temporary_formatting_borrow_is_over_in_the_following_gap')
change('loop_scope','verify/path',r'self.loop_scope_exit\(p,split,leg\)','!FAULT && OLD','the_scope_after_a_while_let_is_on_the_common_exit')
change('member_type','verify',r'p.execution.result_type=c.value_label\(q\);','p.execution.result_type=c.value_label(if FAULT{Place::from(q.local)}else{q});','member_value_uses_the_projected_type')
change('fieldless_tag','verify/runtime',r'variant.is_none\(\) && def.variant\(v\).fields.is_empty\(\)','!FAULT && OLD','both_outcomes_of_a_let_else_account_for_the_drop_of_the_input')
change('closure_return','verify/transfer',r'self.environment\(place\).is_some\(\) &&','!FAULT && OLD','the_return_place_receives_the_moved_closure_capture')
change('region_consumer','verify/lifetimes',r'c\.run\(site,kill\)\.is_some\(\)','!FAULT && OLD','region_lifetimes_can_continue_after_the_borrow_checker_kills_a_loan')
change('region_successor','verify/lifetimes',r'!exits.get\(&y\)','!exits.get(if FAULT{&x}else{&y})','region_lifetimes_can_continue_after_the_borrow_checker_kills_a_loan')
change('hidden_shared','verify/lifetimes',r'!simple\(&loan.issue,loan.region\)','FAULT || OLD','an_iterator_item_can_keep_a_reference_in_the_map')
change('try_carrier','verify/caller',r'!demand\.through\.contains\(&\(last,origin.as_u32\(\)\)\)','FAULT || OLD','the_common_question_dot_can_contrast_both_checked_outcomes')
change('mutable_gap','verify/state',r'if touches_run && run.iter\(\).all','if !FAULT && touches_run && run.iter().all','permissions_before_and_after_a_two_phase_receiver_activates')
change('activation_dominance','verify/state',r'active.dominates\(at,c.mir.basic_blocks.dominators\(\)\)','!FAULT && OLD','permissions_before_and_after_a_two_phase_receiver_activates')
change('field_conflict','verify/state',r'target.projection.starts_with\(&place.projection\)','!FAULT && OLD','a_field_loan_excludes_the_whole_and_the_borrowed_field')
change('carry_join','verify/state',r'reach.contains\(&at\) && self.in_scope\(k,at,false\)','!FAULT && OLD','either_owner_may_be_borrowed_at_the_join')
change('field_before_move','verify/state',r'!sites.is_subset\(&prefix\)','FAULT || OLD','readable_field_until_its_own_move')
change('loop_latch','verify/state',r'lo<hi && \*b==hi &&','!FAULT && OLD','the_latch_is_not_the_break_exit')
change('rank_move','verify/consequences',r'Fact::Consumed\{source,..\} if d==0','OLD && !FAULT','the_store_after_consumption_goes_last')
change('array_coercion','verify/referent',r'!matches!\(owner.ty\(self.mir,self.tcx\).ty.kind\(\),ty::Array','FAULT || OLD','slice_write_reaches_unsized_array')
change('index_trait','verify/referent',r'self.tcx.trait_of_assoc\(def\)\?!=self.tcx.lang_items\(\).index_mut_trait\(\)\?','FAULT || OLD','index_mut_updates_the_vector')
change('copy_trait','verify/copy_trait',r'let copy=self.tcx.type_is_copy_modulo_regions','let copy=FAULT ^ self.tcx.type_is_copy_modulo_regions','one_copy_explanation_for_each_concrete_type')
change('shadow_parent','verify/state',r'!self.tcx.hir_parent_iter\(inner.1\)','FAULT || OLD','shadowing_hides_a_distinct_binding_without_replacing_it')
change('call_gap','verify/consequences',r'tmp!=actual\|\|self.consumer\(start,\*tmp\)!=Some\(at\)','FAULT || OLD','owner_permission_lists_are_complete_or_absent')
change('static_pointer','verify/aggregate',r'c.check_static_ptr\(self.tcx\)!=Some\(def_id\)\{return None\}\n                    path.reverse',r'FAULT || OLD','static_pointer_and_reborrow_identify_the_static')
change('upcoming_move','verify/consequences',r'm.0==hi && answer.replace','!FAULT && OLD','a_whole_move_is_announced_only_at_the_last_clear_gap')
change('type_cue','templates',r'matches!\(proof.fact\(\),Fact::CopyBehavior\{\.\.\}\|Fact::ReferenceType\{\.\.\}\)','!FAULT && OLD','transfer_paths_do_not_qualify_type_properties')
change('move_reason','verify/copy_trait',r'if !copy && p.arm.is_none','if !FAULT && !copy && p.arm.is_none','a_whole_move_is_announced_only_at_the_last_clear_gap')
arm_entry='arm_entry_is_a_separate_move_and_borrow_check'
change('arm_entry_gap','verify/state',r'extra_sites\.insert\(arm\);','if !FAULT { OLD }',arm_entry)
change('contact_loan','verify/state/crossing',r'let access = Access::Contact \{\s*target,\s*mutable,\s*line,\s*loan: k,','let access = Access::Contact {target,mutable,line,loan: if FAULT{k^1}else{k},',arm_entry)
new='a_match_read_and_an_unindexed_payload_region_have_distinct_compiler_witnesses'
change('test_value','verify/consequences',r'!matches!\(place.ty\(self.mir,self.tcx\).ty.kind\(\),ty::Bool\|ty::Int\(_\)\|ty::Uint\(_\)\|ty::Char\)','FAULT || OLD',new)
change('payload_field','verify/temporary_loans',r'adt.variant\(\*v\).fields.len\(\) != 1','adt.variant(*v).fields.len() != if FAULT {2} else {1}',new)
change('guard_origin','verify/temporary_loans',r'bd.borrowed_place\(\).as_local\(\) == Some\(dest.id.local\)','!FAULT && OLD','temporary_loan_is_distinct_from_the_cell_loan')
change('while_header','verify/path',r'if header && self.while_path\(p,split,leg\)','if header && self.while_path(p,split,if FAULT{split}else{leg})','selected_payload_requires_both_the_return_and_the_extraction_leg')
change('retained_index','verify/referent',r'replacement_block\(drop,slot\)','replacement_block(drop,if FAULT{Place::from(slot.local)}else{slot})','indexed_replacement_drops_the_old_resource')
change('activation_normal','verify/selection',r'!self.real_edge\(activation,after\)','!self.real_edge(activation,if FAULT{reserve}else{after})','explicit_mutable_input_has_its_own_hidden_activation_and_visible_return')
change('passed_variant','verify/environment',r'v.fields.len\(\)!=fields.len\(\)','v.fields.len()!=fields.len()+usize::from(FAULT)','distinguish_nested_constructor_arguments_at_each_box_call')
change('zero_fields','verify/arguments',r'if !v.fields.is_empty\(\) \{return None\}','if FAULT == v.fields.is_empty() {return None}','result_mentions_only_the_actual_empty_constructor_or_closure')
drop_exit='shared_drop_is_definite_only_on_the_initialized_exit'
change('drop_join','verify/state',r'self.seek\(start,start!=at\);','if FAULT{self.seek(at,false)}else{OLD}',drop_exit)
change('empty_path','verify/state',r'\*empty=self.descendants','*empty=!FAULT && self.descendants','a_folded_operand_cannot_authorize_a_sibling_exit')
change('drop_maybe','verify/state',r'if self.descendants\(checked\)\?\.iter\(\).any','if !FAULT && self.descendants(checked)?.iter().any',drop_exit)
change('drop_return','verify/state',r'route.get\(1\)==Some\(&success.start_location\(\)\)','route.get(usize::from(!FAULT))==Some(&success.start_location())',drop_exit)
change('scope_set','verify',r'all!=BTreeSet::from\(\[a,b\]\)','all!=BTreeSet::from([a,if FAULT{a}else{b}])','both_scope_exits_prove_the_same_empty_product')
branch_pin='the_hovered_side_keeps_the_permission_and_the_join_keeps_the_move'
ref_pin='brackets_and_give_back_arrows_keep_distinct_borrows'
change('leg_index','verify/captions',r'let a=arms\.get\(index\)\?;', 'let a=arms.get(if FAULT{index^1}else{index})?;',branch_pin)
change('reborrow_live','verify/state',r'&& self\.in_scope\(other,at,false\)\{return false\}', '&& !FAULT && self.in_scope(other,at,false){return false}', 'a_mutable_bracket_spanning_another_loan_must_not_grant_access')
change('bracket_region','verify/state',r'!self\.in_scope\(k,at,false\) \|\|\s+self\.reference_slot', 'FAULT || OLD',ref_pin)
change('shadow_scope','verify/captions',r'old\.source_info\.scope!=s\{continue\}', 'FAULT || OLD',branch_pin)
change('drop_leg','verify/captions',r'!ids\.iter\(\)\.any\(\|&j\|\{', 'FAULT || OLD',branch_pin)
change('arrow_loan','verify/captions',r'BorrowEnd@\{at:\?\}~\{to:\?\}/loan\{idx\}"\)\)\);','BorrowEnd@{at:?}~{to:?}/loan{}",if FAULT{idx^1}else{idx})));',ref_pin)
change('wrong_arm_moves','verify/state',r'if other\(span\)\{return true\}', 'if !FAULT && other(span){return true}',branch_pin)
change("closed_interval","verify/state",r"row>=stop \&\& row>start", "row>=stop && (FAULT || row>start)","no_ownership_across_a_move_in_a_one_row_guard")
change("argument_before_mut","verify/transfer",r"if !supplies\(read,\*destination\) \|\| self.straight\(read,call\).is_none\(\)", "if FAULT || !supplies(read,*destination) || self.straight(read,call).is_none()", "a_nested_read_requires_the_reservation_explanation")
change("arrival_row","../../facts/body/legs_and_rows",r"&& arms.branch_spans.labeled.contains\(&span\)","&& !FAULT OLD","labelled_arrival_occurs_after_the_body")
change("let_else_sibling","verify/state",r"if other_leg\(end\)\{continue\}","if !FAULT && other_leg(end){continue}","partial_move_covers_both_let_else_outcomes_on_the_selected_leg")
change("conditional_payload","templates",r"if prefix\(proof\).is_some_and\(\|cue\| cue.split_whitespace\(\).count\(\)\+text.split_whitespace\(\).count\(\)>25\)", "if !FAULT && prefix(proof).is_some_and(|cue| cue.split_whitespace().count()+text.split_whitespace().count()>25)", "same_cleanup_has_distinct_variant_tests_on_two_returns")
change("two_phase_deref","verify/transfer",r"\[ProjectionElem::Deref\] if matches!\(self.mir.local_decls\[target.local\].ty.kind\(\),","[ProjectionElem::Deref] if !FAULT && matches!(self.mir.local_decls[target.local].ty.kind(),","two_phase_read_through_parameter_names_receiver_and_referent")
change("swap_consequence","templates",r"if prefix\(proof\).is_some_and\(\|cue\|cue.split_whitespace\(\).count\(\)\+long.split_whitespace\(\).count\(\)>25\)", "if !FAULT && prefix(proof).is_some_and(|cue|cue.split_whitespace().count()+long.split_whitespace().count()>25)", "both_moves_during_a_conditional_swap_have_consequences")
change("binding_too_early","verify/attachment",r"\) && lo <= line\s+&& line < hi",") && !FAULT && lo <= line && line < hi","names_become_available_after_the_entire_initializer")
change("join_before_tail","verify/attachment",r"if extents.labelled.iter\(\).any", "if !FAULT && extents.labelled.iter().any","early_break_does_not_join_the_fallthrough")
change("reference_binding","verify/captions",r"!\*m && place.ty==Category::MutRef","!FAULT && OLD","parameter_header_distinguishes_mutable_reference_from_binding")
change("folded_scope_condition","verify",r"if !other.is_empty\(\) && \(label.is_none", "if !FAULT && !other.is_empty() && (label.is_none","folded_exits_keep_their_own_binding_history")
change("return_as_break","verify/path",r"if !wild\.4\.iter\(\)\.any", "if !FAULT && !wild.4.iter().any","returning_inside_a_loop_is_not_a_break")
change("merged_origin","verify/state",r"let specific=entries\.iter\(\)\.all", "let specific=FAULT || entries.iter().all","each_branch_names_only_its_own_borrow")
change("sibling_extent","templates",r"if target.id!=place.id && place.id.contains\(&target.id\)=>","if !FAULT && target.id!=place.id && place.id.contains(&target.id)=>","a_field_loan_distinguishes_siblings_from_the_whole")
change("environment_holder","verify/state",r"if p.execution.exclusive.as_ref\(\).is_some_and\(\|target\|","if !FAULT && p.execution.exclusive.as_ref().is_some_and(|target|","only_the_capture_is_accessible_inside_the_closure")
change("later_field","verify/state",r"if move_line<hi\{continue\}","if move_line<hi || (FAULT && move_line>hi){continue}","a_later_move_does_not_hide_a_readable_sibling")
change("second_index","verify/state",r"if names.len\(\)>1 && names.contains\(missing\)","if !FAULT && names.len()>1 && names.contains(missing)","both_element_moves_are_named_on_the_array")
if __name__=='__main__':
 env=dict(os.environ,CARGO_PROFILE_DEV_DEBUG='0',CARGO_PROFILE_TEST_DEBUG='0',CARGO_TARGET_DIR=str(b/'predicate-target'))
 with (b/'predicate-build.log').open('w') as fh:
    sp.run(['cargo','build','--locked','-p','rustviz-plugin'],cwd=root,env=env,stdout=fh,stderr=fh,check=True)
 env['CARGO_TARGET_DIR']=str(Path('target/light').absolute())
 env['PATH']=str(b/'predicate-target/debug')+':'+env['PATH']
 def run(name,fault,pin):
    proof=b/('accepted-'+name)
    if proof.exists():proof.unlink()
    p=sp.run(['cargo','test' ,'--locked','-p','rustviz-lib','--test','tooltip_v2',pin,'--','--exact','--nocapture'],capture_output=True,text=True,env=dict(env,RV3_CHECKER_FAULT=fault,RV3_CHALLENGE=name.removesuffix("-clean"),RV3_ACCEPTED=str(proof)))
    logs=p.stderr+p.stdout
    if proof.exists() and p.returncode==0:logs+="\nBAD PROOF: "+proof.read_text()
    (b/('predicate-'+name+'.log')).write_text(logs)
    return p.returncode,logs
 alive=[]
 if not sys.argv[1:] or 'product_event' in sys.argv[1:]:
    test=sp.run([sys.executable,'scripts/rv3_rustc_events.py','--control'],text=True,env=env,capture_output=True)
    (b/'product-control.log').write_text(test.stdout+test.stderr)
    print(test.stdout.strip() or 'invalid product control',flush=True)
    if test.returncode: alive.append('product_event')
 for k,pin in rows.items():
    if sys.argv[1:] and k not in sys.argv[1:]:continue
    ret,log=run(k+'-clean','clean',pin)
    if ret or '1 passed' not in log or 'BAD PROOF:' in log:
        print('invalid control',pin,flush=True);alive.append(k);continue
    ret,log=run(k,k,pin)
    killed=ret and '1 failed' in log and 'panicked at rustviz-lib/tests/tooltip_v2.rs' in log and 'driver panicked' not in log and 'error: could not compile' not in log
    if 'BAD PROOF:' in log:
        print(k,pin,'killed',log.split('BAD PROOF:')[-1][:150],flush=True);continue
    if not killed:alive.append(k)
    print(k,pin,'killed' if killed else 'SURVIVED',re.search(r'panicked at [^\n]+',log)[0] if killed else '',flush=True)
 print(len(sys.argv[1:]) or len(rows),'perturbations, surviving or invalid:',alive)
 sys.exit(int(bool(alive)))
