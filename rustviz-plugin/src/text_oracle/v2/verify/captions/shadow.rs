//! The printed column label is not a binding identity. Project the
//! selected HIR declaration into the reader's line space only after
//! rustc has established which binding a MIR local denotes.
use super::*;
use crate::expr_visitor_utils::{display_text, BindingNameCache};
use rustc_hir::HirId;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in super::super::super) struct Site {
    pub(super) line: usize,
    pub(super) column: Option<usize>,
    // A new variable can have exactly the same printed subscript as
    // another one with a different type, even inside its initializer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) distinct_type: Option<String>,
    // A transfer can mention two different bindings with this label.
    // Keep the location on each use when notes could be ambiguous.
    pub(super) inline: bool,
    // Before a guard succeeds, rustc borrows the matched part into a
    // different slot. RefForGuard contains the precise eventual local.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) guards: Vec<PlaceId>,
}

impl Site {
    pub(super) fn location(&self) -> String {
        match self.column {
            Some(col) => format!("L{}:C{col}", self.line),
            None => format!("L{}", self.line),
        }
    }

    // Keep the label a single word. In particular, do not displace
    // the condition on using a moved value again.
    pub(in super::super) fn qualified(&self, column: &str) -> String {
        format!("{column}({})", self.location())
    }

    pub(in super::super) fn name(&self, column: &str) -> String {
        if self.inline {
            self.qualified(column)
        } else {
            column.to_owned()
        }
    }
}

// A small, exact surface vocabulary for types. Omit lifetimes and
// decline to abbreviate generic arguments or guess names of user types.
fn simple_type<'tcx>(tcx: TyCtxt<'tcx>, mut t: Ty<'tcx>) -> Option<String> {
    let mut name = String::new();
    while let ty::Ref(_, target, mutability) = t.kind() {
        name.push_str(if mutability.is_mut() { "&mut " } else { "&" });
        t = *target;
    }
    match t.kind() {
        ty::Bool | ty::Char | ty::Int(_) | ty::Uint(_) | ty::Float(_) | ty::Str => {
            name.push_str(&t.to_string())
        }
        ty::Adt(d, _) if tcx.is_lang_item(d.did(), rustc_hir::LangItem::String) => {
            name.push_str("String")
        }
        _ => return None,
    }
    Some(name)
}

