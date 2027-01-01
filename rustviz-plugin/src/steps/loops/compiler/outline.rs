//! Invert the generated HIR. Recover every physical newline by
//! scanning tokens in order, even where no edit can be offered.
use super::*;
use rustc_hir::{
    self as hir,
    def::{DefKind, Res},
    ExprKind as E, StmtKind as S,
};
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use rustc_middle::ty::{self, adjustment::Adjust};
use rustc_span::{DesugaringKind, ExpnKind, Span, SyntaxContext};

pub(super) struct Outline {
    pub syntax: Syntax,
    pub names: Vec<Name>,
    pub definitions: Vec<hir::def_id::DefId>,
    pub context: SyntaxContext,
    pub newlines: Vec<Newline>,
}

struct Reader<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    types: &'tcx ty::TypeckResults<'tcx>,
    file: &'a File,
}

impl<'tcx> Reader<'_, 'tcx> {
    fn plain(&self, span: Span) -> Result<Site> {
        ensure!(!span.from_expansion(), "expanded written token");
        self.file.site(span).context("missing token")
    }

    fn expr(&self, e: &hir::Expr<'tcx>) -> Result<Site> {
        ensure!(
            self.types.expr_adjustments(e).is_empty(),
            "adjusted expression"
        );
        self.plain(e.span)
    }

    fn unit(&self, e: &hir::Expr<'tcx>) -> Result<()> {
        ensure!(
            self.types.expr_ty(e).is_unit() && self.types.expr_adjustments(e).is_empty(),
            "expected unadjusted unit"
        );
        Ok(())
    }

    fn coerced(&self, e: &hir::Expr<'tcx>) -> Result<()> {
        let [a] = self.types.expr_adjustments(e) else {
            bail!("missing coercion")
        };
        ensure!(
            self.types.expr_ty(e).is_never()
                && matches!(a.kind, Adjust::NeverToAny)
                && a.target.is_unit(),
            "wrong coercion"
        );
        Ok(())
    }

    fn local(&self, e: &hir::Expr<'tcx>, id: hir::HirId) -> Result<Site> {
        let E::Path(hir::QPath::Resolved(None, path)) = e.kind else {
            bail!("expected place")
        };
        let [segment] = path.segments else {
            bail!("expected local name")
        };
        let token = self.plain(segment.ident.span)?;
        ensure!(
            path.res == Res::Local(id) && self.expr(e)? == token,
            "wrong local"
        );
        Ok(token)
    }

    fn action(
        &self,
        stmt: &hir::Stmt<'tcx>,
        owner: hir::HirId,
    ) -> Result<(Action, hir::def_id::DefId)> {
        let S::Semi(e) = stmt.kind else {
            bail!("incomplete action")
        };
        self.unit(e)?;
        let statement = self.plain(stmt.span)?;
        let (call, destination) = match e.kind {
            E::Assign(lhs, rhs, _) => (rhs, Some(self.local(lhs, owner)?)),
            E::Call(..) => (e, None),
            _ => bail!("action"),
        };
        let E::Call(f, args) = call.kind else {
            bail!("missing call")
        };
        let E::Path(hir::QPath::Resolved(None, path)) = f.kind else {
            bail!("helper path")
        };
        let Res::Def(DefKind::Fn, id) = path.res else {
            bail!("helper")
        };
        let ty::FnDef(def, params) = *self.types.expr_ty(f).kind() else {
            bail!("function type")
        };
        ensure!(
            def == id
                && id.is_local()
                && params.is_empty()
                && lowered::signature(self.tcx, self.file, id, f.span).is_ok(),
            "helper signature"
        );
        let (kind, variable) = match (destination, args) {
            (None, [arg]) => (Operation::Take, self.local(arg, owner)?),
            (Some(var), []) => (Operation::Replace, var),
            _ => bail!("operand list"),
        };
        let action = Action {
            kind,
            statement,
            variable,
            call: self.expr(call)?,
            helper: self.expr(f)?,
            definition: self.tcx.def_path_str(id),
        };
        let extent = self.expr(e)?;
        ensure!(
            extent.start == statement.start
                && extent.end == action.call.end
                && self.plain(path.span)? == action.helper,
            "action extent"
        );
        Ok((action, id))
    }
}

