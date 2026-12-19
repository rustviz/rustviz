"""Additional proof faults. Input challenges run unchanged in the control
and mutant builds. They make adversarial, well-typed candidate requests
that the normal renderer is designed never to propose. The crash of a
driver is not a kill. The witness of an accepted bad request is a kill.
"""
from pathlib import Path
def plug(file,needle,addition):
    path=base/(file+'.rs')
    s=path.read_text()
    assert s.count(needle)==1,(file,needle)
    path.write_text(s.replace(needle,addition.replace('ORIGINAL',needle)))
def accepted(test,msg):
    return 'if '+test+' {std::fs::write(std::env::var_os("RV3_ACCEPTED").unwrap(),format!('+msg+')).unwrap();}'
def control(k):
    return '(std::env::var("RV3_CHALLENGE").as_deref()==Ok("'+k+'"))'
change('M01','verify/path',r'\.all\(\|&to\| !self.real_edge\(from, to\) \|\| region.contains\(&to.block\)\)', '.all(|&to| FAULT || !self.real_edge(from,to) || region.contains(&to.block))','conditions_include_the_whole_route_to_the_move')
change('M02','verify/path',r'choices.push\(edge\);','OLD if FAULT {break}', 'all_the_earlier_assertions_are_required')
change('M03','verify/state',r'return Some\(Access::ExclusiveLoan\)','return Some(if FAULT{Access::Read}else{Access::ExclusiveLoan})', 'fixed_point_samples_recurrent_read_and_exclusive_loan')
change('M04','verify/state',r'if self\.uninit.get\(\).contains\(paths\[0\]\) \{','if !FAULT && self.uninit.get().contains(paths[0]){','joins_keep_moved_ancestors_and_fresh_storage_distinct')
change('M05','verify/state',r'for &child in &paths\[1\.\.\] \{\s*if !self.uninit.get','for &child in &paths[1..] {if FAULT || !self.uninit.get','field_move_and_remaining_access')
change('M06','verify',r'&& !region.contains\(&loc\(to\)\)\s*&& self.live_since','&& (FAULT || !region.contains(&loc(to))) && self.live_since','reference_demand_and_inferred_region_are_distinct')
# Future-use scan: inject one erroneous later use in the input relation
# without changing the live-out bit. Both independent tests must hold.
# Keep the ordinary request intact in the clean and faulted drivers.
# Submit an additional challenged relation to the very same function.
def challenge(k,file,sig,name,args,why):
    needle='fn '+name+sig
    replacement=needle+"""
        if """+control(k)+"""{
            """+accepted("self.challenge"+k+"("+args+",true).is_some()",why)+"""
        }
        self.challenge"""+k+"("+args+",false)\n    }\n    fn challenge"+k+sig.replace(",\n    ) ->",") ->").replace(") ->",",invalid:bool) ->",1)
    plug(file,needle,replacement)
challenge("M07","verify","(&mut self, at: Location, p: &PlaceId) -> Option<Fact> {","final_reference_read","at,p",'"last use despite a later use of {:?} at {:?}",p,at')
challenge("M08","verify/runtime","(\n        &self,\n        c: &Compiler<'_, 'tcx>,\n        at: Location,\n        p: &PlaceId,\n    ) -> Option<(Fact, String)> {","skipped_payload","c,at,p",'"NoPayload accepted without var_dropped_at at {:?}",at')
plug('verify','if seen.len() > 4096\n                || step.uses.contains(&l.as_u32())', '''let mut future_uses=step.uses.clone();
            if invalid {future_uses.insert(l.as_u32());}
            if seen.len() > 4096 || future_uses.contains(&l.as_u32())''')
change('M07','verify',r'future_uses.contains\(&l.as_u32\(\)\)','(!FAULT && OLD)','the_last_direct_read_of_a_repointed_binding_needs_no_unique_origin')
# The old arguments-only restriction is gone. The replacement requires
# var_dropped_at and initialization for locals and arguments alike.
plug('verify/runtime','let checked = drop_use && init.get().contains(root);','ORIGINAL let checked=checked && !invalid;')
change('M08','verify/runtime',r'if !checked \{return None\}', 'if !FAULT && !checked {return None}', 'moved_variant_payload_is_not_an_additional_drop')
plug('classify','common.retain(|&x|internal(local,x));','''if '''+control('M09')+''' {
    for &scope in &common{
        for (candidate,d) in mir.local_decls.iter_enumerated(){
            if d.is_user_variable() && !d.source_info.span.from_expansion(){
            '''+accepted('internal(candidate,scope)','"C1 accepted external binding {candidate:?} inside {scope:?}"')+''' }
        }
    }}
    ORIGINAL''')
