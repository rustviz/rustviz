//! Decode the expansion at an actual MIR instruction. Compare
//! resolved items, then consume the tokens of the outer invocation.
//! No HIR recognizer or source-side segmentation enters this pass.
use super::*;
use crate::steps::{
    formatting::{Record, Sink},
    vectors,
};
use rustc_lexer::{tokenize, FrontmatterAllowed, LiteralKind, TokenKind as K};
use rustc_span::{BytePos, DesugaringKind, ExpnId, ExpnKind, Symbol, SyntaxContext};

fn standard(tcx: TyCtxt<'_>, id: DefId, krate: &str, name: &str) -> bool {
    !id.is_local()
        && tcx.crate_name(id.krate).as_str() == krate
        && Some(id) == tcx.get_diagnostic_item(Symbol::intern(name))
}

fn written(tcx: TyCtxt<'_>, mut parent: ExpnId) -> bool {
    while parent != ExpnId::root() {
        let data = parent.expn_data();
        if data.parent != ExpnId::root() && data.call_site.ctxt().outer_expn() == data.parent {
            let emitter = data.parent.expn_data();
            let Some(outer) = emitter.macro_def_id else {
                return false;
            };
            let Some(inner) = data.macro_def_id else {
                return false;
            };
            let Some((_, _, _, newline)) = printing(tcx, outer) else {
                return false;
            };
            if !emitter.call_site.ctxt().is_root() || !arguments(tcx, inner, newline) {
                return false;
            }
            parent = emitter.parent;
            continue;
        }
        if !data.call_site.ctxt().is_root()
            || !data.macro_def_id.is_some_and(|d| {
                standard(tcx, d, "alloc", "vec_macro")
                    || standard(tcx, d, "core", "assert_macro")
                    || standard(tcx, d, "core", "assert_eq_macro")
                    || standard(tcx, d, "core", "assert_ne_macro")
            })
        {
            return false;
        }
        parent = data.parent;
    }
    true
}

pub(in crate::steps) fn vector(tcx: TyCtxt<'_>, at: Span) -> Check<Option<vectors::Invocation>> {
    let id = at.ctxt().outer_expn();
    let data = id.expn_data();
    if !data
        .macro_def_id
        .is_some_and(|d| standard(tcx, d, "alloc", "vec_macro"))
    {
        return Ok(None);
    }
    if !written(tcx, data.parent) || !data.call_site.ctxt().is_root() {
        return Err((Expansion, at));
    }
    Ok(Some(vectors::Invocation {
        id,
        span: data.call_site,
    }))
}

#[derive(Clone, Copy)]
pub(in crate::steps) struct Invocation {
    pub emitter: ExpnId,
    pub sink: Sink,
    pub definition: DefId,
    pub span: Span,
    newline: bool,
    delegated: bool,
}

fn printing(tcx: TyCtxt<'_>, emitted: DefId) -> Option<(&'static str, &'static str, Sink, bool)> {
    [
        ("std", "print_macro", Sink::Out, false),
        ("std", "eprint_macro", Sink::Error, false),
        ("std", "println_macro", Sink::Out, true),
        ("std", "eprintln_macro", Sink::Error, true),
        ("alloc", "format_macro", Sink::String, false),
    ]
    .into_iter()
    .find(|&(krate, item, _, _)| standard(tcx, emitted, krate, item))
}

fn arguments(tcx: TyCtxt<'_>, d: DefId, newline: bool) -> bool {
    if newline {
        !d.is_local()
            && tcx.crate_name(d.krate).as_str() == "core"
            && tcx.item_name(d).as_str() == "format_args_nl"
    } else {
        standard(tcx, d, "core", "format_args_macro")
    }
}

impl Invocation {
    pub fn read(tcx: TyCtxt<'_>, at: Span) -> Check<Self> {
        let emitter = at.ctxt().outer_expn();
        let direct = emitter.expn_data();
        let err = (Expansion, at);
        let emitted = direct.macro_def_id.ok_or(err)?;
        let (krate, stem, sink, newline) = printing(tcx, emitted).ok_or(err)?;
        let delegated = !written(tcx, direct.parent);
        let (definition, span) = if delegated {
            // The only allowed second layer is the print/eprint
            // called by the corresponding empty line macro.
            let name = match stem {
                "print_macro" => "println_macro",
                "eprint_macro" => "eprintln_macro",
                _ => return Err(err),
            };
            let outer = direct.parent.expn_data();
            let def = outer.macro_def_id.ok_or(err)?;
            if !written(tcx, outer.parent)
                || direct.call_site.ctxt().outer_expn() != direct.parent
                || !standard(tcx, def, krate, name)
            {
                return Err(err);
            }
            (def, outer.call_site)
        } else {
            (emitted, direct.call_site)
        };
        if !span.ctxt().is_root() {
            return Err(err);
        }
        Ok(Self {
            emitter,
            definition,
            span,
            sink,
            newline,
            delegated,
        })
    }

