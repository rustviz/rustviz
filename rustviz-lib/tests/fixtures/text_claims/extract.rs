//! Standalone pinned-nightly compiler driver. Tap the input to borrowck
//! before it is stolen. Join to the NLL files by rustc's exact dump key.
#![feature(rustc_private)]
extern crate rustc_ast;
extern crate rustc_driver;
extern crate rustc_interface;
extern crate rustc_middle;
use rustc_middle::mir::{visit::*, *};
use std::fmt::Write;

struct Places(String);

impl<'tcx> Visitor<'tcx> for Places {
    fn visit_place(&mut self, p: &Place<'tcx>, cx: PlaceContext, at: Location) {
        let role = match cx {
            PlaceContext::NonMutatingUse(k) => format!("{k:?}"),
            PlaceContext::MutatingUse(k) => format!("{k:?}"),
            PlaceContext::NonUse(_) => return,
        };
        writeln!(
            self.0,
            "P {} {} {} {role} {:?}",
            at.block.index(),
            at.statement_index,
            p.local.index(),
            p
        )
        .unwrap();
    }
}

struct Dump;
impl rustc_driver::Callbacks for Dump {
    fn config(&mut self, cfg: &mut rustc_interface::interface::Config) {
        cfg.override_queries = Some(|_, providers| {
            providers.queries.mir_promoted = |tcx, id| {
                let result = (rustc_interface::DEFAULT_QUERY_PROVIDERS
                    .queries
                    .mir_promoted)(tcx, id);
                let body = &*result.0.borrow();
                let key = tcx.def_path(id.to_def_id()).to_filename_friendly_no_crate();
                let mut p = Places(format!(
                    "H {} {} {}\n",
                    id.local_def_index.as_u32(),
                    body.arg_count,
                    tcx.def_path_str(id)
                ));
                for (l, d) in body.local_decls.iter_enumerated() {
                    writeln!(
                        p.0,
                        "T {} {} {}",
                        l.index(),
                        d.ty.is_ref() as u8,
                        d.ty.is_bool() as u8
                    )
                    .unwrap();
                }
                for info in &body.var_debug_info {
                    if let VarDebugInfoContents::Place(place) = info.value
                        && place.projection.is_empty()
                    {
                        writeln!(p.0, "N {} {}", place.local.index(), info.name).unwrap();
                    }
                }
                for (bb, block) in body.basic_blocks.iter_enumerated() {
                    for (i, stmt) in block.statements.iter().enumerate() {
                        if let StatementKind::Assign(boxed) = &stmt.kind {
                            if matches!(boxed.1, Rvalue::Ref(..)) && !stmt.source_info.span.from_expansion() {
                                let start = tcx.sess.source_map().lookup_char_pos(stmt.source_info.span.lo());
                                writeln!(p.0, "L {} {i} L{}:C{}", bb.index(), start.line, start.col.0 + 1).unwrap();
                            }
                            // Field numbers are MIR indices. Preserve them even
                            // when another operand is a literal with no Place.
                            match &boxed.1 {
                                Rvalue::Aggregate(kind, items) if matches!(**kind, AggregateKind::Tuple)
                                    || matches!(**kind, AggregateKind::Adt(id, ..) if tcx.adt_def(id).is_struct()) =>
                                {
                                    for (field, op) in items.iter_enumerated() {
                                        if let Some(l) = op.place().and_then(|p| p.as_local()) {
                                            writeln!(p.0, "A {} {i} {} {}", bb.index(), field.index(), l.index()).unwrap();
                                        }
                                    }
                                }
                                Rvalue::Discriminant(place) | Rvalue::Ref(_, _, place) => {
                                    if let [ProjectionElem::Field(field, _)] = &place.projection[..] {
                                        let name = body.local_decls[place.local].ty.ty_adt_def()
                                            .filter(|adt| adt.is_struct())
                                            .map(|adt| adt.non_enum_variant().fields[*field].name.to_string())
                                            .unwrap_or_else(|| field.index().to_string());
                                        writeln!(p.0, "J {} {i} {} {name}", bb.index(), field.index()).unwrap();
                                    }
                                }
                                _ => {}
                            }
                            // Establish Range by compiler identity before
                            // exporting integer bits for the loop checker.
                            if let Rvalue::Aggregate(kind, items) = &boxed.1
                                && let AggregateKind::Adt(id, ..) = **kind
                                && Some(id) == tcx.lang_items().range_struct()
                                && let [Operand::Constant(lo), Operand::Constant(hi)] = items.raw.as_slice()
                                && lo.const_.ty().is_integral()
                                && let Some(a) = lo.const_.try_to_scalar_int()
                                && let Some(b) = hi.const_.try_to_scalar_int()
                            {
                                writeln!(p.0, "G {} {i} {} {}", bb.index(), a.to_bits_unchecked(), b.to_bits_unchecked()).unwrap();
                            }
                            // Scalar assignments and enum constructors. Record
                            // the actual discriminant, not the variant ordinal.
                            let value = match &boxed.1 {
                                Rvalue::Use(Operand::Constant(c), ..) => {
                                    c.const_.try_to_scalar_int().map(|n| n.to_bits_unchecked())
                                }
                                Rvalue::Aggregate(kind, _) => match **kind {
                                    AggregateKind::Adt(def, variant, ..)
                                        if tcx.adt_def(def).is_enum() =>
                                    {
                                        Some(
                                            tcx.adt_def(def)
                                                .discriminant_for_variant(tcx, variant)
                                                .val,
                                        )
                                    }
                                    _ => None,
                                },
                                _ => None,
                            };
                            if let Some(v) = value {
                                writeln!(p.0, "C {} {i} {v}", bb.index()).unwrap();
                            }
                            // Preserve typed integer operands for independent
                            // constant evaluation, including signed comparisons.
                            if let Rvalue::BinaryOp(op, pair) = &boxed.1 {
                                let comparison = match &**pair {
                                    (x, Operand::Constant(c)) => Some((x, c, false)),
                                    (Operand::Constant(c), x) => Some((x, c, true)),
                                    _ => None,
                                };
                                if let Some((x, c, rev)) = comparison
                                    && c.const_.ty().is_integral()
                                    && let Some(v) = c.const_.try_to_scalar_int()
                                {
                                    let width = if c.const_.ty().is_signed() { v.size().bits() } else { 0 };
                                    let src = match x {
                                        Operand::Constant(c) => c.const_.try_to_scalar_int().map(|v| format!("c{}", v.to_bits_unchecked())),
                                        _ => x.place().and_then(|p| p.as_local()).map(|l| l.index().to_string()),
                                    };
                                    if let Some(src) = src {
                                        writeln!(p.0, "F {} {i} int {op:?} {src} {} {width} {rev}", bb.index(), v.to_bits_unchecked()).unwrap();
                                    }
                                }
                            }
                            let flag = match &boxed.1 {
                                Rvalue::Aggregate(..) => "aggregate",
                                Rvalue::Discriminant(place)
                                    if place.ty(body, tcx).ty.ty_adt_def().is_some_and(|adt| {
                                        Some(adt.did()) == tcx.lang_items().option_type()
                                    }) =>
                                {
                                    "option"
                                }
                                _ => "",
                            };
                            if !flag.is_empty() {
                                writeln!(p.0, "F {} {i} {flag}", bb.index()).unwrap();
                            }
                        }
                        p.visit_statement(
                            stmt,
                            Location {
                                block: bb,
                                statement_index: i,
                            },
                        );
                    }
                    // Keep unwind independent of the other metadata. A
                    // replacement Drop, for example, has both properties.
                    let term = &block.terminator().kind;
                    if matches!(term.unwind(), Some(UnwindAction::Cleanup(_) | UnwindAction::Continue | UnwindAction::Terminate(_))) {
                        writeln!(p.0, "W {} {}", bb.index(), block.statements.len()).unwrap();
                    }
                    let flag = match term {
                        TerminatorKind::Drop { replace: true, .. } => "replace",
                        TerminatorKind::Return => "return",
                        TerminatorKind::Call { target: None, .. } => "diverges",
                        TerminatorKind::InlineAsm { options, .. }
                            if options.contains(rustc_ast::InlineAsmOptions::NORETURN) => "diverges",
                        TerminatorKind::Assert { cond, expected, .. } => {
                            if let Operand::Constant(c) = cond
                                && let Some(v) = c.const_.try_to_scalar_int()
                            {
                                writeln!(p.0, "C {} {} {}", bb.index(), block.statements.len(), v.to_bits_unchecked()).unwrap();
                            }
                            // Message arguments are additional MIR operands.
                            // Only cond decides whether control continues.
                            let local = cond.place().and_then(|p| p.as_local());
                            let input = local.map_or_else(|| "?".into(), |l| l.index().to_string());
                            writeln!(p.0, "F {} {} assert {expected} {input}", bb.index(), block.statements.len()).unwrap();
                            ""
                        }
                        TerminatorKind::TailCall { .. } if body.return_ty().is_never() => "diverges",
                        TerminatorKind::TailCall { .. }
                            if !tcx.erase_and_anonymize_regions(body.return_ty())
                                .is_privately_uninhabited(tcx, body.typing_env(tcx)) => "return",
                        TerminatorKind::FalseEdge {
                            imaginary_target, ..
                        } => {
                            writeln!(p.0, "I {} {}", bb.index(), imaginary_target.index()).unwrap();
                            ""
                        }
                        TerminatorKind::Goto { .. }
                        | TerminatorKind::SwitchInt { .. }
                        | TerminatorKind::UnwindResume
                        | TerminatorKind::UnwindTerminate(_)
                        | TerminatorKind::Unreachable
                        | TerminatorKind::Drop { .. }
                        | TerminatorKind::Call { .. }
                        | TerminatorKind::TailCall { .. }
                        | TerminatorKind::Yield { .. }
                        | TerminatorKind::CoroutineDrop
                        | TerminatorKind::FalseUnwind { .. }
                        | TerminatorKind::InlineAsm { .. } => "",
                    };
                    if !flag.is_empty() {
                        writeln!(p.0, "F {} {} {flag}", bb.index(), block.statements.len())
                            .unwrap();
                    }
                    p.visit_terminator(block.terminator(), body.terminator_loc(bb));
                    for i in 0..=block.statements.len() {
                        let at = Location {
                            block: bb,
                            statement_index: i,
                        };
                        let span = body.source_info(at).span;
                        let call = span.source_callsite();
                        let snippet = if i == block.statements.len()
                            && matches!(block.terminator().kind, TerminatorKind::SwitchInt { .. })
                        {
                            tcx.sess
                                .source_map()
                                .span_to_snippet(span)
                                .unwrap_or_default()
                                .split_whitespace()
                                .collect::<Vec<_>>()
                                .join(" ")
                        } else {
                            String::new()
                        };
                        writeln!(
                            p.0,
                            "S {} {i} {} {} {} {} {} {snippet}",
                            bb.index(),
                            span.lo().0,
                            span.hi().0,
                            call.lo().0,
                            call.hi().0,
                            span.from_expansion() as u8
                        )
                        .unwrap();
                    }
                }
                std::fs::write(format!("typed/{key}"), p.0).unwrap();
                result
            };
        });
    }
}
fn main() {
    rustc_driver::run_compiler(&std::env::args().collect::<Vec<_>>(), &mut Dump);
}
