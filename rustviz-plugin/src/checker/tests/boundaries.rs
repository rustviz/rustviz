//! Compiled regression programs with two places, calls or ways that
//! would be indistinguishable if we kept only names and line numbers.
use super::*;

fn siblings(t:&Table,label:&str)->[Slot;2] {
    let ids=t.vars.iter().enumerate().filter_map(|(s,v)|(v.label==label).then_some(s)).collect::<Vec<_>>();
    let [a,b]=ids[..] else {panic!("{label}: {ids:?}")};
    assert_ne!(t.vars[a].key.local,t.vars[b].key.local);
    assert_eq!(t.vars[a].key.projection,t.vars[b].key.projection);
    [a,b]
}

#[test]
fn identity_same_spelled_calls_keep_each_store_result() {
    with("identity_by_mir_local", |t| {
        let slots=siblings(t,"slot");
        let results=siblings(t,"result");
        let calls=results.map(|s| {
            let n=stores(t,s).next().unwrap();
            let call=t.steps[n].call.as_ref().unwrap();
            (n,call.callee.unwrap(),call.name.rsplit("::").next().unwrap())
        });
        assert_ne!(calls[0].0,calls[1].0);
        assert_ne!(calls[0].1,calls[1].1);
        assert_eq!(calls[0].2,calls[1].2);
        let text=var(t,"text");
        let loan=t.borrows.iter().find(|b|b.place==text).unwrap();
        let mut seen=BTreeSet::new();
        for ((n,_,_),slot) in calls.into_iter().zip(slots) {
            let exit=t.graph.nodes[n].after[0];
            assert!(t.flow.certainty(&t.graph,slot,At::Along(exit)).whole());
            assert!(t.flow.loans(At::Along(exit)).iter().any(|l|l.id==loan.id));
            seen.insert((loan.id,t.graph.at(n)));
        }
        assert_eq!(seen.len(),2);
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let columns=slots.map(|s|picture.columns.iter().find(|c|c.slot==s).unwrap().drawn.hash);
        assert_ne!(columns[0],columns[1]);
    });
}

#[test]
fn typed_table_columns_do_not_read_a_same_named_sibling() {
    in_body("typed_table_columns","sibling_columns",|t|{
        let fields=siblings(t,"value.0");
        let p=crate::drawing::project(t);
        for (i,&s) in fields.iter().enumerate() {
            let v=&t.vars[s];
            let other=fields[1-i];
            let active=stores(t,v.root()).flat_map(|n|t.graph.nodes[n].after.iter().copied()).collect::<Vec<_>>();
            assert!(!active.is_empty());
            for e in active {
                assert!(t.flow.certainty(&t.graph,s,At::Along(e)).whole());
                assert!(!t.flow.certainty(&t.graph,other,At::Along(e)).stored);
            }
            assert!(p.slots.contains(&v.root()));
        }
    });
}

#[test]
fn issue_1962_let_else_join_follows_the_pattern_store() {
    in_body("reference_arm_privileges_1962","bind_on_success",|t|{
        let p=var(t,"p");
        let xs=stores(t,p).collect::<Vec<_>>();
        let [n]=xs[..] else {panic!("{xs:?}")};
        let e=t.graph.nodes[n].after[0];
        let point=t.graph.edges[e].to;
        assert_eq!(t.graph.at(n).successor_within_block(),t.graph.at(point));
        assert!(!t.flow.certainty(&t.graph,p,At::Before(n)).whole());
        assert!(t.flow.certainty(&t.graph,p,At::Along(e)).whole());
        assert!(t.state(p,At::Before(point)).readable);
    });
}

#[test]
fn issue_1962_call_join_follows_the_return_edge() {
    in_body("reference_arm_privileges_1962","call_result",|t|{
        let s=var(t,"result");
        let inputs=stores(t,s).map(|n|{
            assert!(t.steps[n].call.is_some());
            let [e]=t.graph.nodes[n].after[..] else {panic!("call return")};
            assert!(!t.flow.certainty(&t.graph,s,At::Before(n)).whole());
            assert!(t.flow.certainty(&t.graph,s,At::Along(e)).whole());
            let join=t.graph.edges[e].to;
            assert_eq!(t.graph.at(join).statement_index,0);
            join
        }).collect::<Vec<_>>();
        assert_eq!(inputs.len(),2);
        assert_eq!(inputs[0],inputs[1]);
        assert!(t.state(s,At::Before(inputs[0])).readable);
    });
}

#[test]
fn issue_1966_switch_release_belongs_to_the_selected_entry() {
    in_body("else_if_condition_row_1380","repro",|t|{
        let r=var(t,"r");
        let loan=t.borrows.iter().find(|b|b.into==r).unwrap();
        let ends=t.relations.ends.iter().filter(|x|x.loan==loan.id&&t.graph.nodes[x.at].after.len()>1).collect::<Vec<_>>();
        let [release]=ends[..] else {panic!("{ends:?}")};
        let e=release.edge.unwrap();
        assert_eq!(t.graph.edges[e].from,release.at);
        assert!(!t.source.edges[e].is_empty());
        assert!(t.flow.loans(At::Before(release.at)).iter().any(|l|l.id==loan.id));
        for &way in &t.graph.nodes[release.at].after {
            assert_eq!(t.flow.loans(At::Along(way)).iter().any(|l|l.id==loan.id),way!=e);
        }
    });
}

#[test]
fn issue_1966_break_cleanup_keeps_its_call_release() {
    with("while_let_binding_kinds",|t|{
        let a=var(t,"a");
        let ends=t.limits.ends.iter().zip(&t.relations.ends)
            .filter(|(why,end)|why.last.contains(&a)&&t.steps[end.at].call.is_some()).collect::<Vec<_>>();
        assert!(!ends.is_empty());
        for (_,end) in ends {
            let edge=t.graph.edges[end.edge.unwrap()];
            assert_eq!(edge.from,end.at);
            assert_eq!(t.graph.at(edge.to).statement_index,0);
            // The original loan is tracked. A reference made through
            // a shared reference has a region, but no BorrowSet bit.
            let tracked = t.borrows[end.loan].tracked;
            assert_eq!(t.flow.loans(At::Before(end.at)).iter().any(|l|l.id==end.loan),tracked);
            assert!(!t.flow.loans(At::Before(edge.to)).iter().any(|l|l.id==end.loan));
            assert!(t.relations.kept[end.at].iter().any(|k|k.loan==end.loan));
            assert!(!t.relations.kept[edge.to].iter().any(|k|k.loan==end.loan));
        }
    });
}

#[test]
fn issue_1966_shared_storage_end_keeps_both_inputs() {
    with("for_copy_elems_1372",|t|{
        let y=var(t,"y");
        let mut inputs=BTreeSet::new();
        for (n,step) in t.steps.iter().enumerate() {
            if !step.uses.iter().any(|u|u.slot==y&&u.op==Operation::Close) {continue;}
            let close=t.graph.at(n);
            let begin=t.graph.id(close.block.start_location()).unwrap();
            assert!(t.flow.certainty(&t.graph,y,At::Before(n)).whole());
            let done=t.graph.nodes[n].after[0];
            assert_eq!(t.graph.at(t.graph.edges[done].to),close.successor_within_block());
            assert!(!t.flow.certainty(&t.graph,y,At::Along(done)).stored);
            for &e in &t.graph.nodes[begin].before {
                let edge=t.graph.edges[e];
                assert!(t.flow.certainty(&t.graph,y,At::Along(e)).whole());
                inputs.insert((t.graph.at(edge.from).block.index(),t.graph.at(n).block.index()));
            }
        }
        assert_eq!(inputs,BTreeSet::from([(15,17),(16,17)]));
    });
}

#[test]
fn issue_1966_irrefutable_if_let_keeps_its_selected_join_input() {
    in_body("dead_else_1873","deferred",|t|{
        let s=var(t,"value");
        let assignments=stores(t,s).collect::<Vec<_>>();
        assert_eq!(assignments.len(),1);
        let n=assignments[0];
        assert_eq!(t.graph.nodes[n].row,6);
        let e=t.graph.nodes[n].after[0];
        assert!(t.flow.certainty(&t.graph,s,At::Along(e)).whole());
        assert!(t.graph.nodes.iter().all(|q|!(8..=10).contains(&q.row)));
        assert!(!t.source.sites[n].arms.is_empty());
    });
}

#[test]
fn issue_1966_join_inputs_follow_guards_nested_arms_and_break_cleanup() {
    for (name,counts) in [("guarded_match",&[2][..]),("let_else_store",&[1]),
                          ("nested_join",&[2,2]),("loop_in_arm",&[2])] {
        in_body("arm_join_boundaries_1966",name,|t|{
            let s=var(t,"saved");
            let mut inputs=vec![];
            for (n,node) in t.graph.nodes.iter().enumerate() {
                // With one continuing input the boundary may be
                // inside a block, immediately following the store.
                if node.before.len()==1 && counts==[1] {
                    let e=node.before[0];
                    if t.steps[t.graph.edges[e].from].dest()==Some(s) {
                        assert!(t.flow.certainty(&t.graph,s,At::Along(e)).whole());
                        assert!(t.state(s,At::Before(n)).readable);
                        assert_eq!(t.source.edges[e],[1]);
                        inputs.push(1);
                    }
                }
                if node.before.len()<2 {continue;}
                let active=node.before.iter().copied().filter(|&e|t.flow.certainty(&t.graph,s,At::Along(e)).whole()).collect::<Vec<_>>();
                if !active.is_empty() {
                    let paths=active.iter().map(|&e|&t.source.edges[e]).collect::<BTreeSet<_>>();
                    assert_eq!(paths.len(),active.len(),"{name} {paths:?} {active:?}");
                    inputs.push(active.len());
                }
            }
            assert_eq!(inputs,counts,"{name}");
        });
    }
}

#[test]
fn owner_arm_join_follows_its_guard_cleanup_1966() {
    in_body("arm_join_boundaries_1966","owner_after_arm_cleanup",|t|{
        let s=var(t,"value");
        let join=t.graph.nodes.iter().position(|q|q.before.len()==2).unwrap();
        let guard=var(t,"_guard");
        assert!(t.destruction.iter().any(|(n,_)|t.steps[*n].uses.iter().any(|u|u.slot==guard&&u.op==Operation::Drop)
            && !t.state(s,At::Before(*n)).readable));
        for &e in &t.graph.nodes[join].before {
            let state=t.state(s,At::Along(e));
            assert!(state.value.whole()&&state.readable&&state.writable,"{state:?}");
        }
    });
}

#[test]
fn owner_arm_join_has_no_value_after_its_move_1966() {
    in_body("arm_join_boundaries_1966","owner_moved_before_join",|t|{
        let s=var(t,"value");
        let join=t.graph.nodes.iter().position(|q|q.before.len()==2).unwrap();
        let input=t.graph.nodes[join].before.iter().map(|&e|t.state(s,At::Along(e))).collect::<Vec<_>>();
        assert_eq!(input.iter().filter(|v|v.value.whole()).count(),1);
        assert_eq!(input.iter().filter(|v|!v.readable&&!v.lost.is_empty()).count(),1);
        let at=t.state(s,At::Before(join));
        assert!(at.value.absent&&at.value.present&&!at.readable);
    });
}

#[test]
fn the_field_acts_on_its_own_column_and_the_whole_loses_a_part() {
    with("book/c4_14_partial_move_field",|t|{
        use crate::drawing::{project,End,What};
        let p=var(t,"p");
        let field=var(t,"p.name");
        let age=var(t,"p.age");
        let n=var(t,"n");
        let picture=project(t).draw(t).unwrap();
        let col=|s|picture.columns.iter().position(|c|c.slot==s).unwrap();
        assert!(col(p)<col(field)&&col(p)<col(age));
        let endpoints=picture.arrows.iter().filter_map(|a|match (a.from,a.to,a.what) {
            (End::Dot(src,_),End::Dot(dst,_),What::Move) if dst==col(n)=>Some(src),
            _=>None,
        }).collect::<Vec<_>>();
        assert_eq!(endpoints,[col(field)]);
        let whole=&picture.columns[col(p)];
        assert!(whole.lines.iter().flatten().any(|m| matches!(m.stretch,
            rustviz_words::Stretch::Here(rustviz_words::State::Moved {whole:Some(_),..}))));
        let says=|s,words:&str|picture.columns[col(s)].dots.iter().any(|m|m.text().words()==words);
        assert!(says(field,"String::from moves a String into p.name."));
        assert!(says(age,"p.age is assigned a u32."));
        assert!(says(n,"p.name moves into n."));
        assert!(says(field,"p goes out of scope. p.name moved on L8, so it owns nothing to drop."));
        assert!(says(age,"p goes out of scope."));
        assert!(says(p,"p goes out of scope."));
    });
}

#[test]
fn a_line_before_a_join_is_on_the_arm_until_the_arms_meet() {
    use rustviz_words::{Stretch,State};
    with("deferred_init_two_ifs", |t|{
        let s=var(t,"s");
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let column=picture.columns.iter().find(|col|col.slot==s).unwrap();
        let mut own=0;
        let mut maybe=0;
        for line in column.lines.iter().flatten() {
            match line.stretch {
                Stretch::Here(State::Held{..}) if line.site.row==13 => own+=1,
                Stretch::Here(State::Empty{may:rustviz_words::Certainty::Possible(_),..}) if line.site.row==14 => maybe+=1,
                _=>{}
            }
        }
        assert_eq!((own,maybe),(1,1));
    });
}

#[test]
fn the_insertion_after_a_tail_uses_the_joined_state_before_cleanup() {
    use rustviz_words::{Stretch,State};
    in_body("known_bugs/1595_struct_arm_parts_moved","match_or",|t|{
        let m=var(t,"m");
        let n=t.source.insertions[&63];
        let before=&t.graph.nodes[n].before;
        assert!(before.len()>1);
        assert!(before.iter().any(|&e|t.state(m,At::Along(e)).readable));
        let joined=t.state(m,At::Before(n));
        assert!(!joined.readable && joined.value.partial);
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let col=picture.columns.iter().find(|col|col.slot==m).unwrap();
        // The incoming arm and the join have the *same* destination.
        // Distinguish the stretch inside the arm from the next stretch.
        use crate::drawing::graph_lines::strokes::stretches;
        let active=col.drawn.pieces.iter().zip(&col.lines)
            .flat_map(|(p,lines)|stretches(&col.drawn,p).into_iter().zip(lines))
            .filter(|(_,l)| l.site.at==n && l.stretch!=Stretch::Elsewhere).collect::<Vec<_>>();
        let [((61,62),arm),((62,63),line)]=active[..] else {panic!("{active:?}")};
        let e=arm.site.way.unwrap();
        assert!(t.state(m,At::Along(e)).readable);
        // Inserting a read in the empty arm on L61 succeeds. Before
        // L62 the same let is a parse error, and at L63 it gives E0382
        // (core.artifacts/tools/arm_gap.py). Only the last is a position
        // between rows at which to describe m. Keep the incoming proof.
        assert!(t.state(m,At::Along(e)).value.whole());
        assert!(!t.source.gaps.contains(&62));
        assert!(matches!(arm.stretch,Stretch::Inside {above:61,below:62}));
        assert!(arm.mark().text().is_empty());
        assert_eq!(line.site.way,None);
        assert!(matches!(line.stretch, Stretch::Here(State::Moved {may:rustviz_words::Certainty::Possible(_),whole:Some(_),..})));
    });
}

#[test]
fn one_insertion_can_be_inside_one_arm_on_a_row_with_two_arms() {
    use crate::drawing::graph_lines::{lines::Ink,strokes::stretches};
    use rustviz_words::{Stretch,State};
    in_body("mut_ref_passed_as_shared_1329","else_if",|t|{
        let e=var(t,"e");
        let n=t.source.insertions[&47];
        assert_eq!(t.source.sites[n].row,47);
        assert_eq!(t.graph.nodes[n].row,46);
        assert!(t.state(e,At::Before(n)).readable);
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let col=picture.columns.iter().find(|col|col.slot==e).unwrap();
        let d=&col.drawn;
        let mut count=(0,0);
        for (i,p) in d.pieces.iter().enumerate() {
            for (k,(a,b)) in stretches(d,p).into_iter().enumerate() {
                if a>=47 || b<47 {continue}
                let line=&col.lines[i][k];
                match (&line.stretch,d.ink[i][k]) {
                    (Stretch::Here(State::Held{..}),Ink::Here(_)) => {
                        assert_eq!(line.site.at,n);
                        count.0+=1;
                    }
                    (Stretch::Elsewhere,Ink::Wait)=>count.1+=1,
                    other=>panic!("{other:?}"),
                }
            }
        }
        assert_eq!(count,(1,1));
    });
}

#[test]
fn one_sign_per_call_keeps_both_guard_occurrences() {
    use rustviz_page::plan::{End,Tip};
    use rustviz_words::{Event,Fact};
    fn verify(t:&Table,name:&str,directions:[usize;2]) {
        let expected=t.steps.iter().enumerate().filter_map(|(n,s)|
            s.invocation().filter(|c|c.name.label()==name).map(|_|n)).collect::<Vec<_>>();
        assert_eq!(expected.len(),2);
        let pic=crate::drawing::project(t).draw(t).unwrap();
        for (i,signs) in directions.into_iter().enumerate() {
            let arrows=pic.arrows.iter().filter(|a|matches!([a.to,a.from][i],
                End::Call(n) if expected.contains(&n))).collect::<Vec<_>>();
            assert_eq!(arrows.len(),signs);
            let mut got=vec![];
            for a in arrows {
                assert_eq!(a.mark.causes.len(),2/signs);
                for r in &a.mark.causes {
                    let Fact::Event { what:Event::Transfer(p),.. }=&r.data else {panic!()};
                    let (from,to)=p.ends();
                    let Tip::Call(n)=[to,from][i] else {panic!()};
                    got.push(*n);
                }
            }
            got.sort();
            if signs>0 {assert_eq!(got,expected);}
        }
    }
    in_body("p4_arm_review","repeated",|t|verify(t,"maybe",[1,1]));
    in_body("rv3_review_value_arguments","guarded",|t|verify(t,"take",[1,0]));
    in_body("p4_arm_review","reassigned",|t|verify(t,"keep",[2,2]));
}

#[test]
fn one_heading_per_guard_declaration_keeps_each_local() {
    let single=|t:&Table,label:&str|{
        let slots=t.vars.iter().enumerate().filter_map(|(s,v)|
            (v.parent.is_none() && v.label==label).then_some(s)).collect::<Vec<_>>();
        let [a,b]=slots[..] else {panic!("{label}: {slots:?}")};
        let slots=[a,b];
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let columns=pic.columns.iter().filter(|c|slots.contains(&c.slot)).collect::<Vec<_>>();
        assert_eq!(columns.len(),1,"{label}");
        let first=columns[0].slot;
        for s in slots {
            assert_eq!(t.vars[s].name.text,label);
            assert_eq!(t.vars[s].written.unwrap_or(s),first);
            let other=if s==a {b} else {a};
            let mut found=false;
            for e in 0..t.graph.edges.len() {
                if t.flow.certainty(&t.graph,s,At::Along(e)).stored {
                    found=true;
                    assert!(!t.flow.certainty(&t.graph,other,At::Along(e)).stored);
                }
            }
            assert!(found);
        }
    };
    in_body("aggregate_hold_end_1941","repeated_guard",move |t| {
        single(t,"pair");
        single(t,"copy");
    });
    in_body("p4_arm_review","repeated",move |t|single(t,"held"));
    in_body("p4_declarations","expansions",|t| {
        let [a,b]=siblings(t,"value");
        assert_ne!(t.vars[a].name.text,t.vars[b].name.text);
        let pic=crate::drawing::project(t).draw(t).unwrap();
        assert_eq!(pic.columns.iter().filter(|c|[a,b].contains(&c.slot)).count(),2);
    });
}

#[test]
fn each_evaluation_returns_the_loan_at_its_last_read() {
    use crate::drawing::{project,End,Key};
    in_body("aggregate_hold_end_1941","repeated_guard",|t| {
        let pic=project(t).draw(t).unwrap();
        let lender=var(t,"a");
        let mut seen=BTreeSet::new();
        for arrow in &pic.arrows {
            for r in &arrow.mark.causes {
                let Key::End(i)=r.fact else {continue};
                let id=t.relations.ends[i].loan;
                if t.borrows[id].place!=lender {continue}
                let (End::Dot(x,u),End::Dot(y,v))=(arrow.from,arrow.to) else {panic!()};
                let (holder,owner)=(&pic.columns[x],&pic.columns[y]);
                assert_eq!(owner.slot,lender);
                assert_eq!(t.vars[holder.slot].label,"copy");
                assert_eq!(holder.drawn.dots[u].row,155);
                assert_eq!(owner.drawn.dots[v].row,155);
                assert!(seen.insert(id));
            }
        }
        assert_eq!(seen.len(),2);
    });
}

#[test]
fn the_incoming_edge_keeps_both_ends_of_the_arrow_with_its_arm() {
    use crate::drawing::{project,End,Key};
    in_body("aggregate_hold_end_1941","alternatives",|t| {
        let picture=project(t).draw(t).unwrap();
        let mut seen=BTreeSet::new();
        for arrow in &picture.arrows {
            for r in &arrow.mark.causes {
                let Key::End(i)=r.fact else {continue};
                let Some(way)=r.way else {continue};
                let b=&t.borrows[t.relations.ends[i].loan];
                let lender=&*t.vars[b.place].label;
                let row=match lender {"a"=>80,"b"=>77,_=>continue};
                assert_eq!(t.source.entrance(&t.graph,way),row);
                assert!(matches!(r.data,rustviz_words::Fact::Event {when:None,..}));
                let (End::Dot(x,u),End::Dot(y,v))=(arrow.from,arrow.to) else {panic!()};
                let (holder,owner)=(&picture.columns[x],&picture.columns[y]);
                assert_eq!(owner.drawn.dots[v].row,row);
                assert!(owner.dots[v].causes.contains(r));
                let at=t.graph.edges[way].from;
                assert_eq!(holder.drawn.dots[u].row,76);
                assert_eq!(t.source.row(at),76);
                assert!(holder.drawn.pieces.iter().all(|p|!p.edges.contains(&way)));
                let other=holder.dots[u].causes.iter().find(|q|q.site==r.site).unwrap();
                let (rustviz_words::Fact::Event{when:None,..},Some(f))=(&other.data,other.data.forks().next()) else {panic!("{other:?}")};
                assert!(!r.data.possible());
                assert_eq!(f.at,t.graph.at(at).block.as_u32() as usize);
                assert_eq!(f.along[0],t.graph.at(t.graph.edges[way].to).block.as_u32() as usize);
                assert!(t.graph.nodes[at].after.iter().any(|&sibling|sibling!=way &&
                    f.along[1]==t.graph.at(t.graph.edges[sibling].to).block.as_u32() as usize &&
                    t.flow.loans(At::Along(sibling)).iter().any(|l|l.id==b.id)));
                assert!(holder.dots[u].text().words().contains("may end here"));
                assert!(owner.dots[v].text().words().contains("on this branch"));
                assert!(arrow.mark.text().words().contains("on this branch"));
                seen.insert(lender);
            }
        }
        assert_eq!(seen,BTreeSet::from(["a","b"]));
    });
}

#[test]
fn an_unwritten_arm_is_a_possible_end_on_the_test() {
    use rustviz_words::Fact;
    use crate::drawing::{project,End,Key};
    in_body("arm_ref_handoff_1333","if_let_arm",|t| {
        let picture=project(t).draw(t).unwrap();
        let a=picture.arrows.iter().find(|a|a.mark.causes.iter().any(|r|
            matches!(r.fact,Key::End(_)) && r.way.is_some())).unwrap();
        for end in [a.from,a.to] {
            let End::Dot(c,d)=end else {panic!("{end:?}")};
            assert_eq!(picture.columns[c].drawn.dots[d].row,15);
            assert!(picture.columns[c].dots[d].causes.contains(&a.mark.causes[0]));
        }
        assert!(matches!(&a.mark.causes[0].data,Fact::Event {when:None,..}));
        assert!(a.mark.causes[0].data.possible());
    });
}

#[test]
fn a_shared_return_is_conditioned_by_the_jump_of_each_occurrence() {
    use rustviz_words::{Fact,Event};
    use crate::drawing::project;
    in_body("arm_value_after_early_exit_1501","first",|t| {
        let picture=project(t).draw(t).unwrap();
        let column=picture.columns.iter().find(|v|v.slot==var(t,"c")).unwrap();
        let mut exits=BTreeMap::new();
        for (dot,m) in column.drawn.dots.iter().zip(&column.dots) {
            for r in &m.causes {
                if let Fact::Event {when,may,what:Event::Leaves{..}}=&r.data {
                    exits.insert(dot.row,(*when,may.possible(),r.jump.and_then(|n|t.source.sites[n].jump)));
                }
            }
        }
        // The occurrence at the explicit return is certain when
        // reached. The same MIR cleanup also has an ordinary exit.
        assert_eq!(exits,BTreeMap::from([(9,(None,false,Some(Jump::Return))),(15,(None,false,None))]));
    });
}

#[test]
fn dropping_at_the_jump_and_ending_storage_after_it_are_one_exit() {
    use rustviz_words::{Event,Fact,ScopeDrop};
    use rustviz_page::plan::Key;
    in_body("let_else_exit_drops_906","looped",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let c=pic.columns.iter().find(|c|c.slot==var(t,"w")).unwrap();
        let mut rows=Vec::new();
        for (dot,mark) in c.drawn.dots.iter().zip(&c.dots) {
            let mut exit=Vec::new();
            for cause in &mark.causes {
                if let Fact::Event{what:Event::Leaves{then,..},may,..}=&cause.data {
                    assert!(!may.possible() && matches!(then,ScopeDrop::Dropped{..}),"{cause:?}");
                    exit.push(cause);
                }
            }
            if exit.is_empty() {continue}
            // Both compiler instructions must still be accounted for.
            assert_eq!(exit.len(),2);
            let drop=exit.iter().find(|r|matches!(r.fact,Key::Cleanup(_))).unwrap();
            let close=exit.iter().find(|r|matches!(r.fact,Key::Access(_))).unwrap();
            assert_eq!(drop.data,close.data);
            assert_eq!(drop.jump,None);
            let jump=t.source.sites[drop.at].jump;
            assert_eq!(close.jump,jump.map(|_|drop.at));
            rows.push((dot.row,jump));
        }
        rows.sort_by_key(|r|r.0);
        assert_eq!(rows,[(52,Some(Jump::Continue)),(54,None)]);
    });
}

#[test]
fn a_storage_end_at_the_jump_finishes_an_exit_already_in_progress() {
    use rustviz_words::{Event,Fact,ScopeDrop};
    use rustviz_page::plan::Key;
    with("learner/jumps_retry_loop",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let c=pic.columns.iter().find(|c|c.slot==var(t,"text")).unwrap();
        let exit=c.dots.iter().flat_map(|m|&m.causes).filter(|r|
            matches!(r.data,Fact::Event{what:Event::Leaves{..},..})).collect::<Vec<_>>();
        assert_eq!(exit.len(),2);
        let drop=exit.iter().find(|r|matches!(r.fact,Key::Cleanup(_))).unwrap();
        let close=exit.iter().find(|r|matches!(r.fact,Key::Access(_))).unwrap();
        assert_eq!(t.source.sites[drop.at].jump,None);
        assert_eq!(t.source.sites[close.at].jump,Some(Jump::Break));
        assert_eq!(drop.data,close.data);
        let Fact::Event{what:Event::Leaves{then:ScopeDrop::Moved{lines},..},..}=&drop.data else {panic!()};
        assert_eq!(lines.as_slice().iter().map(|l|l.number().get()).collect::<Vec<_>>(),[9]);
    });
}

#[test]
fn replacing_the_binding_and_replacing_its_referent_are_different_operations() {
    use rustviz_words::{Stretch,State as Status};
    in_body("p4_replay_review","reborrow_after_repoint",|t|{
        let slot=var(t,"r");
        let point=t.source.insertions[&6];
        let before=t.state(slot,At::Before(point));
        assert!(before.assignable);
        let loan=before.limits.iter().find(|l|l.mode==Mode::Shared).unwrap().loan;
        let subject=t.borrows[loan].place;
        assert_eq!(t.vars[subject].key.projection,vec![Part::Deref]);
        assert!(!t.state(subject,At::Before(point)).assignable);
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let column=picture.columns.iter().find(|c|c.slot==slot).unwrap();
        let line=column.lines.iter().flatten().find(|l|l.site.at==point &&
            matches!(&l.stretch,Stretch::Here(Status::Lent(_)))).unwrap();
        let Stretch::Here(Status::Lent(rustviz_words::Lending{loan:reason,..}))=&line.stretch else {unreachable!()};
        assert_eq!(reason.what(),&t.vars[subject].name);
        assert_eq!(reason.what().text,"what r points to");
    });
}

#[test]
fn an_unnamed_place_needs_a_real_drop_or_a_restriction_across_statements() {
    in_body("inline/scope_conditions_fields_after_matching_a_borrow_of_the_owner","held",|t|{
        let o=var(t,"o");
        let loan=t.borrows.iter().find(|l|l.tracked&&l.place==o).unwrap();
        assert!(t.routes.uses[loan.into].inputs.len()>1);
        assert!(t.temporaries.hidden(&t.vars[loan.into]));
    });
    in_body("inline/temporary_intervals_array_is_borrowed_through_the_unsizing_coercion","run",|t|{
        let (&s,&Lifetime::Drop{at})=t.temporaries.life.first_key_value().unwrap() else {panic!()};
        assert!(t.vars[s].ty.needs_drop && !t.destruction[&at].blocks.is_empty());
        assert_eq!(t.destruction[&at].place,s);
        assert!(!t.temporaries.hidden(&t.vars[s]));
    });
    in_body("adapter_loops_on_mut_1066","Two::add",|t|{
        let (&s,&Lifetime::Keeper{at,loan,chain})=t.temporaries.life.iter().find(|(_,l)|matches!(l,Lifetime::Keeper{..})).unwrap() else {panic!()};
        assert!(t.source.boundaries.contains(&at));
        assert_eq!(t.relations.holders(at,loan).collect::<Vec<_>>(),vec![s]);
        assert_eq!(t.relations.chains[chain].loan,loan);
        assert!(!t.relations.chains[chain].via.is_empty());
    });
}

#[test]
fn a_hidden_route_keeps_the_written_borrower_and_both_inputs_of_an_array() {
    use crate::drawing::{project,End};
    in_body("inline/scope_conditions_fields_after_matching_a_borrow_of_the_owner","held",|t| {
        let o=var(t,"o");
        let s=var(t,"s");
        let picture=project(t).draw(t).unwrap();
        let column=|tip| match tip {End::Dot(c,_)=>Some(picture.columns[c].slot),_=>None};
        assert!(picture.arrows.iter().any(|a|column(a.from)==Some(o)&&column(a.to)==Some(s)));
        assert!(picture.columns.iter().all(|c|!t.vars[c.slot].temporary()));
    });
    in_body("inline/temporary_intervals_array_is_borrowed_through_the_unsizing_coercion","run",|t| {
        let picture=project(t).draw(t).unwrap();
        let array=picture.columns.iter().position(|c|t.vars[c.slot].temporary()).unwrap();
        assert_eq!(t.vars[picture.columns[array].slot].name.text,"the temporary [String; 2]");
        let inputs=picture.arrows.iter().filter_map(|a|match (a.from,a.to) {
            (End::Dot(c,_),End::Dot(d,_)) if d==array=>Some(picture.columns[c].slot),
            _=>None,
        }).collect::<BTreeSet<_>>();
        assert_eq!(inputs,BTreeSet::from([var(t,"a"),var(t,"b")]));
    });
}

#[test]
fn a_generated_comparison_reads_at_the_deref_and_keeps_the_normal_return() {
    use rustviz_words::{Fact,Event};
    use crate::drawing::{project,Key};
    with("book/c15_03_ref_deref",|t| {
        let picture=project(t).draw(t).unwrap();
        let x=var(t,"x");
        let y=var(t,"y");
        assert_eq!(picture.columns.iter().map(|c|c.slot).collect::<BTreeSet<_>>(),BTreeSet::from([x,y]));
        let mut inspections=BTreeMap::new();
        for c in &picture.columns {
            for reason in c.dots.iter().flat_map(|d|&d.causes) {
                if let Fact::Event {when,what,..}=&reason.data {
                    assert!(when.is_none());
                    if let Event::Inspect {what,..}=what {
                        let Key::Issue(loan)=reason.fact else {panic!()};
                        let read=t.expansions.reads[&loan];
                        assert_eq!(read.at,reason.at);
                        assert_eq!(t.operand(read).op,Operation::Copy);
                        assert_eq!(what.place,Some(t.vars[t.borrows[loan].place].key.source()));
                        inspections.insert(reason.row,what.text.clone());
                    }
                }
            }
        }
        assert_eq!(inspections,BTreeMap::from([(4,"x".into()),(5,"what y points to".into())]));
        let ends=picture.arrows.iter().flat_map(|a|&a.mark.causes)
            .filter_map(|r|matches!(r.fact,Key::End(_)).then_some(r.row)).collect::<Vec<_>>();
        assert_eq!(ends,vec![5]);
    });
}

#[test]
fn the_raw_address_follows_the_actual_recipient() {
    use rustviz_words::{Fact,Event};
    with("aggregate_raw_coercion_1657", |t| {
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let addresses=picture.columns.iter().flat_map(|c|&c.dots)
            .flat_map(|d|&d.causes).filter_map(|r|match &r.data {
                Fact::Event{what:Event::Address {pointer,target},..}=>Some((&pointer.text,&target.text)),
                _=>None,
            }).collect::<Vec<_>>();
        assert_eq!(addresses,vec![(&"ptr".to_owned(),&"what source points to".to_owned())]);
    });
}

#[test]
fn one_triangle_summarizes_distinct_exits_at_that_position() {
    use crate::drawing::{project,graph_lines::lines::Falls::{self,*}};
    let check=|file:&str,body:&str,row,expected:&[(&str,Falls,Falls)]| {
        in_body(file,body,move |t| {
            let pic=project(t).draw(t).unwrap();
            for &(name,main,tick) in expected {
                let col=pic.columns.iter().find(|c|c.slot==var(t,name)).unwrap();
                let found=col.drawn.dots.iter().filter(|d|d.row==row)
                    .map(|d|(d.falls,d.tick_falls)).collect::<Vec<_>>();
                assert_eq!(found,[(main,tick)],"{body} {name}");
            }
        });
    };
    // Both exits drop something on p. On p.a, drop(p.a) acts on one
    // arm while the other arm's return leaves by its own tick (3ffd6eeb1).
    check("drop_exit_sites_1904","same_row",107,&[("p",Always,Never),("p.a",Never,Sometimes)]);
    // Both question marks share a tick. The replacement goes into s
    // between them. The previous contents of s drop on the main dot.
    check("drop_exit_sites_1904","two_residuals",76,
        &[("replacement",Never,Sometimes),("s",Sometimes,Sometimes)]);
    // The storage end and the drop on this continue are one exit.
    check("exit_if_let_local_break","g",25,&[("c",Always,Never)]);
}

#[test]
fn shared_cleanup_consults_each_incoming_value_before_the_join() {
    use rustviz_words::{Fact,Event,ScopeDrop as End};
    use crate::drawing::{project,Key,graph_lines::lines::Falls};
    crate::body_failure_tests::with_tcx_at(concat!(env!("CARGO_MANIFEST_DIR"),"/fixtures/exit_value_on_way_into_cleanup.rs"),|tcx| {
        let t=&read(tcx,tcx.entry_fn(()).unwrap().0.expect_local());
        let second=var(t,"second");
        let picture=project(t).draw(t).unwrap();
        let c=picture.columns.iter().find(|c|c.slot==second).unwrap();
        let mut answers=BTreeMap::new();
        for (dot,m) in c.drawn.dots.iter().zip(&c.dots) {
            for r in &m.causes {
                let (Key::Cleanup(i),Fact::Event {what:Event::Leaves{then:d,..},..})=(r.fact,&r.data) else {continue};
                let effect=&t.cleanup[i];
                assert_eq!(effect.place,second);
                let drops=matches!(d,End::Dropped{..});
                // An exit in the middle of the surviving line has
                // its triangle on the spur. The main path has none.
                assert_eq!(dot.spur,dot.row!=12);
                assert_eq!(dot.falls,Falls::Never);
                assert_eq!(dot.tick_falls,if drops {Falls::Always} else {Falls::Never});
                assert_eq!(effect.frequency,if drops {Frequency::Always} else {Frequency::Never});
                for &at in &effect.inputs {assert_eq!(t.flow.certainty(&t.graph,second,at).present,drops);}
                assert!(answers.insert(dot.row,drops).is_none());
                if let End::Moved{lines}=d {assert_eq!(lines.as_slice().iter().map(|r|r.number().get()).collect::<Vec<_>>(),[9]);}
            }
        }
        assert_eq!(answers,BTreeMap::from([(8,true),(9,false),(12,false)]));
    });
}

#[test]
fn only_a_remaining_field_has_a_destructor_in_the_ladder() {
    use rustviz_words::{Fact,Event,ScopeDrop as End};
    in_body("bkfix3_review","fields",|t| {
        let root=var(t,"t");
        let picture=crate::drawing::project(t).draw(t).unwrap();
        // StorageDead and Drop can justify the same dot. Only
        // one real field destructor and one displayed effect.
        let mut effects=vec![];
        let mut sites=vec![];
        for c in picture.columns.iter().filter(|c|t.vars[c.slot].root()==root) {
            for dot in &c.dots {
                for r in &dot.causes {
                    if let Fact::Event {what:Event::Leaves{part:Some(of),what,then:End::Dropped{noun},..},..}=&r.data {
                        assert_eq!(what.name(),&t.vars[root].name);
                        assert_eq!(of,&t.vars[c.slot].name);
                        assert_eq!(serde_json::to_value(noun).unwrap(),"Vec");
                        if let rustviz_page::plan::Key::FieldEnd(i)=r.fact {
                            let id=t.field_ends[i].member.unwrap();
                            assert_eq!(t.cleanup[id].frequency,Frequency::Always);
                            sites.push(t.cleanup[id].place);
                        }
                    }
                }
                if dot.text().words().contains("is dropped here") {
                    effects.push((t.vars[c.slot].label.as_str(),dot.text().words()));
                }
            }
        }
        assert_eq!(sites,[var(t,"t.items")]);
        assert_eq!(effects,[("t.items","t goes out of scope. The Vec it owns is dropped here.".into())]);
        let scopes=picture.columns.iter().filter(|c|t.vars[c.slot].root()==root)
            .flat_map(|c|c.dots.iter().flat_map(|d|&d.causes).filter_map(move |r|
                if let Fact::Event {what:Event::Leaves{part:None,what,then,..},..}=&r.data {
                    Some((c.slot,what.name(),then))
                } else {None})).collect::<Vec<_>>();
        // Both rungs of drop glue supply evidence for one scope.
        assert_eq!(scopes,vec![(root,&t.vars[root].name,&End::None);2]);
        let col=picture.columns.iter().find(|c|c.slot==root).unwrap();
        assert_eq!(col.dots.iter().map(|m|m.text().words()).filter(|s|s.contains("out of scope")).collect::<Vec<_>>(),
            ["t goes out of scope."]);
    });
}

#[test]
fn a_destructor_is_distinct_from_the_conditional_drop_of_its_contents() {
    in_body("box_zst_drop_1608","propagate",|t| {
        let pending=var(t,"pending");
        let actions=t.cleanup.iter().filter(|c|c.place==pending).collect::<Vec<_>>();
        assert_eq!(actions.len(),2);
        for action in actions {
            let d=&t.destruction[&action.at];
            let method=d.destructors.get(&d.place).unwrap();
            assert_eq!(method.frequency,Frequency::Always);
            assert_eq!(action.frequency,Frequency::Always);
            assert!(d.parts.values().any(|p| p.frequency==Frequency::Sometimes &&
                p.blocks.iter().all(|block|!method.blocks.contains(block))));
        }
    });
}

#[test]
fn a_lowered_pointer_retains_its_field_and_the_owners_siblings() {
    in_body("box_payload_reassign_893","main",|t| {
        let bp=var(t,"bp");
        let replaced=t.cleanup.iter().filter(|c| t.vars[c.place].root()==bp &&
            t.destruction[&c.at].replaced && c.frequency!=Frequency::Never)
            .map(|c|t.vars[c.place].key.projection.clone()).collect::<Vec<_>>();
        assert_eq!(replaced,[vec![Part::Deref,Part::Field(1)]]);
    });
    in_body("known_bugs/1711_struct_inner_moves","run",|t| {
        let p=var(t,"p");
        let mut actions=t.cleanup.iter().filter(|c| t.vars[c.place].root()==p && c.frequency==Frequency::Always)
            .map(|c|(t.vars[c.place].key.projection.clone(),t.destruction[&c.at].destructors.contains_key(&c.place)))
            .collect::<Vec<_>>();
        actions.sort();
        assert!(actions.iter().all(|(k,_)|!k.is_empty()),"{actions:?}");
        assert!(actions.contains(&(vec![Part::Field(1)],true)),"{actions:?}");
        assert!(actions.contains(&(vec![Part::Field(2)],false)),"{actions:?}");
        assert!(actions.iter().any(|(k,method)|k.starts_with(&[Part::Field(0)]) && !method),"{actions:?}");
    });
}

#[test]
fn an_expression_interior_has_no_place_for_a_loan_limit() {
    use rustviz_words::Stretch;
    in_body("unused_arm_binding_move_1503","on_tuple",|t| {
        let p=var(t,"p");
        assert!(!t.source.insertions.contains_key(&40));
        assert!(t.source.insertions.contains_key(&41));
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let c=picture.columns.iter().find(|c|c.slot==p).unwrap();
        let mut found=false;
        for line in c.lines.iter().flatten() {
            if let Stretch::Inside{above:39,below:40}=line.stretch {
                found=true;
                let mark=line.mark();
                assert_eq!(mark.causes.len(),1);
                assert!(mark.text().is_empty());
            }
        }
        assert!(found);
    });
}

#[test]
fn a_statement_can_precede_a_tail_with_several_lowered_entrances() {
    use rustviz_words::{Stretch,State};
    in_body("assign_branch_reborrow_holder_1482","ctor",|t| {
        let x=var(t,"a");
        assert!(t.source.gaps.contains(&78));
        assert!(!t.source.gaps.contains(&79));
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let c=picture.columns.iter().find(|c|c.slot==x).unwrap();
        assert!(c.lines.iter().flatten().any(|l| matches!(&l.stretch,
            Stretch::Here(State::Lent(rustviz_words::Lending{loan,..})) if loan.what().text=="a")));
    });
}

#[test]
fn a_captured_string_remains_the_same_place_in_the_coroutine_frame() {
    in_body("learner/async_move_block_and_borrow","save::{closure#0}",|t| {
        let path=var(t,"path");
        assert!(t.cleanup.iter().any(|c|c.place==path && c.frequency==Frequency::Always));
        assert!(t.destruction.values().all(|d|d.unmapped.is_empty()));
    });
}

#[test]
fn a_strand_changes_at_the_reassignment_and_ends_at_the_last_use() {
    use rustviz_words::{State,Stretch};
    in_body("advanced_deref2","main",|t| {
        let y=var(t,"y");
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let c=pic.columns.iter().find(|c|c.slot==y).unwrap();
        let targets=c.strand.iter().map(|p| {
            let Stretch::Here(State::Reference{to,..})=&p.line.stretch else {panic!("{p:?}")};
            (p.above,p.below,to.text.as_str())
        }).collect::<Vec<_>>();
        // The first value of y has no read. A write to x just
        // after the declaration is accepted by rustc. The second
        // value must keep c borrowed right through the print.
        assert_eq!(targets,[(5,8,"c")]);
        for (row,live) in [(4,false),(6,true),(7,true),(8,true)] {
            let gap=t.source.insertions[&row];
            assert_eq!(t.flow.local_live(y,gap),live,"line {row}");
        }
        for line in [3,5] {
            assert!(c.drawn.dots.iter().any(|dot|dot.row==line));
        }
        assert!(c.strand.iter().all(|p|p.points.len()>1));
    });
}

#[test]
fn an_unknown_reference_parameter_is_an_alternative_on_the_strand() {
    use rustviz_words::{State,Stretch};
    in_body("p4_direct_holders","caller_reaches_join",|t| {
        let r=var(t,"r");
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let c=pic.columns.iter().find(|c|c.slot==r).unwrap();
        let at=|n|&c.strand.iter().find(|p|p.above<n && n<=p.below).unwrap().line.stretch;
        assert!(matches!(at(122),Stretch::Here(State::Held{..})),"{:?}",c.strand);
        assert!(matches!(at(124),Stretch::Here(State::Reference{to,..}) if to.text=="pair.0"),"{:?}",c.strand);
    });
}

#[test]
fn an_exit_leaves_only_scopes_inside_its_target() {
    use rustviz_words::{Fact,Event};
    in_body("book/m_10_for_range_break","main",|t| {
        let s=var(t,"s");
        let jump=t.source.sites.iter().position(|q|q.jump==Some(Jump::Break)).unwrap();
        let drops=t.cleanup.iter().filter(|d|d.place==s).collect::<Vec<_>>();
        assert_eq!(drops.len(),1,"{drops:?}");
        assert_eq!(drops[0].jump,None);
        assert!(!t.source.tails.contains(&(drops[0].at,jump)));
        let p=crate::drawing::project(t).draw(t).unwrap();
        let c=p.columns.iter().find(|c|c.slot==s).unwrap();
        let end=c.drawn.dots.iter().zip(&c.dots).filter(|(_,m)|m.causes.iter().any(|r|
            matches!(r.data,Fact::Event{what:Event::Destruction(_)|Event::Leaves{..},..})))
            .map(|(dot,_)|dot.row).collect::<Vec<_>>();
        assert_eq!(end,[9]);
    });
}

#[test]
fn a_written_join_includes_analysis_only_moves_and_excludes_sibling_arms() {
    in_body("mixed_init_review_1902","imaginary_move",|t| {
        let s=var(t,"s");
        let n=t.source.insertions[&20];
        let mut through=t.source.ops.entrances(&t.graph).filter(|at|t.graph.point(*at)==n);
        let At::Entering(id,_) = through.next().unwrap() else {panic!("missing compiler join")};
        let gap=&t.source.ops.cuts[id.0];
        assert_eq!(gap.ways.len(),1);
        assert_eq!(gap.analysis.len(),1);
        let real=At::Along(*gap.ways.first().unwrap());
        assert!(t.state(s,real).readable);
        assert!(t.state(s,real).lost.is_empty());
        let position=At::Entering(id,n);
        let at=t.state(s,position);
        assert!(at.value.present && at.value.absent && !at.readable);
        let origins:Vec<_>=at.lost.iter().map(|m|(m.place,m.row)).collect();
        assert_eq!(origins,[(s,18)]);
        let p=crate::drawing::project(t).draw(t).unwrap();
        let c=p.columns.iter().find(|c|c.slot==s).unwrap();
        assert!(c.lines.iter().flatten().any(|l|
            l.point()==position && matches!(l.stretch,rustviz_words::Stretch::Here(_))));
    });
}

#[test]
fn only_an_exit_to_a_written_gap_shows_the_end() {
    use crate::drawing::{project,Key};
    crate::body_failure_tests::with_tcx_at(concat!(env!("CARGO_MANIFEST_DIR"),"/fixtures/written_exits.rs"),|tcx| {
        let d=inventory::owners(tcx).into_iter().find(|&d|tcx.def_path_str(d)=="check").unwrap();
        let t=&read(tcx,d);
        let r=var(t,"r");
        let loan=t.steps[stores(t,r).next().unwrap()].loan.unwrap();
        let p=project(t).draw(t).unwrap();
        let drawn=p.columns.iter().flat_map(|c|&c.dots).flat_map(|m|&m.causes)
            .filter_map(|q|if let Key::End(i)=q.fact {Some(i)} else {None}).collect::<BTreeSet<_>>();
        let mut seen=BTreeMap::new();
        for (i,release) in t.relations.ends.iter().enumerate().filter(|(_,r)|r.loan==loan) {
            let row=t.source.row(release.at);
            assert_eq!(drawn.contains(&i),t.source.release(release));
            seen.insert(row,drawn.contains(&i));
        }
        assert_eq!(seen,BTreeMap::from([(6,false),(7,true),(8,true)]));
    });
}

#[test]
fn a_tuple_assignment_moves_from_each_binding_to_the_other() {
    use crate::drawing::{project,End,What};
    in_body("borrow_end_nll","swapped",|t| {
        let (a,b)=(var(t,"m1"),var(t,"m2"));
        let p=project(t).draw(t).unwrap();
        assert!(p.columns.iter().all(|c|!t.vars[c.slot].temporary()));
        let mut moves=BTreeSet::new();
        let mut operations=BTreeSet::new();
        for arrow in p.arrows.iter().filter(|x|t.source.row(x.at)==70) {
            let (End::Dot(i,_),End::Dot(j,_))=(arrow.from,arrow.to) else {panic!("unbound swap")};
            assert_eq!(arrow.what,What::Move);
            moves.insert((p.columns[i].slot,p.columns[j].slot));
            assert_eq!(arrow.mark.causes.len(),arrow.via.len());
            assert!(!arrow.via.is_empty());
            for path in &arrow.via {
                assert!(path.len()>=4);
                for arg in path {operations.insert(t.source.sites[arg.at].statement.unwrap());}
            }
        }
        assert_eq!(moves,BTreeSet::from([(a,b),(b,a)]));
        // Only m2 is used on L72. Either write between L71 and L72
        // fails. Distinguish the two restrictions from a stored value.
        for slot in [var(t,"u"),var(t,"w")] {
            let loan=t.borrows.iter().find(|l|l.place==slot).unwrap();
            let (i,r)=t.relations.ends.iter().enumerate().find(|(_,r)|r.loan==loan.id).unwrap();
            assert_eq!(t.source.row(r.at),72);
            assert_eq!(t.limits.ends[i].last,[b]);
            let back=p.arrows.iter().find(|x|x.mark.causes.iter().any(|r|
                r.fact==crate::drawing::Key::End(i))).unwrap();
            let (End::Dot(from,_),End::Dot(to,_))=(back.from,back.to) else {panic!("unbound end")};
            assert_eq!((p.columns[from].slot,p.columns[to].slot),(b,slot));
            if slot==var(t,"w") {
                assert!(r.last.is_empty());
                assert!(t.relations.tied[r.at].iter().any(|k|k.loan==r.loan));
            } else {assert!(!r.last.is_empty());}
        }
        assert_eq!(operations.len(),1);
    });
}

#[test]
fn the_name_in_a_guard_has_one_column_and_preserves_the_actual_place() {
    use crate::drawing::{project,End,What};
    with("learner/match_if_let_guard_fails",|t|{
        let p=project(t).draw(t).unwrap();
        let call=t.steps.iter().position(|s|s.call.as_ref().is_some_and(|f|f.name=="lookup")).unwrap();
        let x=p.arrows.iter().find(|x|x.to==End::Call(call)).unwrap();
        let End::Dot(c,_)=x.from else {panic!("argument without binding")};
        assert_eq!(x.via.len(),1);
        let q=&t.vars[t.operand(x.via[0][0]).slot];
        assert_eq!(x.what,What::Copy);
        assert_eq!(q.name.text,"id");
        assert_eq!(q.key.projection,[Part::Deref]);
        assert_eq!(q.written,Some(p.columns[c].slot));
        assert_eq!(q.name.place,Some(q.key.source()));
        assert!(!p.columns.iter().any(|v|v.slot==q.root()));
    });
}

#[test]
fn an_argument_waits_for_a_nested_block_only_while_live() {
    use crate::drawing::{project,End};
    in_body("inline/temporary_intervals_later_argument_can_skip_the_call","example",|t|{
        let p=project(t).draw(t).unwrap();
        let calls=p.arrows.iter().filter_map(|a|match a.to {
            End::Call(n) if t.steps[n].call.as_ref()?.name=="send"=>Some(n),
            _=>None,
        }).collect::<BTreeSet<_>>();
        assert_eq!(calls.len(),2);
        assert!(!t.routes.pending.is_empty());
        for (&store,edges) in &t.routes.pending {
            let slot=t.steps[store].dest().unwrap();
            for &e in edges {
                assert!(t.source.ops.separates(e));
                assert!(t.flow.certainty(&t.graph,slot,At::Along(e)).whole());
                assert!(t.flow.local_live(slot,t.graph.edges[e].to));
            }
        }
    });
}

#[test]
fn the_guard_limits_the_name_after_its_last_read() {
    let src="../../core.artifacts/round5/guard/later";
    for (body,rows) in [("edit",&[5][..]), ("checked_late",&[16,17,19]), ("avoid",&[38,39,41])] {
        in_body(src,body,move |t|{
            let x=var(t,"x");
            for row in rows {
                let at=At::Before(t.source.insertions[row]);
                let st=t.state(x,at);
                let id=st.guard.unwrap();
                assert_eq!(t.guard_binding(id),Some(x));
                assert!(!t.flow.loans(at).iter().any(|l|l.id==id));
                assert!(st.readable && !st.writable && !st.assignable && !st.movable);
            }
            if body=="edit" {
                let state=t.state(x,At::Before(t.source.insertions[&7]));
                assert!(state.guard.is_none() && state.movable);
                let pic=crate::drawing::project(t).draw(t).unwrap();
                let col=pic.columns.iter().find(|c|c.slot==x).unwrap();
                for row in [4,5] {
                    let at=At::Before(t.source.insertions[&row]);
                    let line=col.lines.iter().flatten().find(|l|l.point()==at).unwrap();
                    assert_eq!(line.mark().text().words(),
                        "Until the guard is done, you can only read x or borrow it immutably.");
                }
            }
        });
    }
    in_body("../../core.artifacts/round5/guard/mixed","mixed",|t|{
        for row in [17,18,19,20,22] {
            let at=At::Before(t.source.insertions[&row]);
            for name in ["a","b"] {
                let slot=var(t,name);
                let id=t.active_guard(slot,at).unwrap();
                assert_eq!(t.guard_binding(id),Some(slot));
                assert_eq!(t.flow.loans(at).iter().any(|l|l.id==id),name=="a" || row==17);
            }
        }
    });
}

#[test]
fn a_guard_reference_kept_across_a_statement_has_no_column_of_its_own() {
    for fixture in [
        "edition2024/box_write_in_condition_1391",
        "inline/guard_rest_guard_rest_borrow_that_ends_on_a_row_of_its_own",
    ] {
        with(fixture,|t|{
            let p=crate::drawing::project(t).draw(t).unwrap();
            assert!(p.columns.iter().all(|c|t.vars[c.slot].guard_of.is_none()),"{fixture}");
            for l in p.columns.iter().flat_map(|c| c.lines.iter().flatten()) {
                let text=l.mark().text().words();
                assert!(!text.contains("the temporary &") && !text.contains("by drop"),"{fixture}: {text}");
            }
        });
    }
    in_body("inline/drop_glyphs_matching_a_variant_does_not_prove_its_payload_is_left","f",|t| {
        let p=crate::drawing::project(t).draw(t).unwrap();
        assert!(p.columns.iter().all(|c|t.vars[c.slot].guard_of.is_none()));
        let col=p.columns.into_iter().find(|c|c.slot==var(t,"t")).unwrap();
        assert!(col.lines.iter().flatten().any(|l| l.mark().text().words()=="Until the guard is done, t can’t be reassigned or borrowed mutably."));
        assert!(col.lines.iter().flatten().all(|l| !l.mark().text().words().contains("by drop")));
    });
}

#[test]
fn a_possible_move_of_the_other_field_names_its_own_operand() {
    with("or_pattern_while_let_different_places", |t| {
        let field=var(t,"u.1");
        let before=At::Before(t.source.insertions[&4]);
        let state=t.state(field,before);
        assert!(state.value.present && state.value.absent);
        let &[cause]=state.lost.as_slice() else {panic!("expected only the other alternative")};
        assert_eq!((cause.place,cause.row),(field,3));
        assert!(t.graph.id(cause.at).is_none());
    });
}

#[test]
fn one_move_lowers_to_several_disjoint_paths() {
    in_body("inline/tooltip_array_range_preserves_a_hole","hole", |t| {
        let a=var(t,"a");
        let state=t.state(a,At::Before(t.source.insertions[&3]));
        let parts=state.lost.iter().map(|m|m.place).collect::<BTreeSet<_>>();
        let operands=state.lost.iter().map(|m|m.operand).collect::<BTreeSet<_>>();
        assert_eq!(parts.len(),15);
        assert_eq!(operands.len(),2);
        assert!(operands.iter().any(|&s|matches!(t.vars[s].key.projection.last(),
            Some(Part::Subslice {from:2,to:16,from_end:false}))));
    });
}

fn dot_rows(t:&Table, name:&str, action:&str)->Vec<usize> {
    let p=crate::drawing::project(t).draw(t).unwrap();
    let c=p.columns.iter().find(|c|c.slot==var(t,name)).unwrap();
    let mut rows=c.drawn.dots.iter().filter(|d|d.what.contains(action)).map(|d|d.row).collect::<Vec<_>>();
    rows.sort_unstable();
    rows
}

#[test]
fn a_replacement_in_an_arm_belongs_to_the_assignment() {
    in_body("inline/leaving_arms_value_skips_a_match_arm_that_returns","pick",|t| {
        let drop=t.steps.iter().position(|s|s.form==Form::Replace).unwrap();
        assert_eq!(t.source.row(drop),4);
        assert_eq!(dot_rows(t,"engine","init"),[4]);
    });
}

#[test]
fn a_tail_store_does_not_open_a_binding_inside_its_initializer() {
    with("geometry_1907/rv3_1907_1127_05_line_through_fork",|t| {
        let s=var(t,"s3");
        let early=t.source.insertions[&9];
        assert!(t.flow.certainty(&t.graph,s,At::Before(early)).whole());
        assert_eq!(dot_rows(t,"s3","init"),[9]);
        let p=crate::drawing::project(t).draw(t).unwrap();
        let c=p.columns.iter().find(|c|c.slot==s).unwrap();
        assert!(c.drawn.pieces.iter().all(|p|p.rows.iter().all(|&r|r>=9)));
    });
}

#[test]
fn shared_cleanup_keeps_each_incoming_jump_and_its_payload() {
    use rustviz_words::{Event,Fact,ScopeDrop};
    in_body("inline/drop_glyphs_a_selected_continue_bypasses_the_move_in_the_other_arm","collect_long",|t| {
        let item=var(t,"item");
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let col=pic.columns.iter().find(|c|c.slot==item).unwrap();
        let mut leaves=Vec::new();
        for (dot,m) in col.drawn.dots.iter().zip(&col.dots) {
            for r in &m.causes {
                if let Fact::Event{what:Event::Leaves{then,..},may,when}=&r.data {
                    assert!(!may.possible() && when.is_none(),"{r:?}");
                    let drops=matches!(then,ScopeDrop::Dropped{..});
                    leaves.push((dot.row,drops));
                }
            }
        }
        leaves.sort_unstable();
        leaves.dedup();
        // The first arm takes the payload. After the second guard
        // fails the payload is still there. None has no payload.
        assert_eq!(leaves,[(6,false),(8,true),(9,false),(12,true)]);
        let jumps=t.cleanup.iter().filter(|c|t.vars[c.place].root()==item)
            .filter_map(|c|c.jump.map(|j|(t.source.row(j),c.at))).collect::<BTreeMap<_,_>>();
        assert_eq!(jumps.keys().copied().collect::<Vec<_>>(),[6,8,9]);
        assert_eq!(jumps[&6],jumps[&8]);
        assert_eq!(jumps[&6],jumps[&9]);
        let proof=crate::checker::inventory::witnesses(t);
        for (e,j,site) in t.source.edge_jumps() {
            assert_eq!(proof["locations"][j],proof["locations"][t.graph.edges[e].from]);
            assert_eq!(proof["decisions"][j][0],site.row);
            assert_eq!(proof["regions"][j]["Jump"],j);
        }
    });
    in_body("inline/geometry_routes_approach_shared_item_keeps_loan","collect_long",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let c=pic.columns.iter().find(|c|c.slot==var(t,"item")).unwrap();
        let at=c.drawn.dots.iter().position(|d|d.row==9).unwrap();
        let m=&c.dots[at];
        // The release on entry precedes the drop and belongs to
        // the same keyword, even without an instruction of its own.
        let bullets=m.text().bullets();
        assert_eq!(bullets.len(),2);
        assert_eq!(bullets[0].text,"The immutable borrow of item ends here.");
        let first=&m.causes[bullets[0].inputs[0]];
        assert!(first.piece.is_some());
        assert!(m.causes.iter().all(|r|r.piece==first.piece));
    });
}

#[test]
fn an_empty_continue_starts_its_tail_at_the_jump() {
    use rustviz_words::{Case, Fact};
    in_body("s1_lifecycle_paths","continue_exit",|t| {
        let entry=t.source.insertions[&58];
        assert_eq!(t.source.sites[entry].jump,Some(Jump::Continue));
        assert_eq!(dot_rows(t,"o","scope"),[58,63]);
        let p=crate::drawing::project(t).draw(t).unwrap();
        let o=p.columns.iter().find(|c|c.slot==var(t,"o")).unwrap();
        assert!(o.dots.iter().flat_map(|m|&m.causes).all(|q| !matches!(&q.data,
            Fact::Event {when:Some(Case::LastPass),..})));
    });
}

#[test]
fn returning_from_the_initializer_never_enters_the_binding() {
    in_body("arm_value_after_early_exit_1501","first",|t| {
        let s=var(t,"t");
        let mut closes=vec![];
        for (n,step) in t.steps.iter().enumerate() {
            if step.uses.iter().any(|u|u.slot==s && u.op==Operation::Close) {
                let at=At::Before(n);
                assert!(t.flow.certainty(&t.graph,s,at).stored);
                closes.push(t.in_scope(s,at));
            }
        }
        closes.sort();
        assert_eq!(closes,[false,true]);
        assert_eq!(dot_rows(t,"t","scope"),[15]);
    });
    in_body("inline/leaving_arms_value_skips_a_match_arm_that_returns","pick",|t| {
        assert_eq!(dot_rows(t,"engine","scope"),[7,11]);
    });
}

/// The destructor of the origin's carrier, never the binding that
/// examined its contents, determines both the name and the end.
fn expects_drop(t:&Table,lender:&str,expected:&[(&str,usize)]) {
    use rustviz_words::{Fact,Event};
    let s=var(t,lender);
    let picture=crate::drawing::project(t).draw(t).unwrap();
    let c=picture.columns.iter().find(|c|c.slot==s).unwrap();
    let claims=c.dots.iter().flat_map(|m|&m.causes).filter_map(|r|match &r.data {
        Fact::Event{what:Event::UntilDrop{holder,line,..},..}=>Some((&holder.0,line.number().get())),
        _=>None,
    }).collect::<Vec<_>>();
    assert_eq!(claims.len(),expected.len());
    let mut slots=BTreeSet::new();
    for ((name,row),&(owner,line)) in claims.into_iter().zip(expected) {
        assert_eq!(name.text,owner);
        assert_eq!(row,line);
        let (slot,v)=t.vars.iter().enumerate().find(|(_,v)|v.name.place==name.place).unwrap();
        assert!(v.ty.needs_drop);
        let (i,end)=t.relations.ends.iter().enumerate().find(|(_,e)|t.borrows[e.loan].place==s &&
            t.destruction.get(&e.at).is_some_and(|d|d.place==slot)).unwrap();
        assert_eq!(t.limits.ends[i].drop,Some(slot));
        assert!(!t.destruction[&end.at].blocks.is_empty());
        assert_eq!(t.limits.ends[i].last,[slot]);
        let endpoint=picture.columns.iter().position(|c|c.slot==slot);
        if owner=="the loop" {
            assert!(endpoint.is_none(),"the hidden iterator must not acquire a column");
        } else {
            use crate::drawing::{Key,End};
            let arrow=picture.arrows.iter().find(|a|a.mark.causes.iter().any(|r|r.fact==Key::End(i))).unwrap();
            assert!(matches!(arrow.from,End::Dot(c,_) if Some(c)==endpoint));
            assert!(matches!(arrow.to,End::Dot(c,_) if picture.columns[c].slot==s));
        }
        assert!(slots.insert(slot));
    }
}

#[test]
fn drop_live_on_both_match_arms_including_one_without_the_binding() {
    with("learner/refcell_match_on_borrow",|t| {
        expects_drop(t,"queue",&[
            ("the temporary Ref<'_, Vec<i32>>",8),
            ("the temporary RefMut<'_, Vec<i32>>",9),
            ("the temporary RefMut<'_, Vec<i32>>₂",10),
        ]);
        assert!(!t.vars[var(t,"n")].ty.needs_drop);
    });
}

#[test]
fn moving_the_item_does_not_drop_the_iterator() {
    in_body("for_moved_mut_binding_1511","literal_head",|t| {
        assert!(!t.vars[var(t,"h")].ty.needs_drop);
        expects_drop(t,"a",&[("the loop",32)]);
        expects_drop(t,"b",&[("the loop",32)]);
    });
}

#[test]
fn an_opaque_iterator_can_be_drop_live_without_a_surviving_destructor() {
    use crate::drawing::Key;
    use rustviz_words::{Fact,Event};
    with("learner/generics_impl_iterator_borrows",|t| {
        let words=var(t,"words");
        let (i,end)=t.relations.ends.iter().enumerate().find(|(_,e)|
            t.borrows[e.loan].place==words && t.destruction.contains_key(&e.at)).unwrap();
        let d=&t.destruction[&end.at];
        assert_eq!(d.frequency,Frequency::Never);
        assert!(d.blocks.is_empty());
        assert_eq!(end.last,[d.place]);
        assert_eq!(t.limits.ends[i].last,[d.place]);
        let p=crate::drawing::project(t).draw(t).unwrap();
        assert!(p.arrows.iter().all(|a|a.mark.causes.iter().all(|r|r.fact!=Key::End(i))));
        let c=p.columns.iter().find(|c|c.slot==words).unwrap();
        assert!(c.dots.iter().flat_map(|m|&m.causes).any(|r|r.fact==Key::End(i)));
        assert!(c.dots.iter().flat_map(|m|&m.causes).all(|r|!matches!(r.data,
            Fact::Event{what:Event::UntilDrop{..},..})));
    });
}

#[test]
fn an_end_keeps_the_next_gaps_limit_on_the_same_place() {
    use crate::drawing::{project,Key};
    for (fixture,body,lender,keeper,end,until) in [
        ("ref_reassigned_other_ref_dead_1439","other_ref_used_after","s5","x5",67,71),
        ("known_bugs/1694_nested_overlapping_loans","direct","v17","other17",20,26),
    ] {
        in_body(fixture,body,move |t| {
            let s=var(t,lender);
            let p=project(t).draw(t).unwrap();
            let col=p.columns.iter().find(|c|c.slot==s).unwrap();
            let mut checked=0;
            let mut plain=0;
            for m in col.dots.iter().chain(p.arrows.iter().map(|a|&a.mark)) {
                for reason in &m.causes {
                    let Key::End(i)=reason.fact else {continue};
                    let r=&t.relations.ends[i];
                    if t.borrows[r.loan].place!=s {continue}
                    if reason.row==end {
                        if lender=="v17" {
                            // The two arms do not meet here. The active
                            // lane keeps its own restriction on v17.
                            assert!(reason.data.possible());
                            // The dot tells it too, as the line does.
                            let label=format!("{lender} is borrowed immutably by {keeper} and x17. Until L{until}");
                            assert!(m.following.contains_key(&i));
                            assert!(m.text().words().contains(&format!("The immutable borrow of v17 may end here. {label}")));
                            assert!(col.lines.iter().flatten().any(|l|l.mark().text().words().contains(&label)));
                            checked+=1;
                            continue;
                        }
                        let f=m.following.get(&i).unwrap_or_else(||panic!("{} {reason:?}",m.text().words()));
                        assert_eq!(f.limit.loan.what().text,lender);
                        assert_eq!(f.limit.by.as_slice()[0].0.text,keeper);
                        assert_eq!(f.limit.line.map(|d|d.row().number().get()),Some(until));
                        let matches_line=col.lines.iter().flatten().any(|l| {
                            matches!(l.site.fact,Key::Line(_,at) if f.gaps==std::collections::BTreeSet::from([at])) &&
                                l.stretch==rustviz_words::Stretch::Here(rustviz_words::State::Lent(f.limit.clone()))
                        });
                        assert!(matches_line || f.gaps==*t.source.following(r.edge.unwrap()));
                        let text=m.text().words();
                        let words=format!("{lender} is borrowed immutably by {keeper}. Until L{until}, you can only read {lender} or borrow it immutably.");
                        assert!(text.ends_with(&words),"{text}");
                        if lender=="s5" {
                            // The alternative at L66 still needs r5. The other
                            // borrow by x5 continues on both paths.
                            assert!(reason.data.possible());
                            assert_eq!(text,format!("The immutable borrow of s5 may end here. {words}"));
                            let line=col.lines.iter().flatten().find(|l|l.mark().text().words()==words);
                            assert!(line.is_some());
                        }
                        checked+=1;
                    } else if reason.row==until {
                        assert!(m.following.get(&i).is_none());
                        plain+=1;
                    }
                }
            }
            assert!(checked>0 && plain>0,"{lender} {checked} {plain}");
            if lender=="s5" {assert_eq!(checked,2);}
        });
    }
}

#[test]
fn the_arms_end_repeats_only_a_line_it_can_reach() {
    use crate::drawing::{project,Key};
    for (fixture,body,lender,row,line,repeat) in [
        ("rv3_issues/1712_two_letelse_one_line","two","p",3,
         "p is borrowed immutably by y. Until L4, you can only read p or borrow it immutably.",false),
        ("assign_branch_keeps_ref_1430","main","a",13,
         "a may be borrowed immutably by best. You can only read a or borrow it immutably here.",true),
        ("oneline_if_repoint_1188","in_loop","k",53,
         "k may be borrowed immutably by u. Until L54, you can only read k or borrow it immutably.",true),
    ] {
        in_body(fixture,body,move |t| {
            let slot=var(t,lender);
            let p=project(t).draw(t).unwrap();
            let col=p.columns.iter().find(|c|c.slot==slot).unwrap();
            assert!(col.lines.iter().flatten().any(|l|l.mark().text().words()==line));
            let mut count=0;
            for m in p.columns.iter().flat_map(|c|&c.dots).chain(p.arrows.iter().map(|a|&a.mark)) {
                for reason in &m.causes {
                    let Key::End(i)=reason.fact else {continue};
                    if reason.row!=row || t.borrows[t.relations.ends[i].loan].place!=slot {continue}
                    let words=m.text().words();
                    assert!(reason.data.possible());
                    assert!(words.contains(&format!("The immutable borrow of {lender} may end here.")));
                    assert_eq!(m.following.contains_key(&i),repeat);
                    assert_eq!(words.contains(line),repeat);
                    // The decision can select either way. After selecting
                    // one we cannot use its sibling, even on a later pass.
                    let g=&t.graph;
                    let edge=t.relations.ends[i].edge.unwrap();
                    let at=g.edges[edge].from;
                    assert_eq!(g.nodes[at].after.len(),2);
                    for &w in &g.nodes[at].after {
                        assert!(t.source.ops.reaches(g,At::Before(at),At::Along(w)));
                        assert_eq!(t.source.ops.reaches(g,At::Along(edge),At::Along(w)),w==edge);
                    }
                    count+=1;
                }
            }
            assert_eq!(count,3); // Both dots and the arrow.
        });
    }
}

#[test]
fn an_explicit_empty_arm_has_its_own_borrow_end() {
    with("arm_one_line_borrow_return_710",|t| {
        let v=var(t,"v");
        let p=crate::drawing::project(t).draw(t).unwrap();
        let col=p.columns.iter().find(|c|c.slot==v).unwrap();
        let (dot,mark)=col.drawn.dots.iter().zip(&col.dots).find(|(d,_)|d.row==5).unwrap();
        assert_eq!(mark.text().words(),"The immutable borrow of v ends here.");
        assert!(mark.following.is_empty());
        let read=col.drawn.dots.iter().zip(&col.dots).find(|(d,_)|d.row==4).unwrap();
        assert_ne!(read.0.node,dot.node);
        assert_eq!(read.1.text().words(),"x isn’t used after this, so the immutable borrow of v ends here.");
    });
}

#[test]
fn a_shared_end_dot_uses_the_common_gap_after_both_alternatives() {
    in_body("arm_binding_value_1327","if_let_ref_default",|t| {
        let s=var(t,"s2");
        // The arm chooses which loan ends and which reaches r2.
        // Inserting s2.clear() before either result is E0502.
        let intervals=t.intervals(s);
        let joined=t.interval(s,At::Before(t.source.insertions[&18]),&intervals);
        assert_eq!(joined.group(t).count(),2);
        assert!(joined.group(t).all(|l|l.by==[var(t,"r2")]));
        assert!(!joined.may);
        let p=crate::drawing::project(t).draw(t).unwrap();
        let col=p.columns.iter().find(|c|c.slot==s).unwrap();
        let mark=col.dots.iter().find(|m|m.following.len()==2).unwrap();
        let text=mark.text().words();
        let expected="The immutable borrow of s2 may end here. s2 is borrowed immutably by r2. Until L18, you can only read s2 or borrow it immutably.";
        assert_eq!(text,expected);
        let arrows=p.arrows.iter().filter(|a|a.mark.following.keys().any(|k|mark.following.contains_key(k))).collect::<Vec<_>>();
        assert_eq!(arrows.len(),2);
        assert!(arrows.iter().all(|a|a.mark.text().words()==expected));
    });
}

#[test]
fn a_join_cannot_supply_the_other_arms_loan_as_a_continuation() {
    use crate::drawing::{Key,project};
    in_body("branch_mut_lend_move_1132","in_match",|t| {
        let s=var(t,"other");
        let p=project(t).draw(t).unwrap();
        let (end,i)=p.arrows.iter().find_map(|a|a.mark.causes.iter().find_map(|why| {
            let Key::End(i)=why.fact else {return None};
            (why.row==20 && t.borrows[t.relations.ends[i].loan].place==s).then_some((a,i))
        })).unwrap();
        let e=&t.relations.ends[i];
        let edge=e.edge.unwrap();
        let gap=*t.source.following(edge).first().unwrap();
        let live=|at|t.flow.loans(at).iter().any(|l|l.id==e.loan);
        assert!(live(gap) && !live(At::Along(edge)));
        assert!(t.limits.ends[i].continuing.is_empty());
        assert!(end.mark.following.is_empty());
    });
}

#[test]
fn the_gap_precedes_a_second_end_on_the_same_row() {
    in_body("ref_reassigned_other_ref_dead_1439","other_ref_read_before_write",|t| {
        let s=var(t,"s9");
        let p=crate::drawing::project(t).draw(t).unwrap();
        let col=p.columns.iter().find(|c|c.slot==s).unwrap();
        // Both borrows end on the same row and the stretch leaving that
        // row is no longer borrowed, so no continuing limit is added.
        for (row,holder) in [(121,"x9"),(124,"r9")] {
            let mark=col.dots.iter().find(|m|m.causes.iter().any(|r|r.row==row)).unwrap();
            let text=mark.text().words();
            assert!(mark.following.is_empty(),"L{row} {text}");
            assert!(text.contains(&format!("{holder} isn’t used after this, so the immutable borrow of s9 ends here.")),"{text}");
            // On the first path r9 can still be needed by the
            // other arm. On the second the unused holder is named.
            let first=if row==121 {"The immutable borrow of s9 may end here."}
                else {"x9 isn’t used on this branch, so the immutable borrow of s9 ends here."};
            assert_eq!(text,format!("{first} {holder} isn’t used after this, so the immutable borrow of s9 ends here."));
        }
    });
}

#[test]
fn the_flag_for_the_whole_and_the_discriminant_are_tested_together() {
    in_body("inline/brief_conditions_earlier_mutable_pattern_does_not_undo_the_later_moves","f",|t| {
        let r=var(t,"r");
        let d=t.destruction.values().find(|d|d.place==r).unwrap();
        assert!(!d.blocks.is_empty());
        assert_eq!(d.frequency,Frequency::Never);
        let draw=crate::drawing::project(t).draw(t).unwrap();
        let col=draw.columns.iter().find(|c|c.slot==r).unwrap();
        // unwrap consumes r on L5. On L7 rustc reports a
        // *partially* moved value after Err(b). Neither arm has
        // anything to drop. Keep both sites and name only the scope.
        let mut sites=BTreeSet::new();
        for dot in &col.dots {
            for reason in &dot.causes {
                use rustviz_words::{Event,Fact,ScopeDrop};
                if let Fact::Event {what:Event::Leaves {then:ScopeDrop::Partial{lines},..},..}=&reason.data {
                    sites.extend(lines.as_slice().iter().map(|r|r.number().get()));
                }
            }
        }
        assert_eq!(sites,BTreeSet::from([5,7]));
        let text=col.dots.iter().map(|m|m.text().words()).collect::<Vec<_>>();
        let exits=text.iter().filter(|line|line.contains("out of scope")).collect::<Vec<_>>();
        assert_eq!(exits,["r goes out of scope."]);
        assert!(col.dots.iter().all(|m|m.drops(false)==(crate::drawing::graph_lines::lines::Falls::Never,crate::drawing::graph_lines::lines::Falls::Never)));
    });
}

#[test]
fn a_repeated_test_keeps_the_pattern_above_its_call() {
    use crate::drawing::{graph_lines::lines::{Graph,Falls},Key};
    for (name,close,moves) in [("take",7,true),("borrow",16,false)] {
        in_body("rare/loop_test_span",name,move |t| {
            let plan=crate::drawing::project(t);
            let g=&plan.graph;
            assert_eq!(Graph::from_text(&g.to_text()).unwrap().tests,g.tests);
            let rows=g.tests.keys().map(|&n|g.nodes[n].row).collect::<BTreeSet<_>>();
            assert!(rows.contains(&(close-5)) && rows.contains(&(close-4)));
            assert!(!rows.contains(&(close-2)));
            let p=plan.draw(t).unwrap();
            let col=p.columns.iter().find(|c|serde_json::to_value(&t.vars[c.slot].ty.noun).unwrap()=="Result").unwrap();
            let dot=|row|col.drawn.dots.iter().zip(&col.dots).find(|(d,_)|d.row==row).unwrap().1;
            let mut causes=dot(close).causes.iter().filter_map(|r|match r.fact {
                Key::Cleanup(i)=>Some(t.cleanup[i].frequency),
                _=>None,
            }).collect::<Vec<_>>();
            causes.sort();
            // On failure the temporary owns the error. On success
            // only a move takes the string out of the temporary.
            let success=if moves {Frequency::Never} else {Frequency::Always};
            assert_eq!(causes,[success,Frequency::Always]);
            assert_eq!(dot(close).drops(false).0,if moves {Falls::Sometimes} else {Falls::Always});
            assert_eq!(dot(close-2).drops(false).0,if moves {Falls::Never} else {Falls::Always});
            assert_eq!(dot(close-4).drops(false).0,Falls::Never);
        });
    }
}

#[test]
fn each_result_keeps_only_the_drop_before_the_unsuccessful_arm() {
    in_body("edition2024/temporary_let_chain_partly_moved","main",|t| {
        let mut by_slot=BTreeMap::new();
        for c in &t.cleanup {
            if serde_json::to_value(&t.vars[c.place].ty.noun).unwrap()!="Result" {continue}
            let d=&t.destruction[&c.at];
            assert!(!d.blocks.is_empty());
            assert_eq!(d.frequency,c.frequency);
            by_slot.entry(c.place).or_insert_with(Vec::new).push(c.frequency);
        }
        assert_eq!(by_slot.len(),2);
        for mut pair in by_slot.into_values() {
            pair.sort();
            assert_eq!(pair,[Frequency::Never,Frequency::Always]);
        }
        for v in ["u","w"] {
            let s=var(t,v);
            assert!(t.cleanup.iter().any(|c|c.place==s && c.frequency==Frequency::Always));
        }
    });
}

#[test]
fn even_a_moved_payload_can_keep_the_enclosing_type_drop_live() {
    with("learner/mutex_while_let_temporary",|t| {
        let queue=var(t,"queue");
        let (i,r)=t.relations.ends.iter().enumerate().find(|(_,r)|
            t.borrows[r.loan].place==queue && t.destruction.get(&r.at)
                .is_some_and(|d| d.frequency==Frequency::Never && !d.blocks.is_empty())).unwrap();
        let owner=t.destruction[&r.at].place;
        let reason=&t.limits.ends[i];
        // E0505 still cites this temporary after drop(jobs).
        assert_eq!(r.last,[owner]);
        assert_eq!(reason.last,[owner]);
        assert_eq!(reason.drop,None);
        assert!(t.relations.reasons(r.at).any(|k|k.for_drop && k.loan==r.loan && k.by==owner));
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let arrow=picture.arrows.iter().find(|a|a.mark.causes.iter().any(|m|m.fact==crate::drawing::Key::End(i))).unwrap();
        assert!(!arrow.mark.text().words().contains("dropped"));
    });
}

#[test]
fn rebinding_a_name_does_not_relabel_the_value_from_the_previous_pass() {
    in_body("inline/ref_last_line","last_line",|t| {
        let last=var(t,"last");
        let line=var(t,"line");
        let input=var(t,"text");
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let col=picture.columns.iter().find(|c|c.slot==last).unwrap();
        // The reborrow through line is made on L4, but reaches
        // the current value of last only after the store on L8.
        for (row,current) in [(4,false),(5,false),(6,false),(9,true),(10,false)] {
            let gap=col.lines.iter().flatten().find(|l|l.site.row==row &&
                matches!(l.stretch,rustviz_words::Stretch::Here(_))).unwrap_or_else(||panic!("gap {row}"));
            let history=t.reaching.get(&t.graph,gap.point());
            let entries=history.contents(&t.vars[last].key)
                .filter(|r|t.vars[t.borrows[r.loan].place].root()==line)
                .map(|r|r.current).collect::<BTreeSet<_>>();
            assert_eq!(entries,BTreeSet::from([current]),"L{row}");
            let text=gap.mark().text().words();
            assert_eq!(text.contains("what line points to"),current,"L{row} {text}");
            // L2 stores None. Both the first pass and a pass
            // following L8 can reach the head and the loop exit.
            // The source loan reaches all those points, but only
            // immediately after L8 is it in last on every path.
            let source=history.contents(&t.vars[last].key)
                .find(|r|t.borrows[r.loan].source==Source::Reference &&
                    t.vars[t.borrows[r.loan].place].root()==input).unwrap();
            assert_eq!(history.required(&t.vars[last].key,t.borrows[source.loan].place),row==9);
            assert_eq!(text.contains("what text points to"),row==9,"L{row} {text}");
            if row!=9 {assert_eq!(text,"last holds an Option.");}
        }
    });
}

#[test]
fn discarding_the_compiler_pointer_does_not_rebind_a_static() {
    in_body("inline/geometry_routes_invalidated_conditional_or_independent_holder_3","run",|t| {
        let s=var(t,"choice");
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let col=pic.columns.iter().find(|c|c.slot==s).unwrap();
        let piece=col.lines.iter().flatten().find(|l|l.site.row==4).unwrap();
        assert!(piece.mark().text().words().contains("borrows DATA"));
    });
}

#[test]
fn an_old_pointer_is_still_an_alternative_to_the_other_referent() {
    in_body("arm_binding_value_1327","method_arm",|t| {
        let s=var(t,"r5");
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let col=pic.columns.iter().find(|c|c.slot==s).unwrap();
        let piece=col.lines.iter().flatten().find(|l|l.site.row==42).unwrap();
        assert!(matches!(piece.stretch,rustviz_words::Stretch::Here(rustviz_words::State::Held{..})));
    });
}

#[test]
fn the_identifier_decides_whether_a_desugared_binding_has_a_name() {
    in_body("inline/tooltip_receiver_interval_split_question","write",|t| {
        let generated=var(t,"val");
        assert_eq!(t.vars[generated].storage,Storage::Generated);
        assert!(!t.source.bindings.contains_key(&generated));
        let plan=crate::drawing::project(t);
        assert!(!plan.slots.contains(&generated));
        let pic=plan.draw(t).unwrap();
        assert!(pic.columns.iter().flat_map(|c|&c.dots).all(|m|
            !m.text().words().split_whitespace().any(|s|s=="val")));
    });
    in_body("inline/ref_last_line","last_line",|t| {
        let line=var(t,"line");
        let iter=var(t,"iter");
        assert_eq!(t.vars[line].storage,Storage::Binding);
        assert_eq!(t.source.bindings[&line].name,"line");
        assert_eq!(t.vars[iter].storage,Storage::Generated);
        assert!(!t.source.bindings.contains_key(&iter));
        assert!(crate::drawing::project(t).slots.contains(&line));
    });
}

#[test]
fn a_captured_field_is_its_written_place() {
    in_body("boxed_closure_borrow_1104","Bag::kept::{closure#0}",|t| {
        let n=var(t,"self.n");
        assert_eq!(t.vars[n].captured,Some(n));
        let plan=crate::drawing::project(t);
        assert!(plan.slots.contains(&n));
        assert!(!plan.slots.contains(&t.vars[n].root()));
    });
}

#[test]
fn the_move_into_a_pattern_and_the_copy_to_drop_use_different_xs() {
    use crate::drawing::End;
    in_body("inline/shadow_identity_a_later_let_in_a_guard_shadows_the_previous_link_first","f",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let xs:Vec<_>=pic.columns.iter().filter(|c|t.vars[c.slot].label=="x").collect();
        let names:Vec<_>=xs.iter().map(|c|c.drawn.name.as_str()).collect();
        assert_eq!(names,["x","x₂","x₃","x₄"]);
        for c in &xs {
            let v=&t.vars[c.slot];
            assert_eq!(v.name.text,c.drawn.name);
            assert_eq!(v.name.var.as_deref(),Some("x"));
        }
        let sent=pic.arrows.iter().find(|a|matches!(a.to,End::Dot(c,_)
            if pic.columns[c].slot==xs[1].slot)).unwrap();
        assert_eq!(sent.mark.text().words(),"The value inside Some in a moves into x₂.");
        for (i,owner,name) in [(2,"b","x₃"),(3,"c","x₄")] {
            let a=pic.arrows.iter().find(|a|matches!(a.to,End::Dot(c,_)
                if pic.columns[c].slot==xs[i].slot)).unwrap();
            assert_eq!(a.mark.text().words(),format!("The value inside Some in {owner} is copied into {name}."));
        }
        let dropped=pic.arrows.iter().find(|a|matches!(a.from,End::Dot(c,_)
            if pic.columns[c].slot==xs[3].slot)).unwrap();
        assert!(dropped.mark.text().words().contains("x₄"));
        assert!(!dropped.mark.text().words().contains("x₂"));
    });
}

#[test]
fn a_parameter_keeps_one_column_across_an_implicit_transfer_to_an_inner_body() {
    use crate::drawing::End;
    in_body("approx_async_135","get",|t| {
        let outer=var(t,"s");
        assert_eq!(t.vars[outer].storage,Storage::Generated);
        assert!(!crate::drawing::project(t).slots.contains(&outer));
    });
    in_body("approx_async_135","get::{closure#0}",|t| {
        let plan=crate::drawing::project(t);
        let s=var(t,"s");
        assert!(t.source.bindings.contains_key(&s));
        let [entry]=stores(t,s).collect::<Vec<_>>()[..] else {panic!()};
        assert_eq!(t.source.parameters,BTreeSet::from([entry]));
        assert_eq!(plan.slots,[s]);
        let pic=plan.draw(t).unwrap();
        assert_eq!(pic.columns[0].drawn.name,"s");
        assert_eq!(pic.arrows.iter().filter(|a|matches!((a.from,a.to),(End::Caller,End::Dot(0,_)))).count(),1);
        assert!(t.destruction.values().any(|d| d.place==s && d.frequency==Frequency::Always));
    });
}

#[test]
fn numbering_remains_consecutive_across_sibling_arms_and_disjoint_loops() {
    for (program,body,stem,headings) in [
        ("inline/geometry_routes_approach_after_two_guards","collect_long","s",vec!["s","s₂","s₃","s₄"]),
        ("for_element_move_forms","main","w",vec!["w","w₂","w₃","w₄","w₅"]),
    ] {
        in_body(program,body,|t| {
            let plan=crate::drawing::project(t);
            let mut actual=plan.slots.iter().filter_map(|&s| {
                let v=&t.vars[s];
                (v.label==stem && t.source.bindings.contains_key(&s))
                    .then_some((v.span.lo(),v.name.text.as_str()))
            }).collect::<Vec<_>>();
            actual.sort_unstable();
            assert_eq!(actual.iter().map(|(_,label)|*label).collect::<Vec<_>>(),headings);
        });
    }
}

#[test]
fn a_guard_passes_the_user_operand_to_len_once() {
    use crate::drawing::{project,End};
    in_body("edition2024/progen_1906_1127_13_event_on_dead_column","run",|t| {
        let x=var(t,"x");
        let hidden=t.borrows.iter().find(|b|t.vars[b.into].guard_of==Some(t.vars[x].key.local)).unwrap();
        assert!(t.internal_guard(hidden.id));
        assert!(t.source.ops.entrances(&t.graph).all(|at|
            t.flow.loans(at).iter().all(|f|f.id!=hidden.id)));
        let pic=project(t).draw(t).unwrap();
        let calls=pic.arrows.iter().filter(|a|
            matches!(a.to,End::Call(n) if t.steps[n].call.as_ref().unwrap().name=="len")
        ).collect::<Vec<_>>();
        let [call]=calls[..] else {panic!("{calls:#?}")};
        assert_eq!(call.via.len(),1);
        let actual=&t.vars[t.operand(call.via[0][0]).slot];
        assert_eq!(actual.key.projection,[Part::Deref,Part::Deref]);
        assert_eq!(actual.name.text,"what x points to");
        assert!(call.mark.text().words().contains("len reborrows what x points to"));
        assert!(pic.columns.iter().flat_map(|c|&c.dots).all(|m|
            !m.text().words().contains("len borrows x")));
    });
    with("edition2024/box_write_in_condition_1391",|t| {
        let kept=t.borrows.iter().find(|b|t.vars[b.into].guard_of.is_some() &&
            t.source.ops.entrances(&t.graph).any(|at|t.flow.loans(at).iter().any(|f|f.id==b.id))).unwrap();
        assert!(t.internal_guard(kept.id));
        assert!(!crate::drawing::project(t).slots.contains(&kept.into));
    });
}

#[test]
fn a_forwarded_parameter_still_needs_its_exact_arrow() {
    use crate::drawing::End;
    in_body("learner/async_question_never_run","add::{closure#0}",|t| {
        let plan=crate::drawing::project(t);
        let pic=plan.draw(t).unwrap();
        let seen=plan.checked_structure(t,&pic);
        assert_eq!(seen["parameters.forwarded"],2);
        assert!(seen.keys().all(|k|!k.starts_with("structure.")),"{seen:?}");
        for change in 0..3 {
            let mut test=pic.clone();
            let c=test.columns.iter_mut().find(|c|!c.dots.is_empty()).unwrap();
            match change {
                0=>c.drawn.dots[0].marks.clear(),
                1=>c.dots[0].causes.clear(),
                _=>{c.dots.pop();}
            }
            let bad=plan.checked_structure(t,&test);
            assert!(bad.contains_key("structure.3.orphan-dot"),"change {change}: {bad:?}");
        }
        let [i,j]=pic.arrows.iter().enumerate().filter_map(|(i,a)|
            (a.from==End::Caller).then_some(i)).collect::<Vec<_>>()[..] else {panic!()};
        for change in 0..5 {
            let mut test=pic.clone();
            match change {
                0=>{test.arrows.remove(i);}
                1=>test.arrows[i].from=test.arrows[i].to,
                2=>test.arrows[i].to=test.arrows[j].to,
                3=>test.arrows[i].at=test.arrows[j].at,
                _=>test.arrows.push(test.arrows[i].clone()),
            }
            let bad=plan.checked_structure(t,&test);
            let key=if change==4 {"structure.2.duplicate"} else {"structure.1.forwarded-parameter"};
            assert!(bad.contains_key(key),"change {change}: {bad:?}");
        }
    });
}

#[test]
fn a_coercion_delivers_a_different_loan_from_the_one_it_started_with() {
    for (sample,body,s,receiver,kind,live) in [
        ("shared_borrow_of_ref_var_925","coerced_reborrow","gx","s","immutably",false),
        ("coerced_reborrow_arrow_926","let_coerced","gm","s","mutably",true),
        ("coerced_reborrow_arrow_926","call_coerced","gn","add","mutably",false),
    ] {
        in_body(sample,body,|t| {
            let root=var(t,s);
            let initial=t.borrows.iter().find(|b|b.place==root).unwrap();
            let (actual,loan)=t.delivered(initial.id);
            assert_ne!(initial.id,actual.id);
            let place=&t.vars[actual.place];
            assert_eq!(place.root(),initial.into);
            assert_eq!(place.key.projection,[Part::Deref,Part::Deref]);
            assert_eq!(loan.what().text,format!("what {s} points to"));
            assert_eq!(t.temporaries.across.contains(&initial.id),live);
            assert_eq!(t.passing(initial.id),!live);
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let caption=format!("{receiver} reborrows what {s} points to {kind}");
            let passages:Vec<_>=pic.arrows.iter().map(|a|a.mark.text().words()).collect();
            assert_eq!(passages.iter().filter(|a|a.contains(&caption)).count(),1,"{passages:#?}");
        });
    }
    in_body("shared_borrow_of_ref_var_925","borrow_shared_ref",|t| {
        let rr=var(t,"rr");
        let initial=t.borrows.iter().find(|b|b.into==rr).unwrap();
        let (actual,loan)=t.delivered(initial.id);
        assert_eq!(initial.id,actual.id);
        assert_eq!(loan.what().text,"x");
        let pic=crate::drawing::project(t).draw(t).unwrap();
        assert!(pic.arrows.iter().any(|a|a.mark.text().words().contains("rr borrows x immutably")));
    });
}

#[test]
fn a_deadline_names_the_exit_and_never_the_previous_pass() {
    use rustviz_words::{State,Stretch};
    with("for_iter_method_borrow_1347",|t| {
        let s=var(t,"v");
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let c=pic.columns.iter().find(|c|c.slot==s).unwrap();
        let mut until=c.lines.iter().flatten().filter_map(|l|{
            let Stretch::Here(State::Lent(limit))=&l.stretch else {return None};
            Some(limit.line.map(|d|d.row().number().get()))
        }).collect::<Vec<_>>();
        until.sort();
        // The second loop can break earlier than the last test.
        assert_eq!(until,[None,None,Some(9),Some(9),Some(19),Some(19)]);
    });
}

#[test]
fn another_borrow_can_change_the_displayed_subject_without_ending_the_first_loan() {
    for (path,owner,line,expected) in [
        ("known_bugs/1686_box_shared_across_read","b",6,Some(13)),
        ("geometry_1907/rv3_1907_1127_22_arrow_along_leg","o",10,None),
    ] {
        with(path,|t|{
            let s=var(t,owner);
            let at=At::Before(t.source.insertions[&line]);
            let all=t.intervals(s);
            let before=t.interval(s,at,&all);
            assert_eq!(before.mode(),Some(Mode::Shared));
            assert_ne!(before.group(t).next().map(|l|t.borrows[l.loan].place),Some(s));
            assert_eq!(last_row(t,&before),expected);
        });
    }
}

#[test]
fn a_return_arrow_belongs_to_the_same_break_as_its_dots() {
    use crate::drawing::{project,End,Key};
    in_body("arm_join_boundaries_1966","loop_in_arm",|t| {
        let picture=project(t).draw(t).unwrap();
        let mut breaks=0;
        for arrow in &picture.arrows {
            for r in &arrow.mark.causes {
                if !matches!(r.fact,Key::End(_)) || r.jump.is_none() {continue;}
                for end in [arrow.from,arrow.to] {
                    let End::Dot(c,i)=end else {panic!("{end:?}")};
                    assert_eq!(picture.columns[c].drawn.dots[i].row,80);
                    assert!(picture.columns[c].dots[i].causes.contains(r));
                }
                breaks+=1;
            }
        }
        assert_eq!(breaks,1);
    });
}

#[test]
fn two_breaks_visit_one_drop_and_each_return_can_be_checked() {
    use crate::drawing::{project,End,Key};
    in_body("p4_loop_review","cleanup_before_continuation",|t| {
        let p=project(t);
        let mut picture=p.draw(t).unwrap();
        let mut exits=Vec::new();
        for (i,arrow) in picture.arrows.iter().enumerate() {
            for reason in &arrow.mark.causes {
                let Key::End(end)=reason.fact else {continue};
                let Some(jump)=reason.jump else {continue};
                let End::Dot(c,j)=arrow.to else {continue};
                assert!(picture.columns[c].dots[j].causes.contains(reason));
                exits.push((picture.columns[c].drawn.dots[j].row,end,jump,i));
            }
        }
        exits.sort();
        assert_eq!(exits.iter().map(|x|x.0).collect::<Vec<_>>(),[113,116]);
        assert_eq!(exits[0].1,exits[1].1);
        assert_ne!(exits[0].2,exits[1].2);
        assert!(!p.checked_structure(t,&picture).keys().any(|s|s.starts_with("structure.")));
        let wrong=picture.arrows[exits[0].3].clone();
        // A second copy on the first break leaves the other break
        // without its own return. Both mistakes must be detected.
        picture.arrows[exits[1].3]=wrong;
        let errors=p.checked_structure(t,&picture);
        assert_eq!(errors["structure.2.duplicate"],1);
        assert_eq!(errors["structure.1.missing-return-visit"],1);
    });
}

// The call evaluates the new String into a temporary. On normal
// return the Drop of the old s leads directly to the store of the new
// s. In the written assignment the left side precedes the call.
fn replacement_first(t:&Table,mark:&rustviz_page::plan::Mark,want:usize) {
    use rustviz_words::{Destruction,Event,Fact};
    let mut seen=0;
    for drop in mark.causes.iter().filter(|r|matches!(r.data,
        Fact::Event {what:Event::Destruction(Destruction::Old{..}),..})) {
        let [e]=t.graph.nodes[drop.at].after[..] else {panic!("replacement exit")};
        let at=t.graph.edges[e].to;
        assert_eq!(t.steps[at].dest(),Some(var(t,"s")));
        let store=mark.causes.iter().find(|r|r.at==at && matches!(r.data,
            Fact::Event {what:Event::Store(_),..})).unwrap();
        let (lhs,rhs)=(drop.piece.unwrap(),store.piece.unwrap());
        assert!(lhs.0<rhs.0 && lhs.1==rhs.1);
        seen+=1;
    }
    assert_eq!(seen,want);
}

#[test]
fn a_selected_replacement_can_still_find_no_old_value() {
    use rustviz_words::{Destruction,Event,Fact,Frequency};
    in_body("edition2024/join_write_review","chain",|t|{
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let col=picture.columns.iter().find(|c|c.slot==var(t,"s")).unwrap();
        let mark=col.dots.iter().find(|m|m.causes.iter().any(|r|matches!(r.data,
            Fact::Event {may:rustviz_words::Certainty::Certain,what:Event::Destruction(Destruction::Old {
                frequency:Frequency::Conditional(_),..}),..}))).unwrap();
        let proof=mark.causes.iter().flat_map(|r|r.data.forks()).next().unwrap();
        assert_ne!(proof.along[0],proof.along[1]);
        replacement_first(t,mark,1);
        assert_eq!(mark.text().words(),"If s still owns a String, that is dropped here. String::new moves a String into s.");
    });
}

#[test]
fn two_writes_on_one_dot_keep_the_old_value_proof_of_each_assignment() {
    with("rv3_1916_same_row_assignment",|t|{
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let col=picture.columns.iter().find(|c|c.slot==var(t,"s")).unwrap();
        let (dot,mark)=col.drawn.dots.iter().zip(&col.dots).find(|(d,_)|d.row==8).unwrap();
        assert_eq!(dot.row,8);
        use rustviz_words::{Certainty,Destruction,Event,Fact,Frequency};
        assert!(mark.omitted.is_empty());
        // Rustc rejects a read before the first assignment with
        // E0382. Inside the second arm the first write dominates.
        let mut writes=mark.causes.iter().filter_map(|r| {
            let Fact::Event{what:Event::Destruction(Destruction::Old{frequency,..}),may,..}=&r.data else {return None};
            assert_eq!(*may,Certainty::Certain);
            let site=&t.source.sites[r.at];
            Some((site.span.lo(),site.statement.unwrap(),*frequency))
        }).collect::<Vec<_>>();
        writes.sort_by_key(|w|w.0);
        let [(a,first,Frequency::Conditional(proof)),(b,second,Frequency::Always)]=writes[..]
            else {panic!("{writes:?}")};
        assert!(a<b && first!=second);
        assert_ne!(proof.along[0],proof.along[1]);
        replacement_first(t,mark,2);
        assert_eq!(mark.text().words(),"If s still owns a String, that is dropped here. String::new moves a String into s. The String that s owned is dropped here. String::from moves a String into s.");
    });
}

#[test]
fn a_variant_without_the_payload_can_skip_each_of_two_moves() {
    use rustviz_words::{Stretch,State};
    in_body("inline/closing_gaps_early_return_from_either_alternative","size",|t|{
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let mut fields=BTreeSet::new();
        for col in &picture.columns {
            let v=&t.vars[col.slot];
            if !v.field || v.root()!=var(t,"pair") {continue;}
            for line in col.lines.iter().flatten() {
                if let Stretch::Here(State::Moved{may,first:rustviz_words::MovedParts{lines,..},..})=&line.stretch {
                    assert_eq!(lines.as_slice().iter().map(|r|r.number().get()).collect::<Vec<_>>(),[3]);
                    let state=t.state(col.slot,line.point());
                    assert!(t.movement(col.slot,line.point(),&state.lost,|m|m.row).unwrap().possible && may.possible());
                    fields.insert(col.slot);
                }
            }
        }
        assert_eq!(fields.len(),2);
    });
}

#[test]
fn moving_a_parent_on_one_way_and_the_field_on_the_other_always_moves_the_field() {
    use rustviz_words::{Stretch,State};
    in_body("box_payload_whole_move_898","main",|t| {
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let mut count=0;
        for col in &picture.columns {
            let v=&t.vars[col.slot];
            if !v.field || v.root()!=var(t,"b1") {continue;}
            for line in col.lines.iter().flatten() {
                if let Stretch::Here(State::Moved{may,first:rustviz_words::MovedParts{lines,..},..})=&line.stretch {
                    if lines.as_slice().iter().map(|r|r.number().get()).collect::<Vec<_>>()!=[12,13] {continue}
                    assert!(!t.movement(col.slot,line.point(),&t.state(col.slot,line.point()).lost,|m|m.row).unwrap().possible && !may.possible());
                    count+=1;
                }
            }
        }
        assert!(count>0);
    });
}

#[test]
fn borrowing_a_container_still_limits_it_when_its_elements_are_references() {
    use rustviz_words::{Stretch,State};
    for (path,body,label,row) in [
        ("basic_for2","main","animals",5),
        ("for_ref_copy_str","main","words",10),
        ("borrow_elem_vec_of_refs_894","by_index","names",13),
    ] {
        in_body(path,body,move |t|{
            let s=var(t,label);
            let at=At::Before(t.source.insertions[&row]);
            let st=t.state(s,at);
            assert!(st.readable && !st.writable && !st.movable && !st.assignable);
            let limit=st.limits.iter().find(|l|l.mode==Mode::Shared && t.borrows[l.loan].place==s).unwrap();
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let c=pic.columns.iter().find(|c|c.slot==s).unwrap();
            let line=c.lines.iter().flatten().find(|l|l.point()==at && matches!(l.stretch,Stretch::Here(_))).unwrap();
            let Stretch::Here(State::Lent(loan))=&line.stretch else {panic!("{label} {line:?}")};
            assert_eq!(loan.loan.what().text,label);
            assert_eq!(&loan.loan,&t.loan(limit.loan).unwrap());
            assert!(!loan.may.possible());
        });
    }
}

#[test]
fn keeping_a_loan_active_is_not_receiving_its_reference() {
    use rustviz_words::{Stretch,State};
    let src="../../core.artifacts/round5/constraints/constraints";
    for (body,row,owner,holder,indirect) in [
        ("next",5,"b","h",true), ("next",5,"a","h",false),
        ("shared",11,"b","h",true), ("shared",11,"a","h",false),
        ("left",15,"x","p",false), ("left",16,"x","p",true),
        ("direct",21,"x","p",false),
    ] {
        in_body(src,body,move |t|{
            let s=var(t,owner);
            let at=At::Before(t.source.insertions[&row]);
            let st=t.state(s,at);
            assert!(!st.writable && !st.movable && !st.assignable);
            let limit=st.limits.iter().find(|l|t.borrows[l.loan].place==s).unwrap();
            assert_eq!(limit.by,[var(t,holder)]);
            assert_eq!(limit.indirect,indirect,"{body} {owner} L{row}");
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let col=pic.columns.iter().find(|c|c.slot==s).unwrap();
            let line=col.lines.iter().flatten().find(|l|l.point()==at).unwrap();
            let Stretch::Here(State::Lent(borrow))=&line.stretch else {panic!("{body} {line:?}")};
            assert_eq!(borrow.indirect,indirect);
            if limit.mode==Mode::Exclusive {
                assert_eq!(line.mark().text().words().contains("is kept alive by"),indirect);
            }
        });
    }
    in_body(src,"untied",|t|{
        let at=At::Before(t.source.insertions[&34]);
        assert!(t.state(var(t,"b"),at).writable);
    });
}

#[test]
fn the_closure_has_the_permissions_of_its_capture() {
    use rustviz_words::{Stretch,State};
    in_body("learner/threads_scope_move_in_loop","main::{closure#0}",|t| {
        let s=var(t,"cities");
        assert_eq!(t.vars[s].capture,Some(How::Shared));
        let at=At::Before(t.source.insertions[&8]);
        let st=t.state(s,at);
        assert!(st.readable && !st.movable && !st.writable && !st.assignable);
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let col=picture.columns.iter().find(|c|c.slot==s).unwrap();
        let gap=col.lines.iter().flatten().find(|l|l.point()==at).unwrap();
        let Stretch::Here(State::Lent(limit))=&gap.stretch else {panic!("{gap:?}")};
        assert_eq!(limit.loan.what().text,"cities");
        assert_eq!(limit.by.as_slice()[0].0.text,"the closure");
        assert_eq!(limit.line,None);
    });
    let nested="shapes/v13b_f06_nested_closures_move_ref";
    in_body(nested,"main::{closure#0}",|t| {
        let s=var(t,"name");
        assert_eq!(t.vars[s].capture,None);
        let at=At::Before(t.source.insertions[&8]);
        let st=t.state(s,at);
        let Some(SharedAccess::LentTo(by))=st.shared else {panic!("{st:?}")};
        assert_eq!(by.as_slice(),[var(t,"shout")]);
    });
    in_body(nested,"main::{closure#1}",|t| {
        let s=var(t,"count");
        assert_eq!(t.vars[s].capture,Some(How::Mutable));
        let at=At::Before(t.source.insertions[&12]);
        let st=t.state(s,at);
        assert!(st.shared.is_none() && st.readable && st.movable && st.writable && st.assignable,"{st:?}");
    });
}

#[test]
fn a_reservation_limits_even_a_gap_without_a_read() {
    use rustviz_words::{Stretch,State};
    in_body("reference_two_phase_reservation_1861","nested",|t|{
        let s=var(t,"r");
        let at=At::Before(t.source.insertions[&12]);
        let st=t.state(s,at);
        assert!(st.readable && st.assignable && !st.writable && !st.movable);
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let col=picture.columns.iter().find(|c|c.slot==s).unwrap();
        assert!(col.lines.iter().flatten().any(|l|l.point()==at &&
            matches!(l.stretch,Stretch::Here(State::Reserved{..}))));
    });
}

#[test]
fn type_names_use_the_argument_tree_and_never_a_closure_location() {
    in_body("inline/brief_conditions_refcell_can_lend_its_vec_while_r_borrows_the_cell", "f", |t| {
        let v = &t.vars[var(t, "r")];
        assert_eq!(serde_json::to_value(&v.ty.spelling).unwrap(), "&RefCell<Vec<i32>>");
        assert_eq!(v.ty.assignment_type.as_ref(), Some(&v.ty.spelling));
    });
    with("learner/closures_returned_with_borrow", |t| {
        let names: Vec<_> = t.vars.iter().map(|v| serde_json::to_value(&v.ty.spelling).unwrap()).collect();
        assert!(names.iter().any(|s| s == "&(impl for<'a> Fn(&'a u32) -> bool + '_)"), "{names:?}");
    });
    with("call_in_iter_loop", |t| {
        let mut found = false;
        for v in &t.vars {
            let data = serde_json::to_value(&v.ty.spelling).unwrap();
            let printed = data.as_str().unwrap();
            assert!(!printed.contains("closure@"), "{printed}");
            assert!(!printed.contains("::vec::"), "{printed}");
            if printed.contains("Map<") && printed.contains("closure>") {
                assert!(printed.contains("Iter<"), "{printed}");
                found = true;
            }
        }
        assert!(found);
    });
}

fn header_for(t: &Table, s: Slot) -> String {
    let picture = crate::drawing::project(t).draw(t).unwrap();
    picture.columns.iter().find(|c| c.slot == s).unwrap().header.text().words()
}

#[test]
fn access_is_to_the_binding_and_not_to_its_contents() {
    use rustviz_words::Binding;
    with("rare/fixed_bindings", |t| {
        for key in ["r", "shared", "cell", "another"] {
            let s = var(t, key);
            assert_eq!(t.vars[s].binding, Some(Binding::Fixed));
            let header = header_for(t, s);
            let expected = format!("{key} isn’t mut, so you can’t reassign it or borrow it mutably.");
            assert!(header.contains(&expected), "{header}");
        }
        for key in ["v", "replaceable"] {
            let s = var(t, key);
            assert!(matches!(t.vars[s].binding, Some(Binding::Mutable { .. })));
            assert!(!header_for(t, s).contains("isn’t mut"));
        }
    });
}

#[test]
fn access_through_a_closure_depends_on_both_the_capture_and_the_receiver() {
    use rustviz_words::Binding;
    // (fixture, owner, key, capture, mutable, writable, mir_movable)
    let cases = [
        ("rare/closure_mutable_loan", "main", "s", Some(How::Mutable), true, true, false),
        ("rare/closure_mutable_loan", "main", "count", Some(How::Mutable), true, true, true),
        ("rare/owned_through_receiver", "counter", "prefix", None, false, false, false),
        ("rare/fn_owns_mut_binding", "main", "s", None, true, false, false),
        ("rare/fn_once_owns_fixed", "main", "s", None, false, false, true),
    ];
    for (fixture,owner,key,capture,mutable,writable,movable) in cases {
        in_body(fixture, &format!("{owner}::{{closure#0}}"), |t| {
            let s = var(t, key);
            let v = &t.vars[s];
            assert_eq!(v.captured, Some(s));
            assert_eq!(v.capture, capture, "{fixture}");
            assert_eq!(v.binding == Some(Binding::Fixed), !mutable, "{fixture}");
            let st = t.state(s, At::Before(0));
            assert_eq!((st.readable, st.writable, st.movable), (true, writable, movable), "{fixture} {st:?}");
            let header = header_for(t,s);
            assert_eq!(header.contains("isn’t mut"), !mutable, "{fixture} {header}");
            // Non-Copy captures through the closure's borrowed receiver make no
            // move claim (neither "moves it" nor "can't be moved out through the closure").
            if !v.ty.copy && !movable {
                assert!(!header.contains("moves it"), "{fixture} {header}");
                assert!(!header.contains("can’t be moved out"), "{fixture} {header}");
            } else if !v.ty.copy {
                assert!(header.contains("moves it"), "{fixture} {header}");
            }
        });
    }
}

#[test]
fn access_to_the_captured_place_uses_the_full_projection() {
    for (fixture, label, name, behind_source_ref) in [
        ("captured_referent", "r", "what r points to", true),
        ("captured_chain", "f", "what f transitively points to", true),
        ("capture_through_box", "b", "the value inside b", false),
        ("box_and_member_capture", "b.0", "b.0", false),
    ] {
        in_body(&format!("rare/{fixture}"), "main::{closure#0}", |t| {
            let s = var(t,label);
            let v = &t.vars[s];
            assert_eq!(v.name.text, name, "{fixture}");
            assert_eq!(v.binding, None);
            assert_eq!(serde_json::to_value(&v.ty.spelling).unwrap(), "String");
            let header = header_for(t,s);
            assert_eq!(header.contains("can’t be moved out through the closure."), behind_source_ref, "{fixture}: {header}");
            assert!(!header.contains("moves it"), "{fixture}: {header}");
            assert!(!header.contains("isn’t mut"), "{header}");
        });
    }
}

#[test]
fn repeated_pattern_moves_share_ink_and_keep_every_operand() {
    use crate::drawing::{project,End,What};
    with("rare/nested_guard_bindings",|t| {
        let p=project(t).draw(t).unwrap();
        let mut operands=BTreeSet::new();
        let mut projected=BTreeSet::new();
        let mut grouped=0;
        for a in &p.arrows {
            let (What::Move,End::Dot(_, _),End::Dot(c,_))=(a.what,a.from,a.to) else {continue};
            let dest=p.columns[c].slot;
            if ![var(t,"x"),var(t,"y")].contains(&dest) {continue;}
            assert_eq!(a.mark.causes.len(),a.via.len());
            if a.via.len()>1 {grouped+=1;}
            let mut places=BTreeSet::new();
            for (cause,path) in a.mark.causes.iter().zip(&a.via) {
                let &arg=path.first().expect("move has an operand");
                assert!(operands.insert(arg));
                assert_eq!(arg.at,cause.at);
                let [route]=t.routes.paths[&arg].as_slice() else {panic!("each move has one result")};
                assert_eq!(*path,route.via);
                places.insert(t.operand(arg).slot);
            }
            assert_eq!(places.len(),1,"separate the two array elements");
            projected.insert((dest,places.pop_first().unwrap()));
        }
        assert_eq!(projected.len(),4);
        assert_eq!(operands.len(),16);
        assert!(grouped>=4);
    });
}


#[test]
fn overrun_on_one_input_ends_a_holder_until_another_store() {
    in_body("rare/holder_join_and_restart","revisit",|t| {
        let it=var(t,"it");
        let intervals=t.intervals(it);
        let joins=t.graph.nodes.iter().enumerate().filter(|(_,node)| {
            node.before.iter().any(|&e|intervals[e].state.spent()) &&
                node.before.iter().any(|&e|intervals[e].state.readable)
        }).collect::<Vec<_>>();
        assert!(!joins.is_empty());
        for (n,_) in joins {
            assert!(!t.state(it,At::Before(n)).readable);
            assert_eq!(t.interval(it,At::Before(n),&intervals).tenure,Tenure::Spent);
        }
        let reset=stores(t,it).last().unwrap();
        assert!(t.state(it,At::Before(reset)).spent());
        let next=&intervals[t.graph.nodes[reset].after[0]];
        assert!(next.state.readable && next.state.blocked.is_empty());
        assert_eq!(next.tenure,Tenure::Within);
    });
}

#[test]
fn moving_a_holder_is_still_a_move_when_its_lender_changes() {
    with("learner/y20",|t| {
        let r=var(t,"r");
        let intervals=t.intervals(r);
        let moved=intervals.iter().filter(|a|!a.state.lost.is_empty() && !a.state.blocked.is_empty()).collect::<Vec<_>>();
        assert!(!moved.is_empty());
        for a in moved {
            assert!(!a.state.value.whole());
            assert_eq!(a.tenure,Tenure::Within);
        }
    });
}

#[test]
fn one_lifetime_can_keep_more_than_the_stored_address_borrowed() {
    for fixture in ["rare/swap_ties_lifetimes","rare/swap_by_mutable_borrow"] {
        with(fixture,|t| {
            let (x,y)=(var(t,"x"),var(t,"y"));
            let at=At::Before(t.source.insertions[&10]);
            for lender in [var(t,"a"),var(t,"b")] {
                let owners=t.state(lender,at).limits.into_iter().flat_map(|l|l.by).collect::<BTreeSet<_>>();
                assert_eq!(owners,BTreeSet::from([x,y]),"{} {}",fixture,t.vars[lender].label);
            }
            for target in [x,y] {
                let state=t.state(target,at);
                assert_eq!(state.target,Referent::Several);
                assert!(state.readable);
                assert!(t.lenders(target,at,&state).is_empty());
            }
        });
    }
}

#[test]
fn a_none_exit_cannot_drop_the_some_payload() {
    in_body("rare/option_arm_cleanup","run",|t| {
        let p=var(t,"p");
        let exits=t.cleanup.iter().filter(|c|t.vars[c.place].root()==p && c.jump.is_some())
            .map(|c|(t.source.row(c.jump.unwrap()),c)).collect::<BTreeMap<_,_>>();
        assert_eq!(exits[&4].at,exits[&7].at);
        assert_eq!(exits[&4].frequency,Frequency::Sometimes);
        assert!(exits[&4].guarded);
        assert_eq!(exits[&7].variants,Some(BTreeSet::from([0])));
        assert_eq!(exits[&7].frequency,Frequency::Never);
        assert!(exits[&7].lost.is_empty());
    });
}

#[test]
fn enum_drop_glue_has_one_outcome_per_question_mark() {
    in_body("rare/two_question_exits","run",|t| {
        let owner=var(t,"t");
        for (row,f) in [(6,Frequency::Always),(13,Frequency::Sometimes)] {
            let entries=t.cleanup.iter().filter(|c|t.vars[c.place].root()==owner &&
                c.jump.is_some_and(|j|t.source.row(j)==row)).collect::<Vec<_>>();
            assert_eq!(entries.len(),3);
            assert!(entries.iter().all(|c|c.subject()==(owner,f)));
        }
    });
}

#[test]
fn uninitialized_is_not_a_move() {
    with("deferred_init_then_moved",|t| {
        let s=var(t,"s");
        let end=t.cleanup.iter().find(|c|c.place==s && !t.destruction[&c.at].replaced).unwrap();
        assert_eq!(end.frequency,Frequency::Never);
        assert!(t.flow.moves(&t.graph,&t.vars,s,end.inputs[0]).any(|m|m.row==11),"{end:?}");
        assert!(end.lost.is_empty());
    });
}

#[test]
fn an_empty_else_has_its_own_opening_before_the_join() {
    use rustviz_words::{Stretch, State};
    in_body("rare/box_branch_field","run",|t| {
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let col=picture.columns.iter().find(|c|c.slot==var(t,"t.a")).unwrap();
        let mut active=BTreeMap::new();
        for (piece,lines) in col.drawn.pieces.iter().zip(&col.lines) {
            for line in lines {
                if let Stretch::Here(state)=&line.stretch {
                    let n=t.graph.point(line.point());
                    if let Some((&row,_))=t.source.insertions.iter().find(|(_,p)|**p==n) {
                        if !(7..=9).contains(&row) {continue;}
                        if row==9 {
                            // This piece starts after the join.
                            let mut reaching=BTreeSet::new();
                            t.graph.visit([n],Direction::Backward,false,|at|{
                                reaching.insert(at);
                                true
                            });
                            assert!([7,8].iter().all(|r|reaching.contains(&t.source.insertions[r])));
                        } else {
                            assert!(t.graph.nodes[n].before.iter().any(|e|piece.edges.contains(e)),"L{row}");
                        }
                        assert!(active.insert(row,state).is_none());
                    }
                }
            }
        }
        assert!(matches!(active[&7],State::Moved {may:rustviz_words::Certainty::Certain,..}));
        assert!(matches!(active[&8],State::Held {..}));
        assert!(matches!(active[&9],State::Moved {may:rustviz_words::Certainty::Possible(_),..}));
    });
}

#[test]
fn paths_and_captures_keep_reserved_field_names() {
    for function in ["direct","captured::{closure#0}"] {
        in_body("rare/raw_fields",function,|t| {
            assert!(t.vars.iter().any(|v|v.name.text=="the.r#type"),"{function} {:?}",t.vars.iter().map(|v|&v.name.text).collect::<Vec<_>>());
            assert!(!t.vars.iter().any(|v|v.name.text=="the.type"));
        });
    }
}

#[test]
fn two_scope_ends_on_one_row_do_not_share_a_drop_flag() {
    use crate::drawing::graph_lines::lines::Falls;
    in_body("inline/ends_tests_binding_used_by_the_body_still_ends_apart","f",|t| {
        let p=crate::drawing::project(t).draw(t).unwrap();
        let col=p.columns.iter().find(|c|c.slot==var(t,"x")).unwrap();
        let mut seen=vec![];
        for (d,m) in col.drawn.dots.iter().zip(&col.dots) {
            if d.row!=5 {continue;}
            let f=m.causes.iter().find_map(|r|match r.fact {
                rustviz_page::plan::Key::Cleanup(i)=>Some(t.cleanup[i].frequency),
                _=>None,
            }).unwrap();
            let caption=m.text().words();
            match f {
                Frequency::Never=>{
                    assert_eq!(d.falls,Falls::Never);
                    assert_eq!(caption,"x goes out of scope. Its String moved on L4, so it owns nothing to drop.");
                }
                Frequency::Always=>{
                    assert_eq!(d.falls,Falls::Always);
                    assert_eq!(caption,"x goes out of scope. The String it owns is dropped here.");
                }
                Frequency::Sometimes=>panic!("{caption}"),
            }
            seen.push(f);
        }
        seen.sort();
        assert_eq!(seen,[Frequency::Never,Frequency::Always]);
    });
}

#[test]
fn a_reassignment_ends_the_old_connection_but_not_a_live_reborrow() {
    with("rv3_issues/1625_repoint_with_live_reborrow",|t| {
        let (x,y,r,a)=(var(t,"x"),var(t,"y"),var(t,"r"),var(t,"a"));
        let at=At::Before(t.source.insertions[&7]);
        assert_eq!(t.state(r,at).target,Referent::Known(y));
        let owners=t.state(x,at).limits.into_iter().flat_map(|l|l.by).collect::<BTreeSet<_>>();
        assert_eq!(owners,BTreeSet::from([a]));
        let later=t.state(y,at).limits.into_iter().flat_map(|l|l.by).collect::<BTreeSet<_>>();
        assert_eq!(later,BTreeSet::from([r,a]));
        assert_eq!(t.state(a,at).target,Referent::Known(x));
        assert_eq!(t.state(a,At::Before(t.source.insertions[&8])).target,Referent::Known(x));
    });
}

#[test]
fn changing_loan_id_does_not_make_the_same_borrow_optional() {
    in_body("inline/skipped_moves_a_store_in_the_condition_is_skipped_above_its_dot","run",|t| {
        let s=var(t,"s");
        let intervals=t.intervals(s);
        let a=t.interval(s,At::Before(t.source.insertions[&8]),&intervals);
        let r=var(t,"r");
        assert_eq!(a.group(t).count(),2);
        assert!(a.group(t).all(|l|l.by==[r]));
        assert!(!a.may);
    });
}

#[test]
fn a_waiting_arm_can_be_the_only_line_left_for_a_joined_move() {
    in_body("learner/iter_find_mut_or_push","add",|t| {
        let s=var(t,"found");
        let n=t.source.insertions[&12];
        let state=t.state(s,At::Before(n));
        assert!(!state.readable && state.value.partial);
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let c=pic.columns.iter().find(|c|c.slot==s).unwrap();
        let lines=c.lines.iter().flatten().filter(|l|l.point()==At::Before(n) &&
            matches!(l.stretch,rustviz_words::Stretch::Here(rustviz_words::State::Moved{..}))).count();
        assert_eq!(lines,1);
    });
}

#[test]
fn the_result_slot_can_initialize_an_item_without_a_caller() {
    use crate::drawing::{project,End,What};
    let f="../../core.artifacts/round5/statics/controls/items";
    in_body(f,"NAME",|t| {
        let plan=project(t);
        let mut pic=plan.draw(t).unwrap();
        let item=&t.vars[0];
        assert!(item.static_item() && !item.static_address() && !item.incoming_static());
        assert!(!item.writable && !item.can_move_out && !item.ty.copy);
        assert_eq!(item.static_def,Some(t.def));
        let col=&pic.columns[0];
        assert_eq!(col.slot,0);
        assert_eq!(col.dots.len(),1);
        assert_eq!(col.dots[0].text().words(),"String::new moves a String into NAME.");
        assert_eq!(col.header.text().words(),"NAME is a static, so you can’t move it, reassign it or borrow it mutably.");
        let [a]=&pic.arrows[..] else {panic!()};
        assert!(matches!((a.from,a.to,a.what),(End::Call(_),End::Dot(0,0),What::Move)));
        assert_eq!(t.routes.result(a.at),Some(Sink::Place(0)));
        let audit=plan.checked_structure(t,&pic);
        assert!(!audit.keys().any(|k|k.starts_with("structure.")),"{audit:?}");
        pic.arrows[0].to=End::Caller;
        assert_eq!(plan.checked_structure(t,&pic)["structure.1.initializer-caller"],1);
        pic.arrows[0].to=End::Dot(0,0);
        pic.columns[0].dots[0].causes.clear();
        assert_eq!(plan.checked_structure(t,&pic)["structure.1.static-receipt"],1);
    });
    for name in ["TEXT","S::OTHER"] {
        in_body(f,name,|t| {
            let pic=project(t).draw(t).unwrap();
            assert!(pic.columns.is_empty() && pic.arrows.is_empty());
            assert!(!t.vars[0].returns_to_caller());
        });
    }
    in_body(f,"make",|t| {
        assert!(t.vars[0].returns_to_caller());
        assert!(project(t).draw(t).unwrap().arrows.iter().any(|a|a.to==End::Caller));
    });
    in_body(f,"VALUE",|t| {
        let pic=project(t).draw(t).unwrap();
        assert_eq!(pic.columns[0].header.text().words(),"usize is Copy, so assigning or passing VALUE copies it. VALUE is a static, so you can’t reassign it or borrow it mutably.");
    });
    in_body(f,"CHANGED",|t| {
        assert!(t.vars[0].writable);
        assert_eq!(project(t).draw(t).unwrap().columns[0].header.text().words(),
            "usize is Copy, so assigning or passing CHANGED copies it.");
    });
}

#[test]
fn an_immutable_static_can_have_both_copy_and_move_only_fields() {
    let fixture="../../core.artifacts/round5/static-fields/controls/access";
    for (function,field,words) in [
        ("see","TABLE.count","u32 is Copy, so assigning or passing TABLE.count copies it. TABLE is a static, so you can’t reassign TABLE.count or borrow it mutably."),
        ("see","TABLE.label","TABLE is a static, so you can’t move TABLE.label, reassign it or borrow it mutably."),
        ("edit","CELL.label","CELL.label can’t be moved out of a static."),
        ("replace","LOG","LOG can’t be moved out of a static. LOG[i] can’t be moved out of LOG."),
    ] {
        in_body(fixture,function,|t| {
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let col=pic.columns.iter().find(|c|t.vars[c.slot].label==field).unwrap();
            assert!(t.vars[col.slot].in_static());
            assert_eq!(col.header.text().words(),words);
        });
    }
}

#[test]
fn static_storage_is_the_item_and_outlives_its_addresses() {
    for fixture in ["ref_static_lender_mut","static_column","static_basic","static_mut_write"] {
        with(fixture,|t| {
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let mut items=std::collections::HashSet::new();
            for col in &pic.columns {
                let v=&t.vars[col.slot];
                assert!(!v.static_address());
                if !v.static_item() {continue;}
                assert!(items.insert(v.static_def.unwrap()),"{}",v.label);
                for n in 0..t.steps.len() {
                    assert!(t.state(col.slot,At::Before(n)).value.whole());
                    assert!(t.scope_end(col.slot,At::Before(n)).is_none());
                }
                for dot in &col.dots {
                    let text=dot.text().words();
                    assert!(!text.contains("goes out of scope"),"{text}");
                    assert!(!text.contains("raw pointer"),"{text}");
                }
                if v.label=="COUNTER" {
                    assert!(v.writable);
                    assert!(col.dots.iter().any(|d|d.text().words().contains("COUNTER holds an i32")));
                }
            }
            assert!(!items.is_empty(),"{fixture}");
            if fixture=="static_column" {assert_eq!(items.len(),5);}
        });
    }
}

#[test]
fn the_capture_records_each_place_that_makes_it_exclusive() {
    for (fixture,places) in [
        ("rv3_issues/1716_closure_unique_capture_of_struct",vec!["what h.r points to"]),
        ("rv3_issues/1627_closure_unique_capture_of_mut_ref",vec!["what r points to"]),
        ("rare/exclusive_capture_fields",vec!["what h.left points to","what h.right points to"]),
    ] {
        with(fixture,move |t| {
            let cap=t.borrows.iter().find(|l|l.unique).unwrap();
            assert_eq!(cap.through.iter().map(|&s| t.vars[s].name.text.as_str()).collect::<Vec<_>>(),places);
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let col=pic.columns.iter().find(|c|c.slot==cap.place).unwrap();
            for (&s,place) in cap.through.iter().zip(&places) {
                assert!(col.dots.iter().any(|m|m.text().words().contains(&format!("reborrows {place} mutably"))));
                let slot=if places.len()>1 {t.vars[s].parent.unwrap()}else{cap.place};
                let line=pic.columns.iter().find(|c|c.slot==slot).unwrap();
                assert!(line.lines.iter().flatten().any(|l|l.mark().text().words().to_lowercase()
                    .contains(&format!("{place} is borrowed mutably"))),"{place} on {}",t.vars[slot].name.text);
                for l in line.lines.iter().flatten() {assert!(l.mark().text().len()<=1);}
            }
        });
    }
}

#[test]
fn a_later_call_does_not_put_a_loan_into_an_empty_vector() {
    with("rv3_issues/1689_extend_ref_field",|t| {
        let (x,s,v)=(var(t,"x"),var(t,"s"),var(t,"v"));
        let keepers=|row|t.state(x,At::Before(t.source.insertions[&row])).limits.into_iter()
            .flat_map(|l|l.by).collect::<BTreeSet<_>>();
        assert_eq!(keepers(5),BTreeSet::from([s]));
        assert!(keepers(6).contains(&v));
    });
}

#[test]
fn a_field_can_drop_but_only_its_owner_goes_out_of_scope() {
    with("rare/member_drop",|t| {
        let p=var(t,"p");
        let right=var(t,"p.right");
        assert!(t.scope_name(p).is_some());
        assert!(t.scope_name(right).is_none());
        assert!(rustviz_words::ScopedName::local(t.vars[right].name.clone()).is_none());
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let dots=|s|pic.columns.iter().find(|c|c.slot==s).unwrap().dots.iter()
            .map(|d|d.text().words()).collect::<Vec<_>>();
        assert_eq!(dots(p).iter().filter(|s|s.contains("p goes out of scope")).map(|x|x.as_str()).collect::<Vec<_>>(),
            ["p goes out of scope."]);
        assert!(!dots(right).iter().any(|s|s.contains("p.right goes out of scope")));
        assert_eq!(dots(right).iter().filter(|s|s.contains("out of scope")).map(|s|s.as_str()).collect::<Vec<_>>(),
            ["p goes out of scope. The String it owns is dropped here."]);
    });
}

#[test]
fn an_unused_reference_argument_has_no_last_use_to_end_its_line() {
    for name in ["first","after_another_statement"] {
        in_body("rare/unused_reference_argument",name,|t| {
            let y=var(t,"_y");
            assert!(t.intervals(y).iter().all(|i|i.tenure==Tenure::Within));
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let col=pic.columns.iter().find(|c|c.slot==y).unwrap();
            assert!(!col.strand.is_empty(),"{name} missing bracket");
            assert!(col.lines.iter().flatten().any(|l|l.mark().text().words().contains("_y")),"{name}");
        });
    }
}

#[test]
fn an_unmentioned_part_drops_on_its_parent() {
    with("rare/anonymous_part_drop",|t| {
        let owner=var(t,"t");
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let cols=pic.columns.iter().filter(|c|t.vars[c.slot].root()==owner).collect::<Vec<_>>();
        assert!(cols.iter().all(|c|t.vars[c.slot].label!="t.1"));
        let col=cols.iter().find(|c|c.slot==owner).unwrap();
        let words=col.dots.iter().map(|d|d.text().words()).collect::<Vec<_>>();
        assert!(words.iter().any(|w|w=="t goes out of scope. The Vec<i32> that t.1 owned is dropped here."),"{words:?}");
    });
}

#[test]
fn a_different_survivor_on_each_way_can_still_be_one_definite_drop() {
    use crate::drawing::{Key,graph_lines::lines::Falls};
    for (fixture,body,owner,row,noun,parts,on_tick) in [
        ("d2_projected_drop_outcomes","array_parts","values",46,"Watch",2,false),
        ("inline/geometry_routes_array_fallback_has_one_dot_for_copy_and_move","inspect","rows",6,"String",2,false),
        ("../../core.artifacts/round5/joint/lists","three","t",7,"String",3,false),
        ("../../core.artifacts/round5/joint/swapped","sides","v",11,"String",2,false),
        ("../../core.artifacts/round5/joint/swapped","rejoin","v",41,"String",2,true),
        ("../../core.artifacts/round5/joint/swapped","rejoin","v",42,"String",2,false),
    ] {
        in_body(fixture,body,move |t| {
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let col=pic.columns.iter().find(|c|c.slot==var(t,owner)).unwrap();
            let dots=col.drawn.dots.iter().zip(&col.dots).filter(|(d,_)|d.row==row).collect::<Vec<_>>();
            assert_eq!(dots.len(),1,"{body}");
            let (dot,m)=dots[0];
            assert_eq!(if on_tick {dot.tick_falls} else {dot.falls},Falls::Always,"{body}");
            assert_eq!(m.text().words(),format!("{owner} goes out of scope. The {noun} it owns is dropped here."));
            let witnesses=m.causes.iter().filter_map(|r|match r.fact {
                Key::Cleanup(id) if t.cleanup[id].member=>Some(id),
                _=>None,
            }).collect::<BTreeSet<_>>();
            assert_eq!(witnesses.len(),parts,"{body}");
            for i in witnesses {
                assert_eq!(t.cleanup[i].frequency,Frequency::Sometimes);
                assert!(!m.omitted.contains(&Key::Cleanup(i)));
            }
        });
    }
}

#[test]
fn a_third_arm_can_leave_nothing_for_the_common_drop() {
    use crate::drawing::graph_lines::lines::Falls;
    in_body("../../core.artifacts/round5/joint/lists","maybe",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let col=pic.columns.iter().find(|c|c.slot==var(t,"t")).unwrap();
        let (dot,m)=col.drawn.dots.iter().zip(&col.dots).find(|(d,_)|d.row==15).unwrap();
        assert_ne!(dot.falls,Falls::Always);
        assert!(!m.text().words().contains("The String it owns is dropped here."));
        let parts=t.cleanup.iter().filter(|c|c.member).collect::<Vec<_>>();
        assert_eq!(parts.len(),2);
        let slots=parts.iter().map(|c|c.place).collect::<Vec<_>>();
        assert_eq!(t.flow.part_counts(&t.graph,&t.source,&slots,&parts[0].inputs),Some(BTreeSet::from([0,1])));
    });
}

#[test]
fn a_conditional_part_gets_the_only_hollow_triangle() {
    use crate::drawing::graph_lines::lines::Falls;
    in_body("rare/conditional_part_drop","run",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        for (label,rate,words) in [
            ("t",Falls::Never,"t goes out of scope."),
            ("t.0",Falls::Always,"t goes out of scope. The String it owns is dropped here."),
            ("t.1",Falls::Sometimes,"t goes out of scope. If it still owns a String, that is dropped here."),
        ] {
            let col=pic.columns.iter().find(|c|t.vars[c.slot].label==label).unwrap();
            let dots=col.drawn.dots.iter().zip(&col.dots)
                .filter(|(d,_)|d.row==7).map(|(d,m)|(d.falls,m.text().words())).collect::<Vec<_>>();
            assert_eq!(dots,[(rate,words.into())],"{label}");
        }
    });
}

#[test]
fn a_captured_write_is_not_the_drop_of_the_closure() {
    in_body("rare/match_arm_release","run::{closure#0}",|t| {
        let env=1;
        assert!(t.destruction.values().any(|d|d.replaced && t.vars[d.place].root()==env));
        let Lifetime::Drop{at}=t.temporaries.life[&env] else {panic!()};
        let drop=&t.destruction[&at];
        assert_eq!(drop.place,env);
        assert!(!drop.replaced);
        assert_eq!(drop.frequency,Frequency::Always);
    });
}

#[test]
fn a_scope_end_and_its_triangle_require_the_same_written_fork() {
    use crate::drawing::graph_lines::lines::Falls;
    use rustviz_words::{Event,Fact,ForkKind,ScopeDrop};
    for (path,body,owner,kind) in [
        ("rare/guard_keeps_the_only_payload","size","o",ForkKind::Guard),
        ("rare/condition_checked_before_cleanup","main","v",ForkKind::If),
        ("rare/normal_cleanup","real","t",ForkKind::And),
    ] {
        in_body(path,body,move |t|{
            let picture=crate::drawing::project(t).draw(t).unwrap();
            let col=picture.columns.iter().find(|c|c.slot==var(t,owner)).unwrap();
            let mut proofs=vec![];
            for mark in &col.dots {
                let mut proof=None;
                for r in &mark.causes {
                    let Fact::Event{what:Event::Leaves{then:ScopeDrop::IfPresent(f),..},..}=&r.data else {continue};
                    let noun=if owner=="o" {"an Option"} else {"a String"};
                    assert_eq!(mark.text().words(),format!("{owner} goes out of scope. If it still owns {noun}, that is dropped here."));
                    assert_eq!(mark.drops(false),(Falls::Sometimes,Falls::Never));
                    assert_eq!(r.data.forks().collect::<Vec<_>>(),[*f]);
                    assert_eq!(f.kind,kind);
                    assert_ne!(f.along[0],f.along[1]);
                    for n in f.along {assert!(t.source.forks.incoming[n].contains(&f.at));}
                    // The Drop and StorageDead may both end here.
                    if let Some(previous)=proof.replace(*f) {assert_eq!(previous,*f);}
                }
                proofs.extend(proof);
            }
            assert_eq!(proofs.len(),1);
        });
    }
}

#[test]
fn an_imaginary_pattern_failure_can_prevent_a_read_but_cannot_skip_cleanup() {
    use crate::drawing::graph_lines::lines::Falls;
    for (fixture,body,name) in [
        ("rv3_issues/1804_imaginary_path_only_unassigned","f","s"),
        ("rare/normal_cleanup","from_binding","t"),
        ("rare/normal_cleanup","either","t"),
        ("rare/normal_cleanup","always","t"),
    ] {
        in_body(fixture,body,move |t| {
            let s=var(t,name);
            let site=t.cleanup.iter().find(|c|c.place==s && !t.destruction[&c.at].replaced).unwrap();
            let d=&t.destruction[&site.at];
            assert_eq!(d.frequency,Frequency::Always);
            assert_eq!(d.parts[&s].frequency,Frequency::Always);
            assert_eq!(site.frequency,Frequency::Sometimes);
            assert!(site.inputs.iter().any(|&at|{
                let v=t.flow.certainty(&t.graph,s,at);
                v.present && v.absent
            }));
            let f=t.value_choice(s,&site.inputs).expect("checked pattern failure");
            assert_eq!(f.kind,match body {
                "either"|"from_binding"=>rustviz_words::ForkKind::And,
                _=>rustviz_words::ForkKind::If,
            });
            assert_ne!(f.along[0],f.along[1]);
            for n in f.along {assert!(t.source.forks.incoming[n].contains(&f.at));}
            assert_eq!(f.along.into_iter().filter(|&n|t.graph.edges.iter().any(|e|
                t.graph.at(e.from).block.index()==f.at && t.graph.at(e.to).block.index()==n
            )).count(),1);
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let col=pic.columns.iter().find(|c|c.slot==s).unwrap();
            assert!(col.lines.iter().flatten().any(|l|
                l.mark().text().words()==format!("{name} may have no value yet.")));
            let ends=col.dots.iter().filter(|m|m.text().words().contains("out of scope")).collect::<Vec<_>>();
            assert_eq!(ends.len(),1);
            assert_eq!(ends[0].text().words(),format!("{name} goes out of scope. If it still owns a String, that is dropped here."));
            assert_eq!(ends[0].drops(false),(Falls::Sometimes,Falls::Never));
            let proofs=ends[0].causes.iter().flat_map(|r|r.data.forks()).collect::<Vec<_>>();
            assert!(!proofs.is_empty() && proofs.iter().all(|x|*x==f));
        });
    }
}

#[test]
fn the_old_value_can_be_required_or_optional_before_a_common_write() {
    for (body,rate) in [("replaced",Frequency::Always),("replaced_real",Frequency::Sometimes)] {
        in_body("rare/normal_cleanup",body,move |t| {
            let s=var(t,"t");
            let replacements=t.cleanup.iter().filter(|c|c.place==s && t.destruction[&c.at].replaced).collect::<Vec<_>>();
            let [init,c]=replacements[..] else {panic!("expected two stores")};
            assert_eq!(init.frequency,Frequency::Never);
            assert_eq!(t.destruction[&c.at].parts[&s].frequency,rate);
            assert_eq!(c.frequency,Frequency::Sometimes);
            assert!(c.inputs.iter().any(|&at|t.flow.certainty(&t.graph,s,at).absent));
            assert!(t.value_choice(s,&c.inputs).is_some());
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let col=pic.columns.iter().find(|c|c.slot==s).unwrap();
            let m=col.dots.iter().find(|m|m.text().words().contains("b moves into t.")).unwrap();
            assert_eq!(m.text().words(),"If t still owns a String, that is dropped here. b moves into t.");
        });
    }
}

#[test]
fn checked_moves_of_an_unreachable_field_do_not_open_the_whole_drop() {
    for (path,body,name,noun) in [
        ("known_bugs/1595_struct_arm_parts_moved","dead_else","de","Pair"),
        ("or_pattern_let_different_fields_reassign","main","p","P"),
        ("or_pattern_let_reassign_holds","main","p","P"),
    ] {
        in_body(path,body,move |t| {
            let root=var(t,name);
            let c=t.cleanup.iter().find(|c|c.place==root && !t.destruction[&c.at].replaced).unwrap();
            let [at]=c.inputs[..] else {panic!()};
            assert!(t.flow.certainty(&t.graph,root,at).partial);
            let moved=t.flow.moves(&t.graph,&t.vars,root,at).collect::<Vec<_>>();
            assert!(!moved.is_empty());
            assert!(moved.iter().all(|m|!t.consumes(root,m) && t.graph.id(m.at).is_none()));
            assert_eq!(t.destruction[&c.at].parts[&root].frequency,Frequency::Always);
            assert_eq!(c.frequency,Frequency::Sometimes);
            assert_eq!(scope_words(t,root),[format!("{name} goes out of scope. If it still owns a {noun}, that is dropped here.")]);
            let (field,ty)=match path {
                "or_pattern_let_different_fields_reassign"=>("p.a","String"),
                "or_pattern_let_reassign_holds"=>("p.a","Option"),
                _=>("de.b","String"),
            };
            let slot=var(t,field);
            assert!(t.flow.certainty(&t.graph,slot,at).whole());
            assert_eq!(scope_words(t,slot),[format!("{name} goes out of scope. The {ty} it owns is dropped here.")]);
        });
    }
}

#[test]
fn an_external_failure_and_async_cancellation_are_not_written_choices() {
    for (path,body) in [("rare/nested_array_label","main"),
        ("vec_closure_cleanup_1779","async_element::{closure#0}")] {
        in_body(path,body,|t| {
            let picture=crate::drawing::project(t).draw(t).unwrap();
            for col in &picture.columns {
                for dot in &col.dots {
                    assert!(dot.causes.iter().all(|r|r.data.forks().next().is_none()),"{}",dot.text().words());
                }
            }
            assert!(t.graph.nodes.iter().all(|n|n.after.len()<=1));
        });
    }
}

#[test]
fn ordinary_continuations_and_written_failure_operands_are_separate() {
    use rustviz_words::ForkKind;
    for path in ["book/c4_11_array_slice","book/c13_10_iter_next","book/c13_06_iter_map_collect","book/c15_03_ref_deref"] {
        in_body(path,"main",move |t| {
            let page=crate::drawing::project(t).draw(t).unwrap();
            let dots=page.columns.iter().flat_map(|c|&c.dots).collect::<Vec<_>>();
            assert!(!dots.is_empty());
            for dot in dots {
                assert!(dot.causes.iter().all(|r|r.data.forks().next().is_none()),"{path} {}",dot.text().words());
            }
        });
    }
    let source="rare/argument_of_failing_operation";
    in_body(source,"message",|t| {
        let page=crate::drawing::project(t).draw(t).unwrap();
        let col=page.columns.iter().find(|c|c.slot==var(t,"s")).unwrap();
        let dot=col.dots.iter().find(|d|d.text().words()=="assert! may borrow s immutably.").unwrap();
        let proof=dot.causes.iter().flat_map(|r|r.data.forks()).next().unwrap();
        assert_eq!((proof.kind,proof.failure_only),(ForkKind::Macro,true));
        assert_ne!(proof.along[0],proof.along[1]);
        assert!(t.limits.calls.values().any(|limit|matches!(limit,
            CallLimit::Within {call,returns:false} if t.graph.nodes[*call].after.is_empty())));
        assert!(col.dots.iter().any(|d|d.text().words()=="s moves into drop."));
    });
    // The implicit gate can bypass the entire block. At the
    // written drop inside it the move is definite.
    in_body(source,"debug",|t| {
        let page=crate::drawing::project(t).draw(t).unwrap();
        let col=page.columns.iter().find(|c|c.slot==var(t,"s")).unwrap();
        let dot=col.dots.iter().find(|d|d.text().words()=="s moves into drop.").unwrap();
        let [r]=dot.causes.as_slice() else {panic!()};
        assert!(r.data.forks().next().is_none());
        assert!(t.source.explicit_input(r.at,r.piece.unwrap()));
        assert!(page.arrows.iter().any(|a|a.mark.text().words()=="s moves into drop."));
    });
    for body in ["explicit","separate"] {
        in_body(source,body,|t| {
            let page=crate::drawing::project(t).draw(t).unwrap();
            let col=page.columns.iter().find(|c|c.slot==var(t,"s")).unwrap();
            let moves=col.dots.iter().filter(|d|d.text().words()=="s moves into drop.").collect::<Vec<_>>();
            assert_eq!(moves.len(),2);
            let mut arms=BTreeSet::new();
            for d in moves {
                let [r]=&d.causes[..] else {panic!("{d:?}")};
                let [id]=r.arms[..] else {panic!("{:?}",r.arms)};
                let arm=&t.source.arms[id];
                arms.insert((arm.group,arm.span.is_empty()));
                assert!(r.data.forks().next().is_none());
            }
            let group=arms.first().unwrap().0;
            assert_eq!(arms,BTreeSet::from([(group,false),(group,true)]));
        });
    }
}

#[test]
fn a_pattern_argument_witnesses_the_condition_in_the_macro_definition() {
    in_body("rare/argument_to_pattern_in_macro","f",|t| {
        let page=crate::drawing::project(t).draw(t).unwrap();
        let forks=page.columns.iter().flat_map(|c|&c.dots).flat_map(|d|&d.causes)
            .flat_map(|r|r.data.forks()).collect::<Vec<_>>();
        let text=include_str!("../../../tests/rare/argument_to_pattern_in_macro.rs");
        assert!(!forks.is_empty());
        for f in forks {
            assert_eq!(f.kind,rustviz_words::ForkKind::If);
            assert_eq!(&text[f.source[0] as usize..f.source[1] as usize],"if let $p = $x { true } else { false }");
        }
    });
}

#[test]
fn promising_a_return_requires_an_ordinary_successor_of_the_last_call_too() {
    use rustviz_words::{Duration,Event,Fact,Passage,Then};
    for (body,row,expected,targets) in [
        ("direct",7,"stop borrows s immutably.",vec![(false,false)]),
        ("returns",11,"unit borrows s immutably until it returns.",vec![(true,true)]),
        ("reference",15,"The call borrows s immutably.",vec![(false,false)]),
        ("message",19,"assert! may borrow s immutably.",vec![(true,false)]),
        ("nested",23,"is_empty borrows s immutably until it returns. assert! may borrow s immutably.",vec![(true,true),(true,false)]),
        ("nested",24,"println! borrows s immutably until it returns.",vec![(true,true)]),
    ] {
        in_body("rare/terminal_calls",body,move |t| {
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let col=pic.columns.iter().find(|c|c.slot==var(t,"s")).unwrap();
            let (_,m)=col.drawn.dots.iter().zip(&col.dots).find(|(d,_)|d.row==row).unwrap();
            assert_eq!(m.text().words(),expected);
            let mut found=vec![];
            for r in &m.causes {
                let Fact::Event{what:Event::Transfer(Passage::Lend{
                    duration:Duration::Borrow{then,..},..
                }),..}=&r.data else {continue};
                let id=t.steps[r.at].loan.unwrap();
                let CallLimit::Within{call,returns}=t.limits.calls[&id] else {panic!()};
                let ends=t.relations.ends.iter().filter(|x|x.loan==id).collect::<Vec<_>>();
                assert!(!ends.is_empty());
                let returns_at=|n:Point| {
                    assert!(t.steps[n].call.is_some());
                    !t.graph.nodes[n].after.is_empty()
                };
                let pair=(returns_at(call),ends.iter().all(|end|returns_at(end.at)));
                assert_eq!(returns,pair.0 && pair.1);
                assert_eq!(*then,if returns {Then::OnlyHere} else {Then::NoReturn});
                found.push(pair);
            }
            assert_eq!(found,targets);
        });
    }
}

#[test]
fn completion_of_a_call_has_its_own_endpoint() {
    for (path,method,line,exclusive) in [
        ("crfix2_iter_chain_holder","sum",10,false),
        ("crfix2_twophase_multirow","insert",8,true),
    ] {
        with(path,|t| {
            let page=crate::drawing::project(t).draw(t).unwrap();
            let s=var(t,"v");
            let col=page.columns.iter().find(|c|c.slot==s).unwrap();
            let mut found=vec![];
            for (dot,mark) in col.drawn.dots.iter().zip(&col.dots) {
                for cause in &mark.causes {
                    let crate::drawing::Key::End(i)=cause.fact else {continue;};
                    let end=&t.relations.ends[i];
                    let Some(call)=t.steps[end.at].call.as_ref() else {continue;};
                    if call.name!=method {continue;}
                    let text=mark.text().words();
                    let kind=if exclusive {"mutable"} else {"immutable"};
                    assert!(text.contains(&format!("The {kind} borrow of v ends here.")),"{text}");
                    if exclusive {
                        let issue=&t.borrows[end.loan];
                        assert!(issue.two_phase);
                        assert_eq!(issue.activation,Some(t.graph.at(end.at)));
                    }
                    found.push(dot.row);
                }
            }
            assert_eq!(found,[line],"{path}");
        });
    }
}

#[test]
fn deadline_and_dot_point_to_the_same_last_use_in_both_layouts() {
    use rustviz_words::{Stretch,State};
    for (function,row) in [("short",3),("tall",11)] {
        in_body("rare/last_use_in_a_chain",function,move |t| {
            let s=var(t,"value");
            let page=crate::drawing::project(t).draw(t).unwrap();
            let col=page.columns.iter().find(|c|c.slot==s).unwrap();
            let ends=col.drawn.dots.iter().zip(&col.dots)
                .filter(|(_,mark)|mark.text().words().contains("borrow of value ends here."))
                .map(|(dot,_)|dot.row).collect::<Vec<_>>();
            assert_eq!(ends,[row]);
            let deadlines=col.lines.iter().flatten().filter_map(|l|{
                let Stretch::Here(State::Lent(r))=&l.stretch else{return None;};
                Some(r.line.map(|n|n.row().number().get()))
            }).collect::<Vec<_>>();
            assert_eq!(deadlines,[Some(row)]);
        });
    }
}

#[test]
fn a_separate_stroke_keeps_its_input_until_the_meeting() {
    use crate::drawing::graph_lines::strokes::stretches;
    use rustviz_words::{Stretch,State};
    for (fixture,body,label,row) in [
        ("inline/label_breaks_labelled_block_left_from_a_loop_inside_it","f","name",8),
        ("geometry_1907/rv3_1907_2711_06_arrow_along_leg","run","s",18)
    ] {
        in_body(fixture,body,move|t| {
            let s=var(t,label);
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let c=pic.columns.iter().find(|c|c.slot==s).unwrap();
            let lines=c.drawn.pieces.iter().zip(&c.lines).flat_map(|(p,ms)|
                stretches(&c.drawn,p).into_iter().zip(ms).map(move |(span,m)|(span,p,m)));
            let mut seen=(false,false);
            for ((lo,hi),p,line) in lines {
                let Stretch::Here(State::Moved{may,..})=&line.stretch else {continue};
                if lo==row {
                    assert!(!may.possible());
                    // The last separate interval reaches the brace.
                    assert_eq!(c.drawn.rows[&p.to],row+1);
                    assert!(c.drawn.pieces.iter().filter(|q|q.to==p.to).count()>1);
                    assert_eq!(t.source.insertions[&(row+1)],t.graph.point(line.point()));
                    let state=t.state(s,line.point());
                    assert!(state.value.absent && !state.value.present);
                    assert_eq!(hi,row+1);
                    seen.0=true;
                }
                if lo==row+1 {
                    assert!(may.possible());
                    // The gap right after the brace is joined, even
                    // if the next event is on the following row.
                    assert_eq!(c.drawn.rows[&p.from],row+1);
                    assert_eq!(c.drawn.pieces.iter().filter(|q|q.from==p.from).count(),1);
                    assert_eq!(t.source.insertions[&(row+2)],t.graph.point(line.point()));
                    let state=t.state(s,line.point());
                    assert!(state.value.present && state.value.absent);
                    seen.1=true;
                }
            }
            assert_eq!(seen,(true,true),"{fixture}");
        });
    }
}

#[test]
fn two_paths_returning_a_loan_have_two_reachable_dots() {
    in_body("else_if_condition_row_1380","repro",|t| {
        let e=var(t,"e");
        let r=var(t,"r");
        let plan=crate::drawing::project(t);
        let pic=plan.draw(t).unwrap();
        let c=pic.columns.iter().find(|c|c.slot==e).unwrap();
        let mut lanes=BTreeSet::new();
        let mut words=BTreeSet::new();
        for (d,m) in c.drawn.dots.iter().zip(&c.dots).filter(|(d,_)|d.row==11) {
            assert!(c.drawn.pieces.iter().any(|p|p.to==d.node && c.drawn.meets[&p.to]==d.lane ||
                p.lane==d.lane && p.passes.contains(&d.node)));
            lanes.insert(d.lane);
            words.insert(m.text().words());
        }
        assert_eq!((lanes.len(),words.len()),(2,2));
        // There is no holder line inside the idle arm. Its
        // endpoint is at the fork and the loan ends on the arm.
        assert!(words.iter().any(|m|m.contains("on this branch")));
        assert!(words.iter().any(|m|m.contains("after this")));
        let holder=pic.columns.iter().find(|c|c.slot==r).unwrap();
        assert_eq!(holder.drawn.dots.iter().filter(|d|d.row==11).count(),1);
        let mut ends=Vec::new();
        for arrow in &pic.arrows {
            let crate::drawing::End::Dot(from,d)=arrow.from else {continue};
            let crate::drawing::End::Dot(to,j)=arrow.to else {continue};
            if pic.columns[from].slot!=r || pic.columns[to].slot!=e {continue;}
            let point=&holder.drawn.dots[d];
            let endpoint=&c.drawn.dots[j];
            ends.push((point.row,endpoint.row));
            if let Some(edge)=arrow.mark.causes[0].way {
                assert!(!t.flow.local_live(r,t.graph.edges[edge].to));
                assert_eq!(t.intervals(r)[edge].tenure,Tenure::AfterUse);
                let start=holder.dots[d].text().words();
                assert!(start.contains("may end here") && !start.contains("on this branch"),"{start}");
                assert!(arrow.mark.text().words().contains("on this branch"));
                assert!(c.dots[j].text().words().contains("on this branch"));
                assert!(holder.drawn.pieces.iter().all(|p|!p.edges.contains(&edge)));
                // An uninterrupted stroke can pass through a
                // contraction node. Require the painted endpoint
                // to coincide exactly with this dot on its own lane.
                let strokes=crate::drawing::graph_lines::strokes::strokes(
                    &holder.drawn,&|x|x as f64*25.,&|y|y as f64*30.);
                let peg=(point.lane as f64*25.,point.row as f64*30.);
                assert!(strokes.iter().any(|a|a.points.last()==Some(&peg)));
                assert!(strokes.iter().any(|a|a.points.first()==Some(&peg)));
            }
        }
        ends.sort();
        assert_eq!(ends,[(10,11),(11,11)]);
        assert!(!plan.checked_structure(t,&pic).keys().any(|k|k.starts_with("structure.")));
    });
}

#[test]
fn a_field_returning_with_its_parent_meets_the_other_drop_lane() {
    in_body("inline/partial_rails_mutually_exclusive_moves_deny_a_fixed_read_on_the_join","test",|t| {
        let root=var(t,"s");
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let mut checked=0;
        for c in pic.columns {
            if !t.vars[c.slot].field || t.vars[c.slot].root()!=root {continue;}
            let d=&c.drawn;
            // If b? is false, both fields are dropped. Otherwise
            // each field is missing on one side of the inner if.
            // L4 now has one dot for each of those distinct exits.
            let dots=d.dots.iter().filter(|q|q.row==4).collect::<Vec<_>>();
            let tips=d.pieces.iter().filter(|p|d.rows[&p.to]==4).collect::<Vec<_>>();
            assert_eq!(tips.len(),2);
            assert_ne!(tips[0].lane,tips[1].lane);
            use crate::drawing::graph_lines::lines::Falls;
            assert_eq!(dots.len(),2);
            assert_ne!(dots[0].lane,dots[1].lane);
            assert_eq!(dots.iter().filter(|q|q.falls==Falls::Always).count(),1);
            assert_eq!(dots.iter().filter(|q|q.falls==Falls::Sometimes).count(),1);
            for p in tips {
                let dot=dots.iter().find(|q|q.lane==p.lane).unwrap();
                assert_eq!(d.meets[&p.to],dot.lane);
            }
            checked+=1;
        }
        assert_eq!(checked,2);
    });
}

#[test]
fn a_container_leaves_scope_even_after_its_last_readable_gap() {
    use rustviz_words::{Event,Fact};
    in_body("rare/ways_into_an_exit","stop_after_read",|t| {
        let s=var(t,"value");
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let c=pic.columns.iter().find(|c|c.slot==s).unwrap();
        let mut ends=BTreeMap::new();
        for (d,m) in c.drawn.dots.iter().zip(&c.dots) {
            for r in &m.causes {
                let Fact::Event{what:Event::Leaves{..},may,..}=&r.data else {continue};
                ends.insert(d.row,(may.possible(),r.jump.and_then(|n|t.source.sites[n].jump)));
                if d.row==12 {assert!(t.state(s,At::Before(r.at)).spent());}
            }
        }
        assert_eq!(ends,BTreeMap::from([(7,(false,Some(Jump::Return))),(12,(false,None))]));
    });
}

#[test]
fn a_release_at_a_holder_drop_is_certain_on_either_arm() {
    use rustviz_words::Fact;
    for (name,row) in [("earlier",24),("later",34)] {
        in_body("rare/ways_into_an_exit",name,move |t| {
            let guard=var(t,"_guard");
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let mut counts=(0,0);
            for col in &pic.columns {
                for (d,m) in col.drawn.dots.iter().zip(&col.dots) {
                    for r in &m.causes {
                        let crate::drawing::Key::End(i)=r.fact else {continue};
                        if t.limits.ends[i].drop!=Some(guard) {continue;}
                        assert_eq!(d.row,row);
                        assert!(matches!(&r.data,Fact::Event{may,..} if !may.possible()));
                        counts.0+=1;
                    }
                }
            }
            for arrow in pic.arrows {
                for r in arrow.mark.causes {
                    let crate::drawing::Key::End(i)=r.fact else {continue};
                    if t.limits.ends[i].drop==Some(guard) {
                        assert!(matches!(r.data,Fact::Event{may,..} if !may.possible()));
                        counts.1+=1;
                    }
                }
            }
            assert_eq!(counts,(2,1));
        });
    }
}

#[test]
fn a_return_belongs_to_one_arm_even_where_the_condition_can_exit() {
    use crate::drawing::{project,End,Key};
    for (fixture,body) in [
        ("edition2024/if_let_chain_else_try","f"),
        ("inline/geometry_routes_ref_end_try_success_borrows","test"),
        ("inline/geometry_routes_ref_end_try_success_borrows_2","test"),
        ("inline/review_guards_a_renamed_binding_keeps_the_stored_value_2","f"),
    ] {
        in_body(fixture,body,move|t| {
            let p=project(t);
            let pic=p.draw(t).unwrap();
            let mut split=0;
            for a in &pic.arrows {
                let (End::Dot(x,i),End::Dot(y,j))=(a.from,a.to) else {continue};
                let (c,d)=(&pic.columns[x],&pic.columns[y]);
                for r in &a.mark.causes {
                    if !matches!(r.fact,Key::End(_)) || r.way.is_none() {continue;}
                    assert!(matches!(r.data,rustviz_words::Fact::Event {when:None,..}));
                    let source=c.dots[i].causes.iter().find(|q|q.site==r.site).unwrap();
                    assert!(matches!(&source.data,rustviz_words::Fact::Event {when:None,..}));
                    assert!(d.dots[j].causes.contains(r));
                    if c.drawn.dots[i].row!=d.drawn.dots[j].row {
                        assert!(source.data.possible());
                        split+=1;
                    }
                }
            }
            assert!(split>0,"{fixture}");
            let audit=p.checked_structure(t,&pic);
            assert!(!audit.keys().any(|k|k.starts_with("structure.")),"{audit:?}");
        });
    }
}

#[test]
fn two_lenders_meet_at_the_gap_after_a_labelled_block() {
    use crate::drawing::graph_lines::strokes::stretches;
    use rustviz_words::{State,Stretch};
    in_body("inline/corpus_txfix21_shared_stroke_crosses_block_join","demo",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        for label in ["a","b"] {
            let s=var(t,label);
            let c=pic.columns.iter().find(|c|c.slot==s).unwrap();
            let intervals=c.drawn.pieces.iter().zip(&c.lines).flat_map(|(p,ms)|
                stretches(&c.drawn,p).into_iter().zip(ms));
            let covering=intervals.filter(|((a,b),_)|*a<=10 && *b>10).collect::<Vec<_>>();
            assert_eq!(covering.len(),1,"{label}");
            let line=covering[0].1;
            assert_eq!(t.graph.point(line.point()),t.source.insertions[&11]);
            assert!(matches!(&line.stretch,Stretch::Here(State::Lent(..))),"{label}");
        }
    });
}

#[test]
fn the_limit_after_one_loan_expires_belongs_to_the_arm() {
    use crate::drawing::{project,End,Key};
    for (fixture,body,holder) in [
        ("edition2024/two_ends_one_line_still_borrowed_1440","other_arm_end_while_shared","r5"),
        ("ref_reassigned_other_ref_dead_1439","other_ref_read_before_write","x9"),
    ] {
        in_body(fixture,body,move|t| {
            let p=project(t);
            let pic=p.draw(t).unwrap();
            let h=var(t,holder);
            let mut checked=false;
            for a in &pic.arrows {
                let (End::Dot(x,i),End::Dot(y,j))=(a.from,a.to) else {continue};
                let (c,d)=(&pic.columns[x],&pic.columns[y]);
                if c.slot!=h {continue;}
                for r in &a.mark.causes {
                    let Key::End(k)=r.fact else {continue};
                    if r.way.is_none() {continue;}
                    assert!(c.drawn.dots[i].row<d.drawn.dots[j].row);
                    assert!(!c.dots[i].following.contains_key(&k));
                    let source=c.dots[i].causes.iter().find(|q|q.site==r.site).unwrap();
                    assert!(source.data.possible());
                    // Both borrows end on the arm row, so the stretch
                    // leaving it is unborrowed and neither mark carries
                    // a continuing limit.
                    assert_eq!(d.dots[j].following.get(&k),a.mark.following.get(&k));
                    assert!(!a.mark.following.contains_key(&k));
                    checked=true;
                }
            }
            assert!(checked);
        });
    }
}

#[test]
fn a_fresh_binding_on_another_pass_cannot_extend_this_reference() {
    in_body("learner/match_none_assigns_shortest","main",|t| {
        let plan=crate::drawing::project(t);
        let pic=plan.draw(t).unwrap();
        let c=pic.columns.iter().find(|c|t.vars[c.slot].label=="best" &&
            c.drawn.dots.iter().any(|d|d.what.contains("gives"))).unwrap();
        let [point]=c.drawn.dots.as_slice() else {panic!("one dot at the decision")};
        assert_eq!(point.row,6);
        assert!(point.what.contains("init"));
        let mut found=0;
        for cause in &c.dots[0].causes {
            if let (crate::drawing::Key::End(i),Some(e))=(cause.fact,cause.way) {
                let release=&t.relations.ends[i];
                assert!(!t.limits.ends[i].unused_after);
                assert_eq!(release.edge,Some(e));
                assert_eq!(t.intervals(c.slot)[e].tenure,Tenure::AfterUse);
                assert!(point.nodes.contains(&release.at));
                found+=1;
            }
        }
        assert_eq!(found,1);
        // Whether the guard fails or the arm is done, the row ends it.
        let text=c.dots[0].text().words();
        assert_eq!(text.matches("The immutable borrow of shortest ends here.").count(),1,"{text}");
        assert!(!text.contains("may end here"),"{text}");
    });
}

/// One answer for a borrow and a row, on both dots and their arrow.
#[test]
fn a_borrow_ends_on_a_row_only_if_no_way_leaves_with_it() {
    for (file,body,row,lender,says) in [
        // Each arm ends the borrow in its own manner.
        ("arm_ref_handoff_1333","block_arm",8,"s","The mutable borrow of s ends here."),
        // The way past the assignment keeps the old borrow.
        ("oneline_if_repoint_1188","main",12,"a","The immutable borrow of a may end here."),
        // The guard can fail, and the arm goes on to use the reference.
        ("learner/match_ref_mut_guard","main",5,"","The mutable borrow of the value inside Some may end here."),
        // Nothing is chosen behind the arm, even on its own row.
        ("known_bugs/1662_arm_loan_kinds","arms",11,"","r isn’t used on this branch, so the mutable borrow of s ends here."),
        ("learner/maps_get_or_default_ref","main",10,"","The immutable borrow of scores ends here."),
        // Another way within the arm keeps it.
        ("inline/temporary_intervals_another_test_in_the_selected_arm_can_skip_the_copy","write",3,"text","The immutable borrow of text may end here."),
        // The test at the closing brace makes a borrow of its own.
        ("learner/mutex_while_let_temporary","main",11,"queue","The immutable borrow of queue ends here."),
    ] {
        in_body(file,body,move|t| {
            let p=crate::drawing::project(t).draw(t).unwrap();
            let mut dots=0;
            let mut joint=0;
            for (dot,mark) in p.columns.iter().flat_map(|c|c.drawn.dots.iter().zip(&c.dots)) {
                let text=mark.text().words();
                let ends=text.matches(" ends here.").count()+text.matches(" may end here.").count();
                if dot.row!=row || ends==0 {continue}
                assert_eq!(ends,1,"{file} {text}");
                let combined=mark.causes.iter().filter_map(|r|r.individual.as_deref()).collect::<Vec<_>>();
                if file=="arm_ref_handoff_1333" {
                    assert!(!combined.is_empty() && combined.iter().all(|r|r.possible()));
                    if combined.len()>=2 {joint+=1;}
                }
                assert!(text.contains(says),"{file} {text}");
                dots+=1;
            }
            if file=="arm_ref_handoff_1333" {
                assert_eq!(joint,1);
                assert_eq!(dots,3);
                let ends=p.arrows.iter().filter(|a|a.mark.text().words()==says).collect::<Vec<_>>();
                assert_eq!(ends.len(),2);
                assert!(ends.iter().all(|a|a.mark.causes.iter().any(|r|
                    r.individual.as_deref().is_some_and(|e|e.possible()))));
            }
            assert!(dots>=if lender.is_empty() {1} else {2},"{file} {dots}");
        });
    }
}

#[test]
fn an_end_stands_behind_every_step_at_which_its_loan_is_in_force() {
    for (file,body,row,says) in [
        // One way ends the loan before the written use of the other.
        ("loop_break_borrow_scope_end","main",12,"ra may be copied into x. The immutable borrow of a ends here."),
        ("rv3_release_occurrences","sibling",22,"r may move into q. The mutable borrow of text ends here."),
        ("basic_ref5","main",5,"z borrows y mutably. z isn’t used after this, so the immutable borrow of x ends here."),
        // The new borrow comes after the end of the old one. It is only
        // reserved while its arguments are evaluated.
        ("rv3_issues/1717_two_phase_alias_read","main",4,"r isn’t used after this, so the immutable borrow of v ends here. push borrows v mutably until it returns."),
        ("known_bugs/1662_arm_loan_kinds","arms",10,"r isn’t used on this branch, so the mutable borrow of s ends here. v borrows s immutably."),
    ] {
        in_body(file,body,move|t| {
            let p=crate::drawing::project(t).draw(t).unwrap();
            let told=p.columns.iter().flat_map(|c|c.drawn.dots.iter().zip(&c.dots))
                .filter(|(d,_)|d.row==row).map(|(_,m)|m.text().words()).collect::<Vec<_>>();
            assert!(told.iter().any(|s|s.contains(says)),"{file} {told:?}");
        });
    }
}

#[test]
fn a_loan_of_a_loops_test_ends_on_the_row_of_the_test() {
    for (file,body,test,close,says) in [
        ("learner/y45","main",3,9,"last_mut borrows v mutably. The mutable borrow of v may end here."),
        ("learner/iter_peek_break","main",4,9,"peek borrows chars mutably. The mutable borrow of chars may end here."),
        // The iterator's loan comes from before the loop and leaves it.
        ("loop_var_name_reuse","main",0,59,"The immutable borrow of q may end here."),
    ] {
        in_body(file,body,move|t| {
            let p=crate::drawing::project(t).draw(t).unwrap();
            let told=|row|p.columns.iter().flat_map(|c|c.drawn.dots.iter().zip(&c.dots))
                .filter(|(d,_)|d.row==row).map(|(_,m)|m.text().words()).collect::<Vec<_>>();
            if test>0 {
                assert!(told(test).iter().any(|s|s==says),"{file} {:?}",told(test));
                assert!(!told(close).iter().any(|s|s.contains("borrow")),"{file} {:?}",told(close));
            } else {assert!(told(close).iter().any(|s|s.contains(says)),"{file} {:?}",told(close));}
        });
    }
}

#[test]
fn an_arm_keeps_its_entrance_when_the_drawing_absorbs_the_edge() {
    use rustviz_words::{Stretch,State};
    use crate::drawing::graph_lines::strokes::stretches;
    for (body,label,entry,mode) in [
        ("first","x",17,Mode::Shared),("second","x",9,Mode::Shared),
        ("in_block","s",29,Mode::Exclusive),("without_block","s",41,Mode::Exclusive),
    ] {
        in_body("rare/branch_entrances",body,move|t| {
            let s=var(t,label);
            let plan=crate::drawing::project(t);
            let pic=plan.draw(t).unwrap();
            let c=pic.columns.iter().find(|c|c.slot==s).unwrap();
            let spans=c.drawn.pieces.iter().zip(&c.lines).flat_map(|(p,ms)|
                stretches(&c.drawn,p).into_iter().zip(ms));
            let covering=spans.filter_map(|((lo,hi),line)|(
                lo<entry && entry<=hi && !matches!(line.stretch,Stretch::Elsewhere)).then_some(line)
            ).collect::<Vec<_>>();
            assert_eq!(covering.len(),1,"{body}");
            let line=covering[0];
            assert!(matches!(line.stretch,Stretch::Here(State::Lent(_))),"{body} {:?}",line.stretch);
            assert_eq!(t.source.insertions[&entry],t.graph.point(line.point()));
            assert_eq!(t.interval(s,line.point(),&t.intervals(s)).mode(),Some(mode));
        });
    }
}

#[test]
fn a_contracted_stroke_cannot_resume_after_invalidation() {
    use rustviz_words::Stretch;
    use crate::drawing::graph_lines::strokes::stretches;
    for (fixture,body,label,first,last) in [
        ("rv3_let_else_nested_ends","example","p",6,7),
        ("loan_returned_in_one_arm_1417","condition_is_last_use","vr",77,79),
    ] {
        in_body(fixture,body,move|t| {
            let s=var(t,label);
            let plan=crate::drawing::project(t);
            let pic=plan.draw(t).unwrap();
            let c=pic.columns.iter().find(|c|c.slot==s).unwrap();
            for row in first+1..=last {
                let n=t.source.insertions[&row];
                let state=t.state(s,At::Before(n));
                assert!(state.spent() && !state.readable);
                let mut seen=false;
                for (piece,lines) in c.drawn.pieces.iter().zip(&c.lines) {
                    for ((a,b),line) in stretches(&c.drawn,piece).into_iter().zip(lines) {
                        if a<row && row<=b {
                            assert!(matches!(line.stretch,Stretch::Elsewhere));
                            seen=true;
                        }
                    }
                }
                assert!(seen,"keep the waiting path at {row}");
            }
        });
    }
}

#[test]
fn a_move_or_borrow_inside_an_expression_is_visible_without_a_caption() {
    use crate::drawing::graph_lines::strokes::{strokes,Brush};
    use rustviz_words::Stretch;
    for (fixture,body,label,row,style) in [
        ("learner/box_list_push_front","List::push","self",8,Brush::Unusable),
        ("aggregate_operand_loans_1657","array_rows","b",109,Brush::Hollow),
        ("rare/inside_strokes","together","n",4,Brush::Lent),
        ("rare/inside_strokes","separately","p",19,Brush::Part),
        ("rare/inside_strokes","argument","v",25,Brush::Hollow),
    ] {
        in_body(fixture,body,move|t| {
            let s=var(t,label);
            let plan=crate::drawing::project(t);
            let pic=plan.draw(t).unwrap();
            let c=pic.columns.iter().find(|c|c.slot==s).unwrap();
            assert!(!t.source.insertions.contains_key(&(row+1)));
            let actual=strokes(&c.drawn,&|x|x as f64*25.,&|y|y as f64*30.);
            let a=actual.iter().find(|x|x.rows.0<=row && x.rows.1>row).unwrap();
            let line=&c.lines[a.of.0][a.of.1];
            assert!(matches!(line.stretch,Stretch::Inside{..}));
            assert!(line.mark().text().is_empty());
            assert!(!a.waits);
            assert_eq!(a.brush,style);
            let state=t.state(s,line.point());
            if style==Brush::Unusable {assert!(!state.value.present && state.value.absent);}
            else if style==Brush::Part {assert!(state.value.partial);}
            else {assert!(!state.limits.is_empty());}
        });
    }
}

#[test]
fn an_empty_transfer_enters_only_after_selection_and_binding() {
    in_body("rare/body_selection","try_it",|t|{
        let selected=t.source.insertions[&11];
        assert_eq!(t.source.sites[selected].jump,Some(Jump::Continue));
        // The two variants bind the same variable, at a different
        // instruction on each way. Its destructor is the first operation
        // the transfer performs after the two alternatives have joined.
        let [text]=t.steps[selected].uses.iter().filter(|u|u.op==Operation::Drop)
            .map(|u|u.slot).collect::<Vec<_>>()[..] else {panic!("missing destruction")};
        assert!(t.flow.certainty(&t.graph,text,At::Before(selected)).whole());
        assert!(t.state(text,At::Before(selected)).limits.is_empty());
        assert_eq!(t.graph.nodes[selected].before.len(),2);
        let common=t.source.insertions[&15];
        let cut=t.source.ops.cuts.iter().find(|gap|gap.last==15).unwrap();
        assert_eq!(cut.ways.len(),1);
        assert!(cut.ways.len()<t.graph.nodes[common].before.len());
        assert_eq!(t.graph.edges[*cut.ways.first().unwrap()].to,common);
        assert_ne!(t.source.sites[common].jump,Some(Jump::Continue));
        crate::drawing::project(t).draw(t).unwrap();
    });
    in_body("rare/body_selection","nothing_bound",|t|{
        let selected=t.source.insertions[&26];
        let [via]=t.graph.nodes[selected].before[..] else {panic!("missing guard edge")};
        assert_eq!(t.steps[t.graph.edges[via].from].form,Form::Check);
        assert_eq!(t.source.sites[selected].jump,Some(Jump::Continue));
        crate::drawing::project(t).draw(t).unwrap();
    });
}

#[test]
fn one_variant_that_survives_a_guard() {
    in_body("rare/body_selection","guarded_result",|t|{
        let x=var(t,"x");
        let [c]=t.cleanup.iter().filter(|c|c.subject().0==x && c.jump.is_none() && c.member)
            .collect::<Vec<_>>()[..] else {panic!("expected one surviving payload")};
        assert_eq!(c.frequency,Frequency::Sometimes);
        assert_eq!(c.variants,Some(BTreeSet::from([0,1])));
        assert!(c.guarded);
        assert!(t.value_choice(c.place,&c.inputs).is_none());
        let Outcome::InParts(Some(rustviz_words::Frequency::Conditional(fork)))=c.outcome.unwrap()
            else {panic!("surviving payload has a conditional destructor")};
        assert_eq!(fork.kind,rustviz_words::ForkKind::Match);
        assert_ne!(fork.along[0],fork.along[1]);
        for target in fork.along {assert!(t.source.forks.incoming[target].contains(&fork.at));}
        crate::drawing::project(t).draw(t).unwrap();
    });
}

#[test]
fn empty_arms_can_enter_the_same_cleanup() {
    in_body("rare/body_selection","shared_target",|t|{
        let at=t.source.insertions[&52];
        assert_eq!(at,t.source.insertions[&54]);
        let sides=[52,54].map(|n|&t.source.ops.cuts.iter().find(|gap|gap.last==n).unwrap().ways);
        assert_eq!([sides[0].len(),sides[1].len()],[1,2]);
        assert!(sides[0].is_subset(sides[1]));
        assert_eq!(t.source.sites[at].jump,None);
        crate::drawing::project(t).draw(t).unwrap();
    });
    in_body("rare/body_selection","adjacent_closing_braces",|t|{
        let at=t.source.insertions[&62];
        assert!(t.graph.nodes[at].row>=63);
        crate::drawing::project(t).draw(t).unwrap();
    });
}

#[test]
fn a_receipt_needs_one_value_on_every_exit_of_the_expression() {
    use rustviz_page::plan::End;
    use rustviz_words::{Certainty,Fact};
    for (name,row,count) in [("vertical",3,2),("horizontal",7,2),("several",15,3)] {
        in_body("rare/evaluated_returns",name,|t|{
            let page=crate::drawing::project(t).draw(t).unwrap();
            let arrows=page.arrows.iter().filter(|a|a.to==End::Caller).collect::<Vec<_>>();
            let [arrow]=arrows[..] else {panic!("{name} has {} receipts",arrows.len())};
            assert_eq!(arrow.from,End::Expression {row,early:false});
            assert_eq!(arrow.mark.causes.len(),count);
            assert_eq!(arrow.via.len(),count);
            assert!(arrow.mark.causes.iter().all(|r|matches!(
                r.data,Fact::Event{when:None,may:Certainty::Certain,..})));
            let points=arrow.mark.causes.iter().map(|r|r.at).collect::<Vec<_>>();
            let op=t.source.sites[points[0]].statement.unwrap();
            assert!(t.exactly_once(op,&points));
            for i in 0..count {
                let mut less=points.clone();
                less.remove(i);
                assert!(!t.exactly_once(op,&less));
                let mut more=points.clone();
                more.push(points[i]);
                assert!(!t.exactly_once(op,&more));
            }
        });
    }
    for (name,expected) in [("other_source",3),("separate",2)] {
        in_body("rare/evaluated_returns",name,|t|{
            let page=crate::drawing::project(t).draw(t).unwrap();
            let arrows=page.arrows.iter().filter(|a|a.to==End::Caller).collect::<Vec<_>>();
            assert_eq!(arrows.len(),expected,"{name}");
            assert!(arrows.iter().all(|a|a.mark.causes.len()==1));
        });
    }
}

#[test]
fn a_use_in_a_selected_operand_is_certain_there() {
    use rustviz_words::{Certainty,Event,Fact};
    for name in ["short","tall"] {
        in_body("rare/selected_operands",name,|t|{
            let page=crate::drawing::project(t).draw(t).unwrap();
            for name in ["a","b"] {
                let col=page.columns.iter().find(|c|t.vars[c.slot].label==name).unwrap();
                let reads=col.dots.iter().flat_map(|m|&m.causes).filter(|r|
                    matches!(&r.data,Fact::Event{what:Event::Inspect{..},..})).collect::<Vec<_>>();
                let [r]=reads[..] else {panic!("{name}: {reads:?}")};
                assert!(matches!(r.data,Fact::Event{when:None,may:Certainty::Certain,..}),"{r:?}");
                assert_eq!(name=="b", !r.arms.is_empty());
            }
        });
    }
    for name in ["guarded","wrapped"] {
        in_body("rare/selected_operands",name,|t|{
            let page=crate::drawing::project(t).draw(t).unwrap();
            for target in ["is_empty","len","capacity"] {
                let words=page.arrows.iter().map(|a|a.mark.text().words()).filter(|s|
                    s.contains(target)).collect::<Vec<_>>();
                assert!(!words.is_empty(),"{target}");
                assert!(words.iter().all(|s|!s.contains(" may ")),"{target}: {words:?}");
            }
        });
    }
}

#[test]
fn guard_after_a_multiline_binding_has_a_choice_for_every_conditional_event() {
    in_body("rare/guard_after_binding","main",|t|{
        let mut n=0;
        let page=crate::drawing::project(t).observed(t,|groups| {
            for group in groups.values() {
                assert!(group.iter().any(|s|!s.pins.is_empty()));
                n+=1;
            }
        }).unwrap();
        assert!(n>1 && !page.arrows.is_empty());
        for dot in page.columns.iter().flat_map(|c|&c.dots) {
            for r in &dot.causes {
                if let rustviz_words::Fact::Event{may,..}=&r.data {
                    if may.possible() {
                        assert!(r.data.forks().next().is_some());
                    }
                }
            }
        }
    });
}

#[test]
fn a_written_guard_operand_inside_an_expansion_has_its_own_spot() {
    use rustviz_words::{Event,Fact,Passage};
    in_body("rv3_call_holder_review","returned_variants",|t| {
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let col=picture.columns.iter().find(|c|c.slot==var(t,"b")).unwrap();
        let mut checked=0;
        for mark in &col.dots {
            for r in &mark.causes {
                let Fact::Event{what:Event::Transfer(Passage::Lend{..}),..}=&r.data else {continue};
                if r.row!=54 {continue}
                assert!(t.source.explicit_input(r.at,r.piece.unwrap()));
                assert!(!r.data.possible());
                assert!(mark.text().words().contains("b is borrowed immutably."));
                checked+=1;
            }
        }
        assert_eq!(checked,1);
    });
}

#[test]
fn the_outcome_of_one_scope_end_includes_both_entrances() {
    use crate::drawing::graph_lines::lines::Falls;
    use rustviz_words::{Event,Fact,ForkKind,ScopeDrop};
    for name in ["success","failure"] {
        in_body("rare/two_ways_out",name,move |t|{
            let page=crate::drawing::project(t).draw(t).unwrap();
            let mut exits=BTreeSet::new();
            let mut endings=vec![];
            for c in &page.columns {
                if t.vars[c.slot].storage!=Storage::Temporary {continue}
                for m in &c.dots {
                    for r in &m.causes {
                        let rustviz_page::plan::Key::Cleanup(i)=r.fact else {continue};
                        let Fact::Event{what:Event::Leaves{then,..},..}=&r.data else {continue};
                        exits.insert(t.cleanup[i].at);
                        if name=="success" {
                            // The two branches have separate dots at
                            // the brace. Each has just its own inputs.
                            match t.cleanup[i].frequency {
                                Frequency::Always=>{
                                    assert!(matches!(then,ScopeDrop::Dropped{..}));
                                    assert_eq!(m.drops(false),(Falls::Always,Falls::Never));
                                }
                                Frequency::Never=>{
                                    let ScopeDrop::Partial{lines}=then else {panic!("{then:?}")};
                                    assert_eq!(lines.as_slice().iter().map(|r|r.number().get()).collect::<Vec<_>>(),[3]);
                                    assert_eq!(m.text().words(),"The temporary Result<String, String> goes out of scope.");
                                    assert_eq!(m.drops(false),(Falls::Never,Falls::Never));
                                }
                                Frequency::Sometimes=>panic!("a single path has a definite outcome"),
                            }
                        } else {
                            // On the shared dot both inputs require
                            // the same proof of the conditional drop.
                            let ScopeDrop::IfPresent(f)=then else {panic!("{name} {then:?}")};
                            assert_eq!(f.kind,ForkKind::If);
                            assert_ne!(f.along[0],f.along[1]);
                            assert_eq!(m.drops(false),(Falls::Sometimes,Falls::Never));
                            endings.push(*f);
                        }
                    }
                }
            }
            assert_eq!(exits.len(),2,"{name}: {exits:?}");
            assert_eq!(endings.len(),if name=="success" {0} else {2});
            assert!(endings.windows(2).all(|w|w[0]==w[1]));
        });
    }
    // Rustc emits no actual drop of the scrutinee if matching
    // removes every possible payload. In particular None needs
    // no drop on the edge bypassing a move out of Some.
    for (name,count,moves) in [("optional",2,1),("either",1,0)] {
        in_body("rare/two_ways_out",name,move |t|{
            let s=t.steps.iter().find(|q|q.invocation().is_some()).unwrap().dest().unwrap();
            let ends=t.cleanup.iter().filter(|c|c.subject().0==s).collect::<Vec<_>>();
            assert_eq!(ends.len(),count);
            assert_eq!(ends.iter().filter(|c|!c.lost.is_empty()).count(),moves);
            assert!(ends.iter().all(|c|c.frequency==Frequency::Never && t.destruction[&c.at].frequency==Frequency::Never));
            let page=crate::drawing::project(t).draw(t).unwrap();
            for m in page.columns.iter().filter(|c|c.slot==s).flat_map(|c|&c.dots) {
                assert_eq!(m.drops(false),(Falls::Never,Falls::Never));
            }
        });
    }
}

#[test]
fn a_return_keeps_its_own_outcome_when_it_shares_the_cleanup() {
    use rustviz_words::{Event,Fact,ScopeDrop};
    for (name,owner) in [("explicit","x"),("residual","b")] {
        in_body("rare/two_ways_out",name,move |t|{
            let page=crate::drawing::project(t).draw(t).unwrap();
            let col=page.columns.iter().find(|c|c.slot==var(t,owner)).unwrap();
            let mut dropped=BTreeSet::new();
            let mut moved=BTreeSet::new();
            for r in col.dots.iter().flat_map(|m|&m.causes) {
                // The actions of each return stay distinct even if
                // one written dot has to describe both outcomes.
                let Fact::Event{what:Event::Leaves{then,..},..}=r.individual.as_deref().unwrap_or(&r.data) else {continue};
                match then {
                    ScopeDrop::Dropped{..}=>{dropped.insert(r.jump);}
                    ScopeDrop::Moved{..}=>{moved.insert(r.jump);}
                    ScopeDrop::IfPresent(_)=>panic!("{name} {r:?}"),
                    ScopeDrop::Partial{..}=>panic!("expected a move of the entire argument"),
                    ScopeDrop::None=>{}
                }
            }
            assert_eq!(dropped.len(),1);
            assert!(!dropped.contains(&None));
            assert!(moved.contains(&None));
            assert_eq!(moved.len(),if name=="residual"{2}else{1});
            assert!(dropped.is_disjoint(&moved));
        });
    }
}

#[test]
fn each_nested_variant_has_its_own_discriminant() {
    use rustviz_words::Frequency as Rate;
    for name in ["nested","overwrite","guarded","carrying","assigned"] {
        in_body("rare/nested_drop_choices",name,move|t|{
            let [end]=t.cleanup.iter().filter(|c|c.tested.len()==2)
                .collect::<Vec<_>>()[..] else {panic!("{name} {:?}",t.cleanup)};
            let replace=matches!(name,"overwrite"|"guarded"|"assigned");
            assert_eq!(t.destruction[&end.at].replaced,replace);
            assert_eq!(end.frequency,Frequency::Always);
            for (s,i,possible) in &end.tested {
                assert_eq!(*i,1);
                assert_eq!(*possible,BTreeSet::from([1]));
                assert!(t.vars[*s].key.contains(&t.vars[end.place].key));
            }
            assert_ne!(end.tested[0].0,end.tested[1].0);
            match end.outcome.unwrap() {
                Outcome::Whole(Some(Rate::Always))=>assert!(replace),
                Outcome::InParts(Some(Rate::Always))=>assert!(!replace),
                answer=>panic!("{name} {answer:?}"),
            }
            crate::drawing::project(t).draw(t).unwrap();
        });
    }
}

#[test]
fn the_surviving_part_carries_its_choice_out_of_the_checker() {
    use rustviz_words::Frequency as Rate;
    for name in ["shared","named","generic","fallible","inner_only","coded","field","alias"] {
        in_body("rare/nested_drop_choices",name,move|t|{
            let depth=if name=="field" {1} else {2};
            let [c]=t.cleanup.iter().filter(|c|c.tested.len()==depth && c.guarded)
                .collect::<Vec<_>>()[..] else {panic!("{name} {:?}",t.cleanup)};
            for (s,i,possible) in &c.tested {
                assert!(possible.len()>1 && possible.contains(i));
                assert!(t.vars[*s].key.contains(&t.vars[c.place].key));
            }
            let Outcome::InParts(Some(Rate::Conditional(fork)))=c.outcome.unwrap()
                else {panic!("{name} {c:?}")};
            assert_ne!(fork.along[0],fork.along[1]);
            for to in fork.along {assert!(t.source.forks.incoming[to].contains(&fork.at));}
            crate::drawing::project(t).draw(t).unwrap();
        });
    }
}

#[test]
fn rejecting_a_guard_does_not_take_the_jump_in_its_body() {
    use rustviz_words::{Event,Fact,ScopeDrop};
    use rustviz_page::plan::Key;
    in_body("inline/loop_lanes_a_temporary_ends_in_the_arms_that_all_leave","next_long",|t|{
        let jumps=t.source.sites.iter().filter_map(|s|s.jump.map(|j|(s.row,j))).collect::<Vec<_>>();
        assert_eq!(jumps.len(),3,"{jumps:?}");
        for at in [(4,Jump::Break),(5,Jump::Continue),(6,Jump::Break)] {
            assert!(jumps.contains(&at),"{jumps:?}");
        }
        let [taken]=t.cleanup.iter().filter(|c|c.jump.is_some_and(|j|t.source.row(j)==4))
            .collect::<Vec<_>>()[..] else {panic!("{:?}",t.cleanup)};
        assert_eq!(taken.frequency,Frequency::Never);
        assert_eq!(taken.lost.len(),1);
        let owner=taken.subject().0;
        let [untaken]=t.cleanup.iter().filter(|c|c.subject().0==owner && c.frequency==Frequency::Always)
            .collect::<Vec<_>>()[..] else {panic!("{:?}",t.cleanup)};
        let exit=untaken.jump.unwrap_or(untaken.at);
        assert_eq!(t.source.sites[exit].jump,Some(Jump::Continue));
        assert_eq!(t.source.row(exit),5);
        let page=crate::drawing::project(t).draw(t).unwrap();
        let column=page.columns.iter().find(|c|c.slot==owner).unwrap();
        let mut seen=BTreeSet::new();
        for (dot,mark) in column.drawn.dots.iter().zip(&column.dots) {
            for r in &mark.causes {
                let Key::Cleanup(_)=r.fact else {continue};
                let Fact::Event{what:Event::Leaves{then,..},..}=&r.data else {continue};
                // A shared cleanup retains the original closing brace
                // as evidence. Its mark is on the jump that entered it.
                let line=t.printed(dot.row).unwrap().number().get();
                assert_eq!(dot.row,t.source.row(r.jump.unwrap_or(r.at)));
                match then {
                    ScopeDrop::Dropped{..}=>assert_eq!(line,5),
                    ScopeDrop::Partial{lines}=>{
                        assert_eq!(line,4);
                        assert_eq!(lines.as_slice().iter().map(|r|r.number().get()).collect::<Vec<_>>(),[4]);
                        assert!(!t.consumes(owner,&taken.lost[0]));
                        assert!(!mark.text().words().contains("Its Option"));
                    }
                    other=>panic!("{line} {other:?}"),
                }
                seen.insert(line);
            }
        }
        assert_eq!(seen,BTreeSet::from([4,5]));
    });
}

#[test]
fn every_guarded_transfer_has_just_one_selected_entrance() {
    use Jump::{Break,Continue,Return};
    for (name,expected) in [
        ("borrowed",vec![(6,Break),(7,Continue),(8,Break)]),
        ("forward",vec![(16,Return),(17,Continue),(18,Return)]),
        ("outer",vec![(26,Break),(27,Continue),(28,Break)]),
        ("alternative",vec![(36,Break),(37,Continue),(38,Break)]),
        ("bare",vec![(46,Return),(47,Continue),(48,Break)]),
        ("braced",vec![(55,Return),(56,Continue),(57,Break)]),
        ("single",vec![(63,Break),(63,Continue),(63,Break)]),
        ("earlier",vec![(69,Return),(69,Break),(70,Continue),(71,Return)]),
    ] {
        in_body("rare/guard_exit_selection",name,move|t|{
            let mut exits=t.source.sites.iter().filter_map(|s|s.jump.map(|j|(s.span.lo(),s.row,j))).collect::<Vec<_>>();
            exits.sort_by_key(|e|e.0);
            assert!(exits.windows(2).all(|pair|pair[0].0!=pair[1].0));
            assert_eq!(exits.into_iter().map(|(_,n,j)|(n,j)).collect::<Vec<_>>(),expected,"{name}");
            crate::drawing::project(t).draw(t).unwrap();
        });
    }
}

#[test]
fn replacing_a_reference_starts_a_new_stretch_after_the_last_use() {
    for (name,ranges) in [
        ("reused",vec![(2,3),(5,6)]),
        ("fresh",vec![(9,10),(12,13)]),
        ("live",vec![(16,18),(20,21)]),
        ("never_read",vec![(49,50)]),
    ] {
        in_body("rare/reference_rebindings",name,move|t|{
            let r=var(t,"r");
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let column=pic.columns.iter().find(|c|c.slot==r).unwrap();
            let mut seen=BTreeSet::new();
            for p in &column.strand {
                for y in p.above..p.below {
                    assert!(seen.insert(y),"{name} duplicate at {y}");
                }
            }
            assert_eq!(seen,ranges.into_iter().flat_map(|(x,y)|x..y).collect(),"{name}");
            for i in column.drawn.pieces.iter().filter(|p|p.state!=crate::drawing::graph_lines::lines::State::NOTHING).flat_map(|p|&p.edges) {
                if *i<t.graph.edges.len() {
                    let at=t.graph.edges[*i].to;
                    let a=t.state(r,At::Along(*i));
                    assert!(t.flow.local_live(r,at) || !a.limits.is_empty(),"{name} at {at}");
                }
            }
        });
    }
}

#[test]
fn the_indexing_loan_and_the_replaced_reference_end_in_different_places() {
    use crate::drawing::{End,Key};
    use rustviz_words::{Fact,Event,Passage,ForkKind};
    in_body("field_until_new_target","main",|t|{
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let tracks=var(t,"tracks");
        let best=var(t,"best");
        let owner=pic.columns.iter().find(|c|c.slot==tracks).unwrap();
        let mut direct=vec![];
        let mut branch=vec![];
        for dot in &owner.dots {
            for r in &dot.causes {
                let Key::End(i)=r.fact else {continue};
                let end=&t.relations.ends[i];
                if t.source.row(end.at)!=23 {continue}
                let active=t.graph.nodes[end.at].after.iter().filter(|&&e|
                    t.flow.loans(At::Along(e)).iter().any(|x|x.id==end.loan)).count();
                let Fact::Event{what,..}=&r.data else {panic!("{r:?}")};
                // Only the old loan through best survives the other
                // edge. Its choice belongs to the arrow and both dots.
                assert_eq!(r.data.possible(),active!=0);
                if active==0 {
                    assert!(matches!(what,Event::End{..}));
                    assert_eq!(r.row,23);
                    direct.push(end.loan);
                } else {
                    assert!(matches!(what,Event::Transfer(Passage::Back{..})));
                    assert_eq!(active,1);
                    assert_eq!(r.row,24);
                    branch.push(end.loan);
                    let [arrow]=pic.arrows.iter().filter(|a|a.mark.causes.contains(r))
                        .collect::<Vec<_>>()[..] else {panic!("{r:?}")};
                    let (End::Dot(x,u),End::Dot(y,v))=(arrow.from,arrow.to) else {panic!()};
                    let holder=&pic.columns[x];
                    assert_eq!(holder.slot,best);
                    assert_eq!(pic.columns[y].slot,tracks);
                    assert_eq!(pic.columns[y].drawn.dots[v].row,24);
                    assert_eq!(holder.drawn.dots[u].row,23);
                    let other=holder.dots[u].causes.iter().find(|q|q.site==r.site).unwrap();
                    let Some(fork)=other.data.forks().next() else {panic!("{other:?}")};
                    assert_eq!(r.data.forks().next(),Some(fork));
                    assert_eq!(fork.kind,ForkKind::If);
                    assert_eq!(fork.at,t.graph.at(end.at).block.as_u32() as usize);
                    assert!(holder.drawn.pieces.iter().all(|p|!p.edges.contains(&r.way.unwrap())));
                }
            }
        }
        assert_eq!(direct.len(),1);
        assert_eq!(branch.len(),1);
        assert_ne!(direct,branch);
    });
}

#[test]
fn the_last_read_of_a_field_and_the_drop_of_its_owner_are_distinct() {
    for (name,row,first,needed,borrowed) in [
        ("sibling",58,57,false,false),
        ("used_in_drop",67,66,true,true),
        ("after_copy",72,71,false,true),
        ("after_copy",73,71,false,false),
    ] {
        in_body("rare/reference_rebindings",name,move|t| {
            let s=var(t,"h.r");
            let a=var(t,"a");
            let at=t.source.insertions[&row];
            assert!(t.flow.local_live(s,at),"owner {name}");
            assert_eq!(t.live(s,at),needed,"field {name}");
            assert_eq!(!t.state(a,At::Before(at)).limits.is_empty(),borrowed,"lender {name}");
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let col=pic.columns.iter().find(|c|c.slot==s).unwrap();
            assert!(col.strand.iter().any(|p|p.above<first && p.below>=first),"{name}");
            assert_eq!(col.strand.iter().any(|p|p.above<row && p.below>=row),needed,
                "{name} {row}: {:?}",col.strand);
        });
    }
}

#[test]
fn a_branch_cannot_supply_a_reference_retired_on_its_sibling() {
    use rustviz_words::Stretch;
    in_body("else_if_condition_row_1380","repro",|t| {
        let s=var(t,"r");
        let here=t.source.insertions[&11];
        assert!(!t.flow.local_live(s,here));
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let col=pic.columns.iter().find(|c|c.slot==s).unwrap();
        assert!(col.strand.iter().any(|p|p.above==9 && p.below==10 && matches!(p.line.stretch,Stretch::Here(_))));
        assert!(col.lines.iter().flatten().any(|m|matches!(m.stretch,Stretch::Elsewhere)));
        assert!(!col.strand.iter().any(|p|p.points.iter().any(|&x|t.graph.point(x)==here) &&
            matches!(p.line.stretch,Stretch::Here(_))));
        assert!(col.drawn.dots.iter().any(|d|d.row==11));
    });
}

#[test]
fn each_strand_and_the_store_show_both_lenders_of_one_call() {
    with("book/c10_07_longest_inner_scope",|t|{
        let s=var(t,"result");
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let col=picture.columns.iter().find(|c|c.slot==s).unwrap();
        let expected="result holds an immutable reference that borrows string1 and string2.";
        assert!(col.lines.iter().flatten().any(|l|l.mark().text().words()==expected));
        assert!(col.strand.iter().any(|p|p.line.mark().text().words()==expected));
        assert!(col.dots.iter().any(|m|m.text().words()==
            "result is assigned an immutable reference that borrows string1 and string2."));
    });
}

#[test]
fn a_move_out_of_a_guarded_payload_names_its_recipient() {
    in_body("inline/scope_conditions_a_guard_can_leave_the_payload_in_place","f",|t|{
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let dot=picture.columns.iter().filter(|c|t.vars[c.slot].label=="s")
            .flat_map(|c|&c.dots).map(|m|m.text().words())
            .find(|s|s.contains("The value inside Some moves into s.")).unwrap();
        assert!(dot.contains("len borrows s immutably until it returns."));
    });
}

#[test]
fn each_call_still_supplies_its_own_result_after_a_shared_store() {
    in_body("rare/receipts_on_each_way","take",|t|{
        use crate::drawing::End;
        let s=var(t,"row.name");
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let dst=picture.columns.iter().position(|c|c.slot==s).unwrap();
        let mut names=BTreeSet::new();
        for a in &picture.arrows {
            if let (End::Call(n),End::Dot(c,_))=(a.from,a.to) {
                if c!=dst {continue}
                let f=&t.steps[n].call.as_ref().unwrap().name;
                // Reaching either call supplies that result. Only
                // the common receipt has a choice between suppliers.
                let expected=format!("{f} moves a String into row.name.");
                assert!(!a.mark.causes.is_empty());
                assert!(a.mark.causes.iter().all(|r|!r.data.possible() &&
                    matches!(r.spot,rustviz_page::plan::Spot::Departure {at,..} if at==n)));
                assert_eq!(a.mark.text().words(),expected);
                names.insert(f.as_str());
            }
        }
        assert_eq!(names,BTreeSet::from(["left","right"]));
        assert!(picture.columns[dst].dots.iter().any(|m| {
            let text=m.text().words();
            // The separate arrows identify their calls. The common
            // receipt sees just one output on each path.
            text=="left may move a String into row.name. right may move a String into row.name."
        }));
        let tail=picture.columns.iter().find(|c|c.slot==var(t,"row.tail")).unwrap();
        assert!(tail.dots.iter().any(|d|d.text().words()=="row.tail is assigned an immutable reference to a string literal."));
    });
}

#[test]
fn a_literal_can_reach_the_same_field_as_a_call_result() {
    in_body("rare/receipts_on_each_way","literal",|t|{
        let s=var(t,"row.tail");
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let tail=picture.columns.iter().find(|c|c.slot==s).unwrap();
        assert!(tail.dots.iter().any(|d|{
            let text=d.text().words();
            text.contains("row.tail may be assigned an immutable reference to a string literal.") &&
                text.contains("row.tail may be assigned an immutable reference that borrows x.")
        }));
        for l in tail.lines.iter().flatten().chain(tail.strand.iter().map(|s|&s.line)) {
            assert!(!l.mark().text().words().contains("that borrows x"));
        }
    });
}

#[test]
fn closure_border_uses_the_declared_body_and_the_captured_places() {
    for (fixture,words) in [
        ("book/c13_03_fnmut_counter",
            "The body of the closure inc. inc captures count by mutable reference."),
        ("book/c13_06_iter_map_collect","The body of the closure passed to map."),
        ("rare/captured_referent",
            "The body of the closure edit. edit captures what r points to by mutable reference."),
        ("no_crash/macro_made_closure",
            "The body of the closure f. f captures s by value, so s moves into f."),
        ("closure_move_multi",
            "The body of the closure f. f captures s by value, so s moves into f. f captures t by value, so t moves into f."),
    ] {
        in_body(fixture,"main::{closure#0}",move |t| {
            let mark=crate::drawing::closure_frame(t).unwrap().unwrap().mark;
            assert_eq!(mark.text().words(),words);
            assert_eq!(mark.causes.len(),mark.text().bullets().len());
            for c in &mark.causes {assert!(c.site.piece.is_some(),"{fixture}")};
        });
    }
}

#[test]
fn two_writes_through_one_fixed_capture_have_their_own_places_and_pieces() {
    in_body("rare/exclusive_capture_fields","main::{closure#0}",|t| {
        let mark=crate::drawing::closure_frame(t).unwrap().unwrap().mark;
        assert_eq!(mark.text().words(),
            "The body of the closure edit. edit captures what h.left points to by mutable reference. edit captures what h.right points to by mutable reference.");
        let pieces=mark.causes.iter().map(|c|c.site.piece.unwrap()).collect::<Vec<_>>();
        let bullets=mark.text().bullets();
        assert_eq!(bullets.len(),3);
        assert_eq!(pieces.len(),3);
        assert_ne!(pieces[1],pieces[2]);
        assert_ne!(bullets[1].inputs,bullets[2].inputs);
    })
}

#[test]
fn the_guard_reads_its_provisional_binding_before_the_arm_takes_the_value() {
    let path="inline/scope_conditions_a_guard_can_leave_the_payload_in_place";
    in_body(path,"f",|t| {
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let column=picture.columns.iter().find(|c|c.slot==var(t,"s")).unwrap();
        let dot=column.dots.iter().find(|m|m.text().words().contains("is_empty")).unwrap();
        let caption=dot.text();
        let bullets=caption.bullets();
        assert_eq!(bullets.len(),5);
        // rustc accepts a read of the whole o here and rejects moving
        // the guarded s (E0507). The arm owns s only after this test.
        assert_eq!(bullets[0].text,"Until the guard is done, you can only read s or borrow it immutably.");
        assert_eq!(bullets[1].text,"is_empty borrows s immutably until it returns.");
        assert_eq!(bullets[2].text,"The value inside Some moves into s.");
        assert_eq!(bullets[3].text,"len borrows s immutably until it returns.");
        assert_eq!(bullets[4].text,"s goes out of scope. The String it owns is dropped here.");
        let program=include_str!("../../../tests/inline/scope_conditions_a_guard_can_leave_the_payload_in_place.rs");
        let mut written=dot.causes.iter().map(|r|{
            let p=r.site.piece.unwrap();
            &program[p.0..p.1]
        }).collect::<Vec<_>>();
        // In borrowck's record, matching tentatively comes before the
        // guard and taking the String for the arm only comes after it.
        assert!(written.contains(&"Some(s)"));
        assert!(written.contains(&"s.is_empty()"));
        assert!(written.contains(&"s.len()"));
        let issue=dot.causes.iter().position(|r| matches!(r.fact,crate::drawing::Key::Issue(_))).unwrap();
        assert_eq!(written[issue],"s");
        written.dedup();
        assert_ne!(written[0],"Some(s)");
    });
}

#[test]
fn both_breaks_end_the_scope_but_only_one_drops_the_value() {
    with("loop_break_several_locals",|t| {
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let program=include_str!("../../../tests/loop_break_several_locals.rs");
        for name in ["k","j"] {
            let column=picture.columns.iter().find(|c|c.slot==var(t,name)).unwrap();
            let movement=format!("{name} may move into r.");
            let dot=column.dots.iter().find(|m|m.text().words().contains(&movement)).unwrap();
            assert!(picture.arrows.iter().any(|a|a.mark.text().words()==movement));
            let bullets=dot.text().bullets();
            // Both breaks run StorageDead. Only the one which did
            // not move this local into r still drops its value.
            assert_eq!(bullets.len(),2,"{name}: {bullets:?}");
            assert_eq!(bullets[0].text,movement);
            assert_eq!(bullets[1].text,
                format!("{name} goes out of scope. If it still owns a String, that is dropped here."));
            assert_eq!(bullets[0].inputs,[0]);
            let mut inputs=bullets[1].inputs.clone();
            inputs.sort_unstable();
            assert_eq!(inputs,[1,2,3,4]);
            assert_eq!(dot.drops(false).0,crate::drawing::graph_lines::lines::Falls::Sometimes);
            let mut decisions=BTreeSet::new();
            for r in dot.causes.iter().filter(|r|r.jump.is_some()) {
                let rustviz_words::Fact::Event {what:rustviz_words::Event::Leaves{
                    then:rustviz_words::ScopeDrop::IfPresent(f),..},may,..}=&r.data else {panic!("{r:?}")};
                assert!(!may.possible());
                decisions.insert((f.at,f.along));
            }
            assert_eq!(decisions.len(),1);
            let mut jumps=dot.causes.iter().filter_map(|r| {
                let p=r.site.piece.unwrap();
                let text=&program[p.0..p.1];
                text.starts_with("break ").then_some(text)
            }).collect::<Vec<_>>();
            jumps.sort();
            assert_eq!(jumps,["break j","break j","break k","break k"]);
        }
    });
}

#[test]
fn a_parenthesized_deref_names_the_operator_on_its_sign() {
    in_body("no_crash/arrows_many_on_a_line", "main", |t| {
        let source = include_str!("../../../tests/no_crash/arrows_many_on_a_line.rs");
        let calls: Vec<_> = t.steps.iter().filter_map(|s| s.invocation()).filter(|c| {
            let Some(e) = t.source.piece(c.expression, false) else { return false };
            &source[e.0..e.1] == "(*temp().0)"
        }).collect();
        assert_eq!(calls.len(), 1);
        let (name, token) = calls[0].spelling();
        let p = t.source.piece(token, false).unwrap();
        assert_eq!(name, "*");
        assert_eq!(&source[p.0..p.1], "*");
    });
}

#[test]
fn the_sign_of_a_nested_operator_skips_comments_and_parens() {
    with("rare/grouped_operators", |t| {
        let code = include_str!("../../../tests/rare/grouped_operators.rs");
        let mut signs = Vec::new();
        for op in t.steps.iter().filter_map(|s| s.invocation()) {
            let (name, token) = op.spelling();
            if !matches!(name, "*" | "-" | "!") {continue}
            let p = t.source.piece(token, false).unwrap();
            assert_eq!(&code[p.0..p.1], name);
            signs.push((p.0,name));
        }
        signs.sort();
        let at = |s:&str| code.find(s).unwrap();
        assert_eq!(signs, [
            (at("* /* * */ s"),"*"),
            (at("- /* - */ n"),"-"),
            (at("!(-m)"),"!"),
            (at("-m)"),"-"),
        ]);
    });
}

#[test]
fn an_intact_enum_field_is_one_value_on_the_selected_exit() {
    use rustviz_words::Frequency as Rate;
    for (name,blocks) in [("field",1),("capture::{closure#0}",1),("two_parts::{closure#0}",2),
                          ("separate::{closure#0}",1),("nested::{closure#0}",1)] {
        in_body("rare/intact_drop_fields",name,move|t|{
            let glue=t.cleanup.iter().filter(|c|c.intact.is_some()).collect::<Vec<_>>();
            assert_eq!(glue.len(),blocks,"{name} {:?}",t.cleanup);
            let s=glue[0].intact.unwrap();
            let member=&t.vars[s];
            assert!(serde_json::to_value(&member.ty.spelling).unwrap().as_str().unwrap().starts_with("Option"),"{name} {member:?}");
            assert_ne!(s,member.root());
            assert_eq!(glue.iter().filter(|c|c.member).count(),1);
            for c in glue {
                assert_eq!(c.intact,Some(s));
                assert!(c.jump.is_some() && c.in_parts);
                assert_eq!(c.frequency,Frequency::Sometimes);
                assert!(c.tested.iter().any(|(prefix,_,tags)|*prefix==s && tags.len()==2));
                assert!(t.destruction[&c.at].parts.contains_key(&c.place));
                assert!(member.key.contains(&t.vars[c.place].key));
                assert!(!c.inputs.is_empty());
                for &at in &c.inputs {assert!(t.flow.certainty(&t.graph,s,at).whole());}
                match c.outcome.unwrap() {
                    Outcome::InParts(Some(Rate::Always))=>assert!(c.member),
                    Outcome::InParts(None)=>assert!(!c.member),
                    other=>panic!("{name} {other:?}"),
                }
            }
            crate::drawing::project(t).draw(t).unwrap();
        });
    }
}

#[test]
fn an_untested_replacement_and_a_known_variant_part_at_a_written_fork() {
    use rustviz_words::{ForkKind,Frequency as Rate};
    for name in ["mixed","guarded"] {
        in_body("rare/intact_drop_fields",name,move|t|{
            let [c]=t.cleanup.iter().filter(|c|c.jump.is_none() && c.guarded && c.member &&
                c.tested.len()==2).collect::<Vec<_>>()[..] else {panic!("{name} {:?}",t.cleanup)};
            assert!(c.intact.is_none());
            let Outcome::InParts(Some(Rate::Conditional(f)))=c.outcome.unwrap()
                else {panic!("{name} {c:?}")};
            assert!(matches!(f.kind,ForkKind::If|ForkKind::Guard|ForkKind::Match),"{f:?}");
            assert_ne!(f.along[0],f.along[1]);
            for to in f.along {assert!(t.source.forks.incoming[to].contains(&f.at));}
            crate::drawing::project(t).draw(t).unwrap();
        });
    }
}

#[test]
fn the_known_arm_keeps_only_its_surviving_field() {
    use rustviz_words::Frequency as Rate;
    in_body("rare/intact_drop_fields","selected",|t|{
        let item=var(t,"item");
        let [c]=t.cleanup.iter().filter(|c|c.jump.is_none() && c.subject().0==item && c.member)
            .collect::<Vec<_>>()[..] else {panic!("{:?}",t.cleanup)};
        assert_eq!(c.variants,Some(BTreeSet::from([0])));
        assert!(c.intact.is_none());
        assert!(matches!(c.outcome,Ok(Outcome::InParts(Some(Rate::Always)))));
        assert_eq!(t.vars[c.place].key.projection,[Part::Downcast(0),Part::Field(1)]);
        crate::drawing::project(t).draw(t).unwrap();
    });
}

#[test]
fn a_certain_move_of_one_field_proves_loss_of_the_whole() {
    use rustviz_words::{Stretch, State};
    for (file, root, member, rows) in [
        ("or_pattern_nested_let","t","t.0",vec![3]),
        ("box_payload_whole_move_898","b1","b1.0",vec![12,13]),
    ] {
        in_body(file,"main",|t| {
            let picture=crate::drawing::project(t).draw(t).unwrap();
            let c=picture.columns.iter().find(|c|c.slot==var(t,root)).unwrap();
            let mut cases=0;
            for line in c.lines.iter().flatten() {
                let Stretch::Here(State::Moved {first:rustviz_words::MovedParts{what,lines},may,whole,also,..})=&line.stretch else {continue};
                let evidence=t.state(c.slot,line.point());
                if !evidence.lost.iter().any(|m|m.place==var(t,member)) ||
                    !evidence.lost.iter().any(|m|m.place!=var(t,member)) {continue}
                assert!(also.is_empty() && !may.possible());
                assert_eq!(whole.as_ref(),Some(&t.vars[c.slot].name));
                assert_eq!(what.as_slice(),&[t.vars[var(t,member)].name.clone()]);
                assert_eq!(lines.as_slice().iter().map(|r|r.number().get()).collect::<Vec<_>>(),rows);
                cases+=1;
            }
            assert!(cases>0,"{file}");
        });
    }
}

#[test]
fn definite_parts_keep_their_own_sets_of_lines() {
    use rustviz_words::{Stretch,State};
    in_body("rare/mixed_move_lines","different",|t| {
        let picture=crate::drawing::project(t).draw(t).unwrap();
        let column=picture.columns.iter().find(|c|c.slot==var(t,"t")).unwrap();
        let mut seen=false;
        for line in column.lines.iter().flatten() {
            if t.state(column.slot,line.point()).lost.len()!=3 {continue}
            let Stretch::Here(State::Moved{first,also,may,whole,..})=&line.stretch else {continue};
            assert!(!may.possible());
            assert_eq!(whole.as_ref(),Some(&t.vars[column.slot].name));
            assert_eq!(first.what.as_slice(),&[t.vars[var(t,"t.0")].name.clone()]);
            assert_eq!(first.lines.as_slice()[0].number().get(),2);
            assert_eq!(first.lines.as_slice().len(),1);
            assert_eq!(also.len(),1);
            assert_eq!(also[0].what.as_slice(),&[t.vars[var(t,"t.1.1")].name.clone()]);
            assert_eq!(also[0].lines.as_slice().iter().map(|r|r.number().get()).collect::<Vec<_>>(),[4,6]);
            assert_eq!(line.mark().text().len(),2);
            seen=true;
        }
        assert!(seen);
    });
}

#[test]
fn moving_an_enum_does_not_establish_a_move_from_one_variant() {
    use rustviz_words::{Stretch,State};
    for (body, count) in [("variants",2),("sibling",3)] {
        in_body("rare/mixed_move_lines",body,move|t| {
            let picture=crate::drawing::project(t).draw(t).unwrap();
            let column=picture.columns.iter().find(|c|c.slot==var(t,"t")).unwrap();
            let mut seen=false;
            for line in column.lines.iter().flatten() {
                if t.state(column.slot,line.point()).lost.len()!=count {continue}
                let Stretch::Here(State::Moved{may,whole,first,also,..})=&line.stretch else {continue};
                assert_eq!(whole.as_ref(),Some(&t.vars[column.slot].name));
                assert_eq!(may.possible(),body=="variants");
                assert!(also.is_empty());
                if body=="sibling" {
                    assert_eq!(first.what.as_slice(),&[t.vars[var(t,"t.1")].name.clone()]);
                    assert_eq!(first.lines.as_slice().iter().map(|r|r.number().get()).collect::<Vec<_>>(),[20]);
                }
                seen=true;
            }
            assert!(seen,"{body}");
        });
    }
}

#[test]
fn the_old_element_and_its_replacement_share_the_indexed_column() {
    use crate::drawing::{project, End, What};
    use rustviz_page::graph_lines::lines::Falls;
    use rustviz_words::{Destruction, Event, Fact, Frequency};
    with("assign_unmodelled_place", |t| {
        let (v, c) = (var(t, "v"), var(t, "c"));
        let p = project(t).draw(t).unwrap();
        let event = p.arrows.iter().find(|a| a.what == What::Move &&
            matches!(a.from, End::Dot(i, _) if p.columns[i].slot == c)).unwrap();
        let End::Dot(i, j) = event.to else { panic!("missing recipient") };
        let col = &p.columns[i];
        assert_eq!(col.slot, v);
        let dot = &col.dots[j];
        assert_eq!(dot.drops(false), (Falls::Always, Falls::Never));
        let (at, old) = dot.causes.iter().find_map(|r| match &r.data {
            Fact::Event { what: Event::Destruction(Destruction::Old {
                of, frequency: Frequency::Always, ..
            }), .. } => Some((r.at, of)),
            _ => None,
        }).unwrap();
        let s = t.destruction[&at].place;
        assert_eq!(old.place, Some(t.vars[s].key.source()));
        assert_eq!(old.text, "v[0]");
        assert_ne!(s, v);
        assert_eq!(t.vars[s].written, Some(v));
        let [edge] = t.graph.nodes[at].after[..] else { panic!("replacement exit") };
        assert_eq!(t.steps[t.graph.edges[edge].to].dest(), Some(s));
        assert!(!p.columns.iter().any(|x| x.slot == s || x.slot == t.vars[s].root()));
        assert_eq!(event.mark.text().words(), "c moves into v[0].");
        // rustc obtains the destination by IndexMut before dropping
        // its old value, then moves the replacement into that place.
        let borrow=dot.causes.iter().find(|r|matches!(r.data,Fact::Event {
            what:Event::Transfer(rustviz_words::Passage::Lend {..}),..
        })).unwrap();
        assert!(t.flow.loans(At::Before(at)).iter().any(|l|t.steps[borrow.at].loan==Some(l.id)));
        assert_eq!(dot.text().words(), "[] borrows v mutably. The String that v[0] owned is dropped here. c moves into v[0]. The mutable borrow of v ends here.");
    });
}

#[test]
fn two_subscripts_on_one_row_have_different_addresses_and_old_values() {
    use rustviz_words::{Destruction, Event, Fact};
    in_body("inline/indexed_places_replacement_distinguishes_the_two_inputs_on_a_row", "f", |t| {
        let p = crate::drawing::project(t).draw(t).unwrap();
        let col = p.columns.iter().find(|c| c.slot == var(t, "xs")).unwrap();
        let mut writes = col.dots.iter().flat_map(|d| &d.causes).filter_map(|r| {
            let Fact::Event { what: Event::Destruction(Destruction::Old { of, .. }), .. } = &r.data
                else { return None; };
            Some((r.piece.unwrap(), of))
        }).collect::<Vec<_>>();
        writes.sort_by_key(|&(piece, _)| piece);
        let [(first, one), (second, two)] = writes[..] else { panic!("{writes:?}") };
        assert!(first.1 < second.0);
        assert_ne!(one.place, two.place);
        assert_eq!((one.text.as_str(), two.text.as_str()), ("xs[0]", "xs[1]"));
    });
}

#[test]
fn a_call_that_can_choose_either_input_gets_its_own_destination() {
    use crate::drawing::{project, End, What};
    in_body("inline/drop_order_a_returned_reference_does_not_identify_either_argument", "f", |t| {
        let p = project(t).draw(t).unwrap();
        let next = var(t, "next");
        let event = p.arrows.iter().find(|a| a.what == What::Move &&
            matches!(a.from, End::Dot(i, _) if p.columns[i].slot == next)).unwrap();
        let End::Dot(i, j) = event.to else { panic!("missing recipient") };
        let col = &p.columns[i];
        let v = &t.vars[col.slot];
        assert_eq!(v.storage, Storage::Indirect);
        assert!(v.written.is_none());
        assert_eq!(col.header.text().words(), "choose(c, d, yes).1 can’t be moved out through choose(c, d, yes).");
        assert!(col.lines.iter().all(Vec::is_empty));
        assert_eq!(col.dots[j].text().words(), "The String that choose(c, d, yes).1 owned is dropped here. next moves into choose(c, d, yes).1.");
    });
}

#[test]
fn forwarding_an_aggregate_does_not_make_a_field_supplier_its_producer() {
    use crate::drawing::{project, End};
    in_body("inline/arm_occurrences_temporary_end_follows_success", "check_both", |t| {
        let p = project(t).draw(t).unwrap();
        let made = t.steps.iter().position(|s| s.call.as_ref().is_some_and(|f| f.name.ends_with("from"))).unwrap();
        let Some(Sink::Component { at, of }) = t.routes.result(made) else { panic!("lost aggregate") };
        assert_eq!(t.steps[at].dest(), Some(of));
        let arrow = p.arrows.iter().find(|a| a.from == End::Call(made)).unwrap();
        let End::Dot(i, j) = arrow.to else { panic!("lost assignment") };
        assert_eq!(p.columns[i].slot, of);
        assert_eq!(arrow.mark.text().words(), "String::from moves a String into the new Option.");
        assert_eq!(p.columns[i].dots[j].text().words(), "The Option that what a.borrow_mut() points to owned is dropped here. What a.borrow_mut() points to is assigned an Option.");
    });
}

#[test]
fn a_fresh_address_of_one_static_keeps_the_name_of_the_item() {
    with("static_column",|t| {
        for label in ["COUNT","ORIGIN"] {
            let items=t.vars.iter().filter(|v|v.static_item() && v.label==label).collect::<Vec<_>>();
            assert_eq!(items.len(),2);
            assert_eq!(items[0].static_def,items[1].static_def);
            assert_ne!(items[0].key,items[1].key);
            assert!(items.iter().all(|v|v.name.text==label));
        }
        let y=t.vars.iter().find(|v|v.label=="ORIGIN.y").unwrap();
        assert_eq!(y.name.text,"ORIGIN.y");
    });
    with("identity_static_columns",|t| {
        let items=t.vars.iter().filter(|v|v.static_item()).collect::<Vec<_>>();
        assert_eq!(items.len(),2);
        assert_ne!(items[0].static_def,items[1].static_def);
        assert_eq!(items.iter().map(|v|v.name.text.as_str()).collect::<BTreeSet<_>>(),BTreeSet::from(["VALUE","VALUE₂"]));
    });
}

fn lending_at(t:&Table,label:&str,row:usize)->Option<rustviz_words::Lending> {
    use rustviz_words::{State,Stretch};
    let pic=crate::drawing::project(t).draw(t).unwrap();
    let col=pic.columns.iter().find(|c|t.vars[c.slot].name.text==label).expect(label);
    let gap=col.lines.iter().flatten().find(|l|l.site.row==row && matches!(l.stretch,Stretch::Here(_)))
        .unwrap_or_else(||panic!("{label} before L{row}"));
    match &gap.stretch {
        Stretch::Here(State::Lent(detail))=>{
            let st=t.state(col.slot,gap.point());
            assert!(st.shared.is_some() && st.limits.is_empty());
            assert!(st.readable && !st.writable && !st.assignable);
            assert_eq!(detail.loan,rustviz_words::Loan::record(t.vars[col.slot].name.clone(),How::Shared,None));
            assert!(detail.line.is_none());
            Some(detail.clone())
        }
        Stretch::Here(State::Held{..})=>None,
        _=>panic!("{gap:?}"),
    }
}

#[test]
fn the_live_holder_of_a_static_named_on_both_columns() {
    with("identity_static_columns",|t| {
        for (s,h,row) in [("VALUE","reference",5),("VALUE₂","reference₂",10)] {
            let loan=lending_at(t,s,row).unwrap();
            assert!(!loan.may.possible());
            assert_eq!(loan.by.as_slice()[0].0.text,h);
            assert!(lending_at(t,s,row+1).is_none());
        }
    });
    with("rare/static_addresses",|t| {
        let loan=lending_at(t,"COUNT",8).unwrap();
        assert_eq!(loan.by.as_slice()[0].0.text,"b");
        assert!(lending_at(t,"COUNT",7).is_none());
    });
    with("ref_static_lender_mut",|t| {
        assert!(lending_at(t,"COUNTER",9).is_none());
    });
}

#[test]
fn the_opaque_cast_on_a_copied_field_is_the_compiler_operand_type() {
    use rustc_middle::mir::{Operand,ProjectionElem,Rvalue,StatementKind};
    let path=concat!(env!("CARGO_MANIFEST_DIR"),"/tests/no_crash/opaque_match.rs");
    crate::body_failure_tests::with_tcx_as(path,"lib",|tcx| {
        let def=inventory::owners(tcx).into_iter().find(|&d|tcx.def_path_str(d)=="open").unwrap();
        let body=&crate::checker::session::facts(tcx,def).body;
        let t=read(tcx,def);
        let pic=crate::drawing::project(&t).draw(&t).unwrap();
        let col=pic.columns.iter().find(|c|c.slot==var(&t,"n")).unwrap();
        let input=col.dots.iter().flat_map(|d|&d.causes).find_map(|r|r.copied).unwrap();
        let at=t.graph.at(input.at);
        let stmt=&body[at.block].statements[at.statement_index];
        let StatementKind::Assign(pair)=&stmt.kind else {panic!("{stmt:?}")};
        let Rvalue::Use(Operand::Copy(place))=&pair.1 else {panic!("{stmt:?}")};
        let ProjectionElem::OpaqueCast(ty)=place.projection[0] else {panic!("{place:?}")};
        let key=&t.vars[t.operand(input).slot].key;
        assert_eq!(key.local,place.local);
        assert_eq!(ty.to_string(),"std::option::Option<(std::string::String, i32)>");
        let id=format!("{:x}",tcx.type_id_hash(tcx.erase_and_anonymize_regions(ty)));
        assert_eq!(key.projection,[Part::OpaqueCast(id),Part::Downcast(1),Part::Field(0),Part::Field(1)]);
    });
}

#[test]
fn the_input_can_depend_on_the_arm_even_when_the_assignment_cannot() {
    in_body("arm_binding_value_1327","pick",|t| {
        let p=crate::drawing::project(t).draw(t).unwrap();
        let r=p.columns.iter().find(|c|c.slot==var(t,"r8")).unwrap();
        let m=r.dots.iter().find(|m|m.causes.iter().any(|r|r.copied.is_some())).unwrap();
        let copy=m.causes.iter().find_map(|x|x.copied).unwrap();
        assert_eq!(t.operand(copy).slot,var(t,"x8"));
        assert_eq!(m.text().words(),"x8 may be copied into r8. r8 may reborrow what d8 points to immutably.");
    });
    in_body("../../core.artifacts/round5/copies/variants","direct",|t| {
        let p=crate::drawing::project(t).draw(t).unwrap();
        for (name,words) in [
            ("a","a is assigned a u32."),
            ("b","b is assigned a u32."),
            ("d","x may be copied into d. y may be copied into d."),
            ("e","x may be copied into e. e may be assigned a u32."),
        ] {
            let col=p.columns.iter().find(|c|c.slot==var(t,name)).unwrap();
            let m=col.dots.iter().find(|m|m.causes.iter().any(|r|r.copied.is_some())).unwrap();
            assert_eq!(m.text().words(),words);
            if name=="d" || name=="e" {
                assert_eq!(m.causes.len(),2);
                assert!(m.causes.iter().all(|r|r.data.forks().next().is_some()));
            }
        }
    });
}

#[test]
fn a_copy_back_to_a_reference_can_cross_another_assignment() {
    use crate::drawing::Key;
    let src="../../core.artifacts/round5/copies/retained";
    for (body,retained) in [("one",1),("pick",1),("part",1),("changed",0),("changed_address",0)] {
        in_body(src,body,move |t| {
            let pic=crate::drawing::project(t).draw(t).unwrap();
            assert_eq!(t.routes.retained.len(),retained,"{body}");
            for &input in &t.routes.retained {
                assert!(!pic.arrows.iter().flat_map(|a|&a.mark.causes).any(|r|r.fact==Key::Access(input)));
                assert!(pic.columns.iter().flat_map(|c|&c.dots).flat_map(|d|&d.causes).any(|r|r.copied==Some(input)));
            }
            if body=="changed" {
                assert!(pic.arrows.iter().any(|a|a.mark.text().words()=="The old value of r is copied into r."));
            }
        });
    }
}

#[test]
fn both_ends_of_one_delivery_share_one_choice_on_the_same_dot() {
    use rustviz_words::{Event,Fact,Passage,Receipt};
    in_body("reassign_branch_value_1010","keeps",|t|{
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let col=pic.columns.iter().find(|c|c.slot==var(t,"y")).unwrap();
        let dot=col.dots.iter().find(|m|m.text().words().contains("m may move into y.")).unwrap();
        let reasons=dot.causes.iter().filter_map(|r|match &r.data {
            Fact::Event {what:Event::Transfer(Passage::Give {from,..}),may,..} if from.value.text=="y" =>
                Some((r.at,may.witness().unwrap())),
            Fact::Event {what:Event::Store(Receipt::Moved {from,..}),may,..} if from.text=="y" =>
                Some((r.supplier.unwrap(),may.witness().unwrap())),
            _=>None,
        }).collect::<Vec<_>>();
        assert_eq!(reasons.len(),2);
        assert_eq!(reasons[0],reasons[1]);
        let caption=dot.text();
        assert_eq!(caption.len(),3);
        let parts=caption.bullets().into_iter().find(|s|s.text=="y may move into y.").unwrap();
        assert_eq!(parts.inputs.len(),2);
        assert!(!caption.words().contains("y moves into y."));
        let departure=dot.causes.iter().find(|r|r.at==reasons[0].0).unwrap();
        let matches=pic.arrows.iter().filter(|a|
            a.mark.causes.iter().any(|r|r.fact==departure.fact)).collect::<Vec<_>>();
        let [arrow]=matches[..] else {panic!("missing or duplicated delivery")};
        assert_eq!(arrow.from,arrow.to);
        assert_eq!(arrow.mark.text().words(),"y may move into y.");
        let [why]=arrow.mark.causes.as_slice() else {panic!()};
        assert_eq!(why.data.forks().collect::<Vec<_>>(),[reasons[0].1]);
        assert_eq!(why.piece,departure.piece);
    });
    for (body,always,maybe) in [("twice",2,0), ("both",1,0), ("together",0,2), ("twice_one",1,1)] {
        in_body("../../core.artifacts/round5/deliveries/own",body,move |t|{
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let col=pic.columns.iter().find(|c|c.slot==var(t,"y")).unwrap();
            let mut count=(0,0);
            for dot in &col.dots {
                for b in dot.text().bullets() {
                    match b.text.as_str() {
                        "y moves into y."=>count.0+=1,
                        "y may move into y."=>count.1+=1,
                        _=>continue,
                    }
                    assert_eq!(b.inputs.len(),if body=="both" {4} else {2},"{body} {b:?}");
                }
            }
            assert_eq!(count,(always,maybe),"{body}");
        });
    }
}

#[test]
fn a_common_write_can_have_distinct_field_or_copy_inputs() {
    use rustviz_words::{Event,Fact,Passage,Receipt};
    let src="../../core.artifacts/round5/deliveries/structures";
    for body in ["one","split","exact"] {
        in_body(src,body,move |t|{
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let field=pic.columns.iter().find(|c|c.slot==var(t,"p.b")).unwrap();
            let mut moves=vec![];
            let mut arrivals=vec![];
            for r in field.dots.iter().flat_map(|d|&d.causes) {
                match &r.data {
                    Fact::Event {what:Event::Transfer(Passage::Give {from,..}),may,..} if from.value.text=="p.b"=>{
                        assert_eq!(may.possible(),body!="exact");
                        let base=t.source.struct_base_field(r.at,1).unwrap();
                        assert_eq!(r.piece,t.source.piece(base,false));
                        moves.push((r.at,r.piece,*may));
                    }
                    Fact::Event {what:Event::Store(Receipt::Moved {from,..}),may,..} if from.text=="p.b"=>
                        arrivals.push((r.supplier.unwrap(),r.piece,*may)),
                    _=>{}
                }
            }
            assert_eq!(moves.len(),1);
            if body=="one" {assert!(arrivals.is_empty())}
            else {assert_eq!(arrivals,moves)}
        });
    }
    in_body("../../core.artifacts/round5/deliveries/more","copy",|t|{
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let col=pic.columns.iter().find(|c|c.slot==var(t,"y")).unwrap();
        let labels=col.dots.iter().map(|m|m.text().words()).collect::<Vec<_>>();
        assert!(labels.iter().any(|s|s=="y may be copied into y. m may be copied into y."),"{labels:?}");
    });
}

#[test]
fn alternative_suppliers_need_a_choice_with_two_normal_successors() {
    use rustviz_words::{Event,Fact,ForkKind};
    for (body,variable) in [("if_let_ref_default","r2"),("pick","r8")] {
        in_body("arm_binding_value_1327",body,move |t| {
            let slot=var(t,variable);
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let column=pic.columns.iter().find(|c|c.slot==slot).unwrap();
            let mut found=Vec::new();
            for r in column.dots.iter().flat_map(|m|&m.causes) {
                let Fact::Event{what:Event::Store(_),may,..}=&r.data else {continue};
                let fork=may.witness().expect("one of two inputs");
                assert_eq!(fork.kind,ForkKind::If);
                assert_ne!(fork.along[0],fork.along[1]);
                for to in fork.along {
                    assert!(t.graph.edges.iter().any(|e|
                        t.graph.at(e.from).block.index()==fork.at && t.graph.at(e.to).block.index()==to
                    ),"{body} {fork:?}");
                }
                found.push(fork);
            }
            assert_eq!(found.len(),2);
            assert_eq!(found[0].at,found[1].at);
            assert_eq!(found[0].along,[found[1].along[1],found[1].along[0]]);
        });
    }
}

#[test]
fn a_call_carries_the_static_only_on_ways_that_reached_the_borrow() {
    let base="inline/geometry_routes_invalidated_conditional_or_independent_holder";
    for (suffix,possible) in [("",false),("_2",true),("_3",false)] {
        in_body(&format!("{base}{suffix}"),"run",move |t| {
            let loan=lending_at(t,"DATA",4).unwrap();
            assert_eq!(loan.by.as_slice()[0].0.text,"choice");
            assert_eq!(loan.may.possible(),possible);
            if let Some(choice)=loan.may.witness() {
                assert_eq!(choice.kind,rustviz_words::ForkKind::If);
                assert_ne!(choice.along[0],choice.along[1]);
            }
            assert!(lending_at(t,"DATA",7).is_none());
        });
    }
}

#[test]
fn reborrowing_a_shared_field_follows_the_current_holder_across_a_join() {
    in_body("p4_direct_holders","caller_reaches_join",|t| {
        for (row,possible) in [(122,true),(124,false)] {
            let loan=lending_at(t,"pair.0",row).unwrap();
            assert_eq!(loan.by.as_slice()[0].0.text,"r");
            assert_eq!(loan.may.possible(),possible);
            if row==122 {
                assert!(lending_at(t,"pair.0",row+1).is_none());
            } else {
                // Both `pair` (L123) and `r` (L124) have had their last use,
                // so `pair.0` stops at L124 instead of continuing to L125.
                let pic=crate::drawing::project(t).draw(t).unwrap();
                let col=pic.columns.iter().find(|c|t.vars[c.slot].name.text=="pair.0").unwrap();
                assert!(col.lines.iter().flatten().all(|l|l.site.row!=125));
            }
        }
    });
}

#[test]
fn a_mention_can_keep_the_reference_live_without_a_read() {
    in_body("inline/tooltip_static_pointer_and_reborrow_identify_the_static","f",|t| {
        let holder=var(t,"r");
        let at=t.steps.iter().position(|a|a.uses.iter().any(|u|
            u.op==Operation::Mention && t.vars[u.slot].root()==holder)).unwrap();
        assert!(t.live(holder,at));
        let loan=lending_at(t,"GLOBAL",5).unwrap();
        assert!(!loan.may.possible());
        assert_eq!(loan.by.as_slice()[0].0.text,"r");
    });
}

#[test]
fn the_closures_shared_capture_and_its_inner_reborrow_coexist() {
    for (name,outer,inner,row) in [
        ("learner/closures_make_closures","currency","currency₂",5),
        ("learner/threads_scope_move_in_loop","greeting","greeting₂",9),
    ] {
        in_body(name,"main::{closure#0}",move |t| {
            let before=lending_at(t,outer,row-1).unwrap();
            assert_eq!(before.by.as_slice().len(),1);
            let both=lending_at(t,outer,row).unwrap();
            assert!(!both.may.possible());
            assert_eq!(both.by.as_slice().len(),2);
            assert_eq!(both.by.as_slice()[0],before.by.as_slice()[0]);
            assert_eq!(both.by.as_slice()[1].0.text,inner);
        });
    }
}

#[test]
fn projected_iterator_item_and_optional_holder_have_different_certainty() {
    in_body("shapes/v13_s39_big150","Store::cheapest",|t| {
        let current=lending_at(t,"self.items",44).unwrap();
        assert_eq!(current.by.as_slice()[0].0.text,"item");
        assert!(!current.may.possible());
        let last=lending_at(t,"self.items",49).unwrap();
        assert_eq!(last.by.as_slice()[0].0.text,"best");
        let choice=last.may.witness().unwrap();
        assert_eq!(choice.kind,rustviz_words::ForkKind::For);
        assert_ne!(choice.along[0],choice.along[1]);
    });
}

#[test]
fn only_the_projected_field_contributes_its_lenders() {
    for (body,row,by,places,possible) in [
        ("optional_first",10,"choice",&["DATA"][..],true),
        ("different_siblings",18,"choice",&["DATA","OTHER"][..],true),
        ("nested",25,"r",&["DATA"][..],true),
        ("always_second",32,"r",&["DATA"][..],false),
    ] {
        in_body("../../core.artifacts/round4/shared/projections/products",body,move |t| {
            for &place in places {
                let loan=lending_at(t,place,row).unwrap();
                assert_eq!(loan.by.as_slice()[0].0.text,by);
                assert_eq!(loan.may.possible(),possible);
                if let Some(f)=loan.may.witness() {
                    assert_eq!(f.kind,rustviz_words::ForkKind::If);
                    assert_ne!(f.along[0],f.along[1]);
                }
            }
        });
    }
}

fn scope_words(t:&Table,slot:Slot)->Vec<String> {
    let picture=crate::drawing::project(t).draw(t).unwrap();
    let col=picture.columns.iter().find(|c|c.slot==slot).unwrap();
    col.dots.iter().map(|m|m.text().words()).filter(|s|s.contains("out of scope")).collect()
}

#[test]
fn freeing_an_emptied_box_has_no_second_drop_of_the_string() {
    in_body("box_contents_move_string","main",|t| {
        let b=var(t,"b");
        let c=t.cleanup.iter().find(|c|c.place==b).unwrap();
        assert_eq!(c.frequency,Frequency::Always);
        let v=c.contents_of(b).unwrap();
        assert_eq!(v.frequency,Frequency::Never);
        assert_eq!(v.moved.len(),1);
        assert_eq!(v.moved[0].operand,v.slot);
        assert!(matches!(c.outcome,Ok(Outcome::Whole(None))));
        assert_eq!(scope_words(t,b),["b goes out of scope. The value inside b moved on L3, so it owns nothing to drop."]);
    });
}

#[test]
fn distinct_exits_can_free_the_same_allocation_with_or_without_a_value() {
    let controls="../../core.artifacts/round4/box-payload/controls/whole";
    in_body(controls,"early",|t| {
        let mut words=scope_words(t,var(t,"b"));
        words.sort();
        assert_eq!(words,["b goes out of scope. The Box it owns is dropped here.",
            "b goes out of scope. The value inside b moved on L40, so it owns nothing to drop."]);
    });
    in_body(controls,"selected",|t| {
        let b=var(t,"b");
        let c=t.cleanup.iter().find(|c|c.place==b).unwrap();
        assert_eq!(c.frequency,Frequency::Always);
        assert_eq!(c.contents_of(b).unwrap().frequency,Frequency::Sometimes);
        assert!(matches!(c.outcome,Ok(Outcome::Whole(Some(rustviz_words::Frequency::Conditional(_))))));
        assert_eq!(scope_words(t,b),["b goes out of scope. If it still owns a String, that is dropped here."]);
    });
    in_body(controls,"both",|t| {
        assert_eq!(scope_words(t,var(t,"b")),["b goes out of scope. The value inside b moved on L30 or L32, so it owns nothing to drop."]);
    });
    in_body(controls,"refilled",|t| {
        assert_eq!(scope_words(t,var(t,"b")),["b goes out of scope. The Box it owns is dropped here."]);
    });
}

#[test]
fn freeing_a_box_in_a_record_keeps_the_sibling() {
    in_body("../../core.artifacts/round4/box-payload/controls/fields","through_member",|t| {
        assert_eq!(scope_words(t,var(t,"w.inner")),["w goes out of scope. The value inside w.inner moved on L34, so it owns nothing to drop."]);
        assert_eq!(scope_words(t,var(t,"w.other")),["w goes out of scope. The String it owns is dropped here."]);
    });
}

#[test]
fn a_boxed_fields_drop_has_its_own_incoming_state() {
    in_body("drop_exit_sites_1904","boxed",|t| {
        let root=var(t,"p");
        let field=var(t,"p.1");
        let c=t.cleanup.iter().find(|c|c.subject().0==root && c.place==field && c.jump.is_none()).unwrap();
        let d=&t.destruction[&c.at];
        assert_eq!(d.destructors[&root].frequency,Frequency::Always);
        assert_eq!(d.parts[&field].frequency,Frequency::Sometimes);
        assert_eq!(c.frequency,Frequency::Sometimes);
        assert!(c.member && c.in_parts);
        assert!(c.inputs.iter().any(|&at|{
            let v=t.flow.certainty(&t.graph,field,at);
            v.present && v.absent
        }));
        let words=scope_words(t,field);
        assert_eq!(words.len(),2);
        assert!(words.contains(&"p goes out of scope. The String it owns is dropped here.".into()));
        assert!(words.contains(&"p goes out of scope. If it still owns a String, that is dropped here.".into()));
        assert!(scope_words(t,var(t,"p.0")).contains(&"p goes out of scope.".into()));
    });
}

#[test]
fn only_the_remainder_is_certain_after_an_alternative_field_move() {
    in_body("or_pattern_tuple_scrutinee","one_arm",|t| {
        let c=t.cleanup.iter().find(|c|c.in_parts && c.member).unwrap();
        let (s,rate)=c.member_value();
        assert_eq!(t.destruction[&c.at].parts[&s].frequency,Frequency::Always);
        assert_eq!(rate,Frequency::Sometimes);
        assert!(t.value_choice(s,&c.inputs).is_some());
        assert_eq!(scope_words(t,c.subject().0),["The temporary (String, String) goes out of scope. The String it owns is dropped here."]);
    });
}

#[test]
fn the_two_fields_of_a_boxed_record_have_their_own_drop_flags() {
    let controls="../../core.artifacts/round4/box-payload/controls/fields";
    in_body(controls,"conditional_member",|t| {
        let b=var(t,"b");
        let name=var(t,"b.name");
        let tag=var(t,"b.tag");
        assert!(t.cleanup.iter().any(|c|c.place==b && c.frequency==Frequency::Always
            && matches!(c.outcome,Ok(Outcome::InParts(None)))));
        assert!(t.cleanup.iter().any(|c|c.place==name &&
            matches!(c.outcome,Ok(Outcome::InParts(Some(rustviz_words::Frequency::Conditional(_)))))));
        assert_eq!(scope_words(t,b),["b goes out of scope."]);
        assert_eq!(scope_words(t,name),["b goes out of scope. If it still owns a String, that is dropped here."]);
        assert_eq!(scope_words(t,tag),["b goes out of scope. The String it owns is dropped here."]);
    });
    in_body(controls,"sibling",|t| {
        assert_eq!(scope_words(t,var(t,"b")),["b goes out of scope."]);
        assert_eq!(scope_words(t,var(t,"b.name")),["b goes out of scope. b.name moved on L9, so it owns nothing to drop."]);
        assert_eq!(scope_words(t,var(t,"b.tag")),["b goes out of scope. The String it owns is dropped here."]);
    });
    for body in ["sole_field","all_fields"] {
        in_body(controls,body,|t| {
            assert_eq!(scope_words(t,var(t,"b")),["b goes out of scope."]);
        });
    }
}

#[test]
fn deallocation_after_the_last_array_element_or_variant_field_has_no_payload_drop() {
    for (file,body) in [
        ("inline/drop_order_both_array_elements_moved_out","take"),
        ("inline/drop_order_moving_the_entire_array_leaves_no_index_to_drop","f"),
        ("no_crash/opaque_box","open"),
    ] {
        in_body(file,body,|t| {
            let b=var(t,"b");
            let c=t.cleanup.iter().find(|c|c.place==b).unwrap();
            let d=&t.destruction[&c.at];
            assert!(d.destructors.contains_key(&b) && d.parts.is_empty());
            assert!(matches!(c.outcome,Ok(Outcome::InParts(None))),"{file}: {:?}",c.outcome);
            assert_eq!(scope_words(t,b),["b goes out of scope."]);
        });
    }
}

#[test]
fn a_nested_move_leaves_the_box_shell_and_the_siblings_own_drop_flag() {
    use crate::drawing::{project,graph_lines::lines::Falls};
    in_body("drop_exit_sites_1904","boxed",|t| {
        let picture=project(t).draw(t).unwrap();
        let at_exit=|name| {
            let col=picture.columns.iter().find(|c|c.slot==var(t,name)).unwrap();
            col.drawn.dots.iter().find(|d|d.row==99).unwrap().falls
        };
        assert_eq!(at_exit("p"),Falls::Never);
        assert_eq!(at_exit("p.0"),Falls::Never);
        assert_eq!(at_exit("p.1"),Falls::Sometimes);
        let sibling=var(t,"p.1");
        assert!(t.cleanup.iter().any(|c|c.place==sibling &&
            matches!(c.outcome,Ok(Outcome::InParts(Some(rustviz_words::Frequency::Conditional(_)))))));
    });
    in_body("no_crash/cycle_two_types","main",|t| {
        for name in ["red","red.next"] {
            assert_eq!(scope_words(t,var(t,name)),["red goes out of scope."]);
        }
    });
}

#[test]
fn a_box_cleanup_on_an_early_return_keeps_its_lane_without_a_triangle() {
    use crate::drawing::{project,graph_lines::lines::Falls};
    in_body("inline/drop_order_early_and_tail_returns_keep_their_own_sibling","split",|t| {
        let picture=project(t).draw(t).unwrap();
        let col=picture.columns.iter().find(|c|c.slot==var(t,"boxed")).unwrap();
        let exit=|row|col.drawn.dots.iter().find(|d|d.row==row).unwrap();
        assert_ne!(exit(3).lane,exit(6).lane);
        for row in [3,6] {
            assert_eq!((exit(row).falls,exit(row).tick_falls),(Falls::Never,Falls::Never));
        }
        let ends=|field| {
            let c=picture.columns.iter().find(|c|c.slot==var(t,field)).unwrap();
            [3,6].map(|row|c.drawn.dots.iter().find(|d|d.row==row).unwrap().falls)
        };
        assert_eq!(ends("boxed.0"),[Falls::Never,Falls::Always]);
        assert_eq!(ends("boxed.1"),[Falls::Always,Falls::Never]);
    });
}

#[test]
fn drops_on_the_owner_identify_both_unmentioned_fields() {
    in_body("inline/drop_order_three_boxes_with_two_surviving_fields","take_middle",|t| {
        let chest=var(t,"chest");
        let pic=crate::drawing::project(t).draw(t).unwrap();
        assert!(!pic.columns.iter().any(|c|matches!(t.vars[c.slot].label.as_str(),"chest.0"|"chest.2")));
        assert_eq!(scope_words(t,chest),["chest goes out of scope. The String that chest.0 owned is dropped here. The String that chest.2 owned is dropped here."]);
    });
    with("or_pattern_three_places",|t| {
        // All three patterns are checked. Only the first one can
        // succeed, and both surviving fields have unguarded drops.
        let root=var(t,"t");
        let mut fields=vec![];
        for c in t.cleanup.iter().filter(|c|c.member && c.subject().0==root) {
            fields.push(t.vars[c.place].key.projection.clone());
            assert_eq!(t.destruction[&c.at].parts[&c.place].frequency,Frequency::Always);
            assert_eq!(c.frequency,Frequency::Sometimes);
            assert!(c.inputs.iter().any(|&at|t.flow.certainty(&t.graph,c.place,at).absent));
            assert!(t.value_choice(c.place,&c.inputs).is_some());
        }
        fields.sort();
        assert_eq!(fields,[vec![Part::Field(1)],vec![Part::Field(2)]]);
        assert_eq!(scope_words(t,root),["t goes out of scope. If t.1 still owns a String, that is dropped here. If t.2 still owns a String, that is dropped here."]);
    });
}

#[test]
fn replacing_an_emptied_box_only_drops_a_surviving_payload() {
    use rustviz_words::Frequency as Rate;
    for (body,contents,expected) in [
        ("emptied",Frequency::Never,"Box::new moves a Box into b."),
        ("boxes",Frequency::Sometimes,"If b still owns a String, that is dropped here. Box::new moves a Box into b."),
    ] {
        in_body("p4_box_join",body,|t| {
            let b=var(t,"b");
            let c=t.cleanup.iter().find(|c|c.place==b && t.destruction[&c.at].replaced).unwrap();
            assert_eq!(c.frequency,Frequency::Always);
            assert_eq!(c.contents_of(b).unwrap().frequency,contents);
            match c.outcome {
                Ok(Outcome::Whole(None))=>assert_eq!(contents,Frequency::Never),
                Ok(Outcome::Whole(Some(Rate::Conditional(proof))))=>{
                    assert_eq!(contents,Frequency::Sometimes);
                    assert_ne!(proof.along[0],proof.along[1]);
                }
                _=>panic!("unexpected replacement outcome"),
            }
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let col=pic.columns.iter().find(|c|c.slot==b).unwrap();
            let [e]=t.graph.nodes[c.at].after[..] else {panic!("replacement exit")};
            let store=t.graph.edges[e].to;
            let dot=col.dots.iter().find(|m|m.causes.iter().any(|r|r.at==store)).unwrap();
            assert_eq!(dot.text().words(),expected);
        });
    }
}

#[test]
fn a_named_sibling_keeps_a_conditional_variant_from_standing_for_the_record() {
    in_body("rare/nested_drop_choices","field",|t| {
        assert_eq!(scope_words(t,var(t,"f")),["f goes out of scope. The String that f.other owned is dropped here."]);
    });
}

#[test]
fn moving_a_replacement_also_takes_its_payload_to_the_caller() {
    for (fixture,body) in [
        ("rv3_issues/1787_box_emptied_return_if","returns_other"),
        ("rv3_issues/1743_return_if_rebox","f"),
    ] {
        in_body(fixture,body,|t| {
            let b=var(t,"b");
            let c=t.cleanup.iter().find(|c|c.place==b && c.frequency==Frequency::Sometimes &&
                !t.destruction[&c.at].replaced).unwrap();
            let v=c.contents_of(b).unwrap();
            assert_eq!(v.frequency,Frequency::Never);
            assert!(v.moved.iter().any(|m|m.operand==b));
            assert!(v.moved.iter().any(|m|m.operand==v.slot));
            let words=scope_words(t,b);
            assert!(words.iter().any(|x|x.contains("The value inside b moved on L3 or L5, so it owns nothing to drop.")),"{words:?}");
        });
    }
}

#[test]
fn array_rest_pattern_names_part_of_the_array_not_a_slice() {
    in_body("inline/tooltip_array_range_preserves_a_hole","hole",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let rest=pic.arrows.iter().find(|a| a.mark.text().words().contains("into rest")).unwrap();
        assert_eq!(rest.mark.text().words(),"Part of a moves into rest.");
    });
    in_body("crfix2_slice_from_end","ends",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        assert!(pic.arrows.iter().any(|a| a.mark.text().words().contains("a slice of what v points to")));
    });
}

#[test]
fn operator_operands_are_read_and_indexed_writes_name_their_target() {
    with("book/m_11_unreachable_arm",|t| {
        let n=var(t,"n");
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let col=pic.columns.iter().find(|c|c.slot==n).unwrap();
        let dot=col.dots.iter().find(|m|m.causes.iter().any(|c|c.row==3)).unwrap();
        assert_eq!(dot.text().words(),"n is read.");
    });
    with("edition2024/if_let_chain_elem_write",|t| {
        let a=var(t,"a");
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let col=pic.columns.iter().find(|c|c.slot==a).unwrap();
        let dot=col.dots.iter().find(|m|m.causes.iter().any(|c|c.row==7)).unwrap();
        let words=dot.text().words();
        assert!(words.contains("a is copied into v[0]."),"{words}");
        assert!(!words.contains("the new i32"),"{words}");
    });
}

#[test]
fn a_field_call_in_a_forwarded_aggregate_does_not_produce_the_whole_struct() {
    for name in ["st","st2"] {
        in_body("chain_wording_other_fn_1002",name,|t| {
            let p=var(t,"p");
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let col=pic.columns.iter().find(|c|c.slot==p).unwrap();
            for m in &col.dots {
                assert!(!m.text().words().contains("String::from moves a P"),"{}",m.text().words());
            }
            assert!(col.dots.iter().any(|m|m.text().words().contains("p is assigned a P")));
        });
    }
    in_body("vfix2_list_append_cursor","append",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        for col in &pic.columns {
            for m in &col.dots {
                let w=m.text().words();
                assert!(!w.contains("Box::new moves an Option"),"{w}");
                assert!(w.matches("is assigned an Option.").count() <= 1,"{w}");
            }
        }
    });
}

#[test]
fn borrowing_a_captured_owner_says_borrows_not_reborrows() {
    in_body("book/c13_12_closure_borrow_then_use","main::{closure#0}",|t| {
        let list=var(t,"list");
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let col=pic.columns.iter().find(|c|c.slot==list).unwrap();
        let text:String=col.dots.iter().map(|m|m.text().words()).collect();
        assert!(text.contains("borrows list immutably"),"{text}");
        assert!(!text.contains("reborrows"),"{text}");
    });
    in_body("alias_d_capture","main::{closure#0}",|t| {
        let slot=var(t,"t");
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let col=pic.columns.iter().find(|c|c.slot==slot).unwrap();
        let text:String=col.dots.iter().map(|m|m.text().words()).collect();
        assert!(text.contains("x borrows t immutably."),"{text}");
        assert!(!text.contains("reborrows"),"{text}");
    });
    in_body("rare/captured_referent","main::{closure#0}",|t| {
        let r=var(t,"r");
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let col=pic.columns.iter().find(|c|c.slot==r).unwrap();
        let text:String=col.dots.iter().map(|m|m.text().words()).collect();
        assert!(text.contains("reborrows what r points to mutably"),"{text}");
    });
}

#[test]
fn every_shared_reference_header_forbids_reassignment_and_mutable_borrows() {
    for (fixture,body,name) in [
        ("inline/brief_conditions_a_deep_pointer_does_not_certify_read_only","f","r"),
        ("inline/brief_conditions_atomic_store_is_legal_through_a_shared_pointer","f","r"),
        ("interior_mut_opaque","main","r"),
        ("book/c10_03_trait_impl","<Tweet as Summary>::summarize","self"),
    ] {
        in_body(fixture,body,|t| {
            let s=var(t,name);
            let h=header_for(t,s);
            let rule=format!("{name} is an immutable reference, so you can’t reassign what {name} points to, borrow it mutably or move it out.");
            assert_eq!(h.matches(&rule).count(),1,"{fixture}: {h}");
            assert_eq!(h.matches("is an immutable reference").count(),1,"{fixture}: {h}");
            assert!(!h.contains("only read"),"{fixture}: {h}");
            // In all four bodies let taken = *r (or *self) is E0507.
            // Interior mutability still permits the methods above.
            assert!(!h.contains("can’t be moved out through"),"{fixture}: {h}");
        });
    }
}

#[test]
fn moving_a_target_and_copying_an_element_have_separate_rules() {
    for (fixture,body,name,target,index) in [
        ("slice_ref_value","total","xs",true,false),    // &[i32]
        ("slice_ref_value","count","names",true,true),  // &[String]
        ("slice_ref_value","len_of","st",true,false),   // &String
        ("slice_ref_value","total","first",false,false),// &i32
        ("slice_ref_value","main","v",false,true),      // Vec<String>
        ("index_copy_read","main","v",false,false),     // Vec<i32>
    ] {
        in_body(fixture,body,|t| {
            let h=header_for(t,var(t,name));
            let through=format!("{name} is an immutable reference, so you can’t reassign what {name} points to, borrow it mutably or move it out.");
            let shared_copy=format!("{name} is an immutable reference, so you can’t reassign what {name} points to or borrow it mutably.");
            assert_eq!(h.matches(&shared_copy).count(),usize::from(name=="first"),"{fixture}: {h}");
            assert!(!h.contains("can’t be moved out through"),"{fixture}: {h}");
            let indexed=format!("{name}[i] can’t be moved out of {name}.");
            assert_eq!(h.matches(&through).count(),usize::from(target),"{fixture}: {h}");
            assert_eq!(h.matches(&indexed).count(),usize::from(index),"{fixture}: {h}");
        });
    }
}

#[test]
fn indexing_restricts_the_selected_container_including_an_overloaded_receiver() {
    for (fixture,body,name) in [
        ("inline/index_result_only_the_element_store_gets_an_index_mut_result","custom","w"),
        ("inline/indexed_places_a_lookalike_index_mut_call_cannot_name_the_returned_fie","unrelated","q"),
        ("learner/maps_contains_then_insert","lookup","cache"),
        ("learner/maps_insert_returns_old","main","phone"),
        ("learner/methods_deref_to_vec","main","names"),
        ("rv3_1969_review","indexed_deque","q"),
    ] {
        in_body(fixture,body,|t| {
            let h=header_for(t,var(t,name));
            let rule=format!("{name}[i] can’t be moved out of {name}.");
            assert_eq!(h.matches(&rule).count(),1,"{fixture}: {h}");
        });
    }
    // The index operand belongs to a field. A common root alone is
    // insufficient evidence for an Index operation on the parent.
    in_body("learner/y35","Bag::pick",|t| {
        let bag=header_for(t,var(t,"self"));
        assert!(!bag.contains("self[i]"),"{bag}");
        let items=header_for(t,var(t,"self.items"));
        assert!(items.contains("self.items[i] can’t be moved out of self.items."),"{items}");
    });
}

fn deref_header(t:&Table,s:Slot,depths:&[usize]) {
    use rustviz_words::{Declaration,Fact,Rule};
    let picture=crate::drawing::project(t).draw(t).unwrap();
    let col=picture.columns.iter().find(|c|c.slot==s).unwrap();
    let name=&t.vars[s].name.text;
    let h=col.header.text().words();
    assert!(!h.contains(&format!("*{name}")),"{h}");
    let mut found=vec![];
    for cause in &col.header.causes {
        if let Fact::Rule(Rule::Declaration{what,rule:Declaration::ThroughDeref{depth,further}})=&cause.data {
            assert_eq!(what,&t.vars[s].name);
            found.push(*depth);
            found.extend(further);
            let reach=if *depth==1 {""} else {"transitively "};
            let expected=format!("What {name} {reach}points to can’t be moved out through {name}.");
            assert_eq!(h.matches(&expected).count(),1,"{h}");
        }
    }
    assert_eq!(found,depths);
    assert_eq!(t.routes.borrowed_derefs[&s].iter().copied().collect::<Vec<_>>(),depths);
}

#[test]
fn the_deref_operator_uses_its_receiver_even_when_the_reference_is_anonymous() {
    // A named field can select a method result via multiple built-in
    // and overloaded dereferences. Both hidden addresses bar moving.
    in_body("inline/corpus_txfix24_intermediate_deref_receiver","lengths",|t| {
        deref_header(t,var(t,"pair"),&[2,3]);
    });
    in_body("inline/corpus_txfix26_contained_target_projected_receiver","length",|t| {
        deref_header(t,var(t,"pair"),&[2]);
    });
    with("learner/refcell_swap_through_guards",|t| {
        for name in ["a","b"] {
            deref_header(t,var(t,name),&[1]);
        }
    });
    with("rare/written_signs",|t| {
        for same_type in ["a","b"] {
            assert!(!header_for(t,var(t,same_type)).contains("moved out through"));
        }
    });
    with("learner/box_own_deref",|t| {
        assert!(!header_for(t,var(t,"number")).contains("moved out through"));
    });
}

#[test]
fn the_guard_reference_does_not_add_a_star_to_an_overloaded_dereference() {
    with("no_crash/caption_dropped_string",|t| {
        let mut checked=0;
        let picture=crate::drawing::project(t).draw(t).unwrap();
        for column in picture.columns.iter().filter(|c|t.vars[c.slot].label=="name") {
            deref_header(t,column.slot,&[2]);
            checked+=1;
        }
        assert_eq!(checked,2);
    });
}

#[test]
fn non_movable_places_explain_why_they_cannot_move_instead_of_claiming_a_move() {
    in_body("book/c10_03_trait_impl","<Tweet as Summary>::summarize",|t| {
        let u=var(t,"self.username");
        assert_eq!(header_for(t,u),"self.username can’t be moved out through self.");
    });
    // Non-Copy captures through a closure's borrowed receiver make no move claim
    // (neither "moves it" nor "can't be moved out through the closure").
    in_body("alias_d_capture","main::{closure#0}",|t| {
        let slot=var(t,"t");
        let h=header_for(t,slot);
        assert_eq!(h,"t isn’t mut, so you can’t reassign it or borrow it mutably.");
    });
    in_body("boxed_closure_borrow_1104","local::{closure#0}",|t| {
        let slot=var(t,"s");
        let h=header_for(t,slot);
        assert_eq!(h,"s isn’t mut, so you can’t reassign it or borrow it mutably.");
    });
    in_body("field_mut_borrow_through_ref","edit",|t| {
        let v=var(t,"p.inner.v");
        assert_eq!(header_for(t,v),"p.inner.v can’t be moved out through p.");
    });
    with("rc_inside",|t| {
        let n0=var(t,"n.0");
        assert_eq!(header_for(t,n0),"Noisy has its own Drop, so its parts can’t be moved out.");
    });
}

#[test]
fn renamed_guard_binding_explains_scrutinee_restriction_with_guard_wording() {
    for (fixture, name) in [
        ("inline/review_guards_a_renamed_binding_keeps_the_stored_value", "a"),
        ("inline/review_guards_a_renamed_binding_keeps_the_stored_value_2", "r"),
    ] {
        in_body(fixture, "f", |t| {
            let s = var(t, name);
            let pic = crate::drawing::project(t).draw(t).unwrap();
            let col = pic.columns.iter().find(|c| c.slot == s).unwrap();
            let lines: Vec<String> = col.lines.iter().flatten()
                .map(|l| rustviz_words::caption(&[rustviz_words::Fact::<()>::State(l.stretch.clone())]).words())
                .collect();
            assert!(
                lines.iter().any(|w| w == &format!("Until the guard is done, {name} can’t be reassigned or borrowed mutably.")),
                "{fixture}: {lines:?}"
            );
            assert!(
                !lines.iter().any(|w| w.contains("borrowed immutably by x")),
                "{fixture}: {lines:?}"
            );
        });
    }
}

#[test]
fn call_supplying_part_of_a_new_value_names_itself_on_the_arrow_while_destination_dot_keeps_its_type() {
    use crate::drawing::{project, End};
    with("array_of_strings_drop", |t| {
        let names = var(t, "names");
        let pic = project(t).draw(t).unwrap();
        let col = pic.columns.iter().find(|c| c.slot == names).unwrap();
        assert!(col.dots.iter().any(|d| d.text().words() == "names is assigned an array."));
        assert!(col.dots.iter().all(|d| !d.text().words().contains("into the new array")));
        let arrows: Vec<_> = pic.arrows.iter()
            .filter(|a| matches!(a.from, End::Call(_)) && matches!(a.to, End::Dot(i, _) if pic.columns[i].slot == names))
            .map(|a| a.mark.text().words())
            .collect();
        assert!(!arrows.is_empty());
        assert!(arrows.iter().all(|w| w == "String::from moves a String into the new array."), "{arrows:?}");
    });
    in_body("chain_wording_other_fn_1002", "st", |t| {
        let p = var(t, "p");
        let pic = project(t).draw(t).unwrap();
        let col = pic.columns.iter().find(|c| c.slot == p).unwrap();
        assert!(col.dots.iter().any(|d| d.text().words().contains("p is assigned a P.")));
        assert!(col.dots.iter().all(|d| !d.text().words().contains("into the new P")));
        assert!(pic.arrows.iter().any(|a|
            matches!(a.from, End::Call(_)) && a.mark.text().words() == "String::from moves a String into the new P."
        ));
    });
}

#[test]
fn a_dot_and_its_outgoing_stretch_share_one_continuing_holder() {
    for (fixture,body,lender,row,expected,wrong) in [
        ("inline/inv_find_cheapest","main","products",23,"cheapest","product"),
        ("inline/kept_borrows_top","by_while","words",30,"last","word"),
        ("learner/y30","main","names",6,"short","n"),
        ("shapes/v13_s30_best_ref_loop","main","v",8,"best","x"),
    ] {
        in_body(fixture,body,move |t| {
            let s=var(t,lender);
            let p=crate::drawing::project(t).draw(t).unwrap();
            let col=p.columns.iter().find(|c|c.slot==s).unwrap();
            let (_,mark)=col.drawn.dots.iter().zip(&col.dots).find(|(d,_)|d.row==row).unwrap();
            let text=mark.text().words();
            assert!(text.contains(expected),"{fixture} L{row}: expected {expected} in {text}");
            assert!(!text.contains(&format!("by {wrong}")),"{fixture} L{row}: stale holder {wrong} in {text}");
            let limit=mark.following.values().next().unwrap();
            let line=col.lines.iter().flatten().find(|l|
                matches!(l.site.fact,crate::drawing::Key::Line(_,at) if limit.gaps.contains(&at)));
            let line=line.expect("outgoing stretch for following gap");
            assert!(line.mark().text().words().contains(expected),"{fixture} L{row} line: {}",line.mark().text().words());
            assert!(limit.limit.by.as_slice().iter().any(|k|k.0.text==expected));
        });
    }
}

#[test]
fn a_projected_field_stops_when_its_enclosing_reference_or_holder_ends() {
    in_body("field_mut_borrow_through_ref","main",|t| {
        let r=var(t,"r");
        let ra=t.vars.iter().position(|v|v.name.text=="r.a").unwrap();
        let on_r=t.intervals(r);
        let on_ra=t.intervals(ra);
        assert!(on_r.iter().any(|i|i.tenure==Tenure::AfterUse));
        for (ir,ira) in on_r.iter().zip(&on_ra) {
            if ir.tenure!=Tenure::Within && ira.state.limits.is_empty() {
                assert_ne!(ira.tenure,Tenure::Within);
            }
        }
    });
    in_body("learner/lifetimes_editor_holds_mut","main",|t| {
        let ed=var(t,"editor");
        let edits=t.vars.iter().position(|v|v.name.text=="editor.edits").unwrap();
        let on_ed=t.intervals(ed);
        let on_edits=t.intervals(edits);
        assert!(on_ed.iter().any(|i|i.tenure==Tenure::Spent));
        for (ie,ifield) in on_ed.iter().zip(&on_edits) {
            if ie.tenure==Tenure::Spent {
                assert_eq!(ifield.tenure,Tenure::Spent);
            }
        }
    });
}

#[test]
fn region_invalidation_ends_borrow_holding_containers_until_reassigned() {
    // Container receiving borrows through &mut self (`push`) becomes spent
    // when the lender moves, and usable again once wholly overwritten.
    in_body("inline/held_loans_a_new_value_makes_the_holder_usable_again","main",|t| {
        let done=var(t,"done");
        let on=t.intervals(done);
        let before_reset=t.source.insertions[&9];
        assert!(t.state(done,At::Before(before_reset)).spent());
        assert_eq!(t.interval(done,At::Before(before_reset),&on).tenure,Tenure::Spent);
        let after_reset=t.source.insertions[&11];
        assert!(!t.state(done,At::Before(after_reset)).spent());
        assert_eq!(t.interval(done,At::Before(after_reset),&on).tenure,Tenure::Within);
    });
    // Arm-local lender pushed into outer Vec invalidates the Vec at the join.
    for (body,bad_row) in [
        ("match_binding",13),
        ("match_binding_block",25),
        ("tuple_binding",37),
        ("let_in_if_arm",47),
        ("let_in_first_of_three_arms",72),
        ("if_let_else",81),
    ] {
        in_body("arm_local_lender_outer_holder_1498",body,|t| {
            let vr=var(t,"vr");
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let col=pic.columns.iter().find(|c|c.slot==vr).unwrap();
            assert!(col.lines.iter().flatten().all(|l|l.site.row!=bad_row),
                "{body}: vr still drew a line at spent row {bad_row}");
        });
    }
    // Partial field overwrite leaves the struct's region tied to the old loan.
    in_body("borrow_struct_overwrite_call","field_struct",|t| {
        let o=var(t,"o");
        let on=t.intervals(o);
        let at_end=t.source.insertions[&85];
        assert!(t.state(o,At::Before(at_end)).spent());
        assert_eq!(t.interval(o,At::Before(at_end),&on).tenure,Tenure::Spent);
    });
    // NLL region tie survives reassignment while another holder bridges the loan.
    in_body("borrow_end_nll","moved_struct",|t| {
        let other=var(t,"other");
        let on=t.intervals(other);
        let at_end=t.source.insertions[&23];
        assert!(t.state(other,At::Before(at_end)).spent());
        assert_eq!(t.interval(other,At::Before(at_end),&on).tenure,Tenure::Spent);
    });
}

#[test]
fn interior_stretches_use_the_called_instructions_state() {
    use rustviz_page::graph_lines::lines::{Ink,State as Stroke};
    for (fixture,body,receiver,row_above,expected) in [
        ("learner/vecs_retain_small","main","prices",4,"own+mut"),
        ("inline/held_loans_a_receiver_is_lent_inside_the_calls_closure","main","stock",5,"own+mut"),
        ("inline/held_loans_a_receiver_is_lent_inside_the_calls_closure_2","Shelf::tidy","self",8,"own+mut"),
        ("inline/held_loans_a_receiver_is_lent_inside_the_calls_closure_3","main","nums",3,"own+mut"),
        // Ordinary arguments (including MIR-less literals after a read of the
        // receiver) run before the call activates its two-phase reservation.
        ("inline/held_loans_a_receiver_is_lent_inside_the_calls_closure_4","main","prices",3,"own+shared"),
        ("inline/held_loans_a_receiver_is_lent_inside_the_calls_closure_4","main","prices",4,"own+shared"),
        ("crfix2_twophase_multirow","main","v",6,"own+shared"),
        // Shadowed unreachable arm must not pollute an interior stretch across a block boundary.
        ("rv3_issues/1804_arm_shadowed_by_wildcard","f","s",4,"own"),
    ] {
        in_body(fixture,body,move |t| {
            let s=var(t,receiver);
            let p=crate::drawing::project(t).draw(t).unwrap();
            let col=p.columns.iter().find(|c|c.slot==s).unwrap();
            let mut found=false;
            for (lines,inks) in col.lines.iter().zip(&col.drawn.ink) {
                for (line,&ink) in lines.iter().zip(inks) {
                    if matches!(line.stretch,rustviz_words::Stretch::Inside{above,..} if above==row_above) {
                        assert_eq!(ink,Ink::Here(Stroke::of(expected)),"{fixture} {receiver} L{row_above}");
                        found=true;
                    }
                }
            }
            assert!(found,"{fixture} {receiver} had no Stretch::Inside starting at L{row_above}");
        });
    }
}

#[test]
fn a_mixed_branch_assignment_uses_a_general_sentence_when_not_every_way_is_named() {
    in_body("learner/mem_replace_state", "publish", |t| {
        let state = var(t, "state");
        let pic = crate::drawing::project(t).draw(t).unwrap();
        let col = pic.columns.iter().find(|c| c.slot == state).unwrap();
        let dot = col.dots.iter().find(|m| m.text().words().contains("owned is dropped here.")).unwrap();
        let bullets = dot.text().bullets();
        let texts: Vec<_> = bullets.iter().map(|b| b.text.as_str()).collect();
        assert!(texts.contains(&"What state points to is assigned a State."), "{texts:?}");
        assert!(!texts.contains(&"other moves into what state points to."), "{texts:?}");
        // `other` still tells its own move on its own arm's piece (L13).
        let other = var(t, "other");
        let other_col = pic.columns.iter().find(|c| c.slot == other).unwrap();
        assert!(other_col.dots.iter().any(|m| m.text().words().contains("other moves into what state points to.")));
    });
}

#[test]
fn struct_update_moves_use_the_base_row_and_piece() {
    for (fixture, body, col_name, expected_row, expected_piece, src) in [
        ("book/c5_04_struct_update", "main", "user1.username", 15, "user1",
         include_str!("../../../tests/book/c5_04_struct_update.rs")),
        ("struct_update_syntax", "main", "user1.username", 18, "user1",
         include_str!("../../../tests/struct_update_syntax.rs")),
        ("p4_owner_segments_review", "arm_update", "base.b", 46, "base",
         include_str!("../../../tests/p4_owner_segments_review.rs")),
        ("rtfix1_rt12_struct_update_from_box", "main", "boxed.name", 15, "*boxed",
         include_str!("../../../tests/rtfix1_rt12_struct_update_from_box.rs")),
    ] {
        in_body(fixture, body, move |t| {
            let pic = crate::drawing::project(t).draw(t).unwrap();
            let col = pic.columns.iter().find(|c| t.vars[c.slot].name.text == col_name).unwrap();
            let (move_dot, drawn) = col.dots.iter().zip(&col.drawn.dots)
                .find(|(m, _)| m.text().words().contains("moves into")).unwrap();
            assert_eq!(drawn.row, expected_row, "{fixture} move dot row");
            let pieces: Vec<_> = move_dot.causes.iter()
                .filter_map(|c| c.site.piece.map(|p| &src[p.0..p.1])).collect();
            assert!(pieces.contains(&expected_piece), "{fixture} pieces: {pieces:?}");
            let needle = format!("moved on L{expected_row}");
            assert!(col.lines.iter().flatten().any(|l| l.mark().text().words().contains(&needle)),
                "{fixture} missing {needle:?} on uninit line");
        });
    }
}

#[test]
fn settled_rows_keep_move_text_dots_and_step_order_in_sync() {
    use rustviz_words::{Event, Fact, ScopeDrop, State as WordState, Stretch};
    // Every multi-line move settles no higher than its operands, and any
    // "moved on L.." text reads that exact settled row.
    for (fixture, body, expected_row) in [
        ("aggregate_reborrow_1657", "multiline", 61),
        ("staged_residual_drop_1911", "replaced", 48),
        ("staged_residual_drop_1911", "maybe_replaced", 57),
        ("staged_residual_drop_1911", "residual_operand", 66),
        ("inline/temporary_receipts_staging_preserves_each_row_of_a_multiline_tuple", "run", 5),
        ("destructure_assign_literal_temp_1387", "d5", 47),
        ("let_tuple_wild_branch_1011", "wild_match", 15),
        ("loop_break_destructure_init_1396", "f5", 59),
    ] {
        in_body(fixture, body, move |t| {
            let pic = crate::drawing::project(t).draw(t).unwrap();
            let move_rows: Vec<_> = pic.columns.iter()
                .filter(|c| t.vars[c.slot].temporary())
                .flat_map(|c| c.dots.iter().zip(&c.drawn.dots))
                .filter(|(m, _)| m.text().words().contains("moves into"))
                .map(|(_, d)| d.row)
                .collect();
            assert!(move_rows.contains(&expected_row),
                "{fixture}::{body} temp move rows {move_rows:?}, expected L{expected_row}");
            // Every "moved on L.." on a temporary column agrees with its move dot row.
            for col in pic.columns.iter().filter(|c| t.vars[c.slot].temporary()) {
                for mark in &col.dots {
                    for cause in &mark.causes {
                        if let Fact::Event { what: Event::Leaves { then: ScopeDrop::Moved { lines }, .. }, .. } = &cause.data {
                            for line in lines.as_slice() {
                                assert!(move_rows.contains(&line.number().get()),
                                    "{fixture}::{body} ScopeDrop::Moved cites L{}, move dots at {move_rows:?}", line.number());
                            }
                        }
                    }
                }
            }
        });
    }
    // Guarded arm moves settle on the guard row (L5), and "moved on L.." text
    // on both lines and scope-end dots agrees with that drawn move dot row.
    in_body("inline/review_guards_a_renamed_binding_keeps_the_stored_value", "f", |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        let a = var(t, "a");
        let col = pic.columns.iter().find(|c| c.slot == a).unwrap();
        let move_rows: Vec<_> = col.dots.iter().zip(&col.drawn.dots)
            .filter(|(m, _)| m.text().words().contains("moves into"))
            .map(|(_, d)| d.row)
            .collect();
        assert_eq!(move_rows, vec![5, 9]);
        for line in col.lines.iter().flatten() {
            if let Stretch::Here(WordState::Moved { first, .. }) = &line.stretch {
                assert!(first.lines.as_slice().iter().all(|r| r.number().get() == 5 || r.number().get() == 9),
                    "expected moved lines in {{5, 9}}, got {:?}", first.lines);
            }
        }
    });
    // Pre-RHS evaluation of `val` in `val += match item { ... }` stays on L4,
    // not pushed down to the closing `};` on L7.
    in_body("inline/slot_loans_a_comparison_call_in_a_loop_guard_keeps_both_exits", "run", |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        let val = var(t, "val");
        let col = pic.columns.iter().find(|c| c.slot == val).unwrap();
        let borrow_rows: Vec<_> = col.dots.iter().zip(&col.drawn.dots)
            .filter(|(m, _)| m.text().words().contains("borrows val mutably"))
            .map(|(_, d)| d.row)
            .collect();
        assert_eq!(borrow_rows, vec![4]);
    });
}

#[test]
fn conditional_call_argument_moves_keep_their_operand_piece() {
    let src = include_str!("../../../tests/call_arg_branch_value_1174.rs");
    in_body("call_arg_branch_value_1174", "main", move |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        for (name, expected_piece) in [
            ("a", "a"),
            ("b", "b"),
            ("y", "y"),
            ("d", "d"),
            ("e", "e"),
            ("f", "f"),
            ("g", "g"),
            ("h", "h"),
        ] {
            let s = var(t, name);
            let col = pic.columns.iter().find(|c| c.slot == s).unwrap();
            let pieces: Vec<_> = col.dots.iter()
                .flat_map(|m| &m.causes)
                .filter(|c| matches!(&c.data,
                    rustviz_words::Fact::Event { what: rustviz_words::Event::Transfer(
                        rustviz_words::Passage::Give { to, .. }
                    ), .. } if matches!(to.at, rustviz_page::plan::Tip::Call(_))))
                .filter_map(|c| c.site.piece.map(|p| &src[p.0..p.1]))
                .collect();
            assert_eq!(pieces, vec![expected_piece],
                "conditional call arg {name} got pieces {pieces:?}");
        }
    });
}

#[test]
fn name_a_carriers_lenders_only_if_they_reach_it_together() {
    use rustviz_words::{State,Stretch};
    let base="inline/geometry_routes_invalidated_conditional_or_independent_holder";
    for (suffix,expected) in [("",&["fallback","DATA"][..]),("_2",&[][..]),("_3",&["DATA"][..])] {
        in_body(&format!("{base}{suffix}"),"run",move |t| {
            let picture=crate::drawing::project(t).draw(t).unwrap();
            let col=picture.columns.iter().find(|c|c.slot==var(t,"choice")).unwrap();
            let line=col.lines.iter().flatten().find(|l|l.site.row==4 && matches!(l.stretch,Stretch::Here(_))).unwrap();
            let by=match &line.stretch {
                Stretch::Here(State::Held{..})=>Vec::new(),
                Stretch::Here(State::Carrier{borrows,..})=>borrows.as_slice().iter().map(|b|b.what().text.as_str()).collect(),
                _=>panic!("{line:?}"),
            };
            assert_eq!(by,expected);
        });
    }
}

#[test]
fn required_lenders_survive_transfers_but_not_a_choice_of_different_inputs() {
    use rustviz_words::{State,Stretch};
    let examples="../../core.artifacts/round5/carriers/controls/flows";
    for (path,body,name,row,expected) in [
        (examples,"swap","pair",5,&["a","b"][..]),
        (examples,"swap","moved",7,&["a","b"]),
        (examples,"call","moved",16,&["a"]),
        (examples,"maybe","moved",22,&[]),
        (examples,"changing","pair",27,&[]),
        (examples,"projected","copy",34,&["text","what earlier.label points to"]),
        (examples,"written","value",41,&["text","tag"]),
        ("crfix2_repeat_array_slot","main","arr",8,&["s","t"]),
        ("field_reborrow_param_1538","from_call","h3",33,&["what m3 points to","what r3 points to"]),
        // The same loan is still live on both ways through r. Its liveness
        // cannot establish that the result of pass holds it on both ways.
        ("../../core.artifacts/round5/carriers/independent","independent","moved",7,&[]),
    ] {
        in_body(path,body,move |t| {
            let picture=crate::drawing::project(t).draw(t).unwrap();
            let col=picture.columns.iter().find(|c|c.slot==var(t,name)).unwrap();
            let mut stretches=0;
            for line in col.lines.iter().flatten().filter(|l|l.site.row==row) {
                let names=match &line.stretch {
                    Stretch::Here(State::Held{..})=>Vec::new(),
                    Stretch::Here(State::Carrier{borrows,..})=>
                        borrows.as_slice().iter().map(|l|l.what().text.as_str()).collect(),
                    _=>continue,
                };
                stretches+=1;
                assert_eq!(names,expected,"{body} {name} L{row}");
            }
            assert!(stretches>0,"{body} {name} L{row}");
        });
    }
}

#[test]
fn loans_live_in_other_values_cannot_supply_a_reference_result() {
    let controls="../../core.artifacts/round5/carriers/independent";
    for body in ["input","optional","immediate"] {
        in_body(controls,body,move |t| {
            let s=var(t,"moved");
            let call=stores(t,s).find(|&n|t.steps[n].call.is_some()).unwrap();
            let candidates=&t.relations.assigned[call];
            for name in ["a","b"] {
                let id=*candidates.iter().find(|&&l|t.borrows[l].place==var(t,name)).unwrap();
                if body!="immediate" {assert!(t.limits.certain[call].contains(id));}
                assert!(!t.relations.coupled.contains(&(call,id)),"{body} {name}");
            }
            assert!(t.supplied_loans(call).is_empty(),"{body}");
            let picture=crate::drawing::project(t).draw(t).unwrap();
            let col=picture.columns.iter().find(|c|c.slot==s).unwrap();
            let texts=col.dots.iter().map(|m|m.text().words()).collect::<Vec<_>>();
            assert!(texts.iter().any(|s|s=="moved is assigned an immutable reference."),"{texts:?}");
            let at=col.lines.iter().flatten().map(|line|line.mark().text().words()).collect::<Vec<_>>();
            assert!(at.iter().any(|s|s=="moved holds an immutable reference."),"{at:?}");
            assert!(!at.iter().any(|s|s.contains("that borrows")),"{at:?}");
        });
    }
    // An indirect store need not leave a known address. It can still
    // constrain the type of the result through an argument on every path.
    for (path,body,name,expected) in [
        ("identity_cell_set","main","r",&["a","b"][..]),
        ("identity_cell_ptr","main","r",&["a","b"]),
        ("iter_mut_holder_1399","adapters","e2",&["a1","t1","refs"]),
    ] {
        in_body(path,body,move |t| {
            let s=var(t,name);
            let call=stores(t,s).find(|&n|t.steps[n].call.is_some()).unwrap();
            let loans=t.supplied_loans(call);
            assert_eq!(loans.iter().map(|l|l.what().text.as_str()).collect::<Vec<_>>(),expected,"{path}");
        });
    }
}

#[test]
fn one_storage_dead_can_be_inside_only_one_of_the_bindings() {
    in_body("learner/question_map_err","age",|t| {
        let n=var(t,"n");
        let close=t.steps.iter().enumerate().find_map(|(i,step)|
            (step.uses.iter().any(|u|u.slot==n && u.op==Operation::Close)
                && t.source.cleanup.get(&i).is_some_and(|v|v.len()>1)).then_some(i)).unwrap();
        assert!(t.in_scope(n,At::Before(close)));
        let seen=t.scope_visits(n,close).unwrap().map(|p|t.source.row(p.unwrap())).collect::<Vec<_>>();
        assert_eq!(seen,[9]);
        assert_eq!(dot_rows(t,"n","scope"),[9,12]);
    });
    for (body,rows) in [("take",&[3,5][..]),("empty",&[13,15,17][..])] {
        in_body("../../core.artifacts/round5/exits/controls/early",body,move |t|
            assert_eq!(dot_rows(t,"n","scope"),rows));
    }
}

#[test]
fn one_drop_instruction_can_destroy_several_surviving_fields() {
    const FILE:&str="rare/partial_product_glue";
    in_body(FILE,"named",|t| {
        let s=var(t,"p.2");
        let end=t.cleanup.iter().find(|c|c.member && c.place==s).unwrap();
        assert_eq!(end.instruction,var(t,"p"));
        assert_eq!(end.frequency,Frequency::Always);
        assert_eq!(scope_words(t,s),["p goes out of scope. The String it owns is dropped here."]);
    });
    in_body(FILE,"unseen",|t| {
        let p=var(t,"p");
        let fields=t.cleanup.iter().filter(|c|c.instruction==p).map(|c| {
            assert!(c.member && c.frequency==Frequency::Always);
            t.vars[c.place].label.as_str()
        }).collect::<BTreeSet<_>>();
        assert_eq!(fields,BTreeSet::from(["p.1.1","p.2"]));
        let words=scope_words(t,p).join(" ");
        assert!(words.contains("that p.1.1 owned is dropped here."),"{words}");
        assert!(words.contains("that p.2 owned is dropped here."),"{words}");
    });
    in_body(FILE,"replace",|t| {
        let end=t.cleanup.iter().find(|c|t.destruction[&c.at].replaced).unwrap();
        assert_eq!((end.instruction,end.place),(var(t,"p"),var(t,"p.1")));
        assert!(matches!(end.outcome,Ok(Outcome::Whole(Some(rustviz_words::Frequency::Always)))));
    });
    in_body(FILE,"maybe",|t| {
        let end=t.cleanup.iter().find(|c|c.member && c.place==var(t,"p.1")).unwrap();
        assert!(matches!(end.outcome,Ok(Outcome::InParts(Some(rustviz_words::Frequency::Conditional(_))))));
    });
}

#[test]
fn a_duration_names_the_surviving_field_that_carries_this_loan() {
    for (body,holders) in [("keep",["pair.1","pair.2"]),("overwrite",["pair.1","pair"])] {
        in_body("rare/partial_product_glue",body,move |t| {
            let pic=crate::drawing::project(t).draw(t).unwrap();
            for (name,holder) in ["s","t"].into_iter().zip(holders) {
                let lender=var(t,name);
                let col=pic.columns.iter().find(|c|c.slot==lender).unwrap();
                let text=col.dots.iter().map(|d|d.text().words()).collect::<Vec<_>>().join(" ");
                assert!(text.contains(&format!("stays borrowed until {holder} is dropped on L")),"{text}");
            }
        });
    }
}

#[test]
fn moving_either_key_leaves_one_string_on_the_same_exit() {
    use crate::drawing::{project,graph_lines::lines::Falls};
    for (name,count) in [("pick",2),("known",3),("types",2),("partial",1),("same_row",1)] {
        in_body("rare/enum_sibling_drops",name,move |t| {
            let v=var(t,"v");
            let whole=!matches!(name,"partial"|"same_row");
            let coverage=if whole {TagCoverage::AllTags} else {TagCoverage::SomeTags};
            let parts=t.cleanup.iter().filter(|c|c.member).collect::<Vec<_>>();
            assert_eq!(parts.len(),count);
            let at=parts[0].at;
            for c in parts {
                assert_eq!(c.at,at);
                assert_eq!(c.cover,Some(coverage));
                let Ok(Outcome::InParts(Some(rustviz_words::Frequency::Conditional(proof))))=c.outcome
                    else {panic!("{c:?}")};
                assert_ne!(proof.along[0],proof.along[1]);
            }
            let drawing=project(t).draw(t).unwrap();
            let column=drawing.columns.iter().find(|c|c.slot==v).unwrap();
            let last=column.dots.iter().find(|m|m.causes.iter().any(|r|r.at==at)).unwrap();
            let words=last.text().words();
            match name {
                "pick"|"known"=>assert_eq!(words,"v goes out of scope. The String it owns is dropped here."),
                "types"=>assert_eq!(words,"v goes out of scope. The String or Vec<u8> it owns is dropped here."),
                "same_row"=>{
                    // Failure returns with Either. Success can leave
                    // just the String, or no value that needs a drop.
                    assert!(words.contains("If it still owns an Either, that is dropped here."),"{words}");
                    assert_eq!(words.matches("goes out of scope.").count(),1);
                    assert!(words.contains("If it still owns a String, that is dropped here."),"{words}");
                }
                _=>assert_eq!(words,"v goes out of scope. If it still owns a String, that is dropped here."),
            }
            let dot=column.drawn.dots.iter().find(|m|m.row==t.source.last).unwrap();
            assert_eq!(dot.falls,if whole {Falls::Always} else {Falls::Sometimes});
        });
    }
}

#[test]
fn lenders_can_end_together_only_when_both_reached_the_use() {
    use crate::drawing::{Key,project};
    use rustviz_words::EndCause;
    for (name,owner,issues,optional) in [
        ("switched","t",4,true),("choice","t",2,true),
        ("together","d",4,false),("same","t",2,false)
    ] {
        in_body("rare/paired_origins",name,move |t| {
            let pic=project(t).draw(t).unwrap();
            let holder=var(t,owner);
            let mark=pic.columns.iter().find(|c|c.slot==holder).unwrap().dots.iter().find(|dot|
                dot.causes.iter().any(|r|matches!(r.fact,Key::End(_)))).unwrap();
            let words=mark.text().words();
            assert_eq!(words.contains("may end here"),optional,"{name} {words}");
            assert_eq!(words.contains(" and "),name=="together","{name} {words}");
            let mut all=std::collections::BTreeMap::new();
            for r in &mark.causes {
                let Key::End(i)=r.fact else {continue};
                let cause=r.data.ending().unwrap();
                assert_eq!(matches!(cause,EndCause::Sometimes(Some(_))),optional,"{name} {cause:?}");
                all.insert(i,cause);
            }
            assert_eq!(all.len(),issues);
            let mut links=0;
            for arrow in &pic.arrows {
                for r in &arrow.mark.causes {
                    let Key::End(i)=r.fact else {continue};
                    if let Some(cause)=all.get(&i) {
                        assert_eq!(r.data.ending(),Some(*cause));
                        links+=1;
                    }
                }
            }
            assert_eq!(links,issues);
        });
    }
}

#[test]
fn checked_only_borrows_end_on_the_lender_without_a_fictitious_transfer() {
    use crate::drawing::{Key,project};
    use rustviz_words::{Event,Fact,EndCause};
    in_body("rare/paired_origins","guard",|t| {
        let pic=project(t).draw(t).unwrap();
        let mut hidden=0;
        for (i,cause) in t.limits.ends.iter().enumerate() {
            if !cause.checked_only {continue;}
            let end=&t.relations.ends[i];
            let slot=t.borrows[end.loan].place;
            let lender=pic.columns.iter().find(|c|c.slot==slot).unwrap();
            let step=lender.dots.iter().flat_map(|m|&m.causes).find(|r|r.fact==Key::End(i)).unwrap();
            assert!(matches!(&step.data,Fact::Event {what:Event::End {cause:Some(EndCause::Sometimes(Some(_))),..},..}),
                "{:?}",step.data);
            assert!(pic.arrows.iter().all(|a|a.mark.causes.iter().all(|r|r.fact!=Key::End(i))));
            hidden+=1;
        }
        assert_eq!(hidden,2);
    });
}

#[test]
fn another_loan_of_the_lender_does_not_erase_the_earlier_alternatives() {
    use crate::drawing::{Key,project};
    in_body("field_until_new_target","main",|t| {
        let pic=project(t).draw(t).unwrap();
        let best=var(t,"best");
        let holder=pic.columns.iter().find(|c|c.slot==best).unwrap();
        let used=holder.dots.iter().find(|m|m.causes.iter().filter(|r|matches!(r.fact,Key::End(_))).count()==2).unwrap();
        let words=used.text().words();
        assert!(words.contains("the immutable borrow of tracks ends here."),"{words}");
        assert!(!words.contains("may end"),"{words}");
    });
}

#[test]
fn call_results_reach_receivers_through_unnamed_temporaries() {
    use rustviz_page::plan::{End,What};
    // Call -> Try::branch -> binding: arrow keeps the `?` expression piece.
    let qsrc = include_str!("../../../tests/book/x10_existing_question_mark.rs");
    in_body("book/x10_existing_question_mark", "parse", move |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        let n = var(t, "n");
        let arr = pic.arrows.iter().find(|a| {
            matches!(a.from, End::Call(c) if t.steps[c].invocation().is_some_and(|i| i.spelling().0 == "parse"))
                && matches!(a.to, End::Dot(col, _) if pic.columns[col].slot == n)
        }).expect("parse -> n arrow");
        assert_eq!(arr.what, What::Copy);
        assert_eq!(arr.mark.text().words(), "When ? succeeds, n is assigned an i32.");
        let piece = arr.mark.causes[0].site.piece.unwrap();
        assert_eq!(&qsrc[piece.0..piece.1], "\"5\".parse()?");
    });
    // Call -> slice pattern bindings: both `first` and `last` receive certain arrows.
    in_body("learner/slices_pattern_ends_or_else", "main", |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        for name in ["first", "last"] {
            let slot = var(t, name);
            let arr = pic.arrows.iter().find(|a| {
                matches!(a.from, End::Call(c) if t.steps[c].invocation().is_some_and(|i| i.spelling().0 == "as_mut_slice"))
                    && matches!(a.to, End::Dot(col, _) if pic.columns[col].slot == slot)
            }).unwrap_or_else(|| panic!("as_mut_slice -> {name} arrow"));
            assert_eq!(arr.mark.text().words(), format!("{name} is assigned a mutable reference that borrows queue."));
        }
    });
    // Call -> deref-copy of Copy element into variable / tuple field / caller.
    in_body("element_copied_on", "main", |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        for target in ["x", "pair.0"] {
            let arr = pic.arrows.iter().find(|a| {
                matches!(a.from, End::Call(c) if t.steps[c].invocation().is_some_and(|i| i.spelling().0 == "[]"))
                    && matches!(a.to, End::Dot(col, _) if t.vars[pic.columns[col].slot].name.text == target)
            }).unwrap_or_else(|| panic!("[] -> {target} copy arrow"));
            assert_eq!(arr.what, What::Copy);
        }
    });
    // Shared multi-supplier store keeps each call's own expression piece.
    let bsrc = include_str!("../../../tests/destructuring_assign_branches_1253.rs");
    in_body("destructuring_assign_branches_1253", "assign_else_if", move |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        let x = var(t, "x");
        let col = pic.columns.iter().find(|c| c.slot == x).unwrap();
        let cause = col.dots.iter().flat_map(|m| &m.causes)
            .find(|c| c.site.supplier.is_some_and(|n| t.steps[n].invocation().is_some_and(|i| i.spelling().0 == "String::new")))
            .expect("String::new supplier on x");
        let piece = cause.site.piece.unwrap();
        assert_eq!(&bsrc[piece.0..piece.1], "String::new()");
    });
}

#[test]
fn unnamed_carrier_does_not_inherit_dead_or_earlier_binding() {
    use crate::drawing::{Key,project};
    in_body("adapter_loops_on_mut_1066","Two::add",|t| {
        let pic=project(t).draw(t).unwrap();
        let x=var(t,"x");
        let y=var(t,"y");
        // The loop's unnamed iterator holds self.a and self.b until exhaustion;
        // x and y are dead at the exit and must not be credited as last holders.
        for (i,cause) in t.limits.ends.iter().enumerate() {
            if !cause.visible { continue; }
            assert!(!cause.last.contains(&x), "end {i} falsely credited x");
            assert!(!cause.last.contains(&y), "end {i} falsely credited y");
        }
        let ends: Vec<String>=pic.columns.iter().flat_map(|c|&c.dots)
            .map(|d|d.text().words())
            .filter(|w|w.contains("After the last pass") && w.contains("ends here"))
            .collect();
        assert!(!ends.is_empty());
        for w in &ends {
            assert!(!w.contains("isn’t used after this"), "{w}");
            assert!(!w.contains("isn't used after this"), "{w}");
        }
        assert!(pic.arrows.iter().all(|a| !a.mark.text().words().contains("After the last pass")));
    });
    in_body("break_loop_keeps_loan","main",|t| {
        let pic=project(t).draw(t).unwrap();
        let value=var(t,"value");
        let name=var(t,"name");
        for (i,cause) in t.limits.ends.iter().enumerate() {
            if !cause.visible { continue; }
            assert!(!cause.last.contains(&value), "end {i} falsely credited value");
        }
        // On the early-break call `short.push_str(name); break;`, the iterator is
        // already dead and `name` genuinely ends the borrow of `names`.
        let name_col=pic.columns.iter().find(|c|c.slot==name).unwrap();
        assert!(name_col.dots.iter().any(|d|
            d.causes.iter().any(|r|matches!(r.fact,Key::End(_))) &&
            d.text().words().contains("name isn’t used after this, so the immutable borrow of names ends here.")));
    });
    in_body("book/c4_07_first_word_loop","first_word",|t| {
        let bytes=var(t,"bytes");
        for (i,cause) in t.limits.ends.iter().enumerate() {
            if !cause.visible { continue; }
            assert!(!cause.last.contains(&bytes), "end {i} falsely credited bytes across loop iterator");
        }
    });
    // Nested blocks/branches inside the SAME enclosing statement must keep
    // temporary handoff provenance (e.g. `read(&*first, { let n = 1; n + 1 })`).
    in_body("reference_loan_holders_1862","unnamed",|t| {
        let first=var(t,"first");
        assert!(t.limits.ends.iter().any(|c| c.visible && c.last == vec![first]),
            "expected first as last holder across sibling block argument");
    });
    in_body("p4_indexed_review","overwrite",|t| {
        let chosen=var(t,"chosen");
        assert!(t.limits.ends.iter().any(|c| c.visible && c.last == vec![chosen]),
            "expected chosen as last holder across if-expression argument in assert_eq!");
    });
}

#[test]
fn leaving_at_a_test_depends_on_its_other_way() {
    use rustviz_words::{Event,Fact};
    with("edition2024/while_let_chain_two_sources",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let endings=|name:&str| {
            let c=pic.columns.iter().find(|c|c.slot==var(t,name)).unwrap();
            let mut ends=Vec::new();
            for (dot,m) in c.drawn.dots.iter().zip(&c.dots) {
                for r in &m.causes {
                    let Fact::Event{what:Event::Leaves{..},may,..}=&r.data else {continue};
                    ends.push((dot.row,may.possible()));
                    if let rustviz_words::Certainty::Possible(f)=may {
                        assert_ne!(f.along[0],f.along[1]);
                        assert!(!f.failure_only && !f.entering);
                        assert_eq!(f.along[0],t.graph.at(r.at).block.as_u32() as usize);
                        for to in f.along {assert!(t.source.forks.incoming[to].contains(&f.at));}
                    }
                }
            }
            ends.sort();
            ends
        };
        // The first binding already exists when the second pattern is
        // tried. Failure ends it here. Success leads on to take(b).
        assert_eq!(endings("b"),[(11,true),(14,false)]);
        assert_eq!(endings("c"),[(14,false)]);
    });
}

#[test]
fn field_drops_need_more_than_sibling_glue_or_a_box_release() {
    in_body("let_else_nested_part_899","main",|t| {
        let endings=|label| {
            let slot=var(t,label);
            t.field_ends.iter().filter(|end|end.slot==slot).map(|end|&end.fate).collect::<Vec<_>>()
        };
        // The last tuple is dropped intact on failure. On success
        // its String moved, even though the first element was copied.
        let text=endings("u.1");
        assert_eq!(text.len(),2);
        assert!(text.iter().any(|f|matches!(f,FieldFate::Drop(rustviz_words::Frequency::Always))));
        assert!(text.iter().any(|f|matches!(f,FieldFate::Moved(_))));
        // Each Some payload moves on success. Failure leaves no
        // payload to drop, even when another instruction survives on
        // that exit (releasing b's allocation or dropping p.b).
        for (field,count) in [("t.0",5),("b.0",4),("p.a",3)] {
            let ends=endings(field);
            assert_eq!(ends.len(),count,"{field}");
            assert!(ends.iter().all(|f|matches!(f,FieldFate::Scope)),"{field}: {ends:?}");
        }
    });
}

#[test]
fn headings_belong_only_to_their_own_graph_edge() {
    use crate::drawing::project;
    // #55: an inner `for`'s LastPass must never leak onto an outer loop's brace.
    in_body("fx6_pass_scope","main",|t| {
        let pic=project(t).draw(t).unwrap();
        let col=|name| pic.columns.iter().find(|c|t.vars[c.slot].label==name).unwrap();
        // Plain inner `for` without jumps keeps "On each pass" on its own brace (L8).
        let s_end=col("s").dots.iter().find(|d|d.causes.iter().any(|r|r.row==8)).unwrap().text().words();
        assert!(s_end.contains("On each pass"), "{s_end}");
        // Outer `while` brace (L19) must NOT inherit inner `for _j`'s "After the last pass".
        for name in ["t","q"] {
            let close=col(name).dots.iter().find(|d|d.causes.iter().any(|r|r.row==19)).unwrap().text().words();
            assert!(!close.contains("After the last pass"), "{name}@L19: {close}");
        }
    });
    in_body("break_loop_keeps_loan","main",|t| {
        let pic=project(t).draw(t).unwrap();
        let row=pic.columns.iter().find(|c|t.vars[c.slot].label=="row").unwrap();
        let row_close=row.dots.iter().find(|d|d.causes.iter().any(|r|r.row==12)).unwrap().text().words();
        assert!(!row_close.contains("After the last pass"), "{row_close}");
        assert!(!row_close.contains("On each pass"), "{row_close}");
        let grid=pic.columns.iter().find(|c|t.vars[c.slot].label=="grid").unwrap();
        let (_, grid_dot)=grid.drawn.dots.iter().zip(&grid.dots).find(|(dd,_)|dd.row==12).unwrap();
        let grid_end=grid_dot.text().words();
        assert!(grid_end.contains("After the last pass"), "{grid_end}");
    });
    // #96: a closing brace skipped by continue / break / return is not "On each pass".
    in_body("inline/tooltip_jump_end_nested_fallthrough","main",|t| {
        let pic=project(t).draw(t).unwrap();
        let s=pic.columns.iter().find(|c|t.vars[c.slot].label=="s").unwrap();
        let close=s.dots.iter().find(|d|d.causes.iter().any(|r|r.row==12)).unwrap().text().words();
        assert!(!close.contains("On each pass"), "{close}");
    });
    in_body("continue_outer","main",|t| {
        let pic=project(t).draw(t).unwrap();
        let n=pic.columns.iter().find(|c|t.vars[c.slot].label=="n").unwrap();
        let close=n.dots.iter().find(|d|d.causes.iter().any(|r|r.row==9)).unwrap().text().words();
        assert!(!close.contains("On each pass"), "{close}");
    });
    // #32: an earlier `?`'s "When ? succeeds" must not label another `?`'s operand.
    in_body("try_two_operands_on_a_line","add",|t| {
        let pic=project(t).draw(t).unwrap();
        let b=var(t,"b");
        let b_move=pic.arrows.iter().find(|a|
            matches!(a.from, crate::drawing::End::Dot(c, _) if pic.columns[c].slot==b)
        ).unwrap().mark.text().words();
        assert!(!b_move.contains("When ? succeeds"), "{b_move}");
        assert_eq!(b_move, "b moves into ?.");
        // The assignment after both `?`s still belongs to the succeeding `?`.
        let n=pic.columns.iter().find(|c|t.vars[c.slot].label=="n").unwrap();
        let n_init=n.dots.iter().find(|d|d.causes.iter().any(|r|r.row==6)).unwrap().text().words();
        assert!(n_init.contains("When ? succeeds"), "{n_init}");
    });
    // A finished `?`'s "When ? succeeds" must not leak onto a later scope's closing brace.
    in_body("call_arg_before_try_1195","demo",|t| {
        let pic=project(t).draw(t).unwrap();
        for col in &pic.columns {
            for (dd, dot) in col.drawn.dots.iter().zip(&col.dots) {
                if dd.row==20 {
                    let words=dot.text().words();
                    assert!(!words.contains("When ? succeeds"), "{words}");
                }
            }
        }
    });
}

#[test]
fn several_holders_name_all_in_written_order_only_when_no_unnamed_carrier_remains() {
    use crate::drawing::{Key,project};
    // 1. Two holders ending in the same statement: names both in written order, no arrow.
    in_body("borrow_struct_moved_holder","copied",|t| {
        let pic=project(t).draw(t).unwrap();
        let g=pic.columns.iter().find(|c|t.vars[c.slot].label=="g").unwrap();
        let (_, dot)=g.drawn.dots.iter().zip(&g.dots).find(|(dd,_)|dd.row==69).unwrap();
        assert_eq!(dot.text().words(), "c1 and c2 aren’t used after this, so the immutable borrow of g ends here.");
        assert!(pic.arrows.iter().all(|a| !a.mark.causes.iter().any(|r| matches!(r.fact, Key::End(_)))));
    });
    in_body("inline/lent_lane_lent_lane_not_after_the_borrow_is_over","main",|t| {
        let pic=project(t).draw(t).unwrap();
        for lender in ["a","b"] {
            let col=pic.columns.iter().find(|c|t.vars[c.slot].label==lender).unwrap();
            let (_, dot)=col.drawn.dots.iter().zip(&col.dots).find(|(dd,_)|dd.row==13).unwrap();
            assert_eq!(dot.text().words(), format!("left and right aren’t used after this, so the immutable borrow of {lender} ends here."));
        }
        assert!(pic.arrows.iter().all(|a| !a.mark.causes.iter().any(|r| matches!(r.fact, Key::End(_)) && r.row==13)));
    });
    // 2. Three holders ending in the same statement: "a, b and c aren’t used after this, ...".
    in_body("basic_alias","main",|t| {
        let pic=project(t).draw(t).unwrap();
        let x_slot=var(t,"x");
        let x=pic.columns.iter().find(|c|c.slot==x_slot).unwrap();
        let (_, dot)=x.drawn.dots.iter().zip(&x.dots).find(|(dd,_)|dd.row==6).unwrap();
        assert_eq!(dot.text().words(), "a, b and c aren’t used after this, so the immutable borrow of x ends here.");
        assert!(pic.arrows.iter().all(|a|
            !matches!(a.to, crate::drawing::End::Dot(c, _) if pic.columns[c].slot==x_slot)
                || !a.mark.causes.iter().any(|r| matches!(r.fact, Key::End(_)))
        ));
    });
    // 3. Only one of two names still holds the loan at the end: must stay singular.
    in_body("borrow_struct_field_overwrite_var","from_field",|t| {
        let pic=project(t).draw(t).unwrap();
        let b=pic.columns.iter().find(|c|t.vars[c.slot].label=="b").unwrap();
        let (_, dot)=b.drawn.dots.iter().zip(&b.dots).find(|(dd,_)|dd.row==47).unwrap();
        assert_eq!(dot.text().words(), "o isn’t used after this, so the immutable borrow of b ends here.");
    });
    in_body("basic_deref3","main",|t| {
        let pic=project(t).draw(t).unwrap();
        let x=pic.columns.iter().find(|c|t.vars[c.slot].label=="x").unwrap();
        let (_, dot)=x.drawn.dots.iter().zip(&x.dots).find(|(dd,_)|dd.row==6).unwrap();
        assert_eq!(dot.text().words(), "y isn’t used after this, so the immutable borrow of x ends here.");
    });
    // 4. Unnamed carrier (loop iterator) beside a live named holder `d` at `0 => break`:
    // must stay bare, never crediting `d` alone.
    in_body("for_break_borrow_end","main",|t| {
        let pic=project(t).draw(t).unwrap();
        let d=var(t,"d");
        let saw_mixed=t.limits.ends.iter().any(|c| c.visible && c.last==vec![d] && !c.all_named);
        assert!(saw_mixed, "expected d beside unnamed iterator in for_break_borrow_end");
        let v=pic.columns.iter().find(|c|t.vars[c.slot].label=="v").unwrap();
        let (_, dot)=v.drawn.dots.iter().zip(&v.dots).find(|(dd,_)|dd.row==21).unwrap();
        assert_eq!(dot.text().words(), "The immutable borrow of v ends here.");
    });
}

#[test]
fn a_pattern_names_the_owner_at_both_ends_of_each_transfer() {
    use crate::drawing::{End,project};
    for (body,to,owners) in [
        ("pick","body",["row.a","row.b"]),
        ("options","x",["pair.0","pair.1"]),
        ("nested","x",["pair.0","pair.1"]),
        ("fixed","s",["arr[0]","arr[1]"]),
    ] {
        in_body("rare/payload_owners",body,move |t|{
            let pic=project(t).draw(t).unwrap();
            let mut seen=BTreeSet::new();
            for a in &pic.arrows {
                let (End::Dot(from,i),End::Dot(target,j))=(a.from,a.to) else {continue};
                if t.vars[pic.columns[target].slot].label!=to {continue}
                let source=&pic.columns[from];
                let words=a.mark.text().words();
                let matches:Vec<_>=owners.into_iter().filter(|o|words.contains(*o)).collect();
                let [owner]=matches[..] else {panic!("{words}")};
                assert!(seen.insert(owner));
                if body!="fixed" {assert_eq!(t.vars[source.slot].label,owner)}
                for dot in [&source.dots[i],&pic.columns[target].dots[j]] {
                    assert!(dot.text().words().contains(owner),"{body}: {:?}",dot.text().words());
                }
            }
            assert_eq!(seen,BTreeSet::from(owners));
        });
    }
}

#[test]
fn a_known_offset_is_distinct_from_an_index_computed_at_run_time() {
    for (body,expected) in [
        ("ends",vec!["first reborrows xs[0]","element 2 from the end of xs","the last element of xs"]),
        ("dynamic",vec!["x borrows an element of arr immutably."]),
        ("single",vec!["The value inside Some moves into x."]),
    ] {
        in_body("rare/payload_owners",body,move |t| {
            let pic=crate::drawing::project(t).draw(t).unwrap();
            for name in expected {
                assert_eq!(pic.arrows.iter().filter(|a|a.mark.text().words().contains(name)).count(),1,"{name}");
            }
        });
    }
}

#[test]
fn omitted_fields_still_distinguish_siblings_in_the_same_variant() {
    for (body,part) in [
        ("only_a","the field body of the value inside Text in the field a of the value inside Pair"),
        ("only_b","the field body of the value inside Text in the field b of the value inside Pair"),
        ("whole","the field 0 of the value inside Pair"),
        ("first_only","the field 0 of the value inside Pair"),
    ] {
        in_body("rare/payload_owners",body,move |t| {
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let arrows:Vec<_>=pic.arrows.iter().map(|a|a.mark.text().words().to_lowercase()).collect();
            assert!(arrows.iter().any(|s|s.contains(&part.to_lowercase())),"{body} {arrows:?}");
        });
    }
}

#[test]
fn a_distinct_payload_needs_no_owner_even_behind_a_reference_or_in_a_tuple() {
    for (fixture,body,expected) in [
        ("book/c6_11_enum_method","Message::call","s reborrows the value inside Write immutably."),
        ("edition2024/progen_1906_review_payload_entry","run","The value inside Some moves into s."),
        ("vfix2_tree_insert_cursor","insert","The mutable borrow of the value inside Some ends here."),
    ] {
        in_body(fixture,body,move |t| {
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let matches=|s:&str| s.contains(expected);
            let tips:Vec<_>=pic.columns.iter().flat_map(|c|&c.dots).map(|d|d.text().words()).collect();
            assert!(tips.iter().filter(|s|matches(s)).count()>=2,"{fixture} {tips:?}");
            assert!(pic.arrows.iter().any(|a|matches(&a.mark.text().words())),"{fixture} {expected}");
        });
    }
}

#[test]
fn short_circuit_failures_agree_about_a_loan_at_the_same_else_entrance() {
    in_body("edition2024/rv3_1954_short_circuit","chain",|t| {
        let p=crate::drawing::project(t).draw(t).unwrap();
        let c=p.columns.iter().find(|c|c.slot==var(t,"calls")).unwrap();
        let dot=c.dots.iter().find(|m|m.causes.iter().any(|r|r.row==7)).unwrap();
        let mut edges=BTreeSet::new();
        let mut loans=BTreeSet::new();
        for r in &dot.causes {
            let crate::drawing::Key::End(i)=r.fact else {panic!("{r:?}")};
            loans.insert(t.relations.ends[i].loan);
            assert!(r.data.possible());
            let way=r.way.unwrap();
            let proof=r.data.forks().next().unwrap();
            let block=|n|t.graph.at(n).block.as_u32() as usize;
            assert_eq!(proof.at,block(t.graph.edges[way].from));
            assert_eq!(proof.along[0],block(t.graph.edges[way].to));
            assert!(edges.insert(way));
        }
        assert_eq!((edges.len(),loans.len()),(2,1));
        assert_eq!(dot.text().words(),"The immutable borrow of calls may end here.");
    });
}

#[test]
fn the_discriminant_is_certain_even_when_both_payload_checks_are_conditional() {
    in_body("rare/shared_actions","test_payload",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let col=pic.columns.iter().find(|c|c.slot==var(t,"r")).unwrap();
        let dot=col.dots.iter().find(|d|d.text().words().contains("r is read.")).unwrap();
        let text=dot.text().words();
        assert!(text.contains("The value inside Ok may be read."),"{text}");
        assert!(text.contains("The value inside Err may be read."),"{text}");
        assert_eq!(text.matches("may be read.").count(),2,"{text}");
        let proofs=dot.causes.iter().flat_map(|r|r.data.forks()).collect::<Vec<_>>();
        assert!(proofs.len()>=2);
        assert!(proofs.iter().any(|a|proofs.iter().any(|b|a.at==b.at &&
            a.along[0]==b.along[1] && a.along[1]==b.along[0])));
    });
}

#[test]
fn incompatible_actions_need_one_choice_on_a_common_dot() {
    for (body,expected) in [
        ("choose",["s may move into drop.","len may borrow s immutably until it returns."]),
        ("separate",["s moves into drop.","len borrows s immutably until it returns."]),
    ] {
        in_body("rare/shared_actions",body,move |t| {
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let col=pic.columns.iter().find(|c|c.slot==var(t,"s")).unwrap();
            let dots=col.dots.iter().map(|d|d.text().words()).collect::<Vec<_>>();
            let relevant=dots.iter().filter(|s|expected.iter().any(|action|s.contains(action))).count();
            assert_eq!(relevant,if body=="choose" {1} else {2},"{body} {dots:?}");
            for action in expected {
                assert!(dots.iter().any(|s|s.contains(action)),"{body} {dots:?}");
                assert!(pic.arrows.iter().any(|a|a.mark.text().words()==action),"{body} {action}");
            }
        });
    }
}

#[test]
fn index_accesses_and_their_ends_can_be_sequential_or_exclusive() {
    in_body("rare/shared_actions","indexing",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let v=pic.columns.iter().find(|c|c.slot==var(t,"v")).unwrap();
        let mut accesses=v.dots.iter().filter(|d|d.text().words().contains("[]"));
        for (start,end) in [
            ("[] borrows v immutably.","The immutable borrow of v ends here."),
            ("[] may borrow v immutably.","The immutable borrow of v may end here."),
        ] {
            let mark=accesses.next().unwrap();
            let text=mark.text().words();
            assert_eq!(text.matches(start).count(),2,"{text}");
            assert_eq!(text.matches(end).count(),2,"{text}");
            let parts:Vec<_>=mark.causes.iter().filter(|r|r.data.possible()).collect();
            assert_eq!(parts.len(),if start.contains("may") {4} else {0});
            for r in parts {assert!(r.data.forks().next().is_some());}
        }
        assert!(accesses.next().is_none());
    });
}

#[test]
fn two_conditional_replacements_drop_exactly_one_old_value() {
    in_body("inline/index_result_index_mut_receipts_follow_their_arm_in_both_styles","f",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let v=pic.columns.iter().find(|c|c.slot==var(t,"v")).unwrap();
        let mark=v.dots.iter().find(|d|d.text().words().contains("s may move into")).unwrap();
        let text=mark.text().words();
        for at in ["v[0]","v[1]"] {
            let pair=format!("s may move into {at}. If it does, the String that {at} owned is dropped.");
            assert!(text.contains(&pair),"{text}");
        }
        assert_eq!(text.matches("may end here.").count(),2,"{text}");
        assert_eq!(mark.drops(false).0,crate::drawing::graph_lines::lines::Falls::Always,"{text}");
    });
}

#[test]
fn either_call_can_make_the_same_use_of_the_receiver() {
    for (file,body,name,row,expected) in [
        ("aggregate_hold_end_1941","stops_on_the_same_row","r",186,"read reborrows what r points to immutably until it returns."),
        ("borrow_target_types_q_occ","unique","f",26,"The call borrows f mutably until it returns."),
        ("learner/y54","main","v",4,"split_at_mut borrows v mutably."),
    ] {
        in_body(file,body,move|t| {
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let col=pic.columns.iter().find(|c|c.slot==var(t,name)).unwrap();
            let (_,mark)=col.drawn.dots.iter().zip(&col.dots).find(|(d,_)|d.row==row).unwrap();
            assert_eq!(mark.text().words(),expected);
            let inputs=mark.text().bullets();
            assert_eq!(inputs.len(),1);
            assert_eq!(inputs[0].inputs.len(),2);
            assert!(mark.causes.iter().all(|r|!r.data.possible()));
        });
    }
}

#[test]
fn one_scope_end_can_have_three_jumps_and_a_shared_cleanup() {
    in_body("rare/guard_exit_selection","single",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let mark=pic.columns.iter().flat_map(|c|&c.dots)
            .find(|m|m.text().words().contains("pop moves an Option")).unwrap();
        let text=mark.text().words();
        assert_eq!(text.matches("out of scope").count(),1,"{text}");
        // The binding is committed only after the guard succeeds.
        // On that path it always takes this one payload.
        assert!(text.contains("The value inside Some moves into w."),"{text}");
        assert!(text.contains("goes out of scope. If it still owns an Option<String>, that is dropped here."),"{text}");
        let ends=mark.causes.iter().filter(|r|matches!(r.data,
            rustviz_words::Fact::Event {what:rustviz_words::Event::Leaves{..},..})).collect::<Vec<_>>();
        assert_eq!(ends.iter().filter_map(|r|r.jump).collect::<BTreeSet<_>>().len(),3);
        assert_eq!(ends.iter().filter_map(|r|r.piece).collect::<BTreeSet<_>>().len(),3);
        assert!(ends.iter().all(|r|r.individual.is_some() && !r.data.possible()),"{ends:?}");
        assert_eq!(mark.drops(false).0,crate::drawing::graph_lines::lines::Falls::Sometimes);
    });
}

#[test]
fn an_exit_and_its_effect_can_be_qualified_by_different_choices() {
    for (body,ending) in [("third_way","s may go out of scope here."),("all_leave","s goes out of scope.")] {
        in_body("rare/shared_actions",body,move |t| {
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let col=pic.columns.iter().find(|c|c.slot==var(t,"s")).unwrap();
            let dot=col.dots.iter().find(|m|m.text().words().contains("If it still owns")).unwrap();
            let text=dot.text().words();
            assert_eq!(text.matches("out of scope").count(),1,"{text}");
            assert!(text.contains("s may move into drop."),"{text}");
            assert!(text.contains(ending),"{text}");
            assert_eq!(dot.drops(false).0,crate::drawing::graph_lines::lines::Falls::Sometimes);
        });
    }
}

#[test]
fn a_loan_end_at_an_entrance_has_evidence_on_each_incoming_edge() {
    use crate::drawing::{Key,project};
    for (fixture,body,owner,row,incoming,losing) in [
        ("fx3_followups","or_chain","s",6,2,1),
        ("inline/leaving_arms_two_tests_on_one_row_enter_their_arm_once","main","s",5,2,1),
        ("edition2024/chain_multiline_split_1291","three_lines","d",42,2,1),
        ("inline/corpus_txfix21_shared_stroke_crosses_block_join","demo","a",7,2,2),
        ("learner/y18","main","s",8,1,1),
    ] {
        in_body(fixture,body,move |t| {
            let pic=project(t).draw(t).unwrap();
            let column=pic.columns.iter().find(|c|c.slot==var(t,owner)).unwrap();
            let mut found=0;
            for (dot,mark) in column.drawn.dots.iter().zip(&column.dots).filter(|(d,_)|d.row==row) {
                for r in &mark.causes {
                    let (Key::End(i),Some(e))=(r.fact,r.way) else {continue};
                    let loan=t.relations.ends[i].loan;
                    let a=t.source.entered_arm(&t.graph,e).unwrap();
                    let arrivals=(0..t.graph.edges.len()).filter(|&w|
                        t.source.edges[w].contains(&a) && !t.source.sites[t.graph.edges[w].from].arms.contains(&a)
                    ).collect::<Vec<_>>();
                    let lost=|w:Way|t.relations.ends.iter().any(|end|end.edge==Some(w) && end.loan==loan);
                    assert_eq!(arrivals.len(),incoming,"{fixture}");
                    assert_eq!(arrivals.iter().filter(|&&w|lost(w)).count(),losing,"{fixture}");
                    assert_eq!(r.entering,incoming==losing,"{fixture}");
                    assert_eq!(r.row,dot.row);
                    if incoming!=losing {
                        let w=t.limits.ends[i].missing_on.unwrap();
                        assert!(arrivals.contains(&w) && !lost(w));
                        assert_eq!(r.at,t.graph.edges[e].from);
                    }
                    found+=1;
                }
            }
            assert_eq!(found,losing,"{fixture}");
        });
    }
}

#[test]
fn a_successful_pattern_has_one_input_even_with_an_exit_or_a_guard() {
    in_body("learner/y05","main",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let sentence="The value inside Some moves into s.";
        let dots:Vec<_>=pic.columns.iter().flat_map(|c|&c.dots)
            .map(|m|m.text().words()).filter(|s|s.contains(sentence)).collect();
        assert_eq!(dots.len(),2,"{dots:?}");
        assert!(dots.iter().any(|s|s=="found is read. The value inside Some moves into s. The mutable borrow of m may end here."));
        assert_eq!(pic.arrows.iter().filter(|a|a.mark.text().words()==sentence).count(),1);
    });
    in_body("book/c6_10_match_guard","main",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let sentence="n is copied into x.";
        assert_eq!(pic.arrows.iter().filter(|a|a.mark.text().words()==sentence).count(),1);
        let x=pic.columns.iter().find(|c|c.slot==var(t,"x")).unwrap();
        let tip=x.dots.iter().find(|m|m.text().words().contains("x is read.")).unwrap();
        assert!(tip.text().words().contains("x is read. x is assigned an i32."));
    });
}

#[test]
fn each_supply_is_quantified_at_its_own_written_spot() {
    use rustviz_page::plan::Spot;
    // Separate field dots, one shared receiving dot.
    in_body("or_pattern_different_values","main",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        for field in [0,1] {
            let origin=format!("The value inside Some in field {field} of the temporary (Option<String>, Option<String>)");
            let sent=format!("{origin} moves into x.");
            let received=format!("{origin} may move into x.");
            let dots=||pic.columns.iter().flat_map(|c|&c.dots);
            assert_eq!(dots().filter(|d|d.text().words().contains(&sent)).count(),1);
            let on_x=dots().filter(|d|d.text().words().contains(&received)).collect::<Vec<_>>();
            let [dot]=on_x[..] else {panic!("missing input {field}")};
            assert_eq!(dot.causes.iter().filter(|r|matches!(r.spot,Spot::Receipt{..}) &&
                r.data.possible()).count(),2);
            assert_eq!(pic.arrows.iter().filter(|a|a.mark.text().words()==sent).count(),1);
        }
    });
    // Separate dots on both ends. Each successful copy assigns x's type.
    in_body("rv3_value_origins","alternatives",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let dots=||pic.columns.iter().flat_map(|c|&c.dots);
        for variant in ["Left","Right"] {
            let sent=format!("The value inside {variant} is copied into value.");
            assert_eq!(dots().filter(|m|m.text().words()==sent).count(),1);
            assert_eq!(pic.arrows.iter().filter(|a|a.mark.text().words()==sent).count(),1);
        }
        assert_eq!(dots().filter(|m|m.text().words()=="value is assigned an i32.").count(),2);
    });
    // In pick the selected pattern itself borrows. In main both
    // references already exist when the choice of r is made.
    for (fixture,body,left,right) in [
        ("rare/payload_owners","pick",
            "body borrows the field body of the value inside Text in row.a immutably.",
            "body borrows the field body of the value inside Text in row.b immutably."),
        ("refused/or_pattern_mut_ref","main",
            "r may borrow a mutably.","r may borrow b mutably."),
    ] {
        in_body(fixture,body,move |t| {
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let dots:Vec<_>=pic.columns.iter().flat_map(|c|&c.dots).map(|m|m.text().words()).collect();
            for expected in [left,right] {
                assert_eq!(dots.iter().filter(|s|s.contains(expected)).count(),2,"{fixture} {dots:?}");
                assert_eq!(pic.arrows.iter().filter(|a|a.mark.text().words()==expected).count(),1,"{fixture} {expected}");
            }
        });
    }
}

#[test]
fn fake_shallow_guard_temporaries_inherit_scrutinee_provenance() {
    use crate::drawing::project;
    // 1. rv3_call_holder_review L54: Fake(Shallow) temporary of `definitely` must not
    // turn `definitely` into an unnamed carrier or produce duplicate bare ends on `b`.
    in_body("rv3_call_holder_review","returned_variants",|t| {
        let pic=project(t).draw(t).unwrap();
        let a=pic.columns.iter().find(|c|t.vars[c.slot].label=="a").unwrap();
        let (_, dot_a)=a.drawn.dots.iter().zip(&a.dots).find(|(dd,_)|dd.row==54).unwrap();
        assert_eq!(dot_a.text().words(), "definitely isn’t used after this, so the immutable borrow of a ends here.");
        let b=pic.columns.iter().find(|c|t.vars[c.slot].label=="b").unwrap();
        let (_, dot_b)=b.drawn.dots.iter().zip(&b.dots).find(|(dd,_)|dd.row==54).unwrap();
        let b_words=dot_b.text().words();
        assert!(b_words.contains("definitely isn’t used after this, so the immutable borrow of b ends here."), "{b_words}");
        assert_eq!(b_words.matches("The immutable borrow of b ends here.").count(), 1, "{b_words}");
    });
    // 2. p4_arm_review L16: `match r { "a" if c => {}, _ => {} }` keeps `s` borrowed only
    // via Fake(Shallow) guard temporaries of `r`, so `r` must still be named as holder.
    in_body("p4_arm_review","compared",|t| {
        let pic=project(t).draw(t).unwrap();
        let s=pic.columns.iter().find(|c|t.vars[c.slot].label=="s").unwrap();
        let (_, dot_s)=s.drawn.dots.iter().zip(&s.dots).find(|(dd,_)|dd.row==16).unwrap();
        assert_eq!(dot_s.text().words(), "r isn’t used after this, so the immutable borrow of s ends here.");
    });
    // 3. Unnamed guard scrutinee (`match &mut self.water { Some(level) if ... }`):
    // Fake(Shallow) temporary inherits Unnamed, so `Some(_)` must stay bare (never naming `level`).
    in_body("learner/match_mut_self_field_guard_refill","Kettle::pour",|t| {
        let pic=project(t).draw(t).unwrap();
        let w=pic.columns.iter().find(|c|t.vars[c.slot].label.ends_with("water")).unwrap();
        let (_, dot_w)=w.drawn.dots.iter().zip(&w.dots).find(|(dd,_)|dd.row==12).unwrap();
        let words=dot_w.text().words();
        assert!(!words.contains("level"), "{words}");
        assert_eq!(words, "The mutable borrow of self.water may end here.");
    });
}

#[test]
fn two_phase_repoint_preserves_same_statement_carrier_provenance() {
    use crate::drawing::project;
    in_body("nrfix2_twophase_repoint","main",|t| {
        let pic=project(t).draw(t).unwrap();
        for (lender, row, holder) in [("b", 19, "q"), ("d", 24, "p"), ("f", 29, "h"), ("k", 39, "m")] {
            let col=pic.columns.iter().find(|c|t.vars[c.slot].label==lender).unwrap();
            let (_, dot)=col.drawn.dots.iter().zip(&col.dots).find(|(dd,_)|dd.row==row).unwrap();
            let words=dot.text().words();
            assert!(words.contains(&format!("{holder} isn’t used after this, so the mutable borrow of {lender} ends here.")), "{lender}@L{row}: {words}");
        }
    });
    in_body("known_bugs/1621_two_phase_reborrow","main",|t| {
        let pic=project(t).draw(t).unwrap();
        let b=pic.columns.iter().find(|c|t.vars[c.slot].label=="b").unwrap();
        let (_, dot)=b.drawn.dots.iter().zip(&b.dots).find(|(dd,_)|dd.row==22).unwrap();
        assert!(dot.text().words().contains("q isn’t used after this, so the mutable borrow of b ends here."), "{}", dot.text().words());
    });
    in_body("inline/tooltip_source_arguments_saved_before_reassignment","main",|t| {
        let pic=project(t).draw(t).unwrap();
        let right=pic.columns.iter().find(|c|t.vars[c.slot].label=="right").unwrap();
        let (_, dot)=right.drawn.dots.iter().zip(&right.dots).find(|(dd,_)|dd.row==11).unwrap();
        assert!(dot.text().words().contains("p isn’t used after this, so the mutable borrow of right ends here."), "{}", dot.text().words());
    });
}

#[test]
fn a_pattern_takes_a_part_at_its_own_instruction() {
    use rustviz_page::plan::{End,Spot,Tip,What};
    use rustviz_words::{Event,Fact,Passage};
    let source=include_str!("../../../tests/rare/call_parts.rs");
    for (body,binding,producer,kind,selected,words) in [
        ("whole","text","String::new",What::Move,false,"String::new moves a String into text."),
        ("variant","text","words",What::Move,true,"The value inside Some moves into text."),
        ("repeat","next","pop",What::Move,true,"The value inside Some moves into next."),
        ("number","n","count",What::Copy,true,"The value inside Some is copied into n."),
        ("two","left","pair",What::Move,true,"field 0 of the temporary (String, String) moves into left."),
        ("two","right","pair",What::Move,true,"field 1 of the temporary (String, String) moves into right."),
        ("nested_fields","word","nested",What::Move,true,"The field 0 of the value inside Some moves into word."),
        ("nested_fields","index","nested",What::Copy,true,"The field 1 of the value inside Some is copied into index."),
        ("link","r","find",What::Move,true,"r is assigned a mutable reference that borrows what slot points to."),
    ] {
        in_body("rare/call_parts",body,move |t| {
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let id=var(t,binding);
            let a=pic.arrows.iter().find(|a|
                matches!(a.from,End::Call(f) if t.steps[f].invocation().is_some_and(|c|c.spelling().0==producer))
                && matches!(a.to,End::Dot(i,_) if pic.columns[i].slot==id)).unwrap();
            assert_eq!(a.what,kind);
            assert_eq!(a.mark.text().words(),words);
            let End::Dot(c,d)=a.to else {unreachable!()};
            let dot=pic.columns[c].dots[d].text().words();
            assert!(dot.contains(words),"{dot} misses {words}");
            let r=&a.mark.causes[0];
            let Fact::Event{what:Event::Transfer(Passage::Result {to,from,..}),..}=&r.data else {panic!()};
            let Tip::Column(s,at)=to.delivered.receiver else {panic!()};
            assert_eq!(s,id);
            let piece=r.piece.unwrap();
            let fragment=&source[piece.0..piece.1];
            if selected {
                let Some(Tip::Column(slot,n))=to.delivered.selected else {panic!("{body}")};
                assert_ne!(*from,Tip::Call(n));
                assert_eq!(at,n);
                assert!(t.steps[n].uses.iter().any(|u|u.slot==slot));
                assert!(!t.vars[slot].key.projection.is_empty());
                assert_eq!(r.spot,Spot::Departure {at});
                assert!(fragment.contains(binding),"{fragment} misses {binding}");
            } else {
                assert_eq!(to.delivered.selected,None);
                assert!(fragment.contains(producer));
            }
        });
    }
}

#[test]
fn an_arrow_can_pass_the_action_its_sentence_describes() {
    use rustviz_page::plan::{End,Tip};
    use rustviz_words::{Event,Fact};
    in_body("rare/call_parts","choice",|t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let z=var(t,"other");
        for (label,words) in [("a","a is borrowed mutably."),("b","b moves into the new tuple.")] {
            let s=var(t,label);
            let a=pic.arrows.iter().find(|a|
                matches!(a.from,End::Dot(i,_) if pic.columns[i].slot==s)
                && matches!(a.to,End::Dot(i,_) if pic.columns[i].slot==z)).unwrap();
            assert_eq!(a.mark.text().words(),words);
            let End::Dot(i,j)=a.from else {panic!()};
            assert!(pic.columns[i].dots[j].text().words().contains(words));
            let r=&a.mark.causes[0];
            let Fact::Event{what:Event::Transfer(p),..}=&r.data else {panic!()};
            let (_,Tip::Column(_,at))=p.delivery().unwrap() else {panic!()};
            assert!(matches!(*p.ends().1,Tip::Column(slot,n) if slot==z && n!=*at));
            assert!(r.data.forks().next().is_none());
        }
    });
}

#[test]
fn a_whole_return_a_selected_operand_and_a_conversion_have_distinct_spots() {
    use rustviz_page::plan::{End,What};
    let source=include_str!("../../../tests/rare/call_parts.rs");
    for (body,producer,binding,kind,piece,words) in [
        ("complete","words","other",What::Move,"words()","words may move an Option into other."),
        ("overwrite","make","right",What::Move,"right","field right of the temporary Words moves into right."),
        ("extract","words","word",What::Move,"words()?","When ? succeeds, word is assigned a String."),
        ("built","words","pair",What::Move,"words()?","When ? succeeds, the value inside Some moves into the new tuple."),
        ("copied","fallible","pair",What::Copy,"fallible()?","When ? succeeds, the value inside Ok is copied into the new tuple."),
    ] {
        in_body("rare/call_parts",body,move |t| {
            let pic=crate::drawing::project(t).draw(t).unwrap();
            let id=var(t,binding);
            let a=pic.arrows.iter().find(|a|
                matches!(a.from,End::Call(f) if t.steps[f].invocation().is_some_and(|c|c.spelling().0==producer))
                && matches!(a.to,End::Dot(i,_) if pic.columns[i].slot==id)).unwrap_or_else(||panic!("{body}"));
            assert_eq!(a.what,kind);
            assert_eq!(a.mark.text().words(),words);
            let rustviz_page::plan::Piece(lo,hi)=a.mark.causes[0].piece.unwrap();
            assert_eq!(&source[lo..hi],piece);
            if body=="complete" {
                let End::Dot(c,d)=a.to else {unreachable!()};
                let dot=&pic.columns[c].dots[d];
                assert!(dot.text().words().contains("words moves an Option into other."));
                for r in &dot.causes {
                    if r.data.forks().next().is_some() {continue}
                    if matches!(r.spot,rustviz_page::plan::Spot::Receipt {..}) {
                        let rustviz_page::plan::Piece(lo,hi)=r.piece.unwrap();
                        assert_eq!(&source[lo..hi],"other");
                    }
                }
            }
        });
    }
    let source=include_str!("../../../tests/rv3_call_result_projections.rs");
    in_body("rv3_call_result_projections","return_field",move |t| {
        let pic=crate::drawing::project(t).draw(t).unwrap();
        let mark=&pic.arrows.iter().find(|a| matches!(a.from,End::Call(_)) && a.to==End::Caller).unwrap().mark;
        assert_eq!(mark.text().words(),"A String is returned to the caller.");
        let rustviz_page::plan::Piece(lo,hi)=mark.causes[0].piece.unwrap();
        assert_eq!(&source[lo..hi],"pair().name");
    });
}
