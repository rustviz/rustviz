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

pub(in crate::steps) fn vector(tcx: TyCtxt<'_>, at: Span) -> Check<Option<vectors::Invocation>> {
    let id = at.ctxt().outer_expn();
    let data = id.expn_data();
    if !data
        .macro_def_id
        .is_some_and(|d| standard(tcx, d, "alloc", "vec_macro"))
    {
        return Ok(None);
    }
    if data.parent != ExpnId::root() || !data.call_site.ctxt().is_root() {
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

impl Invocation {
    pub fn read(tcx: TyCtxt<'_>, at: Span) -> Check<Self> {
        let emitter = at.ctxt().outer_expn();
        let direct = emitter.expn_data();
        let err = (Expansion, at);
        let emitted = direct.macro_def_id.ok_or(err)?;
        let (krate, stem, sink, newline) = [
            ("std", "print_macro", Sink::Out, false),
            ("std", "eprint_macro", Sink::Error, false),
            ("std", "println_macro", Sink::Out, true),
            ("std", "eprintln_macro", Sink::Error, true),
            ("alloc", "format_macro", Sink::String, false),
        ]
        .into_iter()
        .find(|&(krate, item, _, _)| standard(tcx, emitted, krate, item))
        .ok_or(err)?;
        let delegated = direct.parent != ExpnId::root();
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
            if outer.parent != ExpnId::root()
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
        let ok = if self.newline {
            !d.is_local()
                && tcx.crate_name(d.krate).as_str() == "core"
                && tcx.item_name(d).as_str() == "format_args_nl"
        } else {
            standard(tcx, d, "core", "format_args_macro")
        };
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
        if !matches!(name.as_str(), "from_str" | "new") {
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
    fn parse(file: &File, span: Span, empty: bool) -> Check<Self> {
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
        let mut answer = Self {
            path: file.range(words[0].1.start, bang.end).ok_or(err)?,
            bang: span.lo() + BytePos((bang.start - site.start) as u32),
            template: None,
            operands: vec![],
        };
        if empty {
            return body.is_empty().then_some(answer).ok_or(err);
        }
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

    pub fn read(file: &File, inv: Invocation) -> Check<Self> {
        Self::parse(file, inv.span, inv.delegated)
    }

    pub fn empty(file: &File, span: Span) -> Check<Self> {
        Self::parse(file, span, true)
    }

    // Split the original interval of a projected Ref. No HIR selector,
    // capture, grouping or temporary can supply either end.
    pub fn selection(&self, operand: Site) -> Option<(Site, Site)> {
        let k = self
            .operands
            .partition_point(|(_, s)| s.start < operand.start);
        let [(K::Ident | K::RawIdent, base), (K::Dot, _), (K::Ident | K::RawIdent, field)] =
            self.operands.get(k..k + 3)?
        else {
            return None;
        };
        (base.start == operand.start && field.end == operand.end).then_some((*base, *field))
    }

    pub fn accepts(&self, sites: impl DoubleEndedIterator<Item = (Site, bool)>) -> bool {
        let mut written = self.operands.as_slice();
        let mut explicit = false;
        // Captures in the literal follow the explicit arguments.
        // Recover the latter backwards by the byte ranges of the
        // actual Ref instructions in the original token stream.
        for (site, expression) in sites.rev() {
            if self.template.is_some_and(|lit| {
                site == lit
                    || (lit.start < site.start && site.start < site.end && site.end < lit.end)
            }) {
                if explicit || expression {
                    return false;
                }
                continue;
            }
            explicit = true;
            let cut = written.partition_point(|(_, token)| token.start < site.start);
            let (before, arg) = written.split_at(cut);
            if !expression && !matches!(arg, [(K::Ident | K::RawIdent, _)]) {
                return false;
            }
            if arg.first().map(|t| t.1.start) != Some(site.start)
                || arg.last().map(|t| t.1.end) != Some(site.end)
            {
                return false;
            }
            written = match before {
                [prev @ .., (K::Comma, _)]
                | [prev @ .., (K::Comma, _), (K::Ident | K::RawIdent, _), (K::Eq, _)] => prev,
                _ => return false,
            };
        }
        written.is_empty()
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
