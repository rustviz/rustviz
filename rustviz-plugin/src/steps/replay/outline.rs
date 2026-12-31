//! MIR gives us the instructions and their order. Two details need
//! original syntax. A statement boundary need not emit an instruction,
//! and the span of an assignment can point at the RHS. Collect just
//! the outer intervals and the written targets. Never evaluate the RHS.
use super::{Check, Error};
use crate::steps::{
    file::{File, Site},
    lowered,
    written::{Place, Slot},
    Kind,
};
use rustc_hir::{
    self as hir,
    def_id::LocalDefId,
    intravisit::{self, Visitor},
};
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use rustc_middle::{
    mir::{Body, Local, VarDebugInfoContents},
    ty::TyCtxt,
};
use rustc_span::{BytePos, Span};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, VecDeque},
};

pub(super) struct Var {
    pub name: String,
    pub token: Site,
    pub kind: Kind,
    pub mutable: bool,
    pub intro: usize,
    pub uninitialized: bool,
}

pub(super) struct Outline {
    pub block: Site,
    pub items: Vec<Site>,
    pub tail: Option<usize>,
    pub vars: Vec<Var>,
    slot: Vec<Option<Slot>>,
    pub stores: VecDeque<Place>,
}

pub(super) fn site(file: &File, span: Span) -> Check<Site> {
    file.written(span).map_err(|_| Error::Source)
}

// Read the actual MIR operand. Its enclosing parentheses have been
// kept in the span. For an identifier or a literal we need just the
// first meaningful token. For a callee retain the whole path.
pub(super) fn token(file: &File, span: Span, path: bool) -> Check<Site> {
    let text = file.snippet(site(file, span)?);
    let mut at = span.lo();
    let mut range: Option<Span> = None;
    for t in tokenize(text, FrontmatterAllowed::No) {
        let here = span.with_lo(at).with_hi(at + BytePos(t.len));
        at = here.hi();
        if matches!(
            t.kind,
            K::Whitespace
                | K::LineComment { .. }
                | K::BlockComment { .. }
                | K::OpenParen
                | K::CloseParen
        ) {
            continue;
        }
        if t.kind == K::Ident && file.snippet(site(file, here)?) == "mut" {
            continue;
        }
        if !path {
            return site(file, here);
        }
        range = Some(range.map_or(here, |s| s.to(here)));
    }
    site(file, range.ok_or(Error::Source)?)
}

fn part(items: &[Site], s: Site) -> Check<usize> {
    let i = items.partition_point(|x| x.end <= s.start);
    items
        .get(i)
        .filter(|x| x.start <= s.start && s.end <= x.end)
        .map(|_| i + 1)
        .ok_or(Error::Scope)
}

struct Targets<'tcx>(Vec<(Span, &'tcx hir::Expr<'tcx>)>);

impl<'tcx> Visitor<'tcx> for Targets<'tcx> {
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        if let hir::ExprKind::Assign(left, _, _) = e.kind {
            self.0.push((e.span, left));
        }
        intravisit::walk_expr(self, e);
    }
}

impl Outline {
    pub fn part(&self, s: Site) -> Check<usize> {
        part(&self.items, s)
    }

    pub fn read<'tcx>(
        tcx: TyCtxt<'tcx>,
        file: &File,
        def: LocalDefId,
        b: &Body<'tcx>,
    ) -> Check<Self> {
        let body = tcx.hir_body_owned_by(def);
        let hir::ExprKind::Block(block, _) = body.value.kind else {
            return Err(Error::Scope);
        };
        let mut items = block
            .stmts
            .iter()
            .map(|s| site(file, s.span))
            .collect::<Check<Vec<_>>>()?;
        let terminal = matches!(
            block.stmts.last().map(|s| s.kind),
            Some(hir::StmtKind::Semi(hir::Expr {
                kind: hir::ExprKind::Ret(Some(_)),
                ..
            }))
        );
        let tail = if let Some(e) = block.expr {
            items.push(site(file, e.span)?);
            Some(items.len())
        } else if terminal {
            Some(items.len())
        } else {
            None
        };
        let outer = site(file, block.span)?;
        if b.return_ty().is_unit() && !terminal {
            items.push(site(
                file,
                block.span.with_lo(block.span.hi() - BytePos(1)),
            )?);
        }

        let mut roots = Vec::new();
        for debug in &b.var_debug_info {
            let VarDebugInfoContents::Place(p) = debug.value else {
                return Err(Error::Binding);
            };
            let name = token(file, debug.source_info.span, false)?;
            roots.push((name, debug.name, p.local));
        }
        roots.sort_by_key(|(s, _, _)| s.start);
        let mut names = BTreeMap::new();
        let mut vars = Vec::new();
        let mut slot = vec![None; b.local_decls.len()];
        let mut stores = Vec::new();
        for (index, (token, name, local)) in roots.into_iter().enumerate() {
            let d = &b.local_decls[local];
            let kind =
                lowered::classify(tcx, d.ty, d.source_info.span).map_err(|_| Error::Binding)?;
            let mut intro = 0;
            let mut uninitialized = false;
            if local.index() > b.arg_count {
                intro = part(&items, token)?;
                let s = block.stmts.get(intro - 1).ok_or(Error::Binding)?;
                let hir::StmtKind::Let(decl) = s.kind else {
                    return Err(Error::Binding);
                };
                uninitialized = decl.init.is_none();
                if !uninitialized {
                    stores.push((s.span, Place { slot: index, token }));
                }
            } else if local.index() != index + 1 {
                return Err(Error::Binding);
            }
            vars.push(Var {
                name: name.to_string(),
                token,
                kind,
                mutable: d.mutability.is_mut(),
                intro,
                uninitialized,
            });
            names.insert(name, index);
            slot[local.index()] = Some(index);
        }
        let mut targets = Targets(Vec::new());
        targets.visit_body(body);
        for (span, left) in targets.0 {
            let hir::ExprKind::Path(hir::QPath::Resolved(_, p)) = left.kind else {
                return Err(Error::Binding);
            };
            let sym = p.segments.last().ok_or(Error::Binding)?.ident.name;
            let slot = *names.get(&sym).ok_or(Error::Binding)?;
            let token = token(file, left.span, false)?;
            stores.push((span, Place { slot, token }));
        }
        // Stores follow the closing ends of their expressions. If
        // two share an end the innermost one completes first.
        stores.sort_by_key(|(s, _)| (s.hi(), Reverse(s.lo())));
        Ok(Self {
            block: outer,
            items,
            tail,
            vars,
            slot,
            stores: stores.into_iter().map(|(_, p)| p).collect(),
        })
    }

    pub fn named(&self, local: Local) -> Option<Slot> {
        self.slot[local.index()]
    }
}
