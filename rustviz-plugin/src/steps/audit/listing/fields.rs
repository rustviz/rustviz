//! A producer and its consumer can agree on a truncated source
//! expression. Recover written inputs by their HIR occurrences,
//! including the fields for which no separate mark is needed.
use super::*;
use crate::steps::history::{Action, Constructor, Field, Label};
use crate::steps::loops::compiler::items::parts;
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
    ExprKind as E,
};
use rustc_middle::ty;

#[derive(Default)]
struct Expressions<'tcx>(Vec<&'tcx hir::Expr<'tcx>>, Vec<(Span, Span)>);

impl<'tcx> Visitor<'tcx> for Expressions<'tcx> {
    fn visit_local(&mut self, l: &'tcx hir::LetStmt<'tcx>) {
        if matches!(l.pat.kind, hir::PatKind::Wild) {
            if let Some(e) = l.init.filter(|e| matches!(e.kind, E::Path(_))) {
                self.1.push((l.pat.span, e.span))
            }
        }
        intravisit::walk_local(self, l);
    }
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        if let Some(p) = parts(e) {
            self.0.push(e);
            match p.head.kind {
                E::Struct(_, fields, _) => {
                    for field in fields {
                        self.visit_expr(field.expr);
                    }
                }
                E::Call(_, args) => {
                    for arg in args {
                        self.visit_expr(arg);
                    }
                }
                _ => (),
            }
            self.visit_expr(p.body);
            return;
        }
        if e.span.from_expansion() {
            // The invocation can end a loan. Its generated calls
            // have separate compiler witnesses.
            self.0.push(e);
            return;
        }
        if let E::Loop(body, _, hir::LoopSource::Loop, _) = e.kind {
            self.0.push(e);
            self.visit_block(body);
            return;
        }
        if let E::Loop(control, _, hir::LoopSource::While, _) = e.kind {
            self.0.push(e);
            if let Some(hir::Expr {
                kind: E::If(test, body, _),
                ..
            }) = control.expr
            {
                self.visit_expr(test);
                self.visit_expr(body);
            }
            return;
        }
        if matches!(
            e.kind,
            E::If(..)
                | E::Match(..)
                | E::Struct(..)
                | E::Call(..)
                | E::MethodCall(..)
                | E::Tup(..)
                | E::Path(..)
                | E::Binary(..)
                | E::AssignOp(..)
                | E::Unary(hir::UnOp::Neg | hir::UnOp::Deref, _)
        ) {
            self.0.push(e);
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
    let types = tcx.typeck(record.def);
    let mut syntax = Expressions::default();
    syntax.visit_body(tcx.hir_body_owned_by(record.def));
    for path in proof.iter() {
        let h = &path.value.observed;
        ensure!(
            path.via.len() == h.turns.len()
                && path.via.iter().zip(&h.turns).all(|(key, t)| {
                    key.test == t.fork.test && key.arity == t.fork.arms.len() && key.arm == t.arm
                }),
            "different control word"
        );
        let mut abandoned = None;
        let paid = if let Some(p) = &h.piece {
            let header = syntax
                .0
                .iter()
                .find(|e| matches!(e.kind, E::Loop(..)) || parts(e).is_some())
                .and_then(|e| locate(e.span))
                .context("missing loop")?;
            abandoned = p.departure.map(|d| d.site.end..header.end);
            match (p.from, p.to) {
                (None, Some(_)) => 0..header.start,
                (Some(_), Some(_)) => header.start..header.end,
                (Some(_), None) => header.start..usize::MAX,
                _ => bail!("no incident loop"),
            }
        } else {
            0..usize::MAX
        };
        let setup = syntax
            .0
            .iter()
            .find_map(|e| parts(e))
            .and_then(|p| locate(p.head.span));
        visit(
            file,
            types,
            &syntax,
            |start| {
                if setup.is_some_and(|r| (r.start..r.end).contains(&start)) {
                    h.piece.as_ref().is_some_and(|p| p.from.is_none())
                } else {
                    paid.contains(&start) && abandoned.as_ref().is_none_or(|r| !r.contains(&start))
                }
            },
            &h.events[h.first()..],
            h.first(),
            &h.turns,
            &locate,
        )?;
    }
    Ok(())
}

