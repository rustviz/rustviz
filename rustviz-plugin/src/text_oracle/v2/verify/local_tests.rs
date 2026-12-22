//! Name the decision on the marked edge. A branch-specific last
//! use does not require the method call on every trip through a loop.
//! The call and its exact Boolean result must qualify this one exit.
use super::*;
use rustc_hir::{Node, PatExpr, PatExprKind, PatKind};

#[derive(Serialize)]
pub(in super::super) enum LocalTest {
    Call(Cue),
    First {
        #[serde(serialize_with = "location")]
        length: Location,
        #[serde(serialize_with = "location")]
        comparison: Location,
        count: usize,
        text: String,
        matches: bool,
    },
}

impl<'tcx> Compiler<'_, 'tcx> {
    fn direct_limit_test(&self, p: &Proven) -> Option<LocalTest> {
        let Fact::DirectLimit {
            limit: ReferenceLimitKind::Branch,
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Edge(split, leg) = p.domain.witness else {
            return None;
        };
        if p.arm != Some((split, leg)) || p.cue.is_some() {
            return None;
        }
        let cue = self.tested_call((split, leg))?;
        let Cue::CallTest {
            call,
            value,
            expression,
            written,
        } = &cue
        else {
            return None;
        };
        // Check HIR identity and direct use of the Boolean a second
        // way, then recover both real edges from the call's return.
        self.check_call_test(split, *call, *expression, written)?;
        let ends = self.tested_outcomes(*call)?;
        if split != ends.split || leg != if *value { ends.yes } else { ends.no } {
            return None;
        }
        Some(LocalTest::Call(cue))
    }

    // An exact length followed by str::eq on the first element.
    // These are separate switches. A failed string comparison still
    // requires the length to match. Never infer that a whole arm
    // matched; later elements or a guard can require more tests.
    fn first_element_test(&self, p: &Proven) -> Option<LocalTest> {
        let Cue::All(terms) = p.cue()? else {
            return None;
        };
        let [(
            a,
            b,
            Cue::Comparison {
                slice: Some(size),
                value: true,
                definition,
                ..
            },
        ), (
            x,
            y,
            Cue::Comparison {
                slice: None,
                written: None,
                condition: None,
                value,
                definition: compared,
            },
        )] = terms.as_slice()
        else {
            return None;
        };
        let edge = p.arm()?;
        let &[length_edge] = self.prerequisites(edge.0)?.as_slice() else {
            return None;
        };
        if size.minimum
            || size.count == 0
            || *a != format!("{:?}", length_edge.0)
            || *b != format!("{:?}", length_edge.1)
            || *x != format!("{:?}", edge.0)
            || *y != format!("{:?}", edge.1)
        {
            return None;
        }
        self.selected_operation(p, edge)?;
        let TerminatorKind::SwitchInt { discr, targets } = self.term(length_edge.0)? else {
            return None;
        };
        let &[length] = self
            .definitions
            .get(&discr.place()?.as_local()?)?
            .as_slice()
        else {
            return None;
        };
        let (actual, Some(root)) = self.slice_length(length)? else {
            return None;
        };
        if actual != *size
            || *definition != format!("{length:?}")
            || targets.target_for_value(1).start_location() != length_edge.1
            || targets.target_for_value(0) == length_edge.1.block
            || !root.projection.is_empty()
            || self.exposed.contains(&root.local)
        {
            return None;
        }
        let comparison = self.mir.terminator_loc(length_edge.1.block);
        let ends = self.tested_outcomes(comparison)?;
        if *compared != format!("{comparison:?}")
            || edge.0 != ends.split
            || edge.1 != if *value { ends.yes } else { ends.no }
        {
            return None;
        }
        let TerminatorKind::Call { func, args, .. } = self.term(comparison)? else {
            return None;
        };
        let [receiver, pattern] = &args[..] else {
            return None;
        };
        let borrowed = receiver.node.place()?.as_local()?;
        let &[take] = self.definitions.get(&borrowed)?.as_slice() else {
            return None;
        };
        let (t, Rvalue::Ref(_, BorrowKind::Shared, place)) = self.assignment(take)? else {
            return None;
        };
        let [ProjectionElem::Deref, ProjectionElem::ConstantIndex {
            offset: 0,
            min_length,
            from_end: false,
        }, ProjectionElem::Deref] = place.projection.as_slice()
        else {
            return None;
        };
        if *min_length != size.count as u64
            || place.local != root.local
            || length_edge.1 != take
            || self.straight(take, comparison) != Some(1)
            || t.as_local() != Some(borrowed)
            || self.exposed.contains(&borrowed)
        {
            return None;
        }
        let text = self.tested_string(func, *place, &pattern.node)?;
        let slice = self.mir.source_info(length).span;
        let item = self.mir.source_info(comparison).span;
        if item.is_dummy()
            || item.from_expansion()
            || !slice.contains(item)
            || !self.mir.source_info(take).span.source_equal(item)
        {
            return None;
        }
        // Validate both spans against the same slice pattern, including
        // the literal's value. The MIR constant alone cannot select it.
        let owner = self
            .tcx
            .local_def_id_to_hir_id(self.mir.source.def_id().as_local()?)
            .owner;
        let hits=self.tcx.hir_owner_nodes(owner).nodes.iter().filter_map(|node| {
            let Node::Pat(pat)=node.node else {return None};
            let PatKind::Slice([first, rest @ ..],None,[]) = pat.kind else {return None};
            let PatKind::Expr(PatExpr {kind: PatExprKind::Lit{lit,negated:false},..})=first.kind else {return None};
            (pat.span.source_equal(slice) && rest.len()+1==size.count && first.span.source_equal(item)
                && matches!(lit.node,rustc_ast::LitKind::Str(symbol,_) if symbol.as_str()==text))
                .then_some(())
        }).count();
        (hits == 1).then_some(LocalTest::First {
            length,
            comparison,
            count: size.count,
            text,
            matches: *value,
        })
    }

    pub(super) fn local_tests(&self, out: &mut [Proven]) {
        for p in out {
            if p.contrast.is_some()
                || p.both.is_some()
                || p.arm.is_none()
                || !matches!(
                    p.fact(),
                    Fact::DirectLimit { .. }
                        | Fact::CallerBoundary { .. }
                        | Fact::Reserve { .. }
                        | Fact::Activate { .. }
                        | Fact::End { .. }
                        | Fact::Borrow { .. }
                )
                || templates::prefix(p).as_deref() != Some("On this path, ")
            {
                continue;
            }
            if let Some(test) = self
                .direct_limit_test(p)
                .or_else(|| self.first_element_test(p))
            {
                p.execution.local_test = Some(Box::new(test));
                let (full, brief) = templates::render(p);
                if [full, brief]
                    .iter()
                    .any(|s| s.split_whitespace().count() > 25)
                {
                    p.execution.local_test = None;
                }
            }
        }
    }
}
