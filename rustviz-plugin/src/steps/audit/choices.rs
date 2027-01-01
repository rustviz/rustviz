//! A specific notice about a choice makes a positive claim even
//! when no history is available. Check it against the original HIR.
//! No Position, Slot, supplier table or lowered exclusion is used.
use super::{Notice, Record, Result};
use crate::steps::Reason;
use anyhow::{bail, ensure};
use rustc_hir::{
    self as hir,
    def::Res,
    def_id::LocalDefId,
    intravisit::{self, Visitor},
    ExprKind as E, PatKind,
};
use rustc_middle::ty::{TyCtxt, TypeckResults};
use std::collections::HashSet;

#[derive(Default)]
pub(in crate::steps) struct Witnesses {
    if_in_call: bool,
    match_in_call: bool,
    if_with_reference: bool,
    match_with_reference: bool,
    two_sources: bool,
    field_pattern: bool,
}

struct Scan<'tcx> {
    types: &'tcx TypeckResults<'tcx>,
    argument: bool,
    immediate_reference_call: bool,
    initialized: HashSet<hir::HirId>,
    seen: Witnesses,
}

impl Scan<'_> {
    fn decision(&mut self, pat: &hir::Pat<'_>) {
        if pat.span.from_expansion() {
            return;
        }
        let fields = match pat.kind {
            PatKind::Struct(_, fs, _) => fs.len(),
            PatKind::TupleStruct(_, ps, _) => ps.len(),
            _ => 0,
        };
        if fields > 0 {
            let mut binds = false;
            pat.each_binding(|_, _, _, _| binds = true);
            self.seen.field_pattern |= !binds;
        }
    }

    fn writes(&mut self, id: hir::HirId) {
        if self.types.node_type_opt(id).is_some_and(|ty| ty.is_ref())
            && !self.initialized.insert(id)
        {
            self.seen.two_sources = true;
        }
    }
}

impl<'tcx> Visitor<'tcx> for Scan<'tcx> {
    fn visit_local(&mut self, local: &'tcx hir::LetStmt<'tcx>) {
        if local.init.is_some() && !local.pat.span.from_expansion() {
            if let PatKind::Binding(_, id, ..) = local.pat.kind {
                self.writes(id);
            }
        }
        intravisit::walk_local(self, local);
    }

    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        // Only the complete actual argument can supply this call.
        // A subexpression of it can be an argument of a different call.
        let immediate = std::mem::take(&mut self.immediate_reference_call);
        if e.span.from_expansion() {
            return;
        }
        match e.kind {
            E::Call(_, args) | E::MethodCall(_, _, args, _) => {
                let borrowed = args.iter().any(|a| self.types.expr_ty_adjusted(a).is_ref())
                    || matches!(e.kind, E::MethodCall(_, base, ..) if self.types.expr_ty_adjusted(base).is_ref());
                let saved = self.argument;
                self.argument = true;
                for arg in args {
                    self.immediate_reference_call = borrowed;
                    self.visit_expr(arg);
                }
                self.argument = saved;
                return;
            }
            E::If(_, _, other) => {
                self.seen.if_with_reference |= immediate;
                self.seen.if_in_call |= self.argument && !immediate;
                self.seen.two_sources |= other.is_some() && self.types.expr_ty(e).is_ref();
            }
            E::Let(l) => self.decision(l.pat),
            E::Match(_, arms, hir::MatchSource::Normal) => {
                for arm in arms {
                    self.decision(arm.pat);
                }
                self.seen.match_with_reference |= immediate;
                self.seen.match_in_call |= self.argument && !immediate;
                self.seen.two_sources |= arms.len() >= 2 && self.types.expr_ty(e).is_ref();
            }
            E::Assign(place, ..) => {
                if let E::Path(ref path) = place.kind {
                    if let Res::Local(id) = self.types.qpath_res(path, place.hir_id) {
                        self.writes(id);
                    }
                }
            }
            _ => {}
        }
        intravisit::walk_expr(self, e);
    }
}

impl Witnesses {
    pub(in crate::steps) fn read(tcx: TyCtxt<'_>, def: LocalDefId, why: Option<Reason>) -> Self {
        if !matches!(
            why,
            Some(
                Reason::IfArgument
                    | Reason::MatchArgument
                    | Reason::IfWithReference
                    | Reason::MatchWithReference
                    | Reason::SecondReference
                    | Reason::PatternFields
            )
        ) {
            return Self::default();
        }
        let mut scan = Scan {
            types: tcx.typeck(def),
            argument: false,
            immediate_reference_call: false,
            initialized: HashSet::new(),
            seen: Self::default(),
        };
        let body = tcx.hir_body_owned_by(def);
        for p in body.params {
            if let PatKind::Binding(_, id, ..) = p.pat.kind {
                scan.writes(id);
            }
        }
        scan.visit_expr(body.value);
        scan.seen
    }
}

pub(super) fn outside(r: &Record) -> Result<Notice> {
    let why = r.written.as_ref().err().map(|e| e.reason);
    let found = &r.choice_witnesses;
    match (why, r.outside_notice()) {
        (Some(Reason::PatternFields), Notice::PatternFields) if found.field_pattern => {
            Ok(Notice::PatternFields)
        }
        (Some(Reason::IfArgument), Notice::IfArgument) if found.if_in_call => {
            Ok(Notice::IfArgument)
        }
        (Some(Reason::MatchArgument), Notice::MatchArgument) if found.match_in_call => {
            Ok(Notice::MatchArgument)
        }
        (Some(Reason::IfWithReference), Notice::IfWithReference) if found.if_with_reference => {
            Ok(Notice::IfWithReference)
        }
        (Some(Reason::MatchWithReference), Notice::MatchWithReference)
            if found.match_with_reference =>
        {
            Ok(Notice::MatchWithReference)
        }
        (Some(Reason::SecondReference), Notice::SecondReference) if found.two_sources => {
            Ok(Notice::SecondReference)
        }
        (
            Some(
                Reason::IfArgument
                | Reason::MatchArgument
                | Reason::IfWithReference
                | Reason::MatchWithReference
                | Reason::SecondReference
                | Reason::PatternFields,
            ),
            _,
        ) => {
            bail!("missing witness for a choice notice")
        }
        (_, n) => {
            ensure!(
                !matches!(
                    n,
                    Notice::IfArgument
                        | Notice::MatchArgument
                        | Notice::IfWithReference
                        | Notice::MatchWithReference
                        | Notice::SecondReference
                        | Notice::PatternFields
                ),
                "unexpected choice notice"
            );
            Ok(n)
        }
    }
}

pub(super) fn note(n: Notice, names: &[String]) -> String {
    let phrase = match n {
        Notice::PatternFields => {
            "this version doesn’t show patterns with fields, such as `Some(_)`"
        }
        Notice::IfArgument => "an `if` stands inside an argument",
        Notice::MatchArgument => "a `match` stands inside an argument",
        Notice::IfWithReference => "an `if` supplies an argument to a call that takes a reference",
        Notice::MatchWithReference => {
            "a `match` supplies an argument to a call that takes a reference"
        }
        Notice::SecondReference => "a reference can get its value from two places",
        _ => return n.say(names),
    };
    format!("Not drawn, because {phrase}: `{}`.", names.join("`, `"))
}