pub(super) fn read(tcx: TyCtxt<'_>, file: &File, id: LocalDefId) -> Result<Outline> {
    let body = tcx.hir_body_owned_by(id);
    let r = Reader {
        tcx,
        file,
        types: tcx.typeck(id),
    };
    let mut ids = vec![];
    let mut names = vec![];
    ensure!(body.params.len() == 2, "arity");
    for (index, param) in body.params.iter().enumerate() {
        let hir::PatKind::Binding(hir::BindingMode(hir::ByRef::No, m), local, ident, None) =
            param.pat.kind
        else {
            bail!("binding")
        };
        let token = r.plain(ident.span)?;
        ensure!(m.is_mut() == (index == 1), "binding mode");
        ids.push(local);
        names.push(Name {
            token,
            label: ident.to_string(),
            name: ident.name.to_string(),
            mutable: m.is_mut(),
        });
    }
    ensure!(names[0].name != names[1].name, "duplicate parameter");
    let E::Block(outer, None) = body.value.kind else {
        bail!("function block")
    };
    r.unit(body.value)?;
    let outside = r.expr(body.value)?;
    ensure!(outside == r.plain(outer.span)?, "outer span");
    let (e, statement) = match (outer.stmts, outer.expr) {
        ([], Some(tail)) => (tail, r.expr(tail)?),
        ([stmt], None) => {
            let S::Semi(e) = stmt.kind else {
                bail!("not a terminated expression")
            };
            (e, r.plain(stmt.span)?)
        }
        _ => bail!("additional statements"),
    };
    let E::Loop(wrap, None, hir::LoopSource::While, header) = e.kind else {
        bail!("loop")
    };
    let expression = r.expr(e)?;
    r.unit(e)?;
    let context = header.ctxt();
    let mark = context.outer_expn_data();
    ensure!(
        matches!(mark.kind, ExpnKind::Desugaring(DesugaringKind::WhileLoop))
            && r.plain(mark.call_site)? == expression,
        "while origin"
    );
    let branch = wrap.expr.context("while dispatch")?;
    let E::If(test, yes, Some(no)) = branch.kind else {
        bail!("while switch")
    };
    let E::Block(inner, None) = yes.kind else {
        bail!("body block")
    };
    let E::Block(exit, None) = no.kind else {
        bail!("exit block")
    };
    let [stmt] = exit.stmts else {
        bail!("synthetic exit")
    };
    let S::Expr(jump) = stmt.kind else {
        bail!("jump statement")
    };
    let E::Break(destination, None) = jump.kind else {
        bail!("jump")
    };
    ensure!(
        destination.label.is_none()
            && destination.target_id == Ok(e.hir_id)
            && exit.expr.is_none()
            && wrap.stmts.is_empty(),
        "synthetic target"
    );
    for b in [outer, wrap, inner, exit] {
        ensure!(
            !b.targeted_by_break && matches!(b.rules, hir::BlockCheckMode::DefaultBlock),
            "unexpected block"
        );
    }
    for span in [
        wrap.span,
        branch.span,
        no.span,
        exit.span,
        stmt.span,
        jump.span,
    ] {
        ensure!(
            span.ctxt() == context && file.site(span) == Some(expression),
            "wrong generated span"
        );
    }
    r.unit(branch)?;
    r.unit(yes)?;
    r.coerced(jump)?;
    r.coerced(no)?;
    let body = r.expr(yes)?;
    let token = r.local(test, ids[0])?;
    ensure!(
        r.types.expr_ty(test).is_bool()
            && r.plain(inner.span)? == body
            && file.site(header) == file.range(expression.start, token.end)
            && inner.expr.is_none()
            && inner.stmts.len() <= 2,
        "header or body"
    );
    let mut actions = vec![];
    let mut definitions = vec![];
    for s in inner.stmts {
        let (item, helper) = r.action(s, ids[1])?;
        actions.push(item);
        definitions.push(helper);
    }
    let keyword = file
        .range(expression.start, expression.start + "while".len())
        .context("keyword")?;
    let syntax = Syntax {
        outer: outside,
        expression,
        statement,
        body,
        keyword,
        test: token,
        actions,
    };
    let newlines = partition(file, &syntax)?;
    Ok(Outline {
        syntax,
        context,
        names,
        definitions,
        newlines,
    })
}

