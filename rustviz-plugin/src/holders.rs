//! Input adapter for the independent text oracle. Never read DrawModel,
//! the renderer's loan table or its notion of reachable paths.
use rustc_hir::def_id::LocalDefId;
use rustc_middle::{mir::Location, ty::TyCtxt};
use std::collections::{BTreeMap, BTreeSet};

#[path = "text_oracle/operands.rs"]
mod operands;
pub(crate) use operands::alias::Exposures;
pub mod typed {
    use super::Loc;
    use std::collections::{BTreeMap, BTreeSet};
    include!("text_oracle/typed.rs");
}

pub type Loc = (u32, u32);
pub struct Borrow {
    pub at: Loc,
    pub region: u32,
    pub base: Option<u32>,
}
#[derive(Default)]
pub struct Body {
    pub mir: typed::Mir,
    pub killed: BTreeSet<(u32, Loc)>,
    pub issued: BTreeSet<(u32, Loc)>,
    pub regions: BTreeMap<u32, BTreeSet<Loc>>,
    pub borrows: BTreeMap<u32, Borrow>,
    pub fake_reads: BTreeSet<Loc>,
    pub succ: BTreeMap<Loc, Vec<Loc>>,
    cons: BTreeMap<u32, Vec<u32>>,
    universal: BTreeSet<u32>,
    origins: BTreeMap<u32, BTreeSet<u32>>,
}

