//! Find every standard format package, including one with no
//! runtime arguments. The typed addresses and any intervals
//! claimed to have been folded must exhaust the written inputs.
use super::*;
use crate::steps::{
    formatting::Format,
    history::{Action, History, Input},
};
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
    ExprKind as E,
};
use rustc_lexer::{tokenize, FrontmatterAllowed, LiteralKind as L, TokenKind as K};
use rustc_middle::ty;
use rustc_span::{sym, DesugaringKind, Symbol};
use std::collections::HashMap;

struct Packages<'tcx> {
    tcx: TyCtxt<'tcx>,
    types: &'tcx ty::TypeckResults<'tcx>,
    constructors: Vec<(Span, Symbol)>,
    addresses: HashMap<rustc_span::SyntaxContext, &'tcx [hir::Expr<'tcx>]>,
}
impl<'tcx> Visitor<'tcx> for Packages<'tcx> {
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        if e.span.from_expansion() {
            let typed = |s: Span| {
                matches!(
                    s.ctxt().outer_expn_data().kind,
                    ExpnKind::Desugaring(DesugaringKind::FormatLiteral { source: true })
                )
            };
            match e.kind {
                E::Call(f, _) if typed(f.span) => {
                    if let ty::FnDef(d, _) = *self.types.expr_ty(f).kind() {
                        if self.types.expr_ty(e).ty_adt_def().is_some_and(|a| {
                            self.tcx
                                .is_lang_item(a.did(), hir::LangItem::FormatArguments)
                        }) {
                            self.constructors.push((f.span, self.tcx.item_name(d)));
                        }
                    }
                }
                E::Tup(xs) if typed(e.span) && !xs.is_empty() => {
                    self.addresses.insert(e.span.ctxt(), xs);
                }
                _ => (),
            }
        }
        intravisit::walk_expr(self, e);
    }
}

pub(super) fn inspect(
    tcx: TyCtxt<'_>,
    file: &File,
    record: &Record,
    locate: impl Fn(Span) -> Option<Site>,
) -> Result<()> {
    let Some(Ok(proof)) = &record.proof else {
        return Ok(());
    };
    for path in proof.iter() {
        let h = &path.value.observed;
        let mut claims = BTreeMap::new();
        for event in &h.events {
            if let Action::Call {
                path,
                format: Some(crate::steps::formatting::Consumer::Print(format)),
                args,
                ..
            } = &event.action
            {
                ensure!(
                    claims.insert(*path, (format, args)).is_none(),
                    "duplicate print"
                );
            }
        }
        let mut packages = Packages {
            tcx,
            types: tcx.typeck(record.def),
            constructors: vec![],
            addresses: HashMap::new(),
        };
        packages.visit_body(tcx.hir_body_owned_by(record.def));
        for (span, method) in packages.constructors {
            let at = locate(span.source_callsite()).context("source of format package")?;
            let fields = packages.addresses.remove(&span.ctxt()).unwrap_or_default();
            if !super::entered(h, at) {
                continue;
            }
            let (head, body) = invocation(file, at)?;
            let (format, args) = claims.remove(&head).context("missing print")?;
            ensure!(fields.len() == args.len(), "missing printed argument");
            let expected = if !fields.is_empty() {
                sym::new
            } else if format.inlined.is_empty() {
                sym::from_str
            } else {
                sym::from_str_nonconst
            };
            ensure!(method == expected, "wrong format constructor");
            let mut explicit = vec![];
            for (field, input) in fields.iter().zip(args) {
                let E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, expr) = field.kind else {
                    bail!("missing printed address")
                };
                let source =
                    locate(expr.span.source_callsite()).context("missing printed expression")?;
                supplier(h, input, source)?;
                if !format
                    .template
                    .is_some_and(|t| t.start <= source.start && source.end <= t.end)
                {
                    explicit.push(source);
                }
            }
            coverage(file, &body, format, &explicit)?;
        }
        ensure!(
            claims.is_empty() && packages.addresses.is_empty(),
            "extra format claim or tuple"
        );
    }
    Ok(())
}