/// Different MIR slots of one canonical HIR binding (or-patterns)
/// are not different declarations. Require the existing disjoint
/// debug-scope proof before qualifying different bindings.
pub(in super::super) fn sites<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    cache: &BindingNameCache,
    rows: &marks::Rows,
) -> BTreeMap<Local, (HirId, Site)> {
    let def = mir.source.def_id().expect_local();
    let mut bodies = vec![def];
    // A closure has its own debug scopes, but appears inside its
    // enclosing item in one drawing. Compare those bodies only.
    if tcx.def_kind(def) == DefKind::Closure
        || mir
            .local_decls
            .iter()
            .any(|d| matches!(d.ty.kind(), ty::Closure(..)))
    {
        let item = tcx.local_def_id_to_hir_id(def).owner;
        if item.def_id != def && matches!(tcx.def_kind(item.def_id), DefKind::Fn | DefKind::AssocFn)
        {
            bodies.push(item.def_id);
        }
        // Only walk this HIR owner. Other items can have identical
        // visible spellings without sharing the drawing's binding key.
        for node in &tcx.hir_owner_nodes(item).nodes {
            let rustc_hir::Node::Expr(e) = node.node else {
                continue;
            };
            if let ExprKind::Closure(c) = e.kind {
                if c.def_id != def && tcx.def_kind(c.def_id) == DefKind::Closure {
                    bodies.push(c.def_id);
                }
            }
        }
    }
    let mut grouped = BTreeMap::<_, Vec<_>>::new();
    for body in bodies {
        let slots = if body == def {
            mir
        } else {
            &crate::portable::get_body_with_borrowck_facts(tcx, body).body
        };
        let lexical = cache.body_binding_names(&tcx, body);
        let mut labels = BTreeMap::<_, Vec<_>>::new();
        for info in &slots.var_debug_info {
            let VarDebugInfoContents::Place(place) = info.value else {
                continue;
            };
            let Some(local) = place.as_local() else {
                continue;
            };
            if !slots.local_decls[local].is_user_variable()
                || slots.local_decls[local].is_ref_for_guard()
            {
                continue;
            }
            if let Some((_, column)) = lexical.local(tcx, slots, local) {
                labels.entry(display_text(&column)).or_default().push(local);
            }
        }
        for (label, locals) in labels {
            if locals.len() > 1 && !binding::separate(tcx, slots, &lexical, &locals) {
                continue;
            }
            if body != def && !grouped.contains_key(&label) {
                continue;
            }
            let candidates = grouped.entry(label).or_default();
            for local in locals {
                candidates.push((body, local));
            }
        }
    }
    let mut names = BTreeMap::new();
    if !grouped.values().any(|slots| slots.len() > 1) {
        return names;
    }
    let mut guards = BTreeMap::<_, Vec<_>>::new();
    for (slot, decl) in mir.local_decls.iter_enumerated() {
        if decl.is_ref_for_guard() {
            if let LocalInfo::User(BindingForm::RefForGuard(actual)) = decl.local_info() {
                guards
                    .entry(*actual)
                    .or_default()
                    .push(PlaceId::local(slot));
            }
        }
    }
    for (label, locals) in grouped {
        if locals.len() < 2 {
            continue;
        }
        let mut sites = Vec::new();
        let mut shadow = false;
        for (owner, local) in locals {
            let slots = if owner == def {
                mir
            } else {
                &crate::portable::get_body_with_borrowck_facts(tcx, owner).body
            };
            let lexical = cache.body_binding_names(&tcx, owner);
            let Some(binding) = binding::declaration(tcx, slots, &lexical, local) else {
                continue;
            };
            let (row, col) = tcx.start_of(binding.ident.span);
            let Some(&(line, _)) = rows.get(&row.0) else {
                continue;
            };
            let numbered = label != binding.ident.name.as_str();
            shadow |= numbered;
            let ty = if numbered {
                simple_type(tcx, slots.local_decls[local].ty)
            } else {
                None
            };
            sites.push((owner, local, binding.id, line, col, ty));
        }
        let mut types = sites.iter().filter_map(|entry| entry.5.as_ref());
        let mixed = types.next().is_some_and(|first| types.any(|t| t != first));
        let inline = shadow
            || sites.iter().any(|&(_, _, id, ..)| {
                // The result of a let may share its spelling with a
                // binding in that let's initializer, even at depth one.
                // Compare the two HIR subtrees, never their row ranges.
                let Some(init) = tcx.hir_parent_iter(id).find_map(|(_, node)| match node {
                    rustc_hir::Node::LetStmt(stmt) => stmt.init.map(|init| init.hir_id),
                    _ => None,
                }) else {
                    return false;
                };
                !tcx.hir_parent_iter(id).any(|(p, _)| p == init)
                    && sites.iter().any(|&(_, _, other, ..)| {
                        id != other && tcx.hir_parent_iter(other).any(|(p, _)| p == init)
                    })
            });
        for &(owner, local, id, line, col, ref ty) in &sites {
            if owner != def {
                continue;
            }
            let mut others = sites
                .iter()
                .filter(|&&(_, _, peer, ..)| peer != id)
                .peekable();
            if others.peek().is_none() {
                continue;
            }
            let column = others
                .any(|&(_, _, _, other, ..)| other == line)
                .then_some(col);
            names.insert(
                local,
                (
                    id,
                    Site {
                        line,
                        column,
                        inline,
                        distinct_type: ty.clone().filter(|_| mixed),
                        guards: guards.remove(&local).unwrap_or_default(),
                    },
                ),
            );
        }
    }
    names
}

