//! Permission to assign a field at the gaps crossed by a rail.
//! The existing declaration and last-use facts say nothing about
//! permission. In particular, extending a local reference to a new
//! use after an intervening access to its origin can be illegal.
use super::*;
use crate::row_space::RowOf;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;
use rustc_hir::ExprKind;
use std::ops::Range;

type Boundaries = BTreeMap<usize, (usize, usize, bool)>;

impl<'tcx> State<'_, 'tcx> {
    // These are boundaries between source statements, not points
    // during the evaluation of a multiline expression. Entry has
    // no predecessor in MIR. Include the entire set of cuts across
    // the other boundaries, including implicit unit assignments.
    fn body_gaps(c: &Compiler<'_, 'tcx>, rows: &marks::Rows) -> Option<Boundaries> {
        let def = c.mir.source.def_id().expect_local();
        let body = c.tcx.hir_maybe_body_owned_by(def)?;
        let ExprKind::Block(block, _) = body.value.kind else {
            return None;
        };
        let mut gaps = Self::block_gaps(c, rows, block, true)?;
        let owner = c.tcx.local_def_id_to_hir_id(def).owner;
        for h in c.tcx.hir_owner_nodes(owner).nodes.iter() {
            let rustc_hir::Node::Block(inner) = h.node else {
                continue;
            };
            if inner.hir_id == block.hir_id
                || inner.span.from_expansion()
                || !block.span.contains(inner.span)
            {
                continue;
            }
            if let Some(extra) = Self::block_gaps(c, rows, inner, false) {
                for (i, bounds) in extra {
                    if gaps.insert(i, bounds).is_some() {
                        return None;
                    }
                }
            }
        }
        Some(gaps)
    }

    fn block_gaps(
        c: &Compiler<'_, 'tcx>,
        rows: &marks::Rows,
        block: &rustc_hir::Block<'_>,
        outer: bool,
    ) -> Option<Boundaries> {
        let bounds = |span: rustc_span::Span| {
            if span.is_dummy() || span.from_expansion() {
                return None;
            }
            Some((
                rows.get(&c.tcx.row_of(span).0)?.0,
                rows.get(&c.tcx.end_row_of(span).0)?.0,
            ))
        };
        let (open, close) = bounds(block.span)?;
        let mut gaps = BTreeMap::new();
        let mut end = open;
        let mut first = outer;
        for span in block
            .stmts
            .iter()
            .map(|s| s.span)
            .chain(block.expr.map(|e| e.span))
        {
            let (a, z) = bounds(span.source_callsite())?;
            if a < end || z < a || z > close {
                return None;
            }
            for i in end..a {
                gaps.insert(i, (end, a, first));
            }
            first = false;
            end = z;
        }
        for i in end..close {
            gaps.insert(i, (end, close, first));
        }
        Some(gaps)
    }

    // A proposed use of a local &mut can extend its original loan
    // through a gap. Require a loan of a whole owned local, with no
    // intervening access to it on any predecessor (including any use
    // of a projection, reborrow of the owner or end of storage).
    fn untouched_origin(c: &Compiler<'_, 'tcx>, def: Location, at: Location) -> bool {
        let Some((_, Rvalue::Ref(_, BorrowKind::Mut { .. }, source))) = c.assignment(def) else {
            return false;
        };
        let Some(owner) = source.as_local() else {
            return false;
        };
        if !c.mir.local_decls[owner].ty.is_adt() {
            return false;
        }
        let mut work = vec![at];
        let mut seen = BTreeSet::new();
        let mut found = false;
        while let Some(here) = work.pop() {
            if !seen.insert(here) {
                continue;
            }
            let Some(prev) = c.prev.get(&here).filter(|v| !v.is_empty()) else {
                return false;
            };
            for &p in prev {
                if p == def {
                    found = true;
                } else if c.uses.touches.get(&owner).is_some_and(|xs| xs.contains(&p)) {
                    return false;
                } else {
                    work.push(p);
                }
            }
        }
        found
    }

    // A live loan through this slot must be of a disjoint sibling.
    // This includes reserved two-phase borrows. For a local binding,
    // prove its own original loan extends, or can extend, to this cut.
    fn permits_field_assignment(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        l: Local,
        field: rustc_abi::FieldIdx,
        paths: &[MovePathIndex],
        at: Location,
    ) -> Option<()> {
        self.reference_slot(c, Place::from(l), paths, at)?;
        let mut origin = if Self::initial_parameter(c, l, at) {
            None
        } else {
            let def = c.unique_reference(l, at)?;
            if def == at || !def.dominates(at, c.mir.basic_blocks.dominators()) {
                return None;
            }
            let (dest, value) = c.assignment(def)?;
            if dest.as_local() != Some(l) {
                return None;
            }
            match value {
                Rvalue::Ref(_, BorrowKind::Mut { .. }, _) => Some(def),
                // Moving the original mutable reference parameter to
                // a fresh slot does not require another issuance.
                Rvalue::Use(Operand::Move(src))
                    if Self::initial_parameter(c, src.as_local()?, def)
                        && matches!(src.ty(c.mir,c.tcx).ty.kind(), ty::Ref(_,_,m) if m.is_mut()) =>
                {
                    None
                }
                _ => return None,
            }
        };
        self.loans.seek_before_primary_effect(at);
        for loan in self.loans.get().iter() {
            let (&issue, data) = c.bwf.borrow_set.location_map().get_index(loan.index())?;
            if origin == Some(issue) {
                if data.activation_location() != TwoPhaseActivation::NotTwoPhase
                    || !c.continuous(loan.index(), at)
                {
                    return None;
                }
                origin = None;
            }
            let q = data.borrowed_place();
            if q.local == l
                && !matches!(&q.projection[..],
                [ProjectionElem::Deref,ProjectionElem::Field(sibling,_),..] if *sibling!=field)
            {
                return None;
            }
        }
        origin
            .is_none_or(|def| Self::untouched_origin(c, def, at))
            .then_some(())
    }

    fn writable_field(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        place: &Named,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
        gaps: &Boundaries,
        rows: &marks::Rows,
        range: Range<usize>,
    ) -> Option<Vec<(usize, usize, usize)>> {
        let l = place.id.local;
        if c.named(Place::from(l))?.ty != Category::MutRef
            || c.shadowed.contains(&l)
            || c.exposed.contains(&l)
            || range.is_empty()
        {
            return None;
        }
        let q = Self::typed_fields(c, Place::from(l), &place.id.projection, true)?;
        let [ProjectionElem::Deref, ProjectionElem::Field(field, ty)] = q.projection[..] else {
            return None;
        };
        let ty::Ref(_, decl, mutability) = c.mir.local_decls[l].ty.kind() else {
            return None;
        };
        let ty::Adt(adt, _) = decl.kind() else {
            return None;
        };
        if !mutability.is_mut()
            || !adt.is_struct()
            || adt.repr().packed()
            || !adt.non_enum_variant().fields[field]
                .vis
                .is_accessible_from(c.mir.source.def_id(), c.tcx)
            || !ty.is_sized(c.tcx, c.mir.typing_env(c.tcx))
        {
            return None;
        }
        let paths = self.paths(l)?;
        let mut samples = Vec::new();
        for row in range {
            let &(from, to, entry) = gaps.get(&row)?;
            let mut points = BTreeSet::new();
            if entry {
                points.insert(Location::START);
            }
            for gap in from..to {
                if let Some(batch) = cuts.get(&gap) {
                    points.extend(batch.iter().copied());
                }
            }
            points.extend(Self::closing_cuts(c, rows, &c.reachable, from));
            if points.is_empty() {
                return None;
            }
            for at in points {
                self.permits_field_assignment(c, l, field, &paths, at)?;
                samples.push((row, at.block.index(), at.statement_index));
            }
        }
        Some(samples)
    }

    // A declaration can have no hover (for example, an interval
    // immediately before a for loop). Start with the registered MIR
    // column, and keep this evidence out of the sentence census.
    pub(super) fn writable_fields(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        nodes: &[Node<'_, '_>],
        extra: &mut marks::Extra<'_>,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
    ) {
        let def = c.mir.source.def_id().index.as_u32();
        if !extra.columns.values().any(|(owner, ids)| {
            def == *owner
                && ids.iter().any(|id| {
                    matches!(
                        id.projection.first(),
                        Some(crate::facts::EndProjection::Deref)
                    )
                })
        }) {
            return;
        }
        let Some(gaps) = Self::body_gaps(c, extra.rows) else {
            return;
        };
        let mut by_id = None;
        for (index, &n) in nodes.iter().enumerate() {
            let branch = n.attribute("data-rv-kind") == Some("branch_line");
            if !matches!(n.attribute("data-rv-kind"), Some("line" | "branch_line"))
                || n.attribute("data-rv-state") != Some("full_privilege")
                || n.has_attribute("data-rv-part")
                || !(if branch {
                    n.has_tag_name("polygon")
                } else {
                    n.has_tag_name("g")
                })
            {
                continue;
            }
            let Some(MarkHandle::Stroke {
                hash,
                body,
                row,
                end,
                ..
            }) = n.attribute("data-rv-mark").and_then(MarkHandle::parse)
            else {
                continue;
            };
            if body != def {
                continue;
            }
            let Some((owner, ids)) = extra.columns.get(&hash) else {
                continue;
            };
            let [id] = ids.as_slice() else { continue };
            if *owner != def
                || !matches!(
                    id.projection.first(),
                    Some(crate::facts::EndProjection::Deref)
                )
            {
                continue;
            }
            let Some(q) = Self::typed_fields(c, Place::from(id.local), &id.projection, true) else {
                continue;
            };
            let Some(place) = c.named(q).filter(|v| v.id == *id) else {
                continue;
            };
            let (Some(&(lo, _)), Some(&(hi, _)), Some(mark)) = (
                extra.rows.get(&row),
                extra.rows.get(&end),
                n.attribute("data-rv-id"),
            ) else {
                continue;
            };
            let Some(samples) = self.writable_field(c, &place, cuts, &gaps, extra.rows, lo..hi)
            else {
                continue;
            };
            let p = FieldWrite {
                body,
                place,
                mark: mark.to_owned(),
                cuts: samples,
            };
            let map = by_id.get_or_insert_with(|| {
                nodes
                    .iter()
                    .enumerate()
                    .filter_map(|(i, n)| n.attribute("data-rv-id").map(|s| (s, i)))
                    .collect()
            });
            if marks::field_stroke(index, &p, nodes, map, extra) {
                extra.alternatives.fields.insert(index, p);
            }
        }
    }
}
