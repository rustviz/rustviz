//! User-visible construction through a standard macro. A call
//! *inside* format! is not enough. Require the outer call's
//! expansion identity, resolved DefId, span and actual MIR type.
use super::*;
use rustc_hir::{
    def_id::DefId,
    intravisit::{self, Visitor},
    Expr, ExprKind, Node, QPath,
};
use rustc_span::{Span, Symbol};

pub(super) fn formats<'tcx>(tcx: TyCtxt<'tcx>, mir: &Body<'tcx>) -> Vec<(Span, DefId)> {
    struct Outer<'tcx>(TyCtxt<'tcx>, Vec<(Span, DefId)>);
    impl<'tcx> Visitor<'tcx> for Outer<'tcx> {
        fn visit_expr(&mut self, e: &'tcx Expr<'tcx>) {
            let resolved = match e.kind {
                ExprKind::Call(callee, _) => match callee.kind {
                    ExprKind::Path(QPath::Resolved(_, path)) => path.res.opt_def_id(),
                    _ => None,
                },
                _ => None,
            };
            if let Some(def) = resolved {
                let span = e.span.with_parent(None);
                let expansion = span.ctxt().outer_expn();
                if expansion.expn_data().macro_def_id.is_some_and(|id|
                    self.0.is_diagnostic_item(Symbol::intern("format_macro"),id)) &&
                    !self.0.hir_parent_iter(e.hir_id).any(|(_,node)|matches!(node,Node::Expr(parent) if parent.span.ctxt().outer_expn()==expansion)){
                    self.1.push((span,def));
                }
            }
            intravisit::walk_expr(self, e);
        }
    }
    let mut calls = Outer(tcx, Vec::new());
    if let Some(hir) = tcx.hir_maybe_body_owned_by(mir.source.def_id().expect_local()) {
        calls.visit_expr(hir.value);
    }
    calls.1
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Only the list-form conversion accepts the boxed array. Prove
    // the complete array write in the Box<MaybeUninit<[T; N]>>,
    // followed immediately by the move into the builder's argument.
    // The field path is specific to this compiler. Any other lowering,
    // mutation or mixed input leaves only the outer receipt.
    fn vector_list(&self, call: Location) -> Option<VectorList> {
        let list = self.vector_array(call)?;
        let (_, Rvalue::Aggregate(_, ops)) = self.assignment(list.build)? else {
            return None;
        };
        ops.iter()
            .all(|v| self.primitive_constant(v))
            .then_some(list)
    }
    pub(super) fn vector_array(&self, call: Location) -> Option<VectorList> {
        if !self.raw.mir.steps[&loc(call)].vec_list {
            return None;
        }
        let TerminatorKind::Call { args, .. } = self.term(call)? else {
            return None;
        };
        let [arg] = &args[..] else { return None };
        let Operand::Move(boxed) = arg.node else {
            return None;
        };
        let &[pass] = self.definitions.get(&boxed.as_local()?)?.as_slice() else {
            return None;
        };
        if self.consumer(pass, boxed) != Some(call) {
            return None;
        }
        let (out, Rvalue::Use(Operand::Move(input))) = self.assignment(pass)? else {
            return None;
        };
        if *out != boxed || !input.ty(self.mir, self.tcx).ty.is_box() {
            return None;
        }
        // Drops of the moved scratch values and the end of their
        // storage can intervene. No call, alias of the box, alternate
        // entry or write may intervene between the build and the pass.
        let mut build = pass;
        loop {
            let &[prev] = self.prev.get(&build)?.as_slice() else {
                return None;
            };
            if prev == pass || !self.normal_step(prev, build) {
                return None;
            }
            build = prev;
            if let Some(s) = self.mir[prev.block].statements.get(prev.statement_index) {
                match &s.kind {
                    StatementKind::StorageDead(l) if *l != input.local => (),
                    StatementKind::Assign(_) => break,
                    _ => return None,
                }
            } else if !matches!(self.term(prev),Some(TerminatorKind::Drop{place,..}) if place.local!=input.local)
            {
                return None;
            }
        }
        if self.exposed.contains(&input.local) {
            return None;
        }
        let (array, Rvalue::Aggregate(kind, ops)) = self.assignment(build)? else {
            return None;
        };
        if !matches!(**kind, AggregateKind::Array(..))
            || ops.is_empty()
            || input.as_local() != Some(array.local)
        {
            return None;
        }
        use ProjectionElem::{Deref, Field};
        let [Deref, Field(a, _), Field(b, _), Field(c, _)] = &array.projection[..] else {
            return None;
        };
        if (a.index(), b.index(), c.index()) != (1, 0, 0) {
            return None;
        }
        let uninit = self.tcx.mk_place_deref(*input).ty(self.mir, self.tcx).ty;
        let ty::Adt(adt, params) = uninit.kind() else {
            return None;
        };
        if !self
            .tcx
            .is_lang_item(adt.did(), rustc_hir::LangItem::MaybeUninit)
            || self.tcx.erase_and_anonymize_regions(params.type_at(0))
                != self
                    .tcx
                    .erase_and_anonymize_regions(array.ty(self.mir, self.tcx).ty)
        {
            return None;
        }
        let mut cursor = pass;
        while cursor != call {
            let [next] = self.next.get(&cursor)?.as_slice() else {
                return None;
            };
            if *next == call {
                break;
            }
            cursor = *next;
            match self.mir[cursor.block]
                .statements
                .get(cursor.statement_index)
                .map(|s| &s.kind)
            {
                Some(StatementKind::StorageDead(l)) if *l == input.local => {}
                None if matches!(self.term(cursor),Some(TerminatorKind::Drop{place,..}) if place==input) =>
                    {}
                _ => return None,
            }
        }
        Some(VectorList {
            arity: ops.len(),
            build,
            pass,
            array: PlaceId::new(self.tcx, *array),
            boxed: PlaceId::new(self.tcx, boxed),
        })
    }

    pub(super) fn store_origin(&self, at: Location) -> Option<StoreOrigin> {
        let TerminatorKind::Call {
            func,
            destination,
            target: Some(bb),
            ..
        } = self.term(at)?
        else {
            return None;
        };
        let adt = destination.ty(self.mir, self.tcx).ty.ty_adt_def()?;
        let normal = bb.start_location();
        // The raw vec tag requires a diagnostic builder DefId and
        // the standard macro in the builder's expansion stack.
        if self.raw.mir.steps[&loc(at)].vec_macro
            && self.tcx.is_diagnostic_item(rustc_span::sym::Vec, adt.did())
        {
            return Some(StoreOrigin::Vector {
                normal,
                list: self.vector_list(at),
            });
        }
        let (def, _) = func.const_fn_def()?;
        let span = self.mir[at.block]
            .terminator()
            .source_info
            .span
            .with_parent(None);
        if self
            .tcx
            .is_lang_item(adt.did(), rustc_hir::LangItem::String)
            && self.formats.contains(&(span, def))
        {
            return Some(StoreOrigin::Formatted { normal });
        }
        None
    }
}

