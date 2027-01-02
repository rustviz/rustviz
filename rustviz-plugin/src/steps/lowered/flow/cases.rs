//! A switch table describes the *values* selecting each target. For a flat
//! match the imaginary edges link the candidates in written order.
//! A refutable let has one candidate and an edge to failure.
//! Prove that those extra arrivals carry the very same prefix as the
//! direct switch edges before following just the real continuations.
use super::*;
use crate::steps::history::{Label, Selector};

pub(in crate::steps) struct Match {
    pub span: Span,
    pub tag: Option<mir::Local>,
    pub through: Option<Inspection>,
    boolean: bool,
    // The switch on an if let is attributed to the one pattern.
    predicate: Option<Site>,
    labels: Vec<(Option<Site>, Selector)>,
}

// The switch inspects *p. The mention distinguishes *p from
// a reference matched against a dereferencing pattern.
pub(in crate::steps) struct Inspection {
    pub pointer: mir::Local,
    pub explicit: bool,
}

impl Match {
    pub fn accept(&self, pattern: Site) -> Option<Label> {
        let &[(Some(first), selector), (None, other)] = self.labels.as_slice() else {
            return None;
        };
        if self.predicate != Some(pattern)
            || first != pattern
            || selector == Selector::Rest
            || (!self.boolean && other != Selector::Rest)
        {
            return None;
        }
        Some(Label::Let { pattern, selector })
    }

    // A bool's fallback tests the other truth value. The final
    // candidate alone can have spelled that value as a wildcard.
    pub fn label(&self, index: usize, pattern: Site, wildcard: bool) -> Option<Label> {
        let &(span, mut selector) = self.labels.get(index)?;
        if self.predicate.is_some() || span.is_some_and(|s| s != pattern) {
            return None;
        }
        if wildcard {
            if index + 1 != self.labels.len() || (!self.boolean && selector != Selector::Rest) {
                return None;
            }
            selector = Selector::Rest;
        } else if selector == Selector::Rest {
            return None;
        }
        Some(Label::Case { pattern, selector })
    }
}

#[derive(Default)]
pub(super) struct Markers {
    // Reverse topological order. Every false edge and unreachable
    // terminator must belong to exactly one switch.
    pub pending: BTreeSet<BasicBlock>,
    pub statements: BTreeSet<mir::Location>,
}

struct Scrutinee<'tcx> {
    place: Place<'tcx>,
    mentioned: Place<'tcx>,
    span: Span,
    tag: Option<mir::Local>,
}

// Each ordinary entry has a switch key (None for otherwise) and
// a selector. The two differ for enum discriminants and bools.
type Entries = BTreeMap<BasicBlock, (Option<u128>, Selector)>;

