//! Standalone, offline state reader. Run the compiler on the student's
//! original source without loading the plugin. Export unclassified sets,
//! including the predecessor states at joins. No layout or claim inputs.
#![feature(rustc_private)]
extern crate rustc_borrowck;
extern crate rustc_span;
mod rv3_cut_hir;
extern crate rustc_driver;
extern crate rustc_hir;
extern crate rustc_interface;
extern crate rustc_middle;
extern crate rustc_mir_dataflow;

use rustc_borrowck::consumers::{BodyWithBorrowckFacts, Borrows, ConsumerOptions};
use rustc_hir::def_id::LocalDefId;
use rustc_middle::{
    mir::*,
    ty::{self, TyCtxt},
};
use rustc_mir_dataflow::{
    Analysis,
    impls::{
        MaybeInitializedPlaces, MaybeStorageDead, MaybeUninitializedPlaces,
        always_storage_live_locals,
    },
    move_paths::MoveData,
};
use std::{borrow::Cow, fmt::Write};

fn projection(p: Place<'_>) -> String {
    let mut s = p.local.index().to_string();
    for part in p.projection {
        match part {
            ProjectionElem::Field(i, _) => write!(s, ".{}", i.index()).unwrap(),
            ProjectionElem::Downcast(_, v) => write!(s, ".v{}", v.index()).unwrap(),
            ProjectionElem::Deref => s.push_str(".*"),
            ProjectionElem::ConstantIndex {
                offset, from_end, ..
            } => write!(s, ".i{}{}", if from_end { "-" } else { "" }, offset).unwrap(),
            ProjectionElem::Index(i) => write!(s, ".x{}", i.index()).unwrap(),
            ProjectionElem::Subslice { from, to, .. } => write!(s, ".s{from}-{to}").unwrap(),
            _ => s.push_str(".?"),
        }
    }
    s
}

// Hex bit sets, least significant bit = index zero. These avoid an
// O(locations * locals) table of decimal IDs for the large figures.
fn bits(indices: impl Iterator<Item = usize>) -> String {
    let mut bytes: Vec<u8> = Vec::new();
    for i in indices {
        if bytes.len() <= i / 4 {
            bytes.resize(i / 4 + 1, 0)
        }
        bytes[i / 4] |= 1 << (i % 4);
    }
    if bytes.is_empty() {
        return "0".into();
    }
    bytes
        .iter()
        .rev()
        .map(|v| b"0123456789abcdef"[*v as usize] as char)
        .collect()
}

fn dump<'tcx>(tcx: TyCtxt<'tcx>, id: LocalDefId, raw: &BodyWithBorrowckFacts<'tcx>) {
    let body = &raw.body;
    let moves = MoveData::gather_moves(body, tcx, |_| true);
    let mut output = format!(
        "b {} {} {}\n",
        id.local_def_index.as_u32(),
        body.local_decls.len(),
        body.basic_blocks.len()
    );
    for (k, path) in moves.move_paths.iter_enumerated() {
        let ty = path.place.ty(body, tcx).ty;
        // Fields of each actual downcast, including untouched siblings.
        // This is independent of the wording chosen for the variant.
        if let Some(ProjectionElem::Downcast(_, index)) = path.place.projection.last()
            && let ty::Adt(adt, _) = ty.kind()
            && adt.is_enum()
        {
            let v = adt.variant(*index);
            write!(output, "v {} {}", projection(path.place), v.name).unwrap();
            for field in &v.fields {
                write!(output, " {}", field.name).unwrap();
            }
            output.push('\n');
        }
        let shape = match ty.kind() {
            ty::Ref(_, _, m) if m.is_mut() => "mut",
            ty::Ref(..) => "ref",
            ty::Adt(def, _) if def.is_enum() => "enum",
            ty::Adt(def, _) if def.is_struct() => "struct",
            ty::Tuple(..) => "tuple",
            ty::Array(..) => "array",
            _ => "other",
        };
        writeln!(
            output,
            "p {} {} {}",
            k.index(),
            projection(path.place),
            shape
        )
        .unwrap();
    }
    for (i, (at, data)) in raw.borrow_set.location_map().iter().enumerate() {
        let kind = match data.kind() {
            BorrowKind::Shared => "shared",
            BorrowKind::Mut {
                kind: MutBorrowKind::TwoPhaseBorrow,
            } => "reserved",
            BorrowKind::Mut {
                kind: MutBorrowKind::ClosureCapture,
            } => "unique",
            BorrowKind::Mut { .. } => "exclusive",
            BorrowKind::Fake(..) => "fake",
        };
        writeln!(
            output,
            "l {i} {} {} {kind} {} {}",
            at.block.index(),
            at.statement_index,
            projection(data.borrowed_place()),
            projection(data.assigned_place())
        )
        .unwrap();
    }
    let mut init = MaybeInitializedPlaces::new(tcx, body, &moves)
        .iterate_to_fixpoint(tcx, body, None)
        .into_results_cursor(body);
    let mut gone = MaybeUninitializedPlaces::new(tcx, body, &moves)
        .iterate_to_fixpoint(tcx, body, None)
        .into_results_cursor(body);
    let mut dead = MaybeStorageDead::new(Cow::Owned(always_storage_live_locals(body)))
        .iterate_to_fixpoint(tcx, body, None)
        .into_results_cursor(body);
    let mut loans = Borrows::new(tcx, body, &raw.region_inference_context, &raw.borrow_set)
        .iterate_to_fixpoint(tcx, body, None)
        .into_results_cursor(body);
    let dom = body.basic_blocks.dominators();
    for (bb, block) in traversal::preorder(body) {
        if let Some(parent) = dom.immediate_dominator(bb) {
            writeln!(output, "i {} {}", bb.index(), parent.index()).unwrap();
        }
        if block.is_cleanup {
            continue;
        }
        let mut prev = String::new();
        for n in 0..=block.statements.len() {
            let at = Location {
                block: bb,
                statement_index: n,
            };
            if let Some(h) = body.source_info(at).scope.lint_root(&body.source_scopes) {
                let span = tcx.hir_span(h).source_callsite();
                writeln!(
                    output,
                    "h {} {n} {} {} {} {}",
                    bb.index(),
                    h.owner.def_id.local_def_index.as_u32(),
                    h.local_id.as_u32(),
                    span.lo().0,
                    span.hi().0
                )
                .unwrap();
            }
            for after in [false, true] {
                macro_rules! read {
                    ($set:ident) => {{
                        if after {
                            $set.seek_after_primary_effect(at)
                        } else {
                            $set.seek_before_primary_effect(at)
                        }
                        bits($set.get().iter().map(|i| i.index()))
                    }};
                }
                if after {
                    init.seek_after_primary_effect(at)
                } else {
                    init.seek_before_primary_effect(at)
                }
                let full = bits(
                    moves
                        .move_paths
                        .indices()
                        .filter(|&i| init.get().contains(i))
                        .map(|i| i.index()),
                );
                let state = format!("{} {} {} {}", full, read!(gone), read!(dead), read!(loans));
                if state != prev {
                    writeln!(
                        output,
                        "s {} {} {state}",
                        bb.index(),
                        2 * n + usize::from(after)
                    )
                    .unwrap();
                    prev = state;
                }
            }
        }
    }
    print!("{output}");
}