// The projection is part of the proved operand. A location after
// the base label also identifies its direct dereference.
fn source_label(label: &str, id: &PlaceId) -> Option<String> {
    match id.projection.as_slice() {
        [] => Some(label.to_owned()),
        [crate::facts::EndProjection::Deref] => Some(format!("*{label}")),
        _ => None,
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Some strokes already carry this exact binding's declaration.
    // Keep one location on the verified subject. A loan's issue line
    // or a holder's identity is a separate fact and must survive.
    pub(super) fn column_names(
        &self,
        w: &Unplaced,
        nodes: &[Node<'_, '_>],
        extra: &marks::Extra<'_>,
        out: &mut Vec<Proven>,
    ) {
        self.distinguish_sources(out);
        let mut arms = BTreeMap::new();
        for proof in &mut *out {
            let Fact::Access { place, access, .. } = &mut proof.fact else {
                continue;
            };
            if !place.id.projection.is_empty()
                || proof.domain.body.def_index() != self.mir.source.def_id().index.as_u32()
            {
                continue;
            }
            let Some(site) = self.column_site(place.id.local).filter(|s| s.inline) else {
                continue;
            };
            let Some(decl) = self.declaration(place.id.local) else {
                continue;
            };
            let label = display_text(&decl.column);
            let full = site.name(&label);
            if site.column.is_some()
                && nodes[proof.node].attribute("data-rv-kind") == Some("branch_line")
            {
                if let Some(arm) = self.initializer_arm(nodes[proof.node], extra, &decl, &place.id)
                {
                    arms.insert(proof.node, arm);
                }
            }
            if place.name != format!("{full} from L{}", site.line) {
                continue;
            }
            let name = if site.column.is_some() {
                full
            } else {
                format!("{label} from L{}", site.line)
            };
            if let Access::Constraint { target, .. } = access {
                if target == place {
                    target.name.clone_from(&name);
                }
            }
            place.name = name;
        }
        for (node, label) in arms {
            out.push(caption(&w.base, node, label, START_BLOCK.start_location()));
        }
    }

    // If two deliveries share a mark, separate trailing declarations
    // cannot say which source feeds which path. Qualify each established
    // operand in its own clause. A different visit (for instance a line
    // naming a live holder) still has its own, unambiguous column note.
    fn distinguish_sources(&self, out: &mut [Proven]) {
        fn source(p: &mut Proven) -> Option<&mut Named> {
            let Fact::Handoff { delivery } = &mut p.fact else {
                return None;
            };
            match &mut delivery.origin {
                ItemOrigin::Binding { place, .. } | ItemOrigin::Borrow { source: place, .. } => {
                    Some(place)
                }
                _ => None,
            }
        }
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        let body = self.mir.source.def_id().index.as_u32();
        for (i, proof) in out.iter_mut().enumerate() {
            if proof.domain.body.def_index() != body {
                continue;
            }
            let node = proof.node;
            let Some(origin) = source(proof) else {
                continue;
            };
            let local = origin.id.local;
            let Some(site) = self.column_site(local).filter(|s| !s.inline) else {
                continue;
            };
            let Some(binding) = self.declaration(local) else {
                continue;
            };
            let label = display_text(&binding.column);
            if source_label(&label, &origin.id).as_deref() != Some(origin.name.as_str()) {
                continue;
            }
            groups
                .entry((node, label))
                .or_default()
                .push((i, binding.id, site));
        }
        for uses in groups.values() {
            if uses.iter().all(|item| item.1 == uses[0].1) {
                continue;
            }
            for (index, _, site) in uses {
                if let Some(origin) = source(&mut out[*index]) {
                    origin.name = site.qualified(&origin.name);
                }
            }
        }
    }

    // Qualifying two declarations on the same row can make an
    // access readable where only an arm label was visible. Keep both
    // claims when this very branch initializes the outer binding.
    fn initializer_arm(
        &self,
        n: Node<'_, '_>,
        extra: &marks::Extra<'_>,
        decl: &binding::Declaration,
        place: &PlaceId,
    ) -> Option<Label> {
        if n.has_attribute("data-rv-part") {
            return None;
        }
        let (_, rustc_hir::Node::LetStmt(stmt)) = self.tcx.hir_parent_iter(decl.id).next()? else {
            return None;
        };
        let init = stmt.init?;
        if init.hir_id.owner != decl.id.owner || stmt.pat.hir_id != decl.id {
            return None;
        }
        let hash = n.attribute("data-hash")?.parse().ok()?;
        let label = self.arm_caption(n, hash, extra)?;
        matches!(&label,Label::Arm{gray:false,branch,subject,..}
            if subject==place && *branch==init.hir_id.local_id.as_u32())
        .then_some(label)
    }

    pub(in super::super) fn declaration(&self, local: Local) -> Option<binding::Declaration> {
        let lexical = self
            .binding_names
            .body_binding_names(&self.tcx, self.mir.source.def_id().expect_local());
        binding::declaration(self.tcx, self.mir, &lexical, local)
    }

    // Recheck the proof for each reused header. A field names its
    // containing variable, not a second declaration at the field.
    pub(in super::super) fn different_headers(&self, lhs:Local, rhs:Local) -> bool {
        matches!((self.column_site(lhs),self.column_site(rhs)),(Some(a),Some(b))
            if !a.inline && !b.inline && a.location()!=b.location())
    }

    pub(in super::super) fn column_site(&self, local: Local) -> Option<Site> {
        let sites = self
            .uses
            .shadow_sites
            .get_or_init(|| sites(self.tcx, self.mir, &self.binding_names, self.rows));
        sites.get(&local).map(|(_, site)| site.clone())
    }

    // Check the original lettering of the registered place, including
    // its projection. The qualification belongs only in the tooltip.
    pub(super) fn column_text(&self, q: Place<'tcx>, place: &Named) -> Option<String> {
        if self.column_site(q.local).is_none() {
            return Some(place.name.clone());
        }
        let Some(binding) = self.declaration(q.local) else {
            return Some(place.name.clone());
        };
        self.name_projection(q, 0, display_text(&binding.column))
            .map(|p| p.name)
    }

    // The branch key is the HIR expression in this body. A nested
    // branch on a reused column can only track the binding whose
    // lexical scope contains that expression. In particular a match
    // arm's binding cannot name a branch in a sibling arm.
    pub(super) fn branch_column(
        &self,
        node: Node<'_, '_>,
        q: Place<'tcx>,
        place: Named,
    ) -> Option<Named> {
        use rustc_middle::middle::region::{Scope, ScopeData};
        if node.attribute("data-rv-kind") != Some("branch_line")
            || node
                .attribute("data-rv-state")
                .is_some_and(|s| s.ends_with("_gray"))
        {
            return Some(place);
        }
        let Some(site) = self.column_site(q.local) else {
            return Some(place);
        };
        let binding = self.declaration(q.local)?;
        let leg = node
            .attribute("data-rv-mark")?
            .split(';')
            .find_map(|e| e.strip_prefix("g="))?;
        let (branch, _) = leg.rsplit('/').next()?.split_once('.')?;
        let local_id = rustc_hir::ItemLocalId::from_u32(branch.parse().ok()?);
        let body = self.mir.source.def_id().expect_local();
        let id = HirId {
            owner: binding.id.owner,
            local_id,
        };
        self.tcx.hir_owner_nodes(id.owner).nodes.get(local_id)?;
        if self.tcx.hir_enclosing_body_owner(id) != body {
            return None;
        }
        let tree = self.tcx.region_scope_tree(body);
        let scope = tree.var_scope(binding.id.local_id)?;
        if !tree.is_subscope_of(
            Scope {
                local_id,
                data: ScopeData::Node,
            },
            scope,
        ) {
            return None;
        }
        if site.inline {
            Some(place)
        } else {
            self.name_projection(q, 0, site.qualified(&display_text(&binding.column)))
        }
    }

    // The pattern of a match arm and consecutive conditional lets can
    // share one debug scope. A search in its parent alone can name an
    // unrelated outer variable. Work back through *direct* HIR && operands
    // whose tests must already have succeeded. Only after those tests is
    // the enclosing arm pattern a candidate, and only inside its guard.
    fn conditional_shadow(&self, binding: &binding::Declaration) -> Option<(HirId, bool)> {
        use rustc_hir::{BinOpKind, Node};
        let mut parents = self.tcx.hir_parent_iter(binding.id);
        let mut current =
            parents.find_map(|(_, n)| if let Node::Expr(e) = n { Some(e) } else { None })?;
        if !matches!(current.kind, ExprKind::Let(_)) {
            return None;
        }
        let predecessor = |pattern: &rustc_hir::Pat<'_>| {
            // A valid pattern binds this symbol once. The alternatives
            // of an or-pattern share the same canonical HIR identity.
            let mut prior = None;
            pattern.walk_always(|p| {
                if let PatKind::Binding(_, id, ident, _) = p.kind {
                    if ident.name == binding.ident.name
                        && ident.span.ctxt() == binding.ident.span.ctxt()
                    {
                        prior = Some(id);
                    }
                }
            });
            prior
        };
        for (_, n) in parents {
            if let Node::Arm(arm) = n {
                if arm.guard.is_some_and(|test| test.hir_id == current.hir_id) {
                    return predecessor(arm.pat).map(|key| (key, true));
                }
                break;
            }
            let Node::Expr(parent) = n else { break };
            let ExprKind::Binary(op, left, right) = parent.kind else {
                break;
            };
            if op.node != BinOpKind::And {
                break;
            }
            if current.hir_id == right.hir_id {
                let mut before = vec![left];
                while let Some(expr) = before.pop() {
                    match expr.kind {
                        ExprKind::Binary(and, a, b) if and.node == BinOpKind::And => {
                            before.extend([a, b]);
                        }
                        ExprKind::Let(test) => {
                            if let Some(id) = predecessor(test.pat) {
                                return Some((id, false));
                            }
                        }
                        _ => {}
                    }
                }
            }
            current = parent;
        }
        None
    }

    pub(in super::super) fn header_shadow(&self, local: Local) -> Option<(Named, String, usize)> {
        let binding = self.declaration(local)?;
        let line = self.rows.get(&self.tcx.row_of(binding.ident.span).0)?.0;
        if let Some((key, arm)) = self.conditional_shadow(&binding) {
            // A known predecessor without a unique compiler slot cannot
            // be replaced by another same-spelled ancestor. For a guard
            // require the borrow-checker's explicit link to the pattern.
            let mut matching = self.names.keys().copied().filter(|&l| {
                self.declaration(l)
                    .is_some_and(|old| old.id == key && old.scope == binding.scope)
            });
            let local = matching.next()?;
            if matching.next().is_some()
                || arm
                    && !self.mir.local_decls.iter().any(|decl| {
                        decl.is_ref_for_guard()
                            && matches!(decl.local_info(),
                    LocalInfo::User(BindingForm::RefForGuard(actual)) if *actual == local)
                    })
            {
                return None;
            }
            let mut prior = self.named(Place::from(local))?;
            if let Some(site) = self.column_site(local).filter(|s| !s.inline) {
                prior.name = site.qualified(&prior.name);
            }
            return Some((prior, binding.ident.to_string(), line));
        }
        let mut scope = self.mir.source_scopes[binding.scope].parent_scope;
        while let Some(parent) = scope {
            let mut previous = None;
            for old in &self.mir.var_debug_info {
                if old.source_info.scope != parent || old.name != binding.ident.name {
                    continue;
                }
                let VarDebugInfoContents::Place(p) = old.value else {
                    continue;
                };
                let (id, ident) = if let Some(outer) = p.as_local() {
                    if self.mir.local_decls[outer].is_ref_for_guard() {
                        continue;
                    }
                    let prior = self.declaration(outer)?;
                    (prior.id, prior.ident)
                } else {
                    // rustc describes an upvar in the closure as a
                    // projection through its environment. Require the
                    // complete slot and the original binding pattern.
                    let (skip, _, slot, ..) = self.environment(p)?;
                    let owner = self.mir.source.def_id().expect_local();
                    let cap = self.tcx.closure_captures(owner).get(slot)?;
                    if p.projection.len() != skip || !cap.place.projections.is_empty() {
                        return None;
                    }
                    let root = cap.get_root_variable();
                    let rustc_hir::Node::Pat(pat) = self.tcx.hir_node(root) else {
                        return None;
                    };
                    let PatKind::Binding(_, key, ident, _) = pat.kind else {
                        return None;
                    };
                    if key != root
                        || ident.name != old.name
                        || !old.source_info.span.contains(ident.span)
                    {
                        return None;
                    }
                    (root, ident)
                };
                if id == binding.id
                    || ident.span.ctxt() != binding.ident.span.ctxt()
                    || previous.is_some()
                {
                    return None;
                }
                let mut prior = self.named(p)?;
                if let Some(site) = p
                    .as_local()
                    .and_then(|l| self.column_site(l))
                    .filter(|s| !s.inline)
                {
                    prior.name = site.qualified(&prior.name);
                }
                previous = Some(prior);
            }
            if let Some(prev) = previous {
                return Some((prev, binding.ident.to_string(), line));
            }
            scope = self.mir.source_scopes[parent].parent_scope;
        }
        None
    }

    // A mutable binding can still have a single permanent origin.
    // The bracket separately requires a sole reachable assignment
    // which constructs the reference directly. Reject any address
    // of the holder itself: a write through an alias could rebind it.
    // Reborrowing *through* the holder cannot change that binding.
    pub(super) fn fixed_holder(&self, local: Local) -> bool {
        self.column_site(local).is_some()
            && !self.exposed.contains(&local)
            && self.mir.basic_blocks.iter().all(|block| {
                !matches!(block.terminator().kind, TerminatorKind::InlineAsm { .. })
                    && !block.statements.iter().any(|stmt| {
                        let StatementKind::Assign(pair) = &stmt.kind else {
                            return false;
                        };
                        matches!(&pair.1, Rvalue::Ref(_, _, p) | Rvalue::RawPtr(_, p)
                            if p.as_local() == Some(local))
                    })
            })
    }

    // The two site ids locate the same physical segment as the
    // bracket. They never prove a borrow or permission. Some segments
    // carry a group of possible subjects. Use the verifier's complete
    // MIR visit for that span, including every alternative, and require
    // definite storage at every point, as in State::conflicts.
    pub(super) fn stroke_slot<'a>(
        &self,
        n: Node<'_, '_>,
        places: &'a [PlaceId],
        requests: &[Request],
    ) -> Option<&'a PlaceId> {
        use rustc_mir_dataflow::impls::{always_storage_live_locals, MaybeStorageDead};
        let body = self.mir.source.def_id().index.as_u32();
        let from = n.attribute("data-rv-from-site")?;
        let to = n.attribute("data-rv-to-site")?;
        let mut selected = None;
        for request in requests {
            let d = &request.domain;
            if d.body.def_index() != body || d.view != View::Borrowck {
                continue;
            }
            let (MarkRef::Piece { from: a, to: z } | MarkRef::Stroke { from: a, to: z, .. }) =
                d.mark
            else {
                continue;
            };
            if from != format!("{body}:{}", a.0) || to != format!("{body}:{}", z.0) {
                continue;
            }
            let slot = match &request.question {
                Question::Access(slot) | Question::MergedAccess(slot, _) => {
                    places.iter().find(|p| *p == slot)?
                }
                Question::Column(group)
                    if !group.is_empty() && group.iter().all(|p| places.contains(p)) =>
                {
                    let samples = self.samples.borrow();
                    let (visit, _) = samples.get(&d.witness)?.as_ref()?;
                    if visit.is_empty() {
                        return None;
                    }
                    let mut dead = MaybeStorageDead::new(std::borrow::Cow::Owned(
                        always_storage_live_locals(self.mir),
                    ))
                    .iterate_to_fixpoint(self.tcx, self.mir, None)
                    .into_results_cursor(self.mir);
                    let mut active = places.iter().filter(|slot| {
                        group.contains(slot)
                            && visit.iter().all(|&at| {
                                dead.seek_before_primary_effect(at);
                                !dead.get().contains(slot.local)
                            })
                    });
                    let one = active.next()?;
                    if active.next().is_some() {
                        return None;
                    }
                    one
                }
                _ => continue,
            };
            self.declaration(slot.local)?;
            if selected.is_some_and(|prev| prev != slot) {
                return None;
            }
            selected = Some(slot);
        }
        selected
    }

    // A bracket wraps one particular stroke. Reuse its proven
    // reference only when the compiler body and both site IDs agree.
    // The paint, spelling and line numbers cannot identify a borrower.
    pub(super) fn bracket_slot<'a>(
        &self,
        n: Node<'_, '_>,
        places: &'a [PlaceId],
        out: &[Proven],
    ) -> Option<&'a PlaceId> {
        let [one] = places else {
            let body = self.mir.source.def_id().index.as_u32();
            let from = n.attribute("data-rv-from-site")?;
            let to = n.attribute("data-rv-to-site")?;
            let mut found = None;
            for p in out {
                if p.domain.body.def_index() != body {
                    continue;
                }
                let (MarkRef::Piece { from: a, to: z } | MarkRef::Stroke { from: a, to: z, .. }) =
                    p.domain.mark
                else {
                    continue;
                };
                if from != format!("{body}:{}", a.0) || to != format!("{body}:{}", z.0) {
                    continue;
                }
                let (Fact::ReferenceType { place } | Fact::Access { place, .. }) = &p.fact else {
                    continue;
                };
                let Some(id) = places.iter().find(|&id| *id == place.id) else {
                    continue;
                };
                if found.is_some_and(|prev| prev != id) {
                    return None;
                }
                found = Some(id);
            }
            return found;
        };
        Some(one)
    }
}

#[path = "columns.rs"]
mod columns;
pub(super) use columns::Columns;
