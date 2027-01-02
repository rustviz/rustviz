//! A switch table describes the *values* selecting each target. For a flat
//! match the imaginary edges link the candidates in written order.
//! A refutable let has one candidate and an edge to failure.
//! Prove that those extra arrivals carry the very same prefix as the
//! direct switch edges before following just the real continuations.
pub(super) mod ranges;
use super::*;
use crate::steps::history::{Label, Probe, Selector, Trial};

pub(in crate::steps) struct Match {
    pub span: Span,
    pub tagged: bool,
    pub through: Option<Inspection>,
    boolean: bool,
    // The switch on an if let is attributed to the one pattern.
    pub(in crate::steps::lowered) predicate: Option<Site>,
    labels: Vec<Entrance>,
}

// The switch inspects *p. The mention distinguishes *p from
// a reference matched against a dereferencing pattern.
pub(in crate::steps) struct Inspection {
    pub pointer: mir::Local,
    pub explicit: bool,
}

// A single entry can have more than one direct predecessor.
// Its extra checking predecessor always names that same group.
struct Entrance {
    at: Option<Site>,
    selectors: Vec<Selector>,
    // In a comparison chain the checking link names the
    // first subcandidate of the next written pattern.
    starts: Vec<Selector>,
}
impl Entrance {
    fn key(&self) -> Selector {
        match self.selectors.as_slice() {
            [only] => *only,
            _ => Selector::Or,
        }
    }
}

impl Match {
    pub fn len(&self) -> usize {
        self.labels.len()
    }

    pub fn options(&self, i: usize) -> Option<&[Selector]> {
        let entry = self.labels.get(i)?;
        Some(if entry.selectors.len() > 1 {
            &entry.selectors
        } else {
            &[]
        })
    }

    pub fn starts(&self, i: usize, key: Selector) -> bool {
        self.labels
            .get(i)
            .is_some_and(|e| e.starts.is_empty() || e.starts.contains(&key))
    }

    pub(super) fn direct(&self, choice: Choice) -> Option<(usize, Option<Trial>)> {
        if choice.arity == self.len() {
            return Some((choice.arm, None));
        }
        let mut n = choice.arm;
        for (i, group) in self.labels.iter().enumerate() {
            let k = group.selectors.len();
            if n < k {
                return Some((
                    i,
                    Some(Trial {
                        choice,
                        member: (k > 1).then_some(n),
                        tests: vec![Probe::Table],
                    }),
                ));
            }
            n -= k;
        }
        None
    }

    pub fn accept(&self, pattern: Site) -> Option<Label> {
        let [first, other] = self.labels.as_slice() else {
            return None;
        };
        let selector = first.key();
        if self.predicate != Some(pattern)
            || first.at != Some(pattern)
            || other.at.is_some()
            || selector == Selector::Rest
            || (!self.boolean && other.key() != Selector::Rest)
        {
            return None;
        }
        Some(Label::Let { pattern, selector })
    }

    // A bool's fallback tests the other truth value. The final
    // candidate alone can have spelled that value as a wildcard.
    pub fn label(&self, index: usize, pattern: Site, wildcard: bool) -> Option<Label> {
        let entry = self.labels.get(index)?;
        let mut selector = entry.key();
        if self.predicate.is_some() || entry.at.is_some_and(|s| s != pattern) {
            return None;
        }
        if wildcard {
            if index + 1 != self.len() || (!self.boolean && selector != Selector::Rest) {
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
    tagged: bool,
}

// Each ordinary entry has a switch key (None for otherwise) and
// a selector. The two differ for enum discriminants and bools.
type Entries = BTreeMap<BasicBlock, Vec<(Option<u128>, Selector)>>;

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
                series: None,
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
        let (place_read, tagged) = match discr {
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
                    || dst.ty != inspection(tcx, b, input).ok_or(bad)?.discriminant_ty(tcx)
                {
                    return Err(bad);
                }
                (input, true)
            }
            Operand::Copy(p) => (*p, false),
            _ => return Err(bad),
        };
        let end = block.statements.len();
        let start = end.checked_sub(1 + usize::from(tagged)).ok_or(bad)?;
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
            tagged,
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
            tagged,
        } = *subject;
        let bad = (Branch, b[bb].terminator().source_info.span);
        let ty = inspection(tcx, b, place_read).ok_or(bad)?;
        let mut variants = BTreeMap::new();
        match (tagged, *ty.kind()) {
            (false, ty::Bool) if matches!(targets.as_static_if(), Some((0, _, _))) => {}
            (false, ty::Char | ty::Int(..) | ty::Uint(..)) => {}
            (true, ty::Adt(d, _)) if d.is_enum() => {
                for (i, disc) in d.discriminants(tcx) {
                    if variants.insert(disc.val, i.index()).is_some() {
                        return Err(bad);
                    }
                }
            }
            _ => return Err(bad),
        }
        let mut table = Entries::new();
        let mut keys = BTreeSet::new();
        for (value, target) in targets.iter() {
            let label = if tagged {
                let index = variants.remove(&value).ok_or(bad)?;
                Selector::Variant(index)
            } else {
                Selector::Bits(value)
            };
            if !keys.insert(value) {
                return Err(bad);
            }
            table.entry(target).or_default().push((Some(value), label));
        }
        let other = targets.otherwise();
        if tagged && variants.is_empty() {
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
            table.entry(other).or_default().push((
                None,
                if ty.is_bool() {
                    Selector::Bits(1)
                } else {
                    Selector::Rest
                },
            ));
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
            tagged,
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
        // Account for each edge separately, including
        // repeated keys' destinations. Only the first group
        // lacks an additional imaginary predecessor.
        let predecessors = b.basic_blocks.predecessors();
        let mut heads = table
            .keys()
            .filter(|&&a| predecessors[a].iter().all(|&p| p == bb));
        let mut current = *heads.next().ok_or(bad)?;
        if heads.next().is_some() || table.len() < 2 {
            return Err(bad);
        }
        let mut previous = None;
        let mut cases = vec![];
        let mut labels = vec![];
        loop {
            let mut group = table.remove(&current).ok_or(bad)?;
            if predecessors[current].iter().filter(|&&p| p == bb).count() != group.len()
                || predecessors[current].len() != group.len() + usize::from(previous.is_some())
                || previous.is_some_and(|p| !predecessors[current].contains(&p))
            {
                return Err(bad);
            }
            group.sort_by_key(|&(_, key)| key);
            let (edges, selectors): (Vec<_>, Vec<_>) = group.into_iter().unzip();
            cases.extend(edges);
            let mut label = Entrance {
                at: None,
                selectors,
                starts: vec![],
            };
            if table.is_empty() {
                labels.push(label);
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
            label.at = Some(file.written(t.source_info.span)?);
            labels.push(label);
            previous = Some(current);
            current = imaginary_target;
        }
        Ok(Switch {
            test: file.written(span)?,
            join: mir::START_BLOCK,
            cases,
            series: None,
            matching: Some(Match {
                span,
                tagged,
                through: matches!(place.projection.as_ref(), [mir::PlaceElem::Deref]).then_some(
                    Inspection {
                        pointer: place.local,
                        explicit: place == mentioned,
                    },
                ),
                boolean: inspection(tcx, b, place).ok_or(bad)?.is_bool(),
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
