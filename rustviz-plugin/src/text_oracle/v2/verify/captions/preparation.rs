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

impl Compiler<'_, '_> {
    // Staged assignments can carry preparatory rails with no separate
    // MIR effect. Check their printed interval against the complete HIR
    // let, including a destructuring pattern around the declaration.
    pub(super) fn staged_wait(&self, n: Node<'_, '_>, extra: &marks::Extra<'_>) -> Option<Label> {
        if n.attribute("data-rv-prep")? != "true"
            || n.attribute("data-rv-kind")? != "line"
            || n.attribute("data-rv-state")? != "full_privilege_uninit"
            || n.has_attribute("data-rv-part")
        {
            return None;
        }
        let mut handles = n.descendants().filter_map(|v| v.attribute("data-hash"));
        let printed = handles.next()?;
        let hash = printed.parse::<u64>().ok()?;
        let (body, ids) = extra.columns.get(&hash)?;
        let id = ids.first()?;
        let local = id.local;
        let from = n.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let to = n.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        // A figure can show multiple bodies. A local index has
        // meaning only in the body that owns the column.
        if *body != self.mir.source.def_id().index.as_u32() {
            return None;
        }
        let decl = self.mir.local_decls.get(local)?;
        if from >= to
            || handles.any(|q| q != printed)
            || ids.iter().any(|q| q != id)
            || !id.projection.is_empty()
            || self.mir.args_iter().any(|l| l == local)
            || decl.source_info.span.from_expansion()
        {
            return None;
        }
        let definitions = self.definitions.get(&local)?;
        if decl.is_user_variable() {
            let (stmt, true) = self.binding_interval(local)? else {
                return None;
            };
            let first = extra.rows.get(&self.tcx.row_of(stmt).0)?.0;
            let last = extra.rows.get(&self.tcx.end_row_of(stmt).0)?.0;
            let root = self.named(Place::from(local))?;
            let ident = self.declaration(local)?.ident;
            if first > from
                || to > last
                || stmt.from_expansion()
                || !stmt.contains(ident.span)
                || ident.name.as_str() != root.name
                || root.id != *id
                || definitions.is_empty()
                || self.shadowed.contains(&local)
            {
                return None;
            }
            return Some(Label::Waiting {
                hash,
                root,
                first,
                last,
                crosses: false,
                shadow: false,
            });
        }

        // For a scrutinee temporary the binding rule does not apply.
        // Require one tuple initialization per written arm, and no
        // path from an earlier initialization into this one before
        // another StorageLive of the same local.
        if self.mir.local_kind(local) != rustc_middle::mir::LocalKind::Temp
            || self.names.contains_key(&local)
            || self.iterators.contains(&local)
        {
            return None;
        }
        let (b, i) = n.attribute("data-rv-leg")?.split_once('.')?;
        let branch = b.parse::<u32>().ok()?;
        let index = i.parse::<usize>().ok()?;
        let owner = self
            .tcx
            .local_def_id_to_hir_id(self.mir.source.def_id().as_local()?)
            .owner;
        let nodes = &self.tcx.hir_owner_nodes(owner).nodes;
        let hir::Node::Expr(expr) = nodes.get(hir::ItemLocalId::from_u32(branch))?.node else {
            return None;
        };
        let ExprKind::Match(_, arms, hir::MatchSource::Normal) = expr.kind else {
            return None;
        };
        if expr.span.from_expansion()
            || !expr.span.source_equal(decl.source_info.span)
            || definitions.len() != arms.len()
            || index >= arms.len()
            || extra.rows.get(&self.tcx.row_of(expr.span).0)?.0 != from
        {
            return None;
        }
        let mut writes = Vec::new();
        for arm in arms {
            let mut found = definitions
                .iter()
                .copied()
                .filter(|&at| arm.body.span.source_equal(self.mir.source_info(at).span));
            let at = found.next()?;
            let (target, Rvalue::Aggregate(kind, _)) = self.assignment(at)? else {
                return None;
            };
            if found.next().is_some()
                || writes.contains(&at)
                || !self.reachable.contains(&at)
                || self.mir[at.block].is_cleanup
                || arm.guard.is_some()
                || arm.body.span.from_expansion()
                || !matches!(arm.body.kind, ExprKind::Tup(_))
                || target.as_local() != Some(local)
                || !matches!(**kind, rustc_middle::mir::AggregateKind::Tuple)
            {
                return None;
            }
            writes.push(at);
        }
        let chosen = writes[index];
        let span = arms[index].body.span;
        if extra.rows.get(&self.tcx.row_of(span).0)?.0 != to
            || extra.rows.get(&self.tcx.end_row_of(span).0)?.0 != to
        {
            return None;
        }
        let mut work = vec![chosen];
        let mut seen = BTreeSet::new();
        let mut live = false;
        while let Some(at) = work.pop() {
            if !seen.insert(at) {
                continue;
            }
            if at == START_BLOCK.start_location() {
                return None;
            }
            for &p in self.prev.get(&at)? {
                if !self.real_edge(p, at) {
                    continue;
                }
                if writes.contains(&p) || self.mir[p.block].is_cleanup {
                    return None;
                }
                if matches!(self.mir[p.block].statements.get(p.statement_index).map(|s|&s.kind),
                    Some(StatementKind::StorageLive(l)) if *l==local)
                {
                    live = true;
                } else {
                    work.push(p);
                }
            }
        }
        live.then(|| Label::PendingTuple {
            hash,
            slot: id.clone(),
            branch,
            index,
            first: from,
            creation: to,
            writes: writes.into_iter().map(loc).collect(),
        })
    }
}