change('M09','classify',r'!mir.local_decls\[l\].is_user_variable\(\)','FAULT || OLD','reserve_then_transfer_to_push')
# Re-submit the same installation with its read coordinate missing.
plug('census','    let pr = &t.proof;\n    // A return directly','''    if '''+control('M10')+''' && t.proof.read.is_some() && matches!(p.fact(),Fact::Store{stored:Some(_),..}){
        let mut bad=t.clone();bad.proof.read=None;
        '''+accepted('delivered(&bad,p)','"credited Store despite missing read {:?}",t.proof.read')+'''
    }
ORIGINAL''')
change('M10','census',r'pr.read != Some\(s.read\)','(!FAULT && OLD)','vector_receipts_recover_the_inner_read_and_final_store')
plug('verify','    c.scope_drops(&mut out);','''    if '''+control('M11')+' || '+control('M12')+''' {
        for l in mir.args_iter(){
            let p=PlaceId::local(l);
            let slot=c.bwf.borrow_set.location_map().len();
            let mut edges=vec![];
            for (&a,next) in &c.next.clone(){
                for &b in next{
                    if !c.real_edge(a,b) {continue}
                    c.live.seek_after_primary_effect(b);
                    if c.live.get().contains(l){edges.push((a,b))}
                }
            }
            for &(a,b) in &edges {
                let w=MarkWitness::Edge(a,b);
                '''+accepted(control('M11')+' && c.caller_boundary(&p,slot,&w).is_some()','"accepted live caller edge {w:?}"')+'''
                for &(x,y) in &edges{
                    if x==a{continue}
                    let u=MarkWitness::Union(vec![MarkWitness::Edge(a,b),MarkWitness::Edge(x,y)]);
                    '''+accepted(control('M12')+' && c.caller_boundary(&p,slot,&u).is_some()','"accepted union of live caller edges {u:?}"')+'''
                }
            }
        }
    }
ORIGINAL''')
change('M11','verify/caller',r'if !self.real_edge\(\*a, \*b\) \|\| !self.dead_on_entry\(\*b, l\)','if !self.real_edge(*a,*b)||(!FAULT && !self.dead_on_entry(*b,l))','three_direct_uses_have_only_one_final_caller_boundary')
change('M12','verify/caller',r'\|\| !self.dead_on_entry\(\*b, l\)\s*\|\| !self.dead_on_entry\(\*d, l\)','|| (!FAULT && (!self.dead_on_entry(*b,l)||!self.dead_on_entry(*d,l)))','a_joined_use_cannot_end_before_the_common_read')
change('M13','verify/interval',r'if blocked.contains\(&start\)','if FAULT{blocked.clear()} OLD','an_unfinished_block_cannot_authorize_a_read')
change('M14','verify/state',r'if p.projection.is_empty\(\) && c.continuous\(k.index\(\), at\) \{','if p.projection.is_empty() && (FAULT || c.continuous(k.index(), at)) {','the_other_match_arm_does_not_freeze_the_owner')
change('M15','verify',r'&& self.live_since\(issue, loan.index, loan.region, at\)','&& (FAULT || self.live_since(issue, loan.index, loan.region, at))','reference_demand_and_inferred_region_are_distinct')
change('M16','verify/escape',r'state.extend\(e.seeds.iter\(\).copied\(\)\);','if !FAULT{OLD}','a_pointer_to_a_reference_slot_is_an_exposure')
needle='if c["effect"]["role"]=="Borrow" && (role=="Reservation")!=matches!(p.fact(),Fact::Reserve{..}){return None}'
plug('census',needle,'''let authorize=|role:&Value|->Option<()>{ORIGINAL Some(())};
                if '''+control('M17')+''' && role=="Reservation" && matches!(p.fact(),Fact::Reserve{..}){
                    '''+accepted('authorize(&json!("Borrow")).is_some() && !used.contains(&(*i,0)) && matches_effect(checked,p,w,&issues)','"started-borrow role credited by a reservation at {:?}",w')+'''
                }
                authorize(&role)?;''')
change('M17','census',r'if c\["effect"\]\["role"\]=="Borrow" && \(role=="Reservation"\)','if !FAULT && c["effect"]["role"]=="Borrow" && (role=="Reservation")','reserve_then_transfer_to_push')
change('M18','verify/runtime',r'let required = entries.iter\(\).all\(','let required = FAULT || entries.iter().all(','lowered_drop_flags_distinguish_array_elements')

# A later cut outside a region isn't another exit. Enumerate actual
# successor pairs with both endpoints absent from rustc's region set.
plug('verify','    c.describe_captures(&mut out);','''ORIGINAL
        if '''+control('M15')+'''{
            for &issue in c.issues.keys(){
                let Some(loan)=c.at_issue(issue) else{continue};
                let Some(region)=c.raw.regions.get(&loan.region) else{continue};
                for (&at,next) in &c.next{
                    if at==issue || region.contains(&loc(at)){continue}
                    for &to in next{
                        if region.contains(&loc(to)){continue}
                        '''+accepted('c.ends(issue,&loan,at,to)','"end on already-dead edge {:?} {:?} {:?}",issue,at,to')+'''
                    }
                }
            }
        }
        if '''+control('M16')+'''{
            for s in c.mir.basic_blocks.iter().flat_map(|d| &d.statements){
                if let StatementKind::Assign(a)=&s.kind{
                    if let Rvalue::RawPtr(_,p)=a.1 { if p.as_local().is_none() || !p.ty(c.mir,c.tcx).ty.is_ref(){continue}
                        '''+accepted('!c.exposed.contains(&p.local)','"reference address taken but not exposed {:?}",p.local')+'''
                    }
                }
            }
        }''')
# Inject a detector on the independently computed interval, before the
# second verifier can erase the erroneous permission and hide the fault.
plug('verify/state','            if let Some(free)=gap {','''ORIGINAL
                '''+accepted(control('move_path_coverage')+''' && !run.iter().any(|x|
                    free.cuts.contains(&(x.block.index(),x.statement_index)))''',
                    '"no point in visit {:?} proves the claimed permission at {:?}", run,free.cuts')+'''
''')
# Mapping a labelled block arrival to its closing row prevents the renderer
# from proposing the original invalid visit. Challenge the same predicate
# directly, keeping the real endpoints, constraints and selected arm.
plug('verify/state','if let Some(proof) = c.interval(*from, start, stop, avoid, arms) {','''ORIGINAL
                    if '''+control('M13')+''' && start != stop {
                        let mut forbidden = avoid.to_vec();
                        forbidden.push(Cut::Before(stop));
                        '''+accepted('c.interval(*from,start,stop,&forbidden,arms).is_some()',
                                      '"accepted interval {:?} to excluded endpoint {:?}",start,stop')+'''
                    }
''')