    pub fn consume(&self, tcx: TyCtxt<'_>, id: DefId, wrapper: bool) -> bool {
        if id.is_local() || tcx.def_kind(id) != DefKind::Fn {
            return false;
        }
        let full = format!(
            "{}{}",
            tcx.crate_name(id.krate),
            tcx.def_path(id).to_string_no_crate_verbose()
        );
        matches!(
            (self.sink, wrapper, full.as_str()),
            (Sink::Out, false, "std::io::stdio::_print")
                | (Sink::Error, false, "std::io::stdio::_eprint")
                | (Sink::String, false, "alloc::fmt::format")
                | (Sink::String, true, "core::hint::must_use")
        )
    }

    pub fn arguments(&self, tcx: TyCtxt<'_>, at: Span) -> Check<SyntaxContext> {
        let top = at.ctxt().outer_expn_data();
        let args = top.call_site.ctxt().outer_expn_data();
        let err = (Expansion, at);
        if !matches!(
            top.kind,
            ExpnKind::Desugaring(DesugaringKind::FormatLiteral { source: true })
        ) || args.parent != self.emitter
            || args.call_site.ctxt().outer_expn() != self.emitter
        {
            return Err(err);
        }
        let d = args.macro_def_id.ok_or(err)?;
        let ok = arguments(tcx, d, self.newline);
        ok.then_some(at.ctxt()).ok_or(err)
    }
}

pub(in crate::steps) fn constructor(tcx: TyCtxt<'_>, d: DefId, record: bool) -> Option<Symbol> {
    if d.is_local() || tcx.def_kind(d) != DefKind::AssocFn {
        return None;
    }
    let imp = tcx.parent(d);
    if tcx.def_kind(imp) != (DefKind::Impl { of_trait: false }) {
        return None;
    }
    let ty::Adt(adt, _) = *tcx
        .type_of(imp)
        .instantiate_identity()
        .skip_norm_wip()
        .kind()
    else {
        return None;
    };
    let name = tcx.item_name(d);
    let expected = if record {
        if name.as_str() != "from_usize"
            && !matches!(
                name.as_str().strip_prefix("new_"),
                Some(
                    "debug"
                        | "debug_noop"
                        | "display"
                        | "binary"
                        | "octal"
                        | "pointer"
                        | "upper_hex"
                        | "lower_hex"
                        | "upper_exp"
                        | "lower_exp"
                )
            )
        {
            return None;
        }
        rustc_hir::LangItem::FormatArgument
    } else {
        if !matches!(name.as_str(), "from_str" | "from_str_nonconst" | "new") {
            return None;
        }
        rustc_hir::LangItem::FormatArguments
    };
    tcx.is_lang_item(adt.did(), expected).then_some(name)
}

pub(in crate::steps) struct Tokens {
    pub path: Site,
    pub bang: BytePos,
    pub template: Option<Site>,
    operands: Vec<(K, Site)>,
}

impl Tokens {
    pub fn envelope(file: &File, span: Span) -> Check<Self> {
        let err = (Expansion, span);
        let site = file.original_site(span).ok_or(err)?;
        let mut at = site.start;
        let mut words = Vec::new();
        for token in tokenize(file.original_text(site).ok_or(err)?, FrontmatterAllowed::No) {
            let from = at;
            at += token.len as usize;
            match token.kind {
                K::Whitespace
                | K::LineComment { doc_style: None }
                | K::BlockComment {
                    doc_style: None, ..
                } => {}
                kind => words.push((kind, file.range(from, at).ok_or(err)?)),
            }
        }
        let mut rest = words.as_slice();
        // Optional absolute path followed by an exact list of idents.
        if let [(K::Colon, _), (K::Colon, _), tail @ ..] = rest {
            rest = tail;
        }
        let bang = loop {
            let [(K::Ident | K::RawIdent, _), tail @ ..] = rest else {
                return Err(err);
            };
            match tail {
                [(K::Colon, _), (K::Colon, _), more @ ..] => rest = more,
                [(K::Bang, b), more @ ..] => {
                    rest = more;
                    break *b;
                }
                _ => return Err(err),
            }
        };
        let body = match rest {
            [(K::OpenParen, _), body @ .., (K::CloseParen, _)]
            | [(K::OpenBrace, _), body @ .., (K::CloseBrace, _)]
            | [(K::OpenBracket, _), body @ .., (K::CloseBracket, _)] => body,
            _ => return Err(err),
        };
        Ok(Self {
            path: file.range(words[0].1.start, bang.end).ok_or(err)?,
            bang: span.lo() + BytePos((bang.start - site.start) as u32),
            template: None,
            operands: body.to_vec(),
        })
    }

