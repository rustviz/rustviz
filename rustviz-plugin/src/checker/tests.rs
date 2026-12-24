use super::*;

fn with(fixture: &str, test: impl FnOnce(&Table) + Send) {
    crate::body_failure_tests::with_tcx(fixture, |tcx| {
        let (main, _) = tcx.entry_fn(()).expect("fixture has main");
        let t = read(tcx, main.expect_local());
        if std::env::var_os("RV_DEBUG_TABLE").is_some() { dump(&t); }
        test(&t)
    })
}

fn dump(t: &Table) {
    eprintln!("--- {} L{}-L{} {:?}", t.name, t.source.first, t.source.last, t.source.arms);
    for (s, v) in t.vars.iter().enumerate() {
        eprintln!(" {s}: {} {:?} {:?} {:?}",v.label,v.key,v.storage,v.ty.regions);
    }
    for b in &t.borrows { eprintln!(" {b:?}"); }
    for (n, node) in t.graph.nodes.iter().enumerate() {
        let a = &t.steps[n];
        let legs: Vec<_> = node.after.iter().map(|&e| t.graph.edges[e].to).collect();
        eprintln!(" {n} {:?} L{} {:?} {:?} {} {:?} -> {:?} {:?} has {:?} gains {:?} invalidates {:?} drop {:?}",
            node.at,node.row,t.source.sites[n],a.form,a.call.as_ref().map(|c| &*c.name).unwrap_or(""),a.uses,legs,t.flow.borrows[n],t.relations.kept[n],t.relations.assigned[n],t.relations.invalidates[n],t.destruction.get(&n));
    }
    eprintln!("ends {:?}",t.relations.ends);
}
fn var(t: &Table, label: &str) -> Slot { t.vars.iter().position(|v| v.label == label).expect("missing variable") }
fn stores(t: &Table, s: Slot) -> impl Iterator<Item=Point> + '_ {
    t.steps.iter().enumerate().filter(move |(_,a)| a.dest() == Some(s)).map(|(i,_)| i)
}

#[test]
fn nll_distinguishes_two_shared_loans_from_the_later_mutable_one() {
    with("book/c4_06_nll_shared_then_mut", |t| {
        let s = var(t,"s");
        let loans: Vec<_> = t.borrows.iter().filter(|l| l.place == s).collect();
        assert_eq!(loans.iter().map(|b| b.how).collect::<Vec<_>>(), [Some(How::Shared),Some(How::Shared),Some(How::Mutable)]);
        for (i, l) in loans.iter().enumerate() {
            let r = var(t,&format!("r{}",i+1));
            assert_eq!(l.into,r);
            let n = t.graph.id(l.made).unwrap();
            let next = t.graph.edges[t.graph.nodes[n].after[0]].to;
            assert!(t.relations.holders(next,l.id).any(|v| v == r));
            let ends: Vec<_> = t.relations.ends.iter().filter(|e| e.loan == l.id).collect();
            assert!(!ends.is_empty());
            assert!(ends.iter().all(|e| t.graph.nodes[e.at].row == if i < 2 {5} else {8}));
        }
    });
}

#[test]
fn movement_is_not_an_initialization_reset() {
    with("book/c4_12_move_then_reassign", |t| {
        let s = var(t,"s");
        let writes: Vec<_> = stores(t,s).collect();
        assert_eq!(writes.len(),2);
        let before = |n| t.flow.value(&t.graph,s,At::Before(n));
        assert!(!before(writes[0]).ever);
        let missing = before(writes[1]);
        assert!(missing.absent && !missing.present && missing.ever, "{missing:?}");
        for n in writes {
            for &e in &t.graph.nodes[n].after { assert!(t.flow.value(&t.graph,s,At::Along(e)).whole()); }
        }
        let drops: Vec<_> = t.destruction.values().filter(|d| d.place == s && d.frequency != Frequency::Never).collect();
        assert_eq!(drops.len(),1);
        assert!(!drops[0].replaced);
    });
}

