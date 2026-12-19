// Included only in an isolated scratch verifier by rv3_attachment_mutants.py.
// Derive the test cases from compiler inputs on this very compilation.
// Print the *same* occurrence key in the control and the mutant.
fn challenge_review(c: &mut Compiler<'_, '_>, out: &[Proven], test: &str) {
    let function = c.tcx.def_path_str(c.mir.source.def_id());
    let show = |key: String, rejected: bool| {
        eprintln!(
            "GUARD {test} {} {key} rejected={rejected}",
            function
        );
    };
    match test {
        "M02" | "M10" => {
            for (i, (&issue, loan)) in c.bwf.borrow_set.location_map().iter().enumerate() {
                let region = loan.region().as_u32();
                let points = &c.raw.regions[&region];
                for (&a, next) in &c.next {
                    let killed = c.raw.killed.contains(&(i as u32, loc(a))) && a != issue;
                    for &b in next {
                        if !c.real_edge(a, b) || c.mir[b.block].is_cleanup {
                            continue;
                        }
                        let outside = !points.contains(&loc(b));
                        if b != issue && ((test == "M02" && killed && !outside)
                            || (test == "M10" && !killed && outside && points.contains(&loc(a))))
                        {
                            show(
                                format!("loan={i} {issue:?} via {a:?}->{b:?} killed={killed} outside={outside}"),
                                !c.live_since(issue, Some(i), region, b),
                            );
                        }
                    }
                }
            }
        }
        "M03" | "M04" | "M19" | "M20" => {
            // Recompute live-out from the compiler. The signature proof also
            // requires a single definition, an unexposed slot and no mut.
            let mut live = MaybeLiveLocals
                .iterate_to_fixpoint(c.tcx, c.mir, None)
                .into_results_cursor(c.mir);
            let mut candidates = Vec::new();
            for &at in &c.reachable {
                if c.mir[at.block].is_cleanup {
                    continue;
                }
                let step = &c.raw.mir.steps[&loc(at)];
                live.seek_before_primary_effect(at);
                for &l in c.names.keys() {
                    let n = c.definitions.get(&l).map_or(0, Vec::len);
                    if !c.mir.local_decls[l].ty.is_ref()
                        || !step.uses.contains(&l.as_u32())
                        || !step.inputs.iter().any(|i| i.local == l.as_u32())
                    {
                        continue;
                    }
                    let later = live.get().contains(l);
                    let mutable = c.mir.local_decls[l].mutability.is_mut();
                    let exposed = c.exposed.contains(&l);
                    let unique = n == 1 || n == 0 && l.index() <= c.mir.arg_count;
                    let bad = match test {
                        "M03" => later && unique && !exposed && !mutable,
                        "M04" => !later && unique && !exposed && !mutable,
                        "M19" => !later && n > 1 && !mutable && !exposed,
                        _ => !later && unique && (mutable || exposed),
                    };
                    if bad && !step.defs.contains(&l.as_u32()) {
                        candidates.push((at, l, n, later, mutable, exposed))
                    }
                }
            }
            for (at, l, n, later, mutable, exposed) in candidates {
                let got = c.last_use(at, &PlaceId::local(l)).is_some();
                show(
                    format!("{at:?} {l:?} defs={n} later={later} mut={mutable} exposed={exposed}"),
                    got == (test == "M04"),
                );
            }
        }
        "M05" => {
            for (l, d) in c.mir.local_decls.iter_enumerated() {
                if let ty::Ref(_, _, m) = d.ty.kind() {
                    show(
                        format!("{l:?} {:?}", d.ty),
                        matches!((m.is_mut(), c.category(d.ty)),
                                 (true, Category::MutRef) | (false, Category::SharedRef)),
                    );
                }
            }
        }
        "M06" | "M07" => {
            for (b, block) in c.mir.basic_blocks.iter_enumerated() {
                let at = c.mir.terminator_loc(b);
                if !c.reachable.contains(&at) {continue}
                match &block.terminator().kind {
                    TerminatorKind::SwitchInt{targets,..} if test == "M06" && targets.all_targets().len() == 1 => {
                        let only = targets.otherwise().start_location();
                        show(format!("only {at:?}->{only:?}"), c.branch(only).is_none());
                    }
                    TerminatorKind::FalseEdge { real_target, imaginary_target }
                        if test == "M07" && real_target != imaginary_target => {
                        let other = imaginary_target.start_location();
                        if c.next[&at].contains(&other) {
                            show(format!("imaginary {at:?}->{other:?}"), !c.real_edge(at, other));
                        }
                    }
                    _ => {}
                }
            }
        }
        "M09" => {
            for (i, (&at, data)) in c.bwf.borrow_set.location_map().iter().enumerate() {
                if matches!(data.kind(), BorrowKind::Shared)
                    && c.names.contains_key(&data.borrowed_place().local)
                    && !c.mir[at.block].is_cleanup
                {
                    // For a named direct borrow an absent certificate is
                    // just as wrong as one with the wrong borrow kind.
                    if data.borrowed_place().projection.is_empty() {
                        show(format!("{at:?} loan={i}"), c.kind(i).is_some_and(|k|k.kind==LoanKind::Shared));
                    }
                }
            }
        }
        "M21" => {
            for p in out {
                let MarkWitness::Point(Cut::At(at)) = p.domain.witness else { continue };
                if !c.mir[at.block].is_cleanup && c.reachable.contains(&at) {
                    show(format!("normal {at:?}"), c.cleanup_origin(p).is_none());
                }
            }
        }
        "M22" => {
            // A switch on one incoming path cannot qualify work shared
            // by both arms. Require an actual route bypassing that edge.
            for (&join, entries) in &c.prev {
                if join.statement_index != 0 || c.mir[join.block].is_cleanup ||
                    entries.iter().filter(|&&a| c.real_edge(a,join)).count()<2 {continue}
                let sound = c.branch(join).is_none_or(|(split,leg)|{
                    let mut todo = vec![START_BLOCK.start_location()];
                    let mut seen = BTreeSet::new();
                    while let Some(at) = todo.pop(){
                        if at == join {return false}
                        if seen.insert(at) {
                            todo.extend(c.next[&at].iter().copied().filter(|&b|
                                (at,b)!=(split,leg) && c.real_edge(at,b) && !c.mir[b.block].is_cleanup));
                        }
                    }
                    true
                });
                show(format!("shared {join:?}"), sound);
            }
        }
        _ => {}
    }
}
