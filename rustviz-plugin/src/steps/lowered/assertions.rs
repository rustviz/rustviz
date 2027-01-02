//! Contract only a verified edge to an assertion failure. Neither
//! the ordinary switch reader nor MIR dataflow loses an actual join.
//! Find a single normal edge only when the other successor
//! diagnoses this very test and cannot return. The error routine
//! receives the two bound references in order, reborrowed privately.
use super::*;
mod boolean;
pub(in crate::steps) use boolean::{Checks as Boolean, Gate};
use mir::{BasicBlock, Local};
use rustc_span::{Symbol, SyntaxContext};

#[derive(Default)]
pub(in crate::steps) struct Checks {
    pub tests: BTreeMap<BasicBlock, Test>,
    pub boolean: Boolean,
    pub failures: BTreeSet<BasicBlock>,
    pub private: BTreeSet<Local>,
}

#[derive(Clone, Copy)]
pub(in crate::steps) struct Test {
    pub definition: DefId,
    pub span: Span,
    pub success: BasicBlock,
    pub equal: bool,
    pub fields: [Local; 2],
}

fn moved(o: &Operand<'_>) -> Option<Local> {
    if let Operand::Move(p) = o {
        p.as_local()
    } else {
        None
    }
}

fn unit_variant(tcx: TyCtxt<'_>, v: &Rvalue<'_>, module: &str, name: &str) -> bool {
    match v {
        Rvalue::Aggregate(k, fields) if fields.is_empty() => {
            let mir::AggregateKind::Adt(id, index, _, _, None) = **k else {
                return false;
            };
            !id.is_local()
                && tcx.crate_name(id.krate).as_str() == "core"
                && tcx.def_path(id).to_string_no_crate_verbose() == module
                && tcx.adt_def(id).variant(index).name.as_str() == name
        }
        Rvalue::Use(Operand::Constant(c)) => {
            let mir::Const::Unevaluated(u, _) = c.const_ else {
                return false;
            };
            !u.def.is_local()
                && tcx.crate_name(u.def.krate).as_str() == "core"
                && tcx.def_path(u.def).to_string_no_crate_verbose() == format!("{module}::{name}")
        }
        _ => false,
    }
}

struct Uses<'a>(&'a BTreeSet<Local>, bool);
impl<'tcx> mir::visit::Visitor<'tcx> for Uses<'_> {
    fn visit_local(&mut self, l: Local, _: mir::visit::PlaceContext, _: mir::Location) {
        self.1 |= self.0.contains(&l);
    }
}