#[test]
fn a_missing_field_restricts_its_parent_and_does_not_leave_drop_glue_for_a_number() {
    with("book/c4_14_partial_move_field", |t| {
        let (p,n) = (var(t,"p"),var(t,"n"));
        let take = stores(t,n).next().unwrap();
        let e = t.graph.nodes[take].after[0];
        assert!(t.flow.value(&t.graph,p,At::Along(e)).partial);
        assert!(t.flow.value(&t.graph,var(t,"p.name"),At::Along(e)).absent);
        assert!(t.destruction.values().all(|d| d.place != p || d.frequency == Frequency::Never));
        assert!(t.destruction.values().any(|d| d.place == n && d.frequency == Frequency::Always));
    });
}

#[test]
fn reservation_remains_mutable_and_is_not_yet_active() {
    with("reference_two_phase_reservation_1861", |t| {
        let l = t.borrows.iter().find(|l| l.two_phase && t.graph.nodes[t.graph.id(l.made).unwrap()].row == 4).unwrap();
        assert_eq!(l.how,Some(How::Mutable));
        let call = t.graph.id(l.activation.unwrap()).unwrap();
        assert!(t.flow.borrows[call].iter().any(|q| q.id == l.id && q.active));
        assert!(t.graph.nodes[call].before.iter().all(|&e| t.flow.along[e].iter().any(|q| q.id == l.id && !q.active)));
    });
}

#[test]
fn both_pointees_get_a_real_drop_before_their_replacement() {
    with("deref_write_drops_old", |t| {
        let projected = |label| t.vars.iter().position(|v| v.parent == Some(var(t,label)) &&
            v.key.projection.last() == Some(&Part::Deref)).unwrap();
        for label in ["q","b"] {
            let through = projected(label);
            assert_eq!(t.destruction.values().filter(|d| d.replaced &&
                d.place == through && d.frequency == Frequency::Always).count(),1,"{label}");
        }
        let through = projected("rq");
        assert!(t.destruction.values().all(|d| d.place != through || d.frequency == Frequency::Never));
    });
}

#[test]
fn a_maybe_moved_value_gets_a_conditional_drop_before_replacement() {
    with("reassign_after_maybe_move", |t| {
        let s = var(t,"s");
        let (n, old) = t.destruction.iter().find(|(_,d)| d.place == s && d.replaced).unwrap();
        assert_eq!(old.frequency, Frequency::Sometimes);
        let v = t.flow.value(&t.graph,s,At::Before(*n));
        assert!(v.present && v.absent);
        let (join, node) = t.graph.nodes.iter().enumerate().find(|(_,q)| q.before.len() == 2).unwrap();
        let v = t.flow.value(&t.graph,s,At::Before(join));
        assert!(v.present && v.absent);
        let mut sides = node.before.iter().map(|&e| {
            let v = t.flow.value(&t.graph,s,At::Along(e));
            (v.present,v.absent)
        }).collect::<Vec<_>>();
        sides.sort();
        assert_eq!(sides, [(false,true),(true,false)]);
    });
}

#[test]
fn a_loan_can_end_at_the_fork_only_on_the_taken_way() {
    with("borrow_end_other_path", |t| {
        let x = var(t,"x");
        let l = t.borrows.iter().find(|l| l.place == x).unwrap();
        let releases = t.relations.ends.iter().filter(|r| r.loan == l.id).collect::<Vec<_>>();
        let early = releases.iter().find(|r| !r.certain).unwrap();
        let last = releases.iter().find(|r| r.certain).unwrap();
        assert_eq!(t.graph.nodes[early.at].row,9);
        assert_eq!(t.graph.nodes[last.at].row,13);
        assert!(t.flow.loans(At::Along(early.edge.unwrap())).iter().all(|b| b.id != l.id));
        assert!(t.steps.iter().enumerate().filter(|(_,a)| a.dest()==Some(x)).all(|(n,_)|
            t.flow.borrows[n].iter().all(|b| b.id != l.id)));
    });
}

