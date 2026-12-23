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
}

pub(super) fn read<'tcx>(tcx: TyCtxt<'tcx>, b: &Body<'tcx>, g: &Graph,
                         p: &mut Places<'tcx>) -> BTreeMap<Point, Destruction> {
    let mut result = BTreeMap::new();
    for (n, node) in g.nodes.iter().enumerate() {
        if node.at == b.terminator_loc(node.at.block) {
            if let Term::Drop { place, replace, .. } = b[node.at.block].terminator().kind {
                result.insert(n, Destruction { place: p.intern(place), replaced: replace,
                    frequency: Frequency::Never, parts: vec![], blocks: vec![] });
            }
        }
    }
    if result.is_empty() { return result; }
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
    rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut lowered);
    let mut levels: BTreeMap<Point, Vec<BasicBlock>> = BTreeMap::new();
    // Even unreachable landing pads may contain drops. A triangle is
    // evidence of destruction only on a normal path.
    for (bb, data) in mir::traversal::preorder(&lowered) {
        if data.is_cleanup { continue; }
        let term = data.terminator();
        let Some(&n) = tag.get(&term.source_info.scope.index()) else { continue };
        levels.entry(n).or_default().push(bb);
        let Term::Drop { place, .. } = term.kind else { continue };
        let record = result.get_mut(&n).unwrap();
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
    result
}
