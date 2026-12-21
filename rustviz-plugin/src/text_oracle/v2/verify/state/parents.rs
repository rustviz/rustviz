//! A movable field cannot make an otherwise unusable aggregate
//! readable. A different, still initialized, ordinary product field
//! can. Reuse the access proof when it names that field. Otherwise
//! require the move data at the proven cuts, including imaginary edges.
use super::*;
use crate::facts::table::Init;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;

impl<'tcx> State<'_, 'tcx> {
    // A field is unavailable if any of its descendants may be
    // uninitialized. Even then a *nested* product may have a field
    // that remains accessible on every path. Array destructuring,
    // enum downcasts and indexing are not ordinary field selection.
    fn remaining_field(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        owner: Place<'tcx>,
        sites: &BTreeSet<Location>,
    ) -> Option<bool> {
        if sites.is_empty() {
            return None;
        }
        let mut work = vec![owner];
        while let Some(q) = work.pop() {
            let ty = q.ty(c.mir, c.tcx).ty;
            if ty.is_box() {
                let inner = q.project_deeper(&[ProjectionElem::Deref], c.tcx);
                if let LookupResult::Exact(k) = self.md.rev_lookup.find(inner.as_ref()) {
                    if self.md.move_paths[k].first_child.is_some() {
                        work.push(inner)
                    }
                }
                continue;
            }
            let count = match ty.kind() {
                ty::Adt(d, _) if d.is_struct() && !d.repr().packed() => {
                    d.non_enum_variant().fields.len()
                }
                ty::Tuple(fields) => fields.len(),
                _ => continue,
            };
            for i in 0..count {
                let field = Self::product_fields(c, q, &[crate::facts::EndProjection::Field(i)])?;
                let paths = self.field_paths(field)?;
                let intact = sites.iter().all(|&at| {
                    self.seek(at, false);
                    paths
                        .iter()
                        .all(|&k| self.init.get().contains(k) && !self.uninit.get().contains(k))
                });
                if intact {
                    // An intact reference field may itself be
                    // invalid. Never promote it to a usable sibling
                    // without the separate reference check.
                    if sites.iter().all(|&at| {
                        self.seek(at, false);
                        self.field_readable(c, field).is_some()
                    }) {
                        return Some(true);
                    }
                    return None;
                }
                if paths.len() > 1 {
                    work.push(field)
                }
            }
        }
        Some(false)
    }

    fn partial_access(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &Proven,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
        lo: usize,
        hi: usize,
    ) -> Option<bool> {
        let Fact::Access {
            place,
            access,
            readable_fields,
            ..
        } = p.fact()
        else {
            return None;
        };
        match access {
            Access::BoxContents { .. } | Access::Moved { .. } => return Some(false),
            Access::Partial { readable, .. } | Access::PartMoved { readable, .. } => {
                if readable.is_some()
                    || !readable_fields.is_empty()
                    || p.execution
                        .field_gap
                        .as_ref()
                        .is_some_and(|(_, _, extra)| !extra.is_empty())
                {
                    return Some(true);
                }
            }
            Access::Refilled { partial: true, .. } => {}
            _ => return None,
        }
        let root = Self::product_place(c, &place.id)?;
        if let Some((_, _, stop)) = p.execution.closing_move {
            return self.remaining_field(c, root, &BTreeSet::from([stop]));
        }
        let (run, _) = Self::sampling_points(c, &p.domain.witness)?;
        let covered = Self::gap_trace(c, &run, lo, hi, c.rows, cuts);
        self.remaining_field(c, root, covered.as_ref().unwrap_or(&run))
    }

    pub(in super::super) fn partly_moved_owners(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        proofs: &[Proven],
        nodes: &[Node<'_, '_>],
        extra: &mut marks::Extra<'_>,
    ) {
        let def = c.mir.source.def_id().index.as_u32();
        let mut cuts = None;
        for p in proofs {
            let Fact::Access {
                place,
                access:
                    Access::PartMoved { .. }
                    | Access::Partial { .. }
                    | Access::BoxContents { .. }
                    | Access::Refilled { partial: true, .. }
                    | Access::Moved { .. },
                ..
            } = p.fact()
            else {
                continue;
            };
            let Some(&n) = nodes.get(p.node) else {
                continue;
            };
            if n.attribute("data-rv-state") != Some("full_privilege")
                || n.has_attribute("data-rv-part")
                || n.has_attribute("transform")
                || !matches!(n.attribute("data-rv-kind"), Some("line" | "branch_line"))
                || !c.names.contains_key(&place.id.local)
            {
                continue;
            }
            let Some(token) = n.attribute("data-rv-mark") else {
                continue;
            };
            let Some(h) = MarkHandle::parse(token) else {
                continue;
            };
            if token != h.token() {
                continue;
            }
            let MarkHandle::Stroke {
                body,
                hash,
                row,
                end,
                leg,
                state: Some(s),
                inactive: None,
            } = h
            else {
                continue;
            };
            let Some(&(lo, _)) = extra.rows.get(&row) else {
                continue;
            };
            let Some(&(hi, _)) = extra.rows.get(&end) else {
                continue;
            };
            if body != def
                || s.init != Init::Partly
                || !s.partial
                || s.mutable
                || s.shared
                || s.reserved
                || s.reference_live.is_some()
                || hi <= lo
                || leg.0.is_empty() != (n.attribute("data-rv-kind") == Some("line"))
                || !extra
                    .columns
                    .get(&hash)
                    .is_some_and(|(d, v)| *d == body && v.contains(&place.id))
                || !n.has_tag_name("g")
                    && n.attribute("data-hash").and_then(|a| a.parse().ok()) != Some(hash)
                || n.has_tag_name("g")
                    && !n.children().filter(|v| v.is_element()).all(|v| {
                        v.attribute("data-hash").and_then(|a| a.parse().ok()) == Some(hash)
                    })
                || n.attribute("data-rv-line").and_then(|a| a.parse().ok()) != Some(lo)
                || n.attribute("data-rv-line-end").and_then(|a| a.parse().ok()) != Some(hi)
            {
                continue;
            }
            let visible = cuts.get_or_insert_with(|| Self::visible_cuts(c, c.rows));
            if let Some(sibling) = self.partial_access(c, p, visible, lo, hi) {
                let _ = extra.alternatives.owner(nodes, p.node, hash, sibling);
            }
        }
    }
}