#[test]
fn a_closure_keeps_its_capture_until_the_call() {
    with("closure_borrow_imm", |t| {
        let s = var(t,"s");
        let f = var(t,"f");
        let l = t.borrows.iter().find(|l| l.place == s).unwrap();
        let made = stores(t,f).next().unwrap();
        assert_eq!(t.steps[made].form,Form::Aggregate);
        assert!(t.steps[made].closure.is_some());
        assert!(t.relations.assigned[made].contains(&l.id));
        let after = t.graph.edges[t.graph.nodes[made].after[0]].to;
        assert!(t.relations.holders(after,l.id).any(|v| v == f));
        let end = t.relations.ends.iter().find(|e| e.loan == l.id).unwrap();
        assert_eq!(t.graph.nodes[end.at].row,7);
    });
}

#[test]
fn the_ref_in_a_field_can_change_without_shortening_the_old_lifetime() {
    with("borrow_field_overwrite_direct", |t| {
        let (s,t2,field,h) = (var(t,"s"),var(t,"t"),var(t,"hold.r"),var(t,"hold"));
        let update = stores(t,field).next().unwrap();
        let next = t.graph.edges[t.graph.nodes[update].after[0]].to;
        let target = |n| t.reaching.get(&t.graph,At::Before(n)).target(&t.vars[field].key);
        assert_eq!(target(update), Some(s));
        assert_eq!(target(next), Some(t2));
        for x in [s,t2] {
            let l = t.borrows.iter().find(|l| l.place == x).unwrap();
            assert!(t.flow.borrows[next].iter().any(|b| b.id == l.id));
            assert!(t.relations.holders(next,l.id).any(|v| v == h));
        }
    });
}

#[test]
fn shared_type_lifetimes_dont_conflate_the_addresses_of_fields() {
    with("two_holders_one_lifetime", |t| {
        for (field,src) in [("t.left","x"),("t.right","y"),("u.0","x"),("u.1","y")] {
            let key = &t.vars[var(t,field)].key;
            let stored = stores(t,key.local.index()).next().unwrap();
            let after = t.graph.nodes[stored].after[0];
            assert_eq!(t.reaching.get(&t.graph,At::Along(after)).target(key),Some(var(t,src)),"{field}");
        }
    });
}

#[test]
fn reaching_moves_are_killed_by_the_next_store() {
    with("book/c4_12_move_then_reassign", |t| {
        let s = var(t,"s");
        let assign = stores(t,s).nth(1).unwrap();
        let before = t.reaching.get(&t.graph,At::Before(assign));
        let after = t.reaching.get(&t.graph,At::Along(t.graph.nodes[assign].after[0]));
        assert_eq!(before.moves(&t.vars,&t.vars[s].key).count(),1);
        assert_eq!(after.moves(&t.vars,&t.vars[s].key).count(),0);
    });
}

fn debate(fixture: &str, test: impl Fn(&Table) + Send) {
    let path = format!("{}/../core.artifacts/debate/programs/{fixture}.rs",env!("CARGO_MANIFEST_DIR"));
    crate::body_failure_tests::with_tcx_as(&path,"lib", move |tcx| {
        let mut count = 0;
        for def in tcx.hir_body_owners() {
            if !crate::portable::has_body(tcx, def) { continue; }
            let b = &crate::portable::get_body_with_borrowck_facts(tcx,def).body;
            let t = read(tcx,def);
            if std::env::var_os("RV_DEBUG_TABLE").is_some() { dump(&t); eprintln!("saved {:?}",t.saved); }
            let mut all: BTreeSet<_> = t.graph.nodes.iter().map(|q| q.at).collect();
            for q in &t.detached { assert!(all.insert(q.at)); }
            assert_eq!(all.len(), b.basic_blocks.iter().map(|b| b.statements.len()+1).sum::<usize>());
            test(&t);
            count += 1;
        }
        assert!(count > 0);
    });
}

#[test]
fn all_locations_are_accounted_for_including_compiler_and_cleanup_blocks() {
    for f in ["arrows","change","closure","demand","elements","ends","join","method","receiver","use_site"] {
        debate(f,|t| assert_eq!(t.steps.len(), t.graph.nodes.len()));
    }
}