impl Compiler<'_, '_> {
    // In the standard comparison assertions, a two-element tuple
    // holds the initial shared borrows. The comparison can either
    // copy the two pointees or pass fresh reborrows to PartialEq.
    // Neither the error-reporting call nor the macro name alone
    // proves which operand was compared.
    pub(super) fn assertion(&self, issue: Location, loan: &Loan) -> Option<BorrowUse> {
        if loan.receiver.is_some() || loan.kind != LoanKind::Shared {
            return None;
        }
        self.comparison_use(issue, loan.index, loan.region)
    }
    pub(super) fn comparison_use(
        &self,
        issue: Location,
        index: Option<usize>,
        region: u32,
    ) -> Option<BorrowUse> {
        use rustc_span::sym;
        let span = self.mir[issue.block]
            .statements
            .get(issue.statement_index)?
            .source_info
            .span;
        let (id, mac) = span
            .macro_backtrace()
            .filter_map(|b| b.macro_def_id)
            .find_map(|id| {
                if self.tcx.is_diagnostic_item(sym::assert_eq_macro, id) {
                    Some((id, "assert_eq"))
                } else if self.tcx.is_diagnostic_item(sym::assert_ne_macro, id) {
                    Some((id, "assert_ne"))
                } else {
                    None
                }
            })?;
        let (start, Rvalue::Ref(_, BorrowKind::Shared, _)) = self.assignment(issue)? else {
            return None;
        };
        let packed = self.consumer(issue, *start).or_else(|| {
            // The other operand may branch. Demand one tuple-pack
            // use of this slot, with the issue as the unique reaching
            // definition on every incoming path.
            let mut candidates = self
                .mir
                .basic_blocks
                .iter_enumerated()
                .flat_map(|(block, b)| {
                    b.statements
                        .iter()
                        .enumerate()
                        .filter_map(move |(statement_index, s)| {
                            let StatementKind::Assign(a) = &s.kind else {
                                return None;
                            };
                            let Rvalue::Aggregate(k, ops) = &a.1 else {
                                return None;
                            };
                            (matches!(**k, AggregateKind::Tuple)
                                && ops.iter().filter(|o| o.place() == Some(*start)).count() == 1)
                                .then_some(Location {
                                    block,
                                    statement_index,
                                })
                        })
                });
            let pack = candidates.next()?;
            (candidates.next().is_none() && self.relay_def(*start, pack) == Some(issue))
                .then_some(pack)
        })?;
        let (tuple, Rvalue::Aggregate(kind, args)) = self.assignment(packed)? else {
            return None;
        };
        if !matches!(**kind, AggregateKind::Tuple)
            || args.len() != 2
            || !self.mir[packed.block].statements[packed.statement_index]
                .source_info
                .span
                .macro_backtrace()
                .any(|e| e.macro_def_id == Some(id))
        {
            return None;
        }
        let operand = args.iter().position(|o| o.place() == Some(*start))?;
        let local = tuple.as_local()?;
        if self.definitions.get(&local)?.as_slice() != [packed] || !self.independent_slot(local) {
            return None;
        }
        let mut unpacked = packed;
        for _ in 0..32 {
            let &[next] = self.next.get(&unpacked)?.as_slice() else {
                return None;
            };
            if self.prev.get(&next)?.as_slice() != [unpacked] || next == packed {
                return None;
            }
            unpacked = next;
            let Some((binding, Rvalue::Use(Operand::Copy(src)))) = self.assignment(unpacked) else {
                continue;
            };
            if src.local != local
                || !matches!(&src.projection[..],[ProjectionElem::Field(f,_)] if f.index()==operand)
            {
                continue;
            }
            let l = binding.as_local()?;
            if self.definitions.get(&l)?.as_slice() != [unpacked] || !self.independent_slot(l) {
                return None;
            }
            let mut read = unpacked;
            for _ in 0..32 {
                let &[next] = self.next.get(&read)?.as_slice() else {
                    return None;
                };
                if self.prev.get(&next)?.as_slice() != [read] || next == unpacked {
                    return None;
                }
                read = next;
                let Some((tmp, rv)) = self.assignment(read) else {
                    continue;
                };
                let (p, reborrow) = match rv {
                    Rvalue::Ref(_, BorrowKind::Shared, p) => (*p, true),
                    Rvalue::Use(Operand::Copy(p)) => (*p, false),
                    _ => continue,
                };
                if p.local != l || p.projection[..] != [ProjectionElem::Deref] {
                    continue;
                }
                let comparison = self.consumer(read, *tmp)?;
                let passed = if reborrow {
                    let TerminatorKind::Call { args, func, .. } = self.term(comparison)? else {
                        return None;
                    };
                    let (def, _) = func.const_fn_def()?;
                    if self.tcx.trait_of_assoc(def)? != self.tcx.lang_items().eq_trait()?
                        || args.len() != 2
                    {
                        return None;
                    }
                    args[operand].node.place()?
                } else {
                    let (_, Rvalue::BinaryOp(BinOp::Eq | BinOp::Ne, ops)) =
                        self.assignment(comparison)?
                    else {
                        return None;
                    };
                    let ty = self
                        .tcx
                        .erase_and_anonymize_regions(p.ty(self.mir, self.tcx).ty);
                    if !self
                        .tcx
                        .type_is_copy_modulo_regions(self.mir.typing_env(self.tcx), ty)
                    {
                        return None;
                    }
                    if operand == 0 {
                        ops.0.place()?
                    } else {
                        ops.1.place()?
                    }
                };
                if passed != *tmp || !self.live_since(issue, index, region, comparison) {
                    return None;
                }
                return Some(BorrowUse::Assertion {
                    mac,
                    operand,
                    packed,
                    unpacked,
                    read,
                    comparison,
                    reborrow,
                    passed: PlaceId::new(self.tcx, passed),
                });
            }
            return None;
        }
        None
    }
}
