//! Count point drops, subsequent lowering and derived site obligations
//! separately. A no-op ladder is still an original MIR Drop.
use super::*;

fn lowered<'tcx>(tcx: TyCtxt<'tcx>, b: &Body<'tcx>, t: &Table, e: &mut Expected) {
    let mut expected = BTreeSet::new();
    if !e.drops.is_empty() || b.coroutine.is_some() {
        // Lower a fresh copy. Give every Drop, even one outside the
        // execution graph, a source scope in rustc block order. Match the
        // resulting instruction by its original location and block number.
        let mut runtime = b.clone();
        let mut tags = BTreeMap::new();
        for (bb, data) in b.basic_blocks.iter_enumerated() {
            let term = data.terminator();
            if !matches!(term.kind, Term::Drop { .. }) {
                continue;
            }
            let parent = term.source_info.scope;
            let mut info = b.source_scopes[parent].clone();
            info.parent_scope = Some(parent);
            let id = runtime.source_scopes.push(info);
            runtime.basic_blocks.as_mut_preserves_cfg()[bb].terminator_mut().source_info.scope = id;
            tags.insert(id.index(), b.terminator_loc(bb));
        }
        rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut runtime);
        if let Some(layout) = runtime.coroutine_layout_raw() {
            for (v, fields) in layout.variant_fields.iter_enumerated() {
                for field in fields {
                    assert!(expected.insert((v.index(), field.index())));
                }
            }
        }
        let destructor =
            tcx.lang_items().drop_trait().and_then(|d| tcx.associated_item_def_ids(d).first().copied());
        let mut all = BTreeSet::new();
        for (bb, data) in mir::traversal::preorder(&runtime) {
            if data.is_cleanup {
                continue;
            }
            let term = data.terminator();
            let Some(&loc) = tags.get(&term.source_info.scope.index()) else {
                continue;
            };
            let Some(n) = t.graph.id(loc) else {
                continue;
            };
            let method = match &term.kind {
                Term::Call { func, .. } if func.const_fn_def().is_some_and(|(id, _)| Some(id) == destructor) => {
                    true
                }
                Term::Drop { .. } => false,
                _ => continue,
            };
            assert!(all.insert((n, bb.index(), method)));
        }
        e.note("lowered_drops", all.len());
        for (&n, d) in &t.destruction {
            let mut blocks: BTreeSet<_> = d.blocks.iter().copied().collect();
            assert_eq!(blocks.len(), d.blocks.len());
            for (method, parts) in [(true, &d.destructors), (false, &d.parts)] {
                for part in parts.values() {
                    for &bb in &part.blocks {
                        assert!(blocks.remove(&bb));
                        assert!(all.remove(&(n, bb, method)), "wrong lowered block {n} {bb}");
                    }
                }
            }
            assert!(blocks.is_empty(), "unmapped destruction {n} {blocks:?}");
        }
        assert!(all.is_empty(), "missing destruction {all:?}");
    }
    for i in 0..expected.len() {
        e.expect(Saved(i));
    }
    for s in &t.saved {
        assert!(expected.remove(&(s.variant, s.field)));
    }
    assert!(expected.is_empty(), "lost layout fields {expected:?}");
}