#[test]
fn saved_locals_belong_to_the_right_suspension_point() {
    let rows = std::sync::Mutex::new(Vec::new());
    debate("suspend", |t| {
        for s in &t.saved {
            let n = s.at.expect("suspension point in the original graph");
            assert_eq!(t.steps[n].form,Form::Yield);
            let v = &t.vars[s.place.expect("saved local")];
            if ["p","r","k"].contains(&v.label.as_str()) {
                rows.lock().unwrap().push((s.row,v.label.clone()));
            }
        }
    });
    let mut rows = rows.into_inner().unwrap();
    rows.sort();
    assert_eq!(rows, [(4,"k".into()),(4,"p".into()),(6,"k".into()),(6,"p".into()),(6,"r".into())]);
}

#[test]
fn reading_a_shared_reference_does_not_invent_a_conflict() {
    debate("method", |t| {
        assert!(t.borrows.iter().all(|b| !b.tracked));
        assert_eq!(t.borrows.iter().filter(|b| b.source == Source::Reference).count(),2);
        assert!(t.flow.borrows.iter().all(|set| set.is_empty()));
    });
}

#[test]
fn the_old_loan_ends_without_claiming_the_binding_is_finished() {
    debate("ends",|t| {
        let n = var(t,"n");
        let r = var(t,"r");
        let issue = stores(t,r).next().unwrap();
        let loan = t.borrows.iter().find(|l| l.place == n).unwrap().id;
        let e = t.graph.nodes[issue].after[0];
        let state = t.state(n,At::Along(e));
        assert_eq!(state.limits.len(),1);
        assert_eq!(state.limits[0].by,[r]);
        assert_eq!(state.limits[0].end,None);
        assert!(state.readable && !state.writable);
        let ends = t.relations.ends.iter().enumerate().filter(|(_,r)| r.loan == loan).collect::<Vec<_>>();
        assert_eq!(ends.len(),2);
        for (i,release) in ends {
            assert!(!t.limits.ends[i].unused_after);
            assert!(t.state(n,At::Along(release.edge.unwrap())).writable);
        }
    });
}

#[test]
fn a_later_invalidation_bars_an_old_reference_but_is_not_an_active_loan() {
    debate("change",|t| {
        let n = var(t,"n");
        let r = var(t,"r");
        let issue = stores(t,r).next().unwrap();
        let active = t.state(n,At::Along(t.graph.nodes[issue].after[0]));
        let end = active.limits[0].end.unwrap();
        let release = &t.relations.ends[end];
        assert_eq!(t.graph.nodes[release.at].row,3);
        assert!(t.limits.ends[end].unused_after);
        let write = stores(t,n).next().unwrap();
        assert!(t.state(n,At::Before(write)).writable);
        let after = At::Along(t.graph.nodes[write].after[0]);
        let old = t.state(r,after);
        assert_eq!(old.blocked,[(release.loan,write)]);
        assert!(old.value.whole() && !old.readable);
        assert!(t.state(n,after).limits.is_empty());
    });
}

#[test]
fn the_last_binding_before_a_closure_call_keeps_the_capture() {
    debate("closure", |t| {
        if t.name != "call" { return; }
        let n = var(t,"n");
        let f = var(t,"f");
        let a = t.state(n, At::Along(t.graph.nodes[stores(t,f).next().unwrap()].after[0]));
        let i = a.limits[0].end.unwrap();
        assert_eq!(a.limits[0].by,[f]);
        assert_eq!(t.limits.ends[i].last,[f]);
        assert!(t.limits.ends[i].unused_after);
    });
}

#[test]
fn a_signature_is_not_a_direct_address() {
    with("fn_ret_ref_longest",|t| {
        let result = var(t,"result");
        let n = stores(t,result).next().unwrap();
        let call = t.steps[n].call.as_ref().unwrap();
        assert_eq!(call.signature.len(),1);
        assert_eq!(call.signature[0].inputs,[1,2]);
        assert_eq!(call.signature[0].lifetime.as_deref(),Some("'a"));
        let held = t.state(result, At::Along(t.graph.nodes[n].after[0]));
        assert!(held.target.is_none());
        let owners: BTreeSet<_> = held.carries.iter().map(|&l| &*t.vars[t.borrows[l].place].label).collect();
        assert!(owners.contains("string1") && owners.contains("string2"),"{owners:?}");
    });
    debate("method",|t| {
        assert_eq!(t.signature.len(),1);
        assert_eq!(t.signature[0].inputs,[1]);
    });
}

