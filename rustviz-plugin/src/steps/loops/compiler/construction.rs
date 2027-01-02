//! Where a jump came from before SimplifyCfg joined the paths.
//!
//! Keep only owned control information, never a borrowed compiler
//! object. The ordinary builder runs once and hands back its own
//! result, unchanged. Use the same per-thread lifetime as the
//! borrow check consumer. Overwrite an old entry even on failure.
use super::*;
use rustc_middle::{
    mir::{Location, SourceInfo},
    util::Providers,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    sync::OnceLock,
};

mod shapes;
use shapes::Graph;

type Builder = for<'tcx> fn(TyCtxt<'tcx>, LocalDefId) -> Body<'tcx>;
static ORIGINAL: OnceLock<Builder> = OnceLock::new();

thread_local! {
    static BUILT: RefCell<HashMap<LocalDefId,Graph>> = RefCell::default();
}

pub(in crate::steps) fn observe(providers: &mut Providers) {
    ORIGINAL.get_or_init(|| providers.hooks.build_mir_inner_impl);
    providers.hooks.build_mir_inner_impl = capture;
}

fn capture(tcx: TyCtxt<'_>, def: LocalDefId) -> Body<'_> {
    let body = ORIGINAL.get().expect("installed builder")(tcx, def);
    if matches!(tcx.def_kind(def), rustc_hir::def::DefKind::Fn)
        && tcx.hir_maybe_body_owned_by(def).is_some()
        && candidate(tcx, def)
    {
        let built = Graph::read(&body);
        BUILT.with_borrow_mut(|all| {
            all.remove(&def);
            if let Some(row) = built {
                all.insert(def, row);
            }
        });
    }
    body
}

/// Ordered raw gotos since the preceding instruction. Key by its
/// actual outgoing edge. A block entered on multiple edges cannot
/// assign a token to its incoming visits.
#[derive(PartialEq, Eq, Default, Debug)]
pub(super) struct Crossings {
    pub first: Vec<SourceInfo>,
    /// An original path into the header without a final loop goto.
    /// Each such edge must finish a particular continue.
    pub direct: BTreeSet<(Location, usize)>,
    pub after: BTreeMap<(Location, usize), Vec<SourceInfo>>,
}

pub(super) fn recover(def: LocalDefId, body: &Body<'_>) -> Result<Crossings> {
    let g = Graph::read(body).context("unreadable analysis instructions")?;
    BUILT.with_borrow(|all| {
        let raw = all.get(&def).context("missing construction")?;
        align(raw, &g)
    })
}

impl Graph {
    fn next(&self, mut at: Location) -> Result<(Location, Vec<SourceInfo>)> {
        let mut crossed = Vec::new();
        let mut seen = BTreeSet::new();
        loop {
            let (node, targets) = self.nodes.get(&at).context("missing control instruction")?;
            if !node.silent() {
                return Ok((at, crossed));
            }
            ensure!(seen.insert(at), "silent cycle");
            let [next] = targets[..] else {
                bail!("goto target")
            };
            crossed.push(node.info);
            at = next;
        }
    }
}

fn align(raw: &Graph, analysis: &Graph) -> Result<Crossings> {
    ensure!(
        raw.locals == analysis.locals,
        "different local declarations"
    );
    let mut pending = vec![(
        None,
        mir::START_BLOCK.start_location(),
        mir::START_BLOCK.start_location(),
    )];
    let mut matched = BTreeSet::new();
    let mut result = Crossings::default();
    while let Some((edge, old, new)) = pending.pop() {
        let (a, labels) = raw.next(old)?;
        let (b, _) = analysis.next(new)?;
        // A surviving arm may lend its own closing span to the
        // simplified goto. The last construction edge is the loop
        // goto, a direct continue or the end of its drop ladder.
        let node = &raw.nodes[&a].0;
        if node.is_header() {
            let last = labels.last().context("missing original edge to header")?;
            if last.span != node.info.span {
                result.direct.insert(edge.context("entry before header")?);
            }
        }
        match edge {
            None => result.first = labels,
            Some(key) => {
                if let Some(prev) = result.after.insert(key, labels) {
                    ensure!(prev == result.after[&key], "different origins on one edge");
                }
            }
        }
        if !matched.insert((a, b)) {
            continue;
        }
        let (before, p) = &raw.nodes[&a];
        let (after, q) = &analysis.nodes[&b];
        ensure!(
            before == after && p.len() == q.len(),
            "construction {a:?} {before:?} and analysis {b:?} {after:?} disagree"
        );
        for (i, (&s, &t)) in p.iter().zip(q).enumerate() {
            pending.push((Some((b, i)), s, t));
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steps::compiler_test::with_compiler;

    #[test]
    fn an_empty_cycle_and_a_different_label_cannot_pay_the_same_jump() {
        with_compiler("87/leaving", |tcx, _| {
            let d = tcx
                .hir_body_owners()
                .find(|&d| tcx.item_name(d.to_def_id()).as_str() == "early_exit")
                .unwrap();
            let b = &get_body_with_borrowck_facts(tcx, d).body;
            let same = recover(d, b).unwrap();
            assert!(!same.after.is_empty());
            let mut changed = b.clone();
            let head = &mut changed.basic_blocks.as_mut()[mir::START_BLOCK];
            head.statements.clear();
            head.terminator_mut().kind = T::Goto {
                target: mir::START_BLOCK,
            };
            assert!(recover(d, &changed)
                .unwrap_err()
                .to_string()
                .contains("silent cycle"));
            let mut changed = b.clone();
            let fork = changed
                .basic_blocks
                .as_mut()
                .iter_mut()
                .find(|r| matches!(r.terminator().kind, T::SwitchInt { .. }))
                .unwrap();
            let T::SwitchInt { targets, .. } = &mut fork.terminator_mut().kind else {
                unreachable!()
            };
            let (value, t, f) = targets.as_static_if().unwrap();
            *targets = mir::SwitchTargets::static_if(value + 1, t, f);
            assert!(recover(d, &changed).is_err());
            let mut changed = b.clone();
            let unit=changed.basic_blocks.as_mut().iter_mut().flat_map(|r|&mut r.statements).find(|s| matches!(&s.kind,S::Assign(a) if matches!(&a.1,Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_unit()))).unwrap();
            unit.source_info.span = b.span;
            assert!(recover(d, &changed).is_err());
            let mut changed = b.clone();
            let clean = changed
                .basic_blocks
                .as_mut()
                .iter_mut()
                .find(|r| r.is_cleanup && matches!(r.terminator().kind, T::Drop { .. }))
                .unwrap();
            clean.is_cleanup = false;
            assert!(recover(d, &changed).is_err());
        })
    }

    #[test]
    fn each_unit_exit_keeps_its_own_origin() {
        with_compiler("87/leaving", |tcx, file| {
            let mut count = 0;
            for def in tcx.hir_body_owners().filter(|&d| candidate(tcx, d)) {
                let b = &get_body_with_borrowck_facts(tcx, def).body;
                let r =
                    recover(def, b).unwrap_or_else(|e| panic!("{} {e:#}", tcx.def_path_str(def)));
                let mut lines = Vec::new();
                for (bb, row) in b.basic_blocks.iter_enumerated() {
                    for (i, s) in row.statements.iter().enumerate() {
                        if s.source_info.span.from_expansion() {
                            continue;
                        }
                        if let S::Assign(a) = &s.kind {
                            if matches!(&a.1,Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_unit())
                            {
                                let site = file.site(s.source_info.span).unwrap();
                                if file.original_text(site) != Some("break") {
                                    continue;
                                }
                                let at = Location {
                                    block: bb,
                                    statement_index: i,
                                };
                                assert_eq!(r.after[&(at, 0)].first(), Some(&s.source_info));
                                lines.push(site.first);
                            }
                        }
                    }
                }
                lines.sort();
                assert!(!lines.is_empty());
                if tcx.item_name(def.to_def_id()).as_str() == "leave_from_either_arm" {
                    assert_eq!(lines, [58, 60]);
                }
                count += lines.len();
            }
            assert_eq!(count, 11);
        });
    }
}