// One token cursor. The opening and closing braces change its frame,
// a semicolon closes only an action that requires one. The optional
// loop terminator must be accounted for *without* delaying completion.
fn partition(file: &File, s: &Syntax) -> Result<Vec<Newline>> {
    let mut bytes = s.outer.start;
    let mut row = s.outer.first;
    let mut newlines = vec![];
    let mut significant = vec![];
    let mut phase = Boundary::Unfinished;
    let mut completed = 0;
    for token in tokenize(file.snippet(s.outer), FrontmatterAllowed::No) {
        let start = bytes;
        bytes += token.len as usize;
        let site = file.range(start, bytes).context("token extent")?;
        let text = file.snippet(site);
        for (offset, _) in text.match_indices('\n') {
            row += 1;
            let at = if matches!(token.kind, K::BlockComment { .. }) {
                Boundary::Comment
            } else {
                ensure!(token.kind == K::Whitespace, "newline in operand");
                phase
            };
            newlines.push(Newline {
                byte: start + offset,
                row,
                at,
            });
        }
        match token.kind {
            K::Whitespace
            | K::BlockComment {
                doc_style: None, ..
            }
            | K::LineComment { doc_style: None } => continue,
            K::OpenBrace if start == s.outer.start => phase = Boundary::Gap(Point::Before),
            K::OpenBrace if start == s.body.start => phase = Boundary::Gap(Point::Body(0)),
            K::CloseBrace if bytes == s.body.end => phase = Boundary::Gap(Point::After),
            K::Semi
                if s.actions
                    .get(completed)
                    .is_some_and(|a| a.statement.end == bytes) =>
            {
                completed += 1;
                phase = Boundary::Gap(Point::Body(completed));
            }
            K::Semi => (),
            _ => phase = Boundary::Unfinished,
        }
        significant.push(site);
    }
    ensure!(
        completed == s.actions.len() && bytes == s.outer.end,
        "unfinished block"
    );
    let mut tokens = significant.into_iter().peekable();
    let next = |tokens: &mut std::iter::Peekable<std::vec::IntoIter<Site>>, expected: &str| {
        let token = tokens.next().context("missing token")?;
        ensure!(file.snippet(token) == expected, "expected {expected}");
        Ok::<_, anyhow::Error>(token)
    };
    let empty = |tokens: &mut std::iter::Peekable<std::vec::IntoIter<Site>>| {
        while tokens.next_if(|t| file.snippet(*t) == ";").is_some() {}
    };
    next(&mut tokens, "{")?;
    empty(&mut tokens);
    ensure!(
        next(&mut tokens, "while")? == s.keyword
            && s.keyword.start == s.statement.start
            && tokens.next() == Some(s.test)
            && next(&mut tokens, "{")?.start == s.body.start,
        "while tokens"
    );
    for a in &s.actions {
        empty(&mut tokens);
        ensure!(
            tokens.peek().map(|t| t.start) == Some(a.statement.start),
            "statement start"
        );
        if a.kind == Operation::Replace {
            ensure!(tokens.next() == Some(a.variable), "assignment target");
            next(&mut tokens, "=")?;
        }
        ensure!(
            tokens.peek().map(|t| t.start) == Some(a.helper.start)
                && a.helper.start == a.call.start,
            "call start"
        );
        let mut end = None;
        while let Some(part) = tokens.next_if(|t| t.start < a.helper.end) {
            ensure!(
                !matches!(file.snippet(part), "(" | ")" | "!" | "#" | "{" | "}"),
                "helper syntax"
            );
            end = Some(part.end);
        }
        ensure!(end == Some(a.helper.end), "call path");
        next(&mut tokens, "(")?;
        if a.kind == Operation::Take {
            ensure!(tokens.next() == Some(a.variable), "move operand");
            tokens.next_if(|t| file.snippet(*t) == ",");
        }
        ensure!(
            next(&mut tokens, ")")?.end == a.call.end
                && next(&mut tokens, ";")?.end == a.statement.end,
            "action terminator"
        );
    }
    empty(&mut tokens);
    ensure!(
        next(&mut tokens, "}")?.end == s.expression.end && s.expression.end == s.body.end,
        "loop end"
    );
    if s.statement != s.expression {
        ensure!(
            next(&mut tokens, ";")?.end == s.statement.end,
            "wrong loop terminator"
        );
    }
    empty(&mut tokens);
    ensure!(
        next(&mut tokens, "}")?.end == s.outer.end && tokens.next().is_none(),
        "body extent"
    );
    Ok(newlines)
}