#[test]
fn each_live_origin_has_a_region_path_on_the_debate_pages() {
    for f in ["change","closure","elements","ends","method","receiver","suspend"] {
        debate(f,|t| {
            for chain in &t.relations.chains {
                assert_eq!(chain.via.first(),Some(&t.borrows[chain.loan].region));
                assert_eq!(chain.via.last(),Some(&chain.region));
            }
        });
    }
}

#[test]
fn the_source_distinguishes_ambiguous_rows_and_forgets_branches_at_joins() {
    use rustviz_words::Case;
    debate("join",|t| {
        let c = t.steps.iter().position(|a| a.form == Form::Branch).unwrap();
        let outs: Vec<_> = t.graph.nodes[c].after.iter().map(|&e|
            t.source.case(&t.source.edges[e],2)).collect();
        for yes in [false,true] {
            assert!(outs.contains(&Some(Case::When { test: "c".into(),yes })),"{outs:?}");
        }
        let drop = t.steps.iter().position(|a| a.call.as_ref().is_some_and(|c| c.name=="drop")).unwrap();
        let arm = &t.source.sites[drop].arms;
        assert!(!arm.is_empty());
        assert_eq!(t.source.case(arm,3),None);
        let replace = t.steps.iter().position(|a| a.form == Form::Replace).unwrap();
        assert!(t.source.sites[replace].arms.is_empty(),"{:?}",t.source.sites[replace]);
    });
    debate("method",|t| {
        let early = t.steps.iter().position(|a| a.call.as_ref().is_some_and(|c| c.name=="from_residual")).unwrap();
        let x = stores(t,var(t,"x")).next().unwrap();
        assert_eq!(t.source.case(&t.source.sites[early].arms,4),Some(Case::Early));
        assert_eq!(t.source.case(&t.source.sites[x].arms,4),Some(Case::Success));
    });
    debate("elements", |t| {
        assert!(t.source.sites.iter().all(|s| s.jump!=Some(Jump::Break)));
        assert!(t.source.sites.iter().filter(|s| s.row==3).all(|s| t.source.case(&s.arms,3).is_none()));
    });
    debate("arrows", |t| {
        if t.name!="f" { return; }
        let call = t.steps.iter().position(|a| a.call.is_some()).unwrap();
        assert_eq!(t.source.sites[call].arms.len(),2);
        assert_eq!(t.source.case(&t.source.sites[call].arms,3),Some(Case::When { test:"b".into(),yes:true }));
    });
}

#[test]
fn thread_local_access_and_synthetic_suspend_fields() {
    let found = std::sync::Mutex::new((false,false));
    debate("synthetic", |t| {
        for b in &t.borrows {
            let s = &t.vars[b.place];
            if b.tracked && t.vars[s.root()].label == "TEXT" {
                assert!(!t.flow.conflicts(s.root(),b.id));
                assert!(t.flow.conflicts(b.place,b.id));
                found.lock().unwrap().0 = true;
            }
        }
        for s in &t.saved {
            assert_eq!(s.suspension, Suspension::Yield);
            assert_ne!(s.origin, SavedOrigin::Unknown);
            if s.origin == SavedOrigin::DropFlag {
                assert!(s.place.is_none());
                found.lock().unwrap().1 = true;
            }
        }
    });
    assert_eq!(*found.lock().unwrap(), (true,true));
}

