//! Match destruction in post-elaboration MIR to its original point. Spans
//! alone are not unique: several exits can use the same brace, and one
//! destructor can become a ladder of field drops. A new child source scope
//! travels through the lowering with the terminator it labels.
use super::*;
use mir::{BasicBlock, TerminatorKind as Term};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Frequency { #[default] Never, Sometimes, Always }

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Destruction {
    pub place: Slot,
    pub replaced: bool,
    pub frequency: Frequency,
    pub parts: Vec<Slot>,
    /// Post-elaboration blocks, for comparison with rustc's MIR.
    pub blocks: Vec<usize>,
    pub destructor: bool,
}

/// Drop elaboration precedes StateTransform. Its drop flags and futures
/// can be live across suspension even though no such local was borrowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum SavedOrigin { Local, DropFlag, DropFuture, Unknown }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Suspension { Yield, AsyncDrop, Unknown }

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Saved {
    pub origin: SavedOrigin,
    pub suspension: Suspension,
    pub variant: usize,
    pub field: usize,
    pub at: Option<Point>,
    pub row: usize,
    /// A post-analysis temporary may have no pre-lowering local.
    pub place: Option<Slot>,
    pub name: Option<String>,
}

pub(super) fn read<'tcx>(tcx: TyCtxt<'tcx>, b: &Body<'tcx>, g: &Graph,
                         p: &mut Places<'tcx>) -> (BTreeMap<Point, Destruction>, Vec<Saved>) {
    let mut result = BTreeMap::new();
    for (n, node) in g.nodes.iter().enumerate() {
        if node.at == b.terminator_loc(node.at.block) {
            if let Term::Drop { place, replace, .. } = b[node.at.block].terminator().kind {
                result.insert(n, Destruction { place: p.intern(place), replaced: replace,
                    destructor:false, frequency: Frequency::Never, parts: vec![], blocks: vec![] });
            }
        }
    }
    let mut saved = Vec::new();
    if result.is_empty() && b.coroutine.is_none() { return (result,saved); }
    let mut lowered = b.clone();
    let mut tag = BTreeMap::new();
    for &n in result.keys() {
        let bb = g.at(n).block;
        let parent = lowered[bb].terminator().source_info.scope;
        let mut scope = lowered.source_scopes[parent].clone();
        scope.parent_scope = Some(parent);
        let id = lowered.source_scopes.push(scope);
        lowered.basic_blocks.as_mut_preserves_cfg()[bb].terminator_mut().source_info.scope = id;
        tag.insert(id.index(), n);
    }
    let mut locals = BTreeMap::new();
    let mut suspends = BTreeMap::new();
    if lowered.coroutine.is_some() {
        // Preserve the original local number through state transformation.
        // A coroutine layout contains field types and source scopes, but no
        // longer the local numbers in the borrow-checked MIR.
        for (local, decl) in lowered.local_decls.iter_enumerated_mut() {
            let parent = decl.source_info.scope;
            let mut scope = lowered.source_scopes[parent].clone();
            scope.parent_scope = Some(parent);
            decl.source_info.scope = lowered.source_scopes.push(scope);
            locals.insert(decl.source_info.scope.index(),local.index());
        }
        for (bb,block) in lowered.basic_blocks.as_mut_preserves_cfg().iter_enumerated_mut() {
            let term = block.terminator_mut();
            if matches!(term.kind, Term::Yield { .. }) {
                let parent = term.source_info.scope;
                let mut scope = lowered.source_scopes[parent].clone();
                scope.parent_scope = Some(parent);
                term.source_info.scope = lowered.source_scopes.push(scope);
                suspends.insert(term.source_info.scope.index(), b.terminator_loc(bb));
            }
        }
    }
    rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut lowered);
    if let Some(layout) = lowered.coroutine_layout_raw() {
        for (variant,fields) in layout.variant_fields.iter_enumerated() {
            let info = layout.variant_source_info[variant];
            let at = suspends.get(&info.scope.index()).and_then(|&loc| g.id(loc));
            let base = saved.len();
            for &field in fields {
                let decl = &layout.field_tys[field];
                let place = locals.get(&decl.source_info.scope.index()).copied();
                let origin = if place.is_some() { SavedOrigin::Local }
                    else if decl.ty.is_bool() { SavedOrigin::DropFlag }
                    else if matches!(decl.ty.kind(), ty::Alias(a)
                        if tcx.lang_items().async_drop_in_place_fn().is_some_and(|f| Some(f) == tcx.opt_parent(a.kind.def_id()))) {
                        SavedOrigin::DropFuture
                    } else { SavedOrigin::Unknown };
                let suspension = if at.is_some() { Suspension::Yield } else { Suspension::Unknown };
                saved.push(Saved { origin, suspension, variant: variant.index(), field: field.index(), at, place,
                    name: layout.field_names[field].map(|n| n.to_string()), row: tcx.row_of(info.span.source_callsite()).0 });
            }
            // expand_async_drops inserts Yield points after borrow
            // checking. They suspend with the drop future in the layout.
            if at.is_none() && saved[base..].iter().any(|s| s.origin == SavedOrigin::DropFuture) {
                for s in &mut saved[base..] { s.suspension = Suspension::AsyncDrop; }
            }
        }
    }
    let mut levels: BTreeMap<Point, Vec<BasicBlock>> = BTreeMap::new();
    // Even unreachable landing pads may contain drops. A triangle is
    // evidence of destruction only on a normal path.
    for (bb, data) in mir::traversal::preorder(&lowered) {
        if data.is_cleanup { continue; }
        let term = data.terminator();
        let Some(&n) = tag.get(&term.source_info.scope.index()) else { continue };
        levels.entry(n).or_default().push(bb);
        let record = result.get_mut(&n).unwrap();
        // Open drops can end in a call to Drop::drop. For a Box whose
        // contents moved, this is the only destruction still required.
        if let Term::Call { ref func,.. } = term.kind {
            let destructor = tcx.lang_items().drop_trait().and_then(|d|tcx.associated_item_def_ids(d).first().copied());
            if func.const_fn_def().is_some_and(|(id,_)|Some(id)==destructor) {
                record.blocks.push(bb.index());
                record.destructor = true;
            }
        }
        let Term::Drop { place, .. } = term.kind else { continue };
        record.blocks.push(bb.index());
        // A packed field or dereference of a Box can be moved into a
        // freshly generated local before destruction. Its source identity
        // remains the one that was tagged, never that of the fresh local.
        let part = if place.local.index() < b.local_decls.len() &&
                     lowered.local_decls[place.local].ty == b.local_decls[place.local].ty {
            p.intern(place)
        } else { record.place };
        if !record.parts.contains(&part) { record.parts.push(part); }
    }

    for (n, record) in &mut result {
        if record.blocks.is_empty() { continue; }
        let region = &levels[n];
        // Is there a normal entrance that can leave this elaboration
        // without encountering any Drop? This accounts for more than one
        // field and for conditional ladders with a mandatory bottom.
        let mut can_skip = BTreeSet::new();
        loop {
            let mut changed = false;
            for &bb in region.iter().rev() {
                if can_skip.contains(&bb) || record.blocks.contains(&bb.index()) { continue; }
                let skip = lowered[bb].terminator().successors().any(|succ|
                    !lowered[succ].is_cleanup && (!region.contains(&succ) || can_skip.contains(&succ)));
                if skip { changed |= can_skip.insert(bb); }
            }
            if !changed { break; }
        }
        let incoming = lowered.basic_blocks.predecessors();
        record.frequency = if can_skip.iter().any(|&bb| bb == mir::START_BLOCK ||
            incoming[bb].iter().any(|pred| !region.contains(pred) && !lowered[*pred].is_cleanup)) {
            Frequency::Sometimes
        } else { Frequency::Always };
    }
    (result,saved)
}