impl Body {
    pub fn holders(&self, k: u32) -> BTreeSet<u32> {
        let root = self.borrows[&k].region;
        let mut seen = BTreeSet::from([root]);
        let mut work = vec![root];
        while let Some(r) = work.pop() {
            if r != root && self.universal.contains(&r) {
                continue;
            }
            for &n in self.cons.get(&r).into_iter().flatten() {
                if seen.insert(n) {
                    work.push(n);
                }
            }
        }
        self.origins
            .iter()
            .filter_map(|(&l, os)| (!os.is_disjoint(&seen)).then_some(l))
            .collect()
    }
    pub fn read(tcx: TyCtxt<'_>, id: LocalDefId) -> Option<Self> {
        Self::read_regions(tcx, id, false)
    }
    pub fn read_regions(tcx: TyCtxt<'_>, id: LocalDefId, include_reborrows: bool) -> Option<Self> {
        let mut b = Self::default();
        let bwf = crate::portable::get_body_with_borrowck_facts(tcx, id);
        let mir = &bwf.body;
        let f = bwf.input_facts.as_ref()?;
        let table = bwf.location_table.as_ref()?;
        let loc = |at: Location| (at.block.as_u32(), at.statement_index as u32);
        let point = |p| loc(table.to_location(p));
        let records = if include_reborrows {
            operands::extract(tcx, id, mir, true)
        } else {
            operands::operands(tcx, id, mir)
        };
        for row in records.lines() {
            b.mir.ingest(row);
        }
        for (bb, block) in mir.basic_blocks.iter_enumerated() {
            for (i, s) in block.statements.iter().enumerate() {
                let at = (bb.as_u32(), i as u32);
                b.mir.steps.get_mut(&at)?.stmt = format!("{:?};", s.kind);
                if matches!(s.kind, rustc_middle::mir::StatementKind::FakeRead(_)) {
                    b.fake_reads.insert(at);
                }
            }
            b.mir.steps.get_mut(&loc(mir.terminator_loc(bb)))?.stmt =
                format!("{:?};", block.terminator().kind);
        }
        for &(l, p) in &f.var_used_at {
            b.mir.steps.get_mut(&point(p))?.uses.insert(l.as_u32());
        }
        for &(l, p) in &f.var_defined_at {
            b.mir.steps.get_mut(&point(p))?.defs.insert(l.as_u32());
        }
        for &(l, p) in &f.loan_killed_at {
            b.killed.insert((l.index() as u32, point(p)));
        }
        for &(_, l, p) in &f.loan_issued_at {
            b.issued.insert((l.index() as u32, point(p)));
        }
        for &(a, z) in &f.cfg_edge {
            let from = table.to_location(a);
            let to = table.to_location(z);
            if a == table.mid_index(from)
                && !mir[from.block].is_cleanup
                && !mir[to.block].is_cleanup
            {
                b.succ.entry(loc(from)).or_default().push(loc(to));
            }
        }
        for &(l, r) in &f.use_of_var_derefs_origin {
            b.origins.entry(l.as_u32()).or_default().insert(r.as_u32());
        }
        b.universal
            .extend(f.universal_region.iter().map(|r| r.as_u32()));
        for (k, (&at, loan)) in bwf.borrow_set.location_map().iter().enumerate() {
            b.borrows.insert(
                k as u32,
                Borrow {
                    at: loc(at),
                    region: loan.region().as_u32(),
                    base: Some(loan.borrowed_place().local.as_u32()),
                },
            );
        }
        let mut needed: BTreeSet<_> = b.borrows.values().map(|x| x.region)
            .chain(b.mir.steps.values().filter_map(typed::Step::shared_region)).collect();
        if include_reborrows {
            // A hypothetical read requires *all* the regions of this
            // value to include the read. Drop-liveness alone can omit
            // lifetimes in references inside containers.
            needed.extend(f.use_of_var_derefs_origin.iter().map(|(_, r)| r.as_u32()));
            use rustc_middle::mir::{BorrowKind, Rvalue, StatementKind};
            for s in mir.basic_blocks.iter().flat_map(|b| &b.statements) {
                let StatementKind::Assign(a) = &s.kind else { continue };
                // A mutable reference formed through a raw pointer
                // can also lack a BorrowIndex. V2 needs its exact
                // region even though no access restriction follows.
                if let Rvalue::Ref(region, BorrowKind::Shared | BorrowKind::Mut{..}, _) = a.1 {
                    if let rustc_middle::ty::ReVar(id) = region.kind() {
                        needed.insert(id.as_u32());
                    }
                }
            }
        }
        if !needed.is_empty() {
            let opts = &tcx.sess.opts.unstable_opts;
            if opts.dump_mir.as_deref() != Some("nll") {
                return None;
            }
            let key = tcx.def_path(id.to_def_id()).to_filename_friendly_no_crate();
            let name = format!(
                "{}.{key}.-------.nll.0.mir",
                tcx.crate_name(rustc_hir::def_id::LOCAL_CRATE)
            );
            let dump = std::fs::read_to_string(std::path::Path::new(&opts.dump_mir_dir).join(name))
                .ok()?;
            let (_, rest) = dump.split_once("| Inferred Region Values")?;
            let (values, constraints) = rest.split_once("| Inference Constraints")?;
            for line in values.lines().filter_map(|s| s.strip_prefix("| '?")) {
                let (r, rest) = line.split_once(' ')?;
                let r = r.parse().ok()?;
                if !needed.contains(&r) {
                    continue;
                }
                let set = b.regions.entry(r).or_default();
                for el in rest.split_once('{')?.1.split_once('}')?.0.split(", ") {
                    let Some(el) = el.strip_prefix("bb") else {
                        continue;
                    };
                    let (bb, range) = el.split_once('[')?;
                    let bb = bb.parse().ok()?;
                    let range = range.strip_suffix(']')?;
                    let (a, z) = range.split_once("..=").unwrap_or((range, range));
                    set.extend((a.parse::<u32>().ok()?..=z.parse().ok()?).map(|i| (bb, i)));
                }
            }
            if needed.len() != b.regions.len() {
                return None;
            }
            for line in constraints
                .lines()
                .take_while(|s| s.starts_with('|') || s.is_empty())
                .filter_map(|s| s.strip_prefix("| '?"))
            {
                if let Some((a, z)) = line.split_once(": '?") {
                    b.cons
                        .entry(a.parse().ok()?)
                        .or_default()
                        .push(z.split_whitespace().next()?.parse().ok()?);
                }
            }
        }
        Some(b)
    }
}