#[test]
fn follow_both_sites_of_a_transfer_through_a_temporary() {
    debate("arrows", |t| {
        if t.name != "f" { return; }
        let mut seen = Vec::new();
        for (input,route) in &t.routes.paths {
            let u = t.operand(*input);
            let name = &t.vars[u.slot].label;
            if !["x","y"].contains(&name.as_str()) { continue; }
            let Sink::Call(n) = route.to else { panic!("{route:?}") };
            assert_eq!(t.steps[n].call.as_ref().unwrap().name,"sink");
            assert_eq!(u.op,Operation::Copy);
            assert_eq!(route.via.len(),2);
            let last = t.operand(route.via[1]);
            assert_eq!(last.op,Operation::Move);
            assert_eq!(t.steps[input.at].dest(),Some(last.slot));
            assert!(t.single(last.slot));
            seen.push((name.as_str(),route.via[1].index));
        }
        assert_eq!(seen,[("x",0),("y",1)]);
    });
}

#[test]
fn the_expected_type_changes_the_route_but_the_spelling_does_not() {
    debate("passing", |t| {
        let (wanted,call) = match t.name.as_str() {
            "call" => (Operation::Borrow,Some("fill")),
            "typed" => (Operation::Borrow,None),
            "plain" => (Operation::Move,None),
            "generic" => (Operation::Move,Some("keep")),
            _ => return,
        };
        let v = var(t,"v");
        let (&i,route) = t.routes.paths.iter().find(|(i,_)| t.vars[t.operand(**i).slot].root() == v).unwrap();
        let from = t.operand(i);
        assert_eq!(from.op,wanted);
        assert_eq!(t.vars[from.slot].behind_ref.is_some(), wanted==Operation::Borrow);
        match (call,route.to) {
            (Some(call), Sink::Call(n)) => assert_eq!(t.steps[n].call.as_ref().unwrap().name,call),
            (None, Sink::Place(s)) => assert_eq!(t.vars[s].label,"w"),
            _ => panic!("{}: {route:?}",t.name)
        }
    });
}

#[test]
fn a_borrow_can_be_uncertain_but_restrict_the_joined_line() {
    debate("../blind/01_either", |t| {
        let r = var(t,"r");
        for name in ["a","b"] {
            let x = var(t,name);
            let intervals = t.intervals(x);
            assert!(intervals.iter().any(|a| a.mode()==Some(Mode::Shared) &&
                a.may && a.until==Some(11) && a.state.limits.iter().any(|l| l.by.contains(&r))),"{name}");
            assert!(intervals.iter().any(|a| a.mode()==Some(Mode::Shared) && !a.may));
        }
    });
}

#[test]
fn a_refill_on_all_ways_is_a_bound_on_not_having_the_value() {
    debate("join",|t| {
        let s = t.intervals(var(t,"s"));
        assert!(s.iter().any(|i| i.state.value.present && i.state.value.absent && i.until_new));
        assert!(s.iter().any(|i| !i.state.lost.is_empty() && !i.until_new));
    });
}

#[test]
fn restriction_continues_through_a_loop_and_a_change_of_holder() {
    debate("../blind/04_longest", |t| {
        let words=var(t,"words");
        let limits=t.intervals(words);
        let get=stores(t,var(t,"longest")).next().unwrap();
        let e=t.graph.nodes[get].after[0];
        assert_eq!(limits[e].until,Some(9));
        assert!(t.detached.iter().any(|d| !d.cleanup && d.step.form==Form::Diverge));
    });
}

#[test]
fn open_drop_still_deallocates_the_box_after_its_value_was_moved() {
    debate("../special/box_move_out", |t| {
        let b=var(t,"b");
        let (_,d)=t.destruction.iter().find(|(_,d)|d.place==b).unwrap();
        assert_eq!(d.frequency,Frequency::Always);
        assert!(d.parts.is_empty());
        let method=d.destructors.get(&d.place).unwrap();
        assert_eq!(method.frequency,Frequency::Always);
        assert!(!method.blocks.is_empty());
    });
}