// A choice may have a closing parenthesis on a later line than
// its closing brace. Check the complete occurrence before checking
// any dates within it. An implicit else has no body at all.
fn choice<'tcx>(
    e: &hir::Expr<'tcx>,
    types: &ty::TypeckResults<'tcx>,
    t: &history::Turn,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<Option<Site>> {
    let fork = &t.fork;
    ensure!(t.arm < fork.arms.len(), "unknown alternative");
    let body = |index: usize, written: &hir::Expr<'_>| -> Result<()> {
        let range = locate(written.span.source_callsite()).context("missing arm body")?;
        ensure!(fork.arms[index].body == Some(range), "incomplete arm body");
        Ok(())
    };
    let written = if let Some(p) = parts(e) {
        E::If(p.head, p.body, None)
    } else if let E::Loop(control, _, hir::LoopSource::While, _) = e.kind {
        let Some(hir::Expr {
            kind: E::If(test, body, Some(_)),
            ..
        }) = control.expr
        else {
            bail!("no while test")
        };
        E::If(test, body, None)
    } else {
        e.kind
    };
    let (test, selected) = match written {
        E::If(condition, yes, no) => {
            ensure!(fork.arms.len() == 2, "wrong if arity");
            body(0, yes)?;
            if let Some(other) = no {
                body(1, other)?;
            } else {
                ensure!(fork.arms[1].body.is_none(), "no implicit skip");
            }
            ensure!(
                fork.arms[1].label
                    == if no.is_some() {
                        Label::Else
                    } else {
                        Label::Skip
                    },
                "wrong alternative for if"
            );
            let input = if let E::Let(l) = condition.kind {
                ensure!(
                    matches!(fork.arms[0].label, Label::Let{pattern,..} if Some(pattern) == locate(l.pat.span)),
                    "wrong if let pattern"
                );
                l.init
            } else {
                ensure!(fork.arms[0].label == Label::Then, "wrong first alternative");
                condition
            };
            (input, if t.arm == 0 { Some(yes) } else { no })
        }
        E::Match(subject, arms, hir::MatchSource::Normal) => {
            ensure!(fork.arms.len() == arms.len(), "wrong match arity");
            for (i, arm) in arms.iter().enumerate() {
                ensure!(
                    matches!(fork.arms[i].label, Label::Case{pattern,..} if Some(pattern) == locate(arm.pat.span)),
                    "wrong match pattern"
                );
                body(i, arm.body)?;
            }
            (subject, Some(arms[t.arm].body))
        }
        _ => bail!("no written choice"),
    };
    ensure!(locate(test.span) == Some(fork.test), "incomplete test");
    if types.expr_ty(e).is_unit() {
        return Ok(None);
    }
    // Only the innermost choice on a tail chain owns a receipt.
    // A call taking a chosen argument ends such a chain. Its
    // argument and its own result must each have a supplier.
    let mut source = selected.context("no result on a skip")?;
    while let E::Block(block, _) = source.kind {
        source = block.expr.context("no tail in result position")?;
    }
    if matches!(source.kind, E::If(..) | E::Match(..)) {
        Ok(None)
    } else {
        Ok(Some(
            locate(source.span.source_callsite()).context("missing result expression")?,
        ))
    }
}