impl Checks {
    pub(super) fn read<'tcx>(tcx: TyCtxt<'tcx>, file: &File, b: &Body<'tcx>) -> Check<Self> {
        let mut checks = Self::default();
        for (failed, block) in b.basic_blocks.iter_enumerated() {
            if block.is_cleanup {
                continue;
            }
            let term = block.terminator();
            let T::Call {
                target: None,
                func: Operand::Constant(f),
                args,
                destination,
                ..
            } = &term.kind
            else {
                continue;
            };
            let at = term.source_info.span;
            let bad = (Call, at);
            let ctx = at.ctxt();
            let data = ctx.outer_expn_data();
            let definition = data.macro_def_id.ok_or(bad)?;
            let span = data.call_site;
            if definition.is_local()
                || tcx.crate_name(definition.krate).as_str() != "core"
                || span.from_expansion()
            {
                return Err(bad);
            }
            let ty::FnDef(panic, _) = *f.const_.ty().kind() else {
                return Err(bad);
            };
            if panic.is_local()
                || tcx.crate_name(panic.krate).as_str() != "core"
                || !b.local_decls[destination.local].ty.is_never()
            {
                return Err(bad);
            }
            if tcx.is_diagnostic_item(Symbol::intern("assert_macro"), definition) {
                checks.panic(
                    tcx,
                    file,
                    b,
                    failed,
                    panic,
                    args,
                    destination.as_local().ok_or(bad)?,
                )?;
                continue;
            }
            let equal = if Some(definition)
                == tcx.get_diagnostic_item(Symbol::intern("assert_eq_macro"))
            {
                true
            } else if Some(definition) == tcx.get_diagnostic_item(Symbol::intern("assert_ne_macro"))
            {
                false
            } else {
                return Err(bad);
            };
            if tcx.def_path(panic).to_string_no_crate_verbose() != "::panicking::assert_failed" {
                return Err(bad);
            }
            let [kind, left, right, message] = args.as_ref() else {
                return Err(bad);
            };
            let fields = checks
                .diagnostic(
                    tcx,
                    b,
                    failed,
                    ctx,
                    equal,
                    [&kind.node, &left.node, &right.node, &message.node],
                    destination.as_local().ok_or(bad)?,
                )
                .ok_or(bad)?;
            let [test] = b.basic_blocks.predecessors()[failed].as_slice() else {
                return Err(bad);
            };
            let branch = b[*test].terminator();
            let T::SwitchInt { targets, discr } = &branch.kind else {
                return Err(bad);
            };
            let Some((0, no)) = targets.iter().next() else {
                return Err(bad);
            };
            let yes = targets.otherwise();
            let (success, expected) = if equal { (yes, no) } else { (no, yes) };
            if expected != failed
                || success == failed
                || branch.source_info.span.ctxt() != ctx
                || targets.all_targets().len() != 2
                || !discr.ty(&b.local_decls, tcx).is_bool()
                || !checks.failures.insert(failed)
                || checks
                    .tests
                    .insert(
                        *test,
                        Test {
                            definition,
                            span,
                            success,
                            equal,
                            fields,
                        },
                    )
                    .is_some()
            {
                return Err(bad);
            }
        }
        // A failure-only binding must never double as a local in
        // ordinary code. Diverging blocks can also reserve a place
        // of type ! with no incoming definition.
        if !checks.failures.is_empty() {
            for (l, d) in b.local_decls.iter_enumerated() {
                if d.ty.is_never()
                    && !d.is_user_variable()
                    && checks
                        .tests
                        .values()
                        .any(|t| d.source_info.span.ctxt().outer_expn_data().call_site == t.span)
                {
                    checks.private.insert(l);
                }
            }
        }
        if !checks.private.is_empty() {
            use mir::visit::Visitor;
            let mut seen = Uses(&checks.private, false);
            for (bb, block) in b.basic_blocks.iter_enumerated() {
                if !checks.failures.contains(&bb) {
                    seen.visit_basic_block_data(bb, block);
                    if seen.1 {
                        return Err((Call, block.terminator().source_info.span));
                    }
                }
            }
        }
        Ok(checks)
    }

    fn diagnostic<'tcx>(
        &mut self,
        tcx: TyCtxt<'tcx>,
        b: &Body<'tcx>,
        failed: BasicBlock,
        ctx: SyntaxContext,
        equal: bool,
        args: [&Operand<'tcx>; 4],
        dest: Local,
    ) -> Option<[Local; 2]> {
        let mut defs = BTreeMap::new();
        let mut inspected = None;
        let private =
            |l: Local| l.index() > b.arg_count && b.local_decls[l].source_info.span.ctxt() == ctx;
        for s in &b[failed].statements {
            if s.source_info.span.ctxt() != ctx {
                return None;
            }
            match &s.kind {
                S::StorageLive(l) | S::StorageDead(l) if private(*l) => {}
                S::Assign(pair) => {
                    let l = pair.0.as_local()?;
                    if !private(l) || !self.private.insert(l) || defs.insert(l, &pair.1).is_some() {
                        return None;
                    }
                }
                S::FakeRead(pair)
                    if matches!(pair.0, mir::FakeReadCause::ForLet(None))
                        && inspected.is_none() =>
                {
                    inspected = Some(pair.1.as_local()?)
                }
                _ => return None,
            }
        }
        let Rvalue::Use(kind) = defs.remove(&moved(args[0])?)? else {
            return None;
        };
        let code = moved(kind)?;
        if !private(dest)
            || !self.private.insert(dest)
            || Some(code) != inspected
            || !unit_variant(
                tcx,
                defs.remove(&code)?,
                "::panicking::AssertKind",
                if equal { "Eq" } else { "Ne" },
            )
            || !unit_variant(
                tcx,
                defs.remove(&moved(args[3])?)?,
                "::option::Option",
                "None",
            )
        {
            return None;
        }
        let mut root = |arg: &Operand<'_>| {
            let mut l = moved(arg)?;
            while let Some(v) = defs.remove(&l) {
                let Rvalue::Ref(_, mir::BorrowKind::Shared, p) = v else {
                    return None;
                };
                if !matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref])
                    || !private(p.local)
                    || !same(tcx, b.local_decls[l].ty, b.local_decls[p.local].ty)
                {
                    return None;
                }
                l = p.local;
            }
            Some(l)
        };
        let fields = [root(args[1])?, root(args[2])?];
        (defs.is_empty() && fields[0] != fields[1]).then_some(fields)
    }
}