#[test]
fn each_boolean_leaf_has_the_arm_its_switch_establishes() {
    use rustviz_words::Case;
    let path = format!("{}/../core.artifacts/probes/programs/branches.rs",env!("CARGO_MANIFEST_DIR"));
    crate::body_failure_tests::with_tcx_as(&path,"lib", move |tcx| {
        let def = inventory::owners(tcx).into_iter().find(|&d| tcx.def_path_str(d)=="walk").unwrap();
        let t=read(tcx,def);
        let arm=|n:usize| t.source.sites[n].arms.last().map(|&i| &t.source.arms[i].condition);
        let mut probes=t.steps.iter().enumerate().filter_map(|(n,s)| {
            let call=s.call.as_ref()?;
            Some((call.span.lo(),n,tcx.sess.source_map().span_to_snippet(call.span).unwrap()))
        }).collect::<Vec<_>>();
        probes.sort();
        let expected=[("a",true),("a",false),("!a",true),("!a",false),
            ("a",true),("a && tick(5)",true),("a && tick(5)",false),
            ("a",false),("a || tick(8)",true),("a || tick(8)",false),
            ("a",true),("let Some(_) = x",true),("let Some(_) = x",true),("let Some(_) = x",false),
            ("b",false),("!a && (b || tick(15))",true)];
        assert_eq!(probes.len(),expected.len());
        for ((_,n,code),(test,yes)) in probes.into_iter().zip(expected) {
            assert_eq!(arm(n),Some(&Case::When { test:test.into(),yes }),"{code}");
            if matches!(t.source.sites[n].row,8|12) {
                assert_eq!(t.source.case(&t.source.sites[n].arms,t.source.sites[n].row),None,"{code}");
            }
        }
    });
}

#[test]
fn invalidating_one_alternative_does_not_make_the_other_address_certain() {
    debate("../blind/01_either",|t| {
        let r=var(t,"r");
        let n=t.steps.iter().position(|s| s.call.as_ref().is_some_and(|c| c.name=="push")).unwrap();
        let e=t.graph.nodes[n].after[0];
        assert_eq!(t.state(r,At::Along(e)).target,None);
    });
}

#[test]
fn alternatives_deliver_distinct_mutable_references_to_one_binding() {
    with("refused/or_pattern_mut_ref",|t| {
        let r=var(t,"r");
        let sources:BTreeSet<_>=stores(t,r).flat_map(|n|t.steps[n].inputs()).map(|u| {
            assert_eq!(u.op,Operation::Move);
            t.vars[u.slot].key.projection.clone()
        }).collect();
        assert_eq!(sources,BTreeSet::from([vec![Part::Field(0)],vec![Part::Field(1)]]));
        let made=t.borrows.iter().filter(|b|b.how==Some(How::Mutable) && [var(t,"a"),var(t,"b")].contains(&b.place)).count();
        assert_eq!(made,2);
    });
}

fn in_body(fixture: &str, name: &str, test: impl FnOnce(&Table) + Send) {
    let path = format!("{}/tests/{fixture}.rs",env!("CARGO_MANIFEST_DIR"));
    crate::body_failure_tests::with_tcx_as(&path,"lib",move |tcx| {
        let def = inventory::owners(tcx).into_iter().find(|&d| tcx.def_path_str(d) == name).expect(name);
        let t = read(tcx, def);
        if std::env::var_os("RV_DEBUG_TABLE").is_some() { dump(&t); }
        test(&t)
    })
}

#[test]
fn a_caller_reference_is_a_reaching_definition_at_the_join() {
    in_body("p4_direct_holders", "caller_reaches_join", |t| {
        let r = var(t,"r");
        let at = At::Before(stores(t,r).last().unwrap());
        let h = t.reaching.get(&t.graph,at);
        let origin: Vec<_> = h.contents(&t.vars[r].key).filter(|s| s.definition).collect();
        assert_eq!(origin.len(), 2, "{origin:?}");
        assert!(origin.iter().any(|s| t.borrows[s.loan].source == Source::Parameter));
        assert_eq!(origin.iter().filter(|s| s.points_to.is_some()).count(),1);
        let state = t.state(r,at);
        assert!(state.value.whole());
        assert_eq!(state.target,None);
    });
}