fn check(
    tcx: TyCtxt<'_>,
    id: LocalDefId,
) -> rustc_middle::queries::mir_borrowck::ProvidedValue<'_> {
    let mut bodies = rustc_borrowck::consumers::get_bodies_with_borrowck_facts(
        tcx,
        id,
        ConsumerOptions::PoloniusInputFacts,
    )
    .into_iter()
    .collect::<Vec<_>>();
    bodies.sort_by_key(|(id, _)| id.local_def_index.as_u32());
    for (owner, raw) in bodies {
        dump(tcx, owner, &raw)
    }
    (rustc_interface::DEFAULT_QUERY_PROVIDERS
        .queries
        .mir_borrowck)(tcx, id)
}

// D70 evaluates private standard-library platform synchronization
// storage as on a host where it has no extra destructor. A different
// target changes even the block numbers of later, unrelated locals.
// Keep user ADTs, payloads, public locks and guards under rustc's
// default rules. Do not consult renderer outputs or import its code.
fn private_sync(tcx: TyCtxt<'_>, id: rustc_hir::def_id::DefId) -> bool {
    if id.is_local() || tcx.crate_name(id.krate).as_str() != "std" {
        return false;
    }
    let path = tcx.def_path(id);
    let mut parts = path.data.iter().filter_map(|x| x.data.get_opt_name());
    matches!((parts.next(), parts.next()), (Some(a), Some(b))
        if a.as_str() == "sys" && b.as_str() == "sync")
}

struct AnalysisOnly;
impl rustc_driver::Callbacks for AnalysisOnly {
    fn config(&mut self, config: &mut rustc_interface::interface::Config) {
        config.override_queries = Some(|_, providers| {
            providers.queries.adt_drop_tys = |tcx, id| {
                if private_sync(tcx, id) {
                    return Ok(ty::List::empty());
                }
                (rustc_interface::DEFAULT_QUERY_PROVIDERS.queries.adt_drop_tys)(tcx, id)
            };
            providers.queries.adt_significant_drop_tys = |tcx, id| {
                if private_sync(tcx, id) {
                    return Ok(ty::List::empty());
                }
                (rustc_interface::DEFAULT_QUERY_PROVIDERS.queries.adt_significant_drop_tys)(tcx, id)
            };
            providers.queries.mir_borrowck = check;
        });
    }
    fn after_analysis<'tcx>(
        &mut self,
        _: &rustc_interface::interface::Compiler,
        tcx: TyCtxt<'tcx>,
    ) -> rustc_driver::Compilation {
        // Analysis can finish without demanding a local const used
        // solely as an array length. Request each root explicitly.
        use rustc_hir::intravisit::Visitor;
        for id in tcx.hir_body_owners() {
            rv3_cut_hir::Lexical(tcx, id.local_def_index.as_u32())
                .visit_body(tcx.hir_body_owned_by(id));
            if !tcx.is_typeck_child(id.to_def_id()) {
                let _ = tcx.mir_borrowck(id);
            }
        }
        rustc_driver::Compilation::Stop
    }
}

fn main() {
    rustc_driver::run_compiler(&std::env::args().collect::<Vec<_>>(), &mut AnalysisOnly);
}
