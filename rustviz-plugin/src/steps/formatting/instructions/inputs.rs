//! A borrowed scalar can have a different assignment on each visit.
//! Look up the actual place in the package. The last block visited
//! while reading the body need not supply this address on this way.
use super::*;

#[derive(Default)]
pub(super) struct Definitions {
    writes: BTreeMap<Local, Vec<Location>>,
    positions: BTreeMap<Location, usize>,
}

impl Definitions {
    pub(super) fn read(b: &Body<'_>, ops: &[Location]) -> Self {
        let mut index = Self::default();
        for (i, &loc) in ops.iter().enumerate() {
            let bb = &b[loc.block];
            let dest = match bb.statements.get(loc.statement_index).map(|s| &s.kind) {
                Some(S::Assign(a))
                    if matches!(
                        a.1,
                        R::Ref(..)
                            | R::UnaryOp(..)
                            | R::BinaryOp(..)
                            | R::Use(..)
                            | R::Aggregate(..)
                    ) =>
                {
                    a.0.as_local()
                }
                None => match bb.terminator().kind {
                    T::Call {
                        destination,
                        target: Some(_),
                        ..
                    } => destination.as_local(),
                    _ => None,
                },
                _ => None,
            };
            if let Some(local) = dest {
                index.writes.entry(local).or_default().push(loc);
                index.positions.insert(loc, i);
            }
        }
        index
    }

    // Generated tuple fields and the loads of promoted addresses
    // have one definition. The borrowed value can have several.
    pub(super) fn single(&self, local: Local) -> Option<(usize, Location)> {
        let &[at] = self.writes.get(&local)?.as_slice() else {
            return None;
        };
        Some((self.positions[&at], at))
    }
}

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn storage_for(
        &self,
        place: mir::Place<'tcx>,
        local: Local,
    ) -> Option<InputStorage> {
        let source = self.ty(place.local);
        let target = self.ty(local);
        match place.projection.as_ref() {
            [P::Deref] if self.same(target, source) && pointee(target).is_some() => {
                Some(InputStorage::Element)
            }
            [] if self.same(pointee(target)?, source) => {
                let kind = lowered::classify(self.tcx, self.file, source, self.span).ok()?;
                if kind.marked_result() {
                    Some(InputStorage::Owner {
                        drops: kind.needs_drop(),
                    })
                } else {
                    Some(InputStorage::Private)
                }
            }
            _ => None,
        }
    }

    pub(super) fn input(
        &self,
        local: Local,
        address: Span,
        storage: &InputStorage,
    ) -> Option<(Site, Vec<Location>)> {
        let writes = self.definitions.writes.get(&local)?;
        if matches!(storage, InputStorage::Element) {
            let [at] = writes[..] else { return None };
            let span = self.body.source_info(at).span;
            if span.from_expansion()
                || !address.contains(span)
                || self.body.terminator_loc(at.block) != at
                || !matches!(
                    self.body[at.block].terminator().kind,
                    T::Call {
                        call_source: mir::CallSource::OverloadedOperator,
                        ..
                    }
                )
            {
                return None;
            }
            return Some((self.file.original_site(address)?, writes.clone()));
        }
        if matches!(*self.ty(local).kind(), ty::Ref(_, _, mir::Mutability::Mut)) {
            return None;
        }
        // For a directly printed vec! or format! the generated
        // address can itself be in the definition of that macro.
        // The producer then identifies its written invocation.
        if let [at] = writes[..] {
            if let Some(&site) = self.macro_results.get(&at) {
                let span = self.body.source_info(at).span;
                if address.from_expansion()
                    && (span.lo(), span.hi()) == (address.lo(), address.hi())
                {
                    return Some((site, writes.clone()));
                }
            }
        }
        // A block or choice lends the place filled by its selected
        // tail. The definition can precede a departure. Check *every*
        // definition against this input. inputs() checks one per visit.
        let outer = self.file.original_site(address)?;
        for at in writes {
            let span = self.body.source_info(*at).span;
            let source = if let Some(&site) = self.macro_results.get(at) {
                site
            } else {
                if span.from_expansion() {
                    return None;
                }
                self.file.original_site(span)?
            };
            if source.start < outer.start || source.end > outer.end {
                return None;
            }
        }
        Some((outer, writes.clone()))
    }
}

impl Temporary {
    pub(in crate::steps) fn whole(&self) -> bool {
        matches!(self.storage, InputStorage::Owner { .. })
    }
    pub(super) fn drops(&self) -> bool {
        matches!(self.storage, InputStorage::Owner { drops: true })
    }
    pub(in crate::steps) fn element(&self) -> bool {
        matches!(self.storage, InputStorage::Element)
    }

    /// An explicit address of an indexed place forwards the address
    /// returned by Index. Check the actual destination of the call,
    /// even when two calls have the very same return type.
    pub(in crate::steps) fn receives(&self, body: &Body<'_>, at: Location) -> bool {
        if self.producers.contains(&at) {
            return true;
        }
        let [loc] = self.producers[..] else {
            return false;
        };
        let Some((_, R::Ref(_, mir::BorrowKind::Shared, p))) = assigned(body, loc) else {
            return false;
        };
        matches!(p.projection.as_ref(), [P::Deref])
            && body.terminator_loc(at.block) == at
            && matches!(&body[at.block].terminator().kind,
                T::Call { destination, target: Some(_), .. }
                if destination.as_local() == Some(p.local))
    }
}

impl Program {
    pub(in crate::steps) fn inputs(
        &self,
        b: &Body<'_>,
        paths: &crate::steps::Paths<Vec<usize>>,
    ) -> Check<()> {
        if self.temporaries.is_empty() {
            return Ok(());
        }
        let ways = lowered::visits(b, paths);
        for temp in self.temporaries.values() {
            lowered::definitions(b, &ways, &temp.producers, temp.borrow)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn both_writes_are_needed_for_the_one_printed_address() {
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("84/printing_a_test", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "both")
            .unwrap();
        let mut chain = lowered::read(tcx, &file, def).unwrap();
        let b = &rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def).body;
        let path = &chain.normal;
        let check = |forms: &Program| forms.inputs(b, path);
        let forms = &mut chain.formats;
        let (&slot, temp) = forms.temporaries.first_key_value().unwrap();
        assert_eq!(temp.producers.len(), 2);
        check(forms).unwrap();
        let assignments = temp.producers.clone();
        for &one in &assignments {
            for writes in [vec![one], vec![one, one]] {
                forms.temporaries.get_mut(&slot).unwrap().producers = writes;
                assert!(check(forms).is_err());
            }
        }
    })
}