    // assert_eq! and assert_ne! give their address operations the span
    // of &$left or &$right in core. Keep the actual argument extents.
    pub fn pair(&self, file: &File, span: Span) -> Option<[Span; 2]> {
        let start = file.original_site(span)?.start;
        let body = match self.operands.as_slice() {
            [args @ .., (K::Comma, _)] => args,
            args => args,
        };
        let mut level = 0usize;
        let mut split = None;
        for (i, &(kind, _)) in body.iter().enumerate() {
            match kind {
                K::OpenParen | K::OpenBrace | K::OpenBracket => level += 1,
                K::CloseParen | K::CloseBrace | K::CloseBracket => level = level.checked_sub(1)?,
                K::Comma if level == 0 && split.replace(i).is_some() => return None,
                _ => {}
            }
        }
        if level != 0 {
            return None;
        }
        let range = |arg: &[(K, Site)]| {
            let lo = span.lo() + BytePos((arg.first()?.1.start - start) as u32);
            let hi = span.lo() + BytePos((arg.last()?.1.end - start) as u32);
            Some(span.with_lo(lo).with_hi(hi))
        };
        Some([range(&body[..split?])?, range(&body[split? + 1..])?])
    }

    pub fn empty(&self) -> bool {
        self.operands.is_empty()
    }

    pub fn read(file: &File, inv: Invocation) -> Check<Self> {
        let err = (Expansion, inv.span);
        let mut answer = Self::envelope(file, inv.span)?;
        if inv.delegated {
            return answer.empty().then_some(answer).ok_or(err);
        }
        let tokens = std::mem::take(&mut answer.operands);
        let body = tokens.as_slice();
        let body = match body {
            [args @ .., (K::Comma, _)] => args,
            fields => fields,
        };
        let [(
            K::Literal {
                kind: LiteralKind::Str { .. } | LiteralKind::RawStr { .. },
                ..
            },
            template,
        ), written @ ..] = body
        else {
            return Err(err);
        };
        answer.template = Some(*template);
        answer.operands.extend_from_slice(written);
        Ok(answer)
    }

    // The operand list here has already lost its trailing comma.
    // Peel off captures first, then the addresses in reverse order.
    // A gap before an actual operand must be fully accounted for.
    pub fn inlined(
        &self,
        file: &File,
        sites: impl DoubleEndedIterator<Item = (Site, bool)>,
    ) -> Option<Vec<Site>> {
        let mut written = self.operands.as_slice();
        let mut refs = sites.rev().peekable();
        while let Some(&(site, temporary)) = refs.peek() {
            if !self
                .template
                .is_some_and(|lit| lit.start <= site.start && site.end <= lit.end)
            {
                break;
            }
            if temporary {
                return None;
            }
            refs.next();
        }
        let mut missing = vec![];
        while let Some(&(_, last)) = written.last() {
            if refs.peek().is_some_and(|(s, _)| s.end == last.end) {
                let (site, temporary) = refs.next()?;
                let cut = written.partition_point(|(_, s)| s.start < site.start);
                let (before, arg) = written.split_at(cut);
                if arg.first()?.1.start != site.start
                    || (!temporary && !matches!(arg, [(K::Ident | K::RawIdent, _)]))
                {
                    return None;
                }
                written = match before {
                    [prev @ .., (K::Comma, _)]
                    | [prev @ .., (K::Comma, _), (K::Ident | K::RawIdent, _), (K::Eq, _)] => prev,
                    _ => return None,
                }
            } else {
                let comma = written.iter().rposition(|(k, _)| *k == K::Comma)?;
                let field = match &written[comma + 1..] {
                    [(K::Ident | K::RawIdent, _), (K::Eq, _), arg @ ..] => arg,
                    arg => arg,
                };
                missing.push(crate::steps::formatting::literal(file, field)?);
                written = &written[..comma];
            }
        }
        missing.reverse();
        refs.next().is_none().then_some(missing)
    }

    pub fn record(&self, file: &File, index: usize, op: Symbol, span: Span) -> Check<Record> {
        let literal = self.template.ok_or((Call, span))?;
        let placeholder = match file.original_site(span) {
            Some(s) if s.start >= literal.start && s.end <= literal.end => s,
            _ => literal,
        };
        Ok(Record {
            argument: index,
            constructor: op.as_str().into(),
            placeholder,
        })
    }
}
