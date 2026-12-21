//! The prep rails can have their colour on the children of the
//! group and no separate MIR event. An unfinished let still has an
//! exact HIR binding. Do not infer construction of a field from this.
use super::*;
use rustc_hir as hir;

impl Compiler<'_, '_> {
    pub(super) fn pending_column(
        &self,
        n: Node<'_, '_>,
        extra: &marks::Extra<'_>,
    ) -> Option<Label> {
        if n.attribute("data-rv-prep")? != "true"
            || n.attribute("data-rv-kind")? != "line"
            || n.attribute("data-rv-state")? != "full_privilege_uninit"
            || n.has_attribute("data-rv-part")
        {
            return None;
        }
        let mut handles = n.descendants().filter_map(|v| v.attribute("data-hash"));
        let printed = handles.next()?;
        if handles.any(|other| other != printed) {
            return None;
        }
        let hash = printed.parse::<u64>().ok()?;
        let (body, ids) = extra.columns.get(&hash)?;
        let [id] = ids.as_slice() else { return None };
        if *body != self.mir.source.def_id().index.as_u32()
            || self.mir.args_iter().any(|l| l == id.local)
            || !self.definitions.contains_key(&id.local)
            || self.shadowed.contains(&id.local)
        {
            return None;
        }
        let place = match self.column_label(n, hash, id, false) {
            Some(Label::Column { place, .. }) => place,
            None if self.mir.local_decls[id.local].ty.is_ref() => {
                let q =
                    state::State::typed_fields(self, Place::from(id.local), &id.projection, true)?;
                let place = self.named(q)?;
                let printed = n.attribute("data-rv-var")?;
                let (root, field) = printed.rsplit_once('.')?;
                let (var, index) = root.rsplit_once(&format!("@b{body}_p"))?;
                if index.parse::<usize>().is_err()
                    || place.id != *id
                    || place.name != format!("{var}.{field}")
                {
                    return None;
                }
                place
            }
            _ => return None,
        };
        let decl = self.declaration(id.local)?;
        let root = self.named(Place::from(id.local))?;
        let mut pat = decl.id;
        let stmt = loop {
            let (key, node) = self.tcx.hir_parent_iter(pat).next()?;
            match node {
                hir::Node::Pat(p)
                    if matches!(p.kind, PatKind::Tuple(..)) && !p.span.from_expansion() =>
                {
                    pat = key
                }
                hir::Node::LetStmt(s) if s.pat.hir_id == pat => break s,
                _ => return None,
            }
        };
        let init = stmt.init?;
        if stmt.span.from_expansion()
            || stmt.els.is_some()
            || init.span.from_expansion()
            || !stmt.pat.span.contains(decl.ident.span)
            || !stmt.span.contains(init.span)
            || !matches!(
                init.kind,
                ExprKind::If(..) | ExprKind::Match(..) | ExprKind::Loop(..)
            )
        {
            return None;
        }
        let first = extra.rows.get(&self.tcx.row_of(stmt.span).0)?.0;
        let last = extra.rows.get(&self.tcx.end_row_of(init.span).0)?.0;
        let from = n.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let to = n.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        if first > from || from >= to || to > last {
            return None;
        }
        Some(Label::PendingColumn {
            hash,
            place,
            root,
            first,
            last,
        })
    }
}

impl Compiler<'_, '_> {
    // A receiver can have its assigned value in MIR before a name
    // denotes it in source. This fact is true even on a path that
    // leaves the expression without reaching the let boundary.
    pub(super) fn waiting_caption(
        &self,
        n: Node<'_, '_>,
        extra: &marks::Extra<'_>,
    ) -> Option<Label> {
        use crate::facts::availability::Init;
        use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
        // The two outlines and their bevels have independent listeners.
        // Each must carry its own proof of the same lexical interval.
        if !matches!(
            (n.attribute("data-rv-kind"), n.attribute("data-rv-part")),
            (Some("line" | "branch_line"), None)
                | (
                    Some("branch_line"),
                    Some("side1" | "side2" | "bevel1" | "bevel2")
                )
        ) || !matches!(
            n.attribute("data-rv-state"),
            Some("full_privilege" | "partial_privilege")
        ) {
            return None;
        }
        let token = n.attribute("data-rv-mark")?;
        let h = MarkHandle::parse(token)?;
        if h.token() != token {
            return None;
        }
        let MarkHandle::Stroke {
            body,
            hash,
            row,
            end,
            leg,
            state: Some(p),
            inactive: None,
        } = h
        else {
            return None;
        };
        let (owner, places) = extra.columns.get(&hash)?;
        let local = places.first()?.local;
        if *owner != body
            || body != self.mir.source.def_id().index.as_u32()
            || !places.iter().all(|q| q.local == local)
            || leg.0.is_empty() != (n.attribute("data-rv-kind")? == "line")
            || p.init != Init::Own
            || p.partial
            || p.mutable
            || p.shared
            || p.reserved
        {
            return None;
        }
        let mut hashes = n.descendants().filter_map(|q| q.attribute("data-hash"));
        let printed = hashes.next()?;
        if printed.parse::<u64>().ok()? != hash || hashes.any(|s| s != printed) {
            return None;
        }
        let (stmt, true) = self.binding_interval(local)? else {
            return None;
        };
        let first = extra.rows.get(&self.tcx.row_of(stmt).0)?.0;
        let last = extra.rows.get(&self.tcx.end_row_of(stmt).0)?.0;
        let from = extra.rows.get(&row)?.0;
        let to = extra.rows.get(&end)?.0;
        // A single closure stroke can cross the binding. It has a
        // dashed approach, then uninterrupted ink after the let ends.
        // The caption names the transition rather than attributing the
        // pre-binding state to the entire interval.
        let crosses = from < last
            && last < to
            && matches!(self.mir.local_decls[local].ty.kind(), ty::Closure(..))
            && places.iter().all(|q| q.projection.is_empty())
            && leg.0.is_empty()
            && p.reference_live.is_none()
            && n.attribute("data-rv-state") == Some("full_privilege");
        if first > from
            || from >= to
            || (to > last && !crosses)
            || n.attribute("data-rv-line")?.parse::<usize>().ok()? != from
            || n.attribute("data-rv-line-end")?.parse::<usize>().ok()? != to
        {
            return None;
        }
        let root = self.named(Place::from(local))?;
        Some(Label::Waiting {
            hash,
            root,
            first,
            last,
            crosses,
            shadow: self.header_shadow(local).is_some(),
        })
    }
}