#[test]
fn writing_a_reference_does_not_invalidate_the_old_pointee() {
    in_body("p4_reference_segments", "repoint", |t| {
        let old = var(t,"old");
        let r = var(t,"r");
        let assigned = stores(t,r).next().unwrap();
        let loan = t.borrows.iter().find(|b| b.into == old).unwrap();
        assert!(t.relations.kills[assigned].contains(&loan.id));
        assert!(!t.relations.invalidates[assigned].contains(&loan.id));
        let n = t.steps.iter().enumerate().rfind(|(_,a)| a.inputs().any(|u| t.vars[u.slot].root()==old)).unwrap().0;
        let state = t.state(old,At::Before(n));
        assert!(state.readable, "{state:?}");
        assert!(state.blocked.is_empty());
        assert_eq!(state.target,None);
    });
}

#[test]
fn environment_access_and_capture_mutability_are_both_needed() {
    for (owner,writable,movable) in [("tuple",false,true), ("shared_call",false,false), ("mutable_call",true,false)] {
        in_body("rv3_closure_call_results",&format!("{owner}::{{closure#0}}"),|t| {
            let v = &t.vars[var(t,"s")];
            assert_eq!(v.storage,Storage::Capture);
            assert_eq!((v.writable,v.can_move_out),(writable,movable),"{v:?}");
        })
    }
}

#[test]
fn using_a_place_reads_its_index_without_transferring_it() {
    with("learner/match_guard_then_break_moves", |t| {
        let mut found=0;
        for step in &t.steps {
            for access in &step.uses {
                for part in &t.vars[access.slot].key.projection {
                    if let Part::Index(index)=part {
                        let mut matching=step.uses.iter().filter(|u| u.slot==*index);
                        assert_eq!(matching.next().map(|u|u.op),Some(Operation::Read),"{step:?}");
                        assert!(matching.all(|u|u.op==Operation::Read),"{step:?}");
                        found+=1;
                    }
                }
            }
        }
        assert!(found>0);
    });
}

mod boundaries;

#[test]
fn a_pattern_entrance_keeps_the_outcome_at_the_prebinding_edge() {
    use rustviz_words::Case;
    for (file, body, row, test, yes) in [
        ("edition2024/chain_assigns_ref_no_else_603", "skipped", 10, "let Some(_n) = y", true),
        ("ref_end_on_other_path_1425", "mut_in_if_let_then_moved", 70, "let Some(_v) = o", true),
        ("learner/lets_chain_borrow_and_copy", "main", 8, "let Some(age) = form.age", false),
    ] {
        let path=format!("{}/tests/{file}.rs",env!("CARGO_MANIFEST_DIR"));
        crate::body_failure_tests::with_tcx_as(&path, "lib", move |tcx| {
            let owner=inventory::owners(tcx).into_iter().find(|&d|tcx.def_path_str(d)==body).unwrap();
            let t=read(tcx,owner);
            if body=="main" {
                let n=stores(&t,var(&t,"age")).next().unwrap();
                let case=|n:usize|t.source.case(&t.source.sites[n].arms,row);
                assert_eq!(case(n),Some(Case::When {test:test.into(),yes:true}));
                let decision=t.steps.iter().enumerate().find(|(i,q)|q.form==Form::Branch && t.source.row(*i)==row).unwrap().0;
                assert_eq!(case(decision),None,"the test is evaluated before either outcome");
            }
            let outcomes=t.relations.ends.iter().filter(|r| t.source.release(r))
                .filter_map(|r| {
                    let (at,arms)=if let Some(w)=r.edge.filter(|_|!r.certain) {
                        (t.source.entrance(&t.graph,w),&t.source.edges[w])
                    } else {(t.source.row(r.at),&t.source.sites[r.at].arms)};
                    (at==row).then(||t.source.case(arms,row)).flatten()
                }).collect::<Vec<_>>();
            assert!(outcomes.contains(&Case::When {test:test.into(),yes}),"{file}: {outcomes:?}");
            assert!(!outcomes.contains(&Case::When {test:test.into(),yes:!yes}),"{file}: {outcomes:?}");
        });
    }
}