impl Markers {
    pub fn switch<'tcx>(
        &mut self,
        tcx: TyCtxt<'tcx>,
        file: &File,
        b: &Body<'tcx>,
        bb: BasicBlock,
        counts: &[usize],
    ) -> Check<Switch> {
        let block = &b[bb];
        let t = block.terminator();
        let at = t.source_info.span;
        let bad = (Branch, at);
        let T::SwitchInt { discr, targets } = &t.kind else {
            return Err(bad);
        };
        if targets.all_targets().len() > MAX_WAYS + 1 {
            return Err(bad);
        }
        if matches!(discr, Operand::Move(p) if b.local_decls[p.local].ty.is_bool())
            && matches!(targets.as_static_if(), Some((0, _, _)))
        {
            // An if tests a compiler temporary, true before false.
            return Ok(Switch {
                test: file.written(at)?,
                join: mir::START_BLOCK,
                cases: vec![None, Some(0)],
                matching: None,
            });
        }

        let subject = self.subject(tcx, b, bb, discr, counts)?;
        let entries = self.entries(tcx, b, bb, &subject, targets)?;
        self.order(tcx, file, b, bb, subject, entries)
    }

    // A decision can apply one built-in dereference to the
    // mentioned local. A scalar switch copies the selected place.
    // A variant switch consumes the intervening discriminant.
    fn subject<'tcx>(
        &mut self,
        tcx: TyCtxt<'tcx>,
        b: &Body<'tcx>,
        bb: BasicBlock,
        discr: &Operand<'tcx>,
        counts: &[usize],
    ) -> Check<Scrutinee<'tcx>> {
        let block = &b[bb];
        let at = block.terminator().source_info.span;
        let bad = (Branch, at);
        let (place_read, tag) = match discr {
            Operand::Move(p) => {
                let dst = &b.local_decls[p.local];
                let last = block.statements.last().ok_or(bad)?;
                let S::Assign(pair) = &last.kind else {
                    return Err(bad);
                };
                let Rvalue::Discriminant(input) = pair.1 else {
                    return Err(bad);
                };
                if pair.0 != *p
                    || p.as_local().is_none()
                    || !(input.projection.is_empty()
                        || matches!(input.projection.as_ref(), [mir::PlaceElem::Deref]))
                    || dst.is_user_variable()
                    || p.local.index() <= b.arg_count
                    || counts[p.local.index()] != 2
                    || dst.ty
                        != place_type(tcx, b, input, false)
                            .ok_or(bad)?
                            .discriminant_ty(tcx)
                {
                    return Err(bad);
                }
                (input, Some(input.local))
            }
            Operand::Copy(p) => (*p, None),
            _ => return Err(bad),
        };
        let end = block.statements.len();
        let start = end.checked_sub(1 + usize::from(tag.is_some())).ok_or(bad)?;
        let mention = &block.statements[start];
        let span = mention.source_info.span;
        let S::PlaceMention(p) = &mention.kind else {
            return Err(bad);
        };
        let mentioned = **p;
        if span.from_expansion()
            || (mentioned != place_read
                && !(mentioned.as_local() == Some(place_read.local)
                    && matches!(place_read.projection.as_ref(), [mir::PlaceElem::Deref])))
        {
            return Err(bad);
        }
        for statement_index in start..end {
            if block.statements[statement_index].source_info.span != span
                || !self.statements.insert(mir::Location {
                    block: bb,
                    statement_index,
                })
            {
                return Err(bad);
            }
        }
        Ok(Scrutinee {
            place: place_read,
            mentioned,
            span,
            tag,
        })
    }

    fn entries<'tcx>(
        &mut self,
        tcx: TyCtxt<'tcx>,
        b: &Body<'tcx>,
        bb: BasicBlock,
        subject: &Scrutinee<'tcx>,
        targets: &SwitchTargets,
    ) -> Check<Entries> {
        let Scrutinee {
            place: place_read,
            mentioned,
            span,
            tag,
        } = *subject;
        let bad = (Branch, b[bb].terminator().source_info.span);
        let ty = place_type(tcx, b, place_read, false).ok_or(bad)?;
        let mut variants = BTreeMap::new();
        match (tag, *ty.kind()) {
            (None, ty::Bool) if matches!(targets.as_static_if(), Some((0, _, _))) => {}
            (None, ty::Char | ty::Int(..) | ty::Uint(..)) => {}
            (Some(_), ty::Adt(d, _)) if d.is_enum() => {
                for (i, disc) in d.discriminants(tcx) {
                    if variants.insert(disc.val, i.index()).is_some() {
                        return Err(bad);
                    }
                }
            }
            _ => return Err(bad),
        }
        let mut table = BTreeMap::new();
        let mut keys = BTreeSet::new();
        for (value, target) in targets.iter() {
            let label = if tag.is_some() {
                let index = variants.remove(&value).ok_or(bad)?;
                Selector::Variant(index)
            } else {
                Selector::Bits(value)
            };
            if !keys.insert(value) || table.insert(target, (Some(value), label)).is_some() {
                return Err(bad);
            }
        }
        let other = targets.otherwise();
        if table.contains_key(&other) {
            return Err(bad);
        }
        if tag.is_some() && variants.is_empty() {
            // No discriminant can reach this edge. On this pin the
            // whole suffix is one fake read followed by unreachable.
            let dead = &b[other];
            let [read] = &dead.statements[..] else {
                return Err(bad);
            };
            if !matches!(&read.kind,S::FakeRead(pair) if matches!(pair.0,mir::FakeReadCause::ForMatchedPlace(None)) && pair.1==mentioned)
                || !matches!(dead.terminator().kind, T::Unreachable)
                || read.source_info.span != span
                || dead.terminator().source_info.span != span
                || b.basic_blocks.predecessors()[other].as_slice() != [bb]
                || !self.pending.remove(&other)
                || !self.statements.insert(mir::Location {
                    block: other,
                    statement_index: 0,
                })
            {
                return Err(bad);
            }
        } else {
            table.insert(
                other,
                (
                    None,
                    if ty.is_bool() {
                        Selector::Bits(1)
                    } else {
                        Selector::Rest
                    },
                ),
            );
        }

        Ok(table)
    }

    fn order<'tcx>(
        &mut self,
        tcx: TyCtxt<'tcx>,
        file: &File,
        b: &Body<'tcx>,
        bb: BasicBlock,
        subject: Scrutinee<'tcx>,
        mut table: Entries,
    ) -> Check<Switch> {
        let Scrutinee {
            place,
            mentioned,
            span,
            tag,
        } = subject;
        let head = b[bb].terminator().source_info.span;
        let bad = (Branch, head);
        // Match starts before its subject and ends with it. The
        // decision tree of a refutable let starts at the pattern.
        let predicate = if head.lo() < span.lo() && head.hi() == span.hi() {
            None
        } else if head.hi() < span.lo() && table.len() == 2 {
            Some(file.written(head)?)
        } else {
            return Err(bad);
        };
        // Each candidate has the switch as a predecessor. Exactly one
        // has no other predecessor. Walk from there, removing each arm.
        let predecessors = b.basic_blocks.predecessors();
        let mut heads = table.keys().filter(|&&a| predecessors[a].len() == 1);
        let mut current = *heads.next().ok_or(bad)?;
        if heads.next().is_some() || table.len() < 2 {
            return Err(bad);
        }
        let mut cases = vec![];
        let mut labels = vec![];
        loop {
            let (key, label) = table.remove(&current).ok_or(bad)?;
            if !predecessors[current].contains(&bb)
                || predecessors[current].len() != 1 + usize::from(!cases.is_empty())
            {
                return Err(bad);
            }
            cases.push(key);
            if table.is_empty() {
                labels.push((None, label));
                break;
            }
            let candidate = &b[current];
            let t = candidate.terminator();
            let T::FalseEdge {
                imaginary_target, ..
            } = t.kind
            else {
                return Err(bad);
            };
            if !candidate.statements.is_empty() || !self.pending.remove(&current) {
                return Err(bad);
            }
            labels.push((Some(file.written(t.source_info.span)?), label));
            current = imaginary_target;
        }
        Ok(Switch {
            test: file.written(span)?,
            join: mir::START_BLOCK,
            cases,
            matching: Some(Match {
                span,
                tag,
                through: matches!(place.projection.as_ref(), [mir::PlaceElem::Deref]).then_some(
                    Inspection {
                        pointer: place.local,
                        explicit: place == mentioned,
                    },
                ),
                boolean: place_type(tcx, b, place, false).ok_or(bad)?.is_bool(),
                predicate,
                labels,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steps::compiler_test::with_compiler;

    #[test]
    fn even_an_imaginary_detour_has_to_be_paid_for() {
        with_compiler("22/order_of_arms", |tcx, file| {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == "choose")
                .unwrap();
            let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
            let orig = &facts.body;
            let count = |b| -> Check<usize> {
                let (normal, _) = blocks(tcx, b)?;
                let routes = walks(
                    tcx,
                    &file,
                    b,
                    &normal,
                    &mut Size::default(),
                    &counts(b).1,
                    Default::default(),
                )?;
                Ok(routes.paths.len())
            };
            assert_eq!(count(orig).unwrap(), 3);
            let mut blank = orig.clone();
            let block = &mut blank.basic_blocks.as_mut_preserves_cfg()[mir::START_BLOCK];
            let mention = block
                .statements
                .iter_mut()
                .find(|s| matches!(s.kind, S::PlaceMention(_)))
                .unwrap();
            mention.kind = S::Nop;
            assert!(count(&blank).is_err());
            let mut extra = orig.clone();
            let mut changed = false;
            for block in extra.basic_blocks.as_mut() {
                if let T::FalseEdge {
                    imaginary_target,
                    real_target,
                } = &mut block.terminator_mut().kind
                {
                    *imaginary_target = *real_target;
                    changed = true;
                    break;
                }
            }
            assert!(changed && count(&extra).is_err());
            let mut dead = orig.clone();
            let block = dead
                .basic_blocks
                .as_mut_preserves_cfg()
                .iter_mut()
                .find(|b| matches!(b.terminator().kind, T::Unreachable))
                .unwrap();
            block.statements.clear();
            assert!(count(&dead).is_err());
        });
    }
}