fn visit<'tcx>(
    file: &File,
    types: &ty::TypeckResults<'tcx>,
    syntax: &Expressions<'tcx>,
    paid: impl Fn(usize) -> bool,
    events: &[history::Event],
    first: usize,
    turns: &[history::Turn],
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<()> {
    // Visit the HIR in preorder, suppressing exactly the bodies
    // refused by earlier choices. Tests cannot have inner choices.
    let mut choices = turns.iter();
    let mut outside = Vec::<Site>::new();
    let mut mentions = events.iter().filter_map(|e| match e.action {
        Action::Mention {
            source, pattern, ..
        } if pattern.start > source.token.start => Some((source.token, pattern)),
        _ => None,
    });
    let mut suppliers = BTreeMap::new();
    let mut wanted = BTreeMap::new();
    let mut returns = BTreeMap::new();
    let mut loads = BTreeMap::new();
    for event in events {
        if let Action::Mention {
            source, pattern, ..
        } = event.action
        {
            if pattern.start < source.token.start {
                ensure!(
                    syntax.1.iter().any(
                        |&(p, s)| locate(p) == Some(pattern) && locate(s) == Some(source.token)
                    ),
                    "missing wildcard declaration"
                );
            }
        }
        if let Some(s) = event.arm_value {
            ensure!(
                suppliers.insert(s.start, s).is_none(),
                "two receipts for one arm value"
            );
        }
        let span = match &event.action {
            Action::Build { shape, site, .. } if shape.constructor != Constructor::EmptyVector => {
                *site
            }
            Action::Compute { site, .. } => *site,
            Action::Load {
                source,
                implicit: false,
                ..
            } => {
                ensure!(
                    loads
                        .insert(source.token.start, (source.token, event.row))
                        .is_none(),
                    "two reads through one star"
                );
                continue;
            }
            Action::Complete { call } => {
                let call = call
                    .checked_sub(first)
                    .and_then(|k| events.get(k))
                    .context("missing call")?;
                let Action::Call { path, .. } = call.action else {
                    bail!("completion without a call")
                };
                ensure!(
                    returns.insert(path.start, (path, event.row)).is_none(),
                    "two returns from one call"
                );
                continue;
            }
            _ => continue,
        };
        ensure!(
            wanted
                .insert((span.start, span.end), (span, &event.action))
                .is_none(),
            "two producers at one expression"
        );
    }
    for &e in &syntax.0 {
        let Some(at) = locate(e.span.source_callsite()) else {
            continue;
        };
        if !paid(at.start) {
            continue;
        }
        if let E::Unary(hir::UnOp::Deref, base) = e.kind {
            if let Some(ptr) = locate(base.span) {
                if let Some((_, &(name, row))) = loads.range(ptr.start..ptr.end).next() {
                    let (head, op) = leading(file, at)?;
                    ensure!(
                        op == "*" && name.end <= ptr.end && end_row(file, at, head)? == row,
                        "wrong date of copy through a pointer"
                    );
                    loads.remove(&name.start);
                }
            }
        }
        // Find the name in the callee, independently of the grouping
        // recorded for this expression and its list of arguments.
        let callee = match e.kind {
            _ if parts(e).is_some() => None,
            _ if e.span.from_expansion() => Some(at),
            E::Call(f, _) => locate(f.span),
            E::MethodCall(s, ..) => locate(s.ident.span),
            _ => None,
        };
        if let Some(head) = callee {
            if let Some((_, &(path, row))) = returns.range(head.start..head.end).next() {
                ensure!(
                    path.end <= head.end && end_row(file, at, path.start)? == row,
                    "wrong call completion"
                );
                returns.remove(&path.start);
            }
        }
        let is_for = parts(e).is_some();
        if e.span.from_expansion() && !is_for {
            continue;
        }
        if (is_for
            || matches!(
                e.kind,
                E::If(..) | E::Match(..) | E::Loop(_, _, hir::LoopSource::While, _)
            ))
            && !outside
                .iter()
                .any(|s| s.start <= at.start && at.end <= s.end)
        {
            if let E::Match(input, [a], hir::MatchSource::Normal) = e.kind {
                let (place, pattern) = mentions.next().context("missing wildcard mention")?;
                let subject = locate(input.span).context("missing mentioned place")?;
                let pat = locate(a.pat.span).context("missing wildcard")?;
                ensure!(
                    matches!(a.pat.kind, hir::PatKind::Wild)
                        && subject.start <= place.start
                        && place.end <= subject.end
                        && pat.start <= pattern.start
                        && pattern.end <= pat.end,
                    "wrong wildcard occurrence"
                );
                continue;
            }
            let t = choices.next().context("missing written choice")?;
            ensure!(at == t.fork.extent, "incomplete choice");
            if let Some(s) = choice(e, types, t, locate)? {
                ensure!(
                    suppliers.remove(&s.start) == Some(s),
                    "incomplete arm value"
                );
            }
            for (i, a) in t.fork.arms.iter().enumerate() {
                if i != t.arm {
                    outside.extend(a.body);
                }
            }
        }
        let Some((claimed, action)) = wanted.remove(&(at.start, at.end)) else {
            continue;
        };
        ensure!(at == claimed, "expression rows");
        let Action::Build { fields, .. } = action else {
            ensure!(
                matches!(
                    e.kind,
                    E::Binary(..) | E::AssignOp(..) | E::Unary(hir::UnOp::Neg, _)
                ),
                "calculation without an operator"
            );
            continue;
        };
        let input = |arg: &hir::Expr<'_>, field: &Field| -> Result<()> {
            ensure!(
                locate(arg.span.source_callsite()) == Some(field.expression),
                "incomplete field expression"
            );
            Ok(())
        };
        match e.kind {
            E::Struct(q, written, hir::StructTailExpr::None) => {
                let ty::Adt(def, _) = *types.expr_ty(e).kind() else {
                    bail!("not a record")
                };
                let variant = def.variant_of_res(types.qpath_res(q, e.hir_id));
                ensure!(
                    fields.len() == variant.fields.len() && written.len() == fields.len(),
                    "wrong field count"
                );
                for (arg, item) in written.iter().zip(fields) {
                    let given = &item.field;
                    let position = types.field_index(arg.hir_id);
                    let declared = variant.fields.get(position).context("unknown field")?;
                    // The compiler resolves the name in NFC. The mark
                    // retains the spelling at the use, including r#.
                    let label = locate(arg.ident.span).context("field outside source")?;
                    let word = fragment(file, label).context("missing field spelling")?;
                    ensure!(
                        declared.name == arg.ident.name
                            && given.index == position.index()
                            && given.label == Some(label)
                            && given.name.as_deref() == Some(word),
                        "wrong field name or position"
                    );
                    input(arg.expr, given)?;
                }
            }
            E::Tup(args) | E::Call(_, args) => {
                ensure!(args.len() == fields.len(), "wrong positional count");
                for (i, (arg, item)) in args.iter().zip(fields).enumerate() {
                    let field = &item.field;
                    ensure!(
                        field.index == i && field.label.is_none() && field.name.is_none(),
                        "wrong positional field"
                    );
                    input(arg, field)?;
                }
            }
            E::Path(_) if fields.is_empty() => (),
            _ => bail!("missing constructor"),
        }
    }
    ensure!(choices.next().is_none(), "extra choice");
    ensure!(mentions.next().is_none(), "extra mention");
    ensure!(suppliers.is_empty(), "extra arm value");
    ensure!(loads.is_empty(), "missing copy through a pointer");
    ensure!(returns.is_empty(), "missing returning call");
    ensure!(wanted.is_empty(), "missing full expression");
    Ok(())
}