// Each unexpanded instruction is accounted for on each entrance. A
// dropped product can have several subplaces, a destructor can subsume
// inner instructions. Check coverage in both directions.
pub(super) fn destruction<'tcx>(tcx: TyCtxt<'tcx>, b: &Body<'tcx>, t: &Table, e: &mut Expected) {
    lowered(tcx, b, t, e);
    let mut instructions = BTreeSet::new();
    let mut visits = BTreeSet::new();
    for &at in &e.drops {
        let d = &t.destruction[&at];
        let mut parts: BTreeSet<_> = d.parts.keys().chain(d.destructors.keys()).copied().collect();
        if d.blocks.is_empty() {
            parts.insert(d.place);
        }
        let mut entrance = BTreeMap::from([(None, BTreeSet::from([At::Before(at)]))]);
        if let Some(real) = t.source.cleanup.get(&at) {
            entrance = real.clone();
        }
        assert!(!entrance.is_empty());
        for (jump, inputs) in entrance {
            assert!(!inputs.is_empty());
            let input: Vec<_> = inputs.into_iter().collect();
            assert!(visits.insert((at, jump, input.clone())));
            for &slot in &parts {
                assert!(instructions.insert((at, jump, slot)));
            }
        }
    }
    e.note("entrances", visits.len());
    let mut sites = BTreeMap::new();
    let mut members = BTreeSet::new();
    let mut fields = BTreeSet::new();
    let mut observed = BTreeSet::new();
    let mut covered = BTreeSet::new();
    for (i, c) in t.cleanup.iter().enumerate() {
        let d = &t.destruction[&c.at];
        observed.insert((c.at, c.jump, c.inputs.clone()));
        assert!(instructions.contains(&(c.at, c.jump, c.instruction)));
        covered.insert((c.at, c.jump, c.instruction));
        assert!(t.vars[c.instruction].key.contains(&t.vars[c.place].key));
        assert!(sites.insert((c.at, c.jump, c.instruction, c.place), i).is_none());
        let owner = c.subject().0;
        if !d.replaced {
            if let Some(fs) = e.fields.get(&owner) {
                fields.extend(fs.iter().map(|&f| (c.at, c.jump, owner, f)));
            }
            // Deallocating an emptied Box is still an instruction for
            // that member. Only a box opened into its own field actions
            // is subsumed by those inner actions.
            let allocation = &t.vars[c.place].key;
            let opened = d.destructors.contains_key(&c.place)
                && t.vars[c.place].ty.is_box
                && t.vars.iter().enumerate().any(|(s, v)| {
                    // The allocation can be nested under several other
                    // boxes. Its payload follows the full deref path.
                    if !allocation.contains(&v.key)
                        || d.destructors.contains_key(&s)
                        || !v.key.projection[allocation.projection.len()..].iter().all(|p| *p == Part::Deref)
                    {
                        return false;
                    }
                    c.inputs.iter().any(|&at| {
                        t.flow.certainty(&t.graph, s, at).partial
                            && t.flow.moves(&t.graph, &t.vars, s, at).any(|m| {
                                let operand = &t.vars[m.operand].key;
                                v.key.contains(operand)
                                    && matches!(
                                        operand.projection.get(v.key.projection.len()),
                                        Some(Part::Field(_))
                                    )
                            })
                    })
                });
            if c.in_parts && c.frequency != Frequency::Never && c.place != owner && !opened {
                members.insert((c.at, c.jump, c.intact.unwrap_or(c.place)));
            }
        }
        if c.outcome.is_err() {
            e.note("unproved_outcome", 1);
        }
    }
    assert_eq!(visits, observed, "drop entrances in {}", t.name);
    for &(at, jump, s) in instructions.difference(&covered) {
        let d = &t.destruction[&at];
        assert!(
            d.destructors
                .keys()
                .any(|&p| p != s && covered.contains(&(at, jump, p)) && t.vars[p].key.contains(&t.vars[s].key)),
            "lost instruction {at}:{s}"
        );
        e.note("subsumed", 1);
    }
    for i in 0..sites.len() {
        e.expect(Cleanup(i));
    }
    for (i, c) in t.cleanup.iter().enumerate() {
        if c.member {
            assert!(members.remove(&(c.at, c.jump, c.member_value().0)), "unexpected member {i} {c:?}");
            e.expect(Member(i));
        }
    }
    assert!(members.is_empty(), "lost members {members:?}");
    for i in 0..fields.len() {
        e.expect(FieldEnd(i));
    }
    for f in &t.field_ends {
        let c = &t.cleanup[f.cleanup];
        assert!(fields.remove(&(c.at, c.jump, c.subject().0, f.slot)), "unexpected field end {f:?}");
    }
    assert!(fields.is_empty(), "missing field ends {fields:?}");
}