pub(super) fn supplier(h: &History, input: &Input, source: Site) -> Result<()> {
    let (Input::Computed(i) | Input::From(i)) = *input else {
        bail!("unexpected print constant")
    };
    let supplied = match h.events.get(i).context("missing format operand")?.action {
        Action::Read { source, .. }
        | Action::Load { source, .. }
        | Action::Borrow { source, .. } => source.token,
        Action::Save { choice, .. } => choice,
        Action::Compute { site, .. } | Action::Lend { site, .. } => site,
        Action::Call { path, .. } => path,
        _ => bail!("wrong address in format tuple"),
    };
    ensure!(
        source.start <= supplied.start && supplied.end <= source.end,
        "wrong format argument for this expression"
    );
    Ok(())
}

pub(super) fn invocation(file: &File, at: Site) -> Result<(Site, Vec<(K, Site)>)> {
    let mut tokens = Vec::new();
    let mut pos = at.start;
    for t in tokenize(
        fragment(file, at).context("printed call")?,
        FrontmatterAllowed::No,
    ) {
        let start = pos;
        pos += t.len as usize;
        if !matches!(
            t.kind,
            K::Whitespace
                | K::LineComment { doc_style: None }
                | K::BlockComment {
                    doc_style: None,
                    ..
                }
        ) {
            tokens.push((t.kind, file.range(start, pos).context("print token")?));
        }
    }
    let first = tokens
        .iter()
        .position(|(k, _)| *k == K::Bang)
        .context("missing printed bang")?;
    let [(K::Bang, bang), _, body @ .., _] = &tokens[first..] else {
        bail!("print delimiters")
    };
    let head = file.range(at.start, bang.end).context("print path")?;
    Ok((head, body.to_vec()))
}

fn coverage(file: &File, body: &[(K, Site)], format: &Format, explicit: &[Site]) -> Result<()> {
    let Some(template) = format.template else {
        ensure!(
            body.is_empty() && explicit.is_empty() && format.inlined.is_empty(),
            "arguments of blank line"
        );
        return Ok(());
    };
    let [(_, literal), rest @ ..] = body else {
        bail!("missing template")
    };
    let mut tail = rest;
    ensure!(*literal == template, "wrong template");
    for group in [&format.inlined[..], explicit] {
        ensure!(
            group.windows(2).all(|p| p[0].end < p[1].start),
            "order of printed arguments"
        );
    }
    let mut spans: Vec<_> = explicit
        .iter()
        .map(|&s| (s, false))
        .chain(format.inlined.iter().map(|&s| (s, true)))
        .collect();
    spans.sort_by_key(|p| p.0.start);
    for (s, folded) in spans {
        let left = tail.partition_point(|(_, t)| t.start < s.start);
        let (punctuation, rest) = tail.split_at(left);
        ensure!(
            matches!(
                punctuation,
                [(K::Comma, _)] | [(K::Comma, _), (K::Ident | K::RawIdent, _), (K::Eq, _)]
            ),
            "missing printed argument before an expression"
        );
        let right = rest.partition_point(|(_, t)| t.end <= s.end);
        let (value, after) = rest.split_at(right);
        ensure!(
            value.first().map(|t| t.1.start) == Some(s.start)
                && value.last().map(|t| t.1.end) == Some(s.end)
                && file.range(s.start, s.end) == Some(s),
            "wrong printed interval"
        );
        if folded {
            check_literal(file, value)?
        }
        tail = after;
    }
    ensure!(
        matches!(tail, [] | [(K::Comma, _)]),
        "unaccounted printed argument"
    );
    Ok(())
}

// Work from the outside of the proposed interval to its sole leaf.
fn check_literal(file: &File, mut words: &[(K, Site)]) -> Result<()> {
    loop {
        words = match words {
            [(K::OpenParen, _), inside @ .., (K::CloseParen, _)] => inside,
            [(K::And, _), (K::Ident, m), more @ ..] if fragment(file, *m) == Some("mut") => more,
            [(K::And, _), more @ ..] => more,
            [(
                K::Literal {
                    kind: L::Int { .. } | L::Str { .. } | L::RawStr { .. },
                    ..
                },
                _,
            )] => return Ok(()),
            _ => bail!("an expression claimed as a folded literal"),
        };
    }
}
