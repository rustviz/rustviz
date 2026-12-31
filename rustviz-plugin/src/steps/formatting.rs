//! Common vocabulary and trusted identities for standard formatting.
//! The two readers recover the addresses and records separately.
pub(super) mod instructions;
use super::{Check, File, Reason::*, Site};
use rustc_hir::{def::DefKind, def_id::DefId};
use rustc_lexer::{tokenize, FrontmatterAllowed, LiteralKind, TokenKind as K};
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::{BytePos, DesugaringKind, ExpnId, ExpnKind, Span, Symbol, SyntaxContext};
use serde::Serialize;

// Keep the formatting theorem on its original operand types. A
// newly eligible aggregate can select a user-defined formatter.
pub(super) fn operand(kind: &super::Kind) -> bool {
    use super::words::{Ground, Kind};
    !matches!(
        kind,
        Kind::Value(Ground::Whole(_)) | Kind::Shared(Ground::Whole(_))
    )
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Format {
    pub template: Option<Site>,
    /// One record per (argument, formatter), in the compiler's order.
    pub records: Vec<Record>,
    pub bytes: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Record {
    pub argument: usize,
    pub constructor: String,
    pub placeholder: Site,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sink {
    Out,
    Error,
    String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Invocation {
    pub sink: Sink,
    pub definition: DefId,
    pub span: Span,
    /// Empty println! and eprintln! delegate to print! and eprint!.
    pub emitter: ExpnId,
    blank: bool,
    newline: bool,
}

fn standard(tcx: TyCtxt<'_>, id: ExpnId, span: Span) -> Check<(DefId, Sink, bool)> {
    let d = id.expn_data().macro_def_id.ok_or((Expansion, span))?;
    if d.is_local() {
        return Err((Expansion, span));
    }
    let item = tcx.get_diagnostic_name(d).ok_or((Expansion, span))?;
    let (sink, line) = match (tcx.crate_name(d.krate).as_str(), item.as_str()) {
        ("std", "print_macro") => (Sink::Out, false),
        ("std", "println_macro") => (Sink::Out, true),
        ("std", "eprint_macro") => (Sink::Error, false),
        ("std", "eprintln_macro") => (Sink::Error, true),
        ("alloc", "format_macro") => (Sink::String, false),
        _ => return Err((Expansion, span)),
    };
    Ok((d, sink, line))
}

impl Invocation {
    // Follow only the exact parent permitted for a delegated empty
    // line. A wrapper can forward tokens with entirely original spans.
    pub fn read(tcx: TyCtxt<'_>, at: Span) -> Check<Self> {
        let emitter = at.ctxt().outer_expn();
        let info = emitter.expn_data();
        let (mut definition, sink, newline) = standard(tcx, emitter, at)?;
        let mut span = info.call_site;
        let blank = info.parent != ExpnId::root();
        if blank {
            let (outer, channel, line) = standard(tcx, info.parent, at)?;
            let parent = info.parent.expn_data();
            if parent.parent != ExpnId::root()
                || span.ctxt().outer_expn() != info.parent
                || channel != sink
                || !line
                || newline
            {
                return Err((Expansion, at));
            }
            definition = outer;
            span = parent.call_site;
        }
        if span.from_expansion() {
            return Err((Expansion, span));
        }
        Ok(Self {
            sink,
            definition,
            span,
            emitter,
            blank,
            newline,
        })
    }

    pub fn consume(self, tcx: TyCtxt<'_>, id: DefId, wrapper: bool) -> bool {
        if id.is_local() || tcx.def_kind(id) != DefKind::Fn {
            return false;
        }
        let (krate, module, item) = match (self.sink, wrapper) {
            (Sink::Out, false) => ("std", "stdio", "_print"),
            (Sink::Error, false) => ("std", "stdio", "_eprint"),
            (Sink::String, false) => ("alloc", "fmt", "format"),
            (Sink::String, true) => ("core", "hint", "must_use"),
            _ => return false,
        };
        let p = tcx.parent(id);
        tcx.crate_name(id.krate).as_str() == krate
            && tcx.item_name(id).as_str() == item
            && tcx.def_kind(p) == DefKind::Mod
            && tcx.item_name(p).as_str() == module
    }

    // Validate both the built-in format_args expansion and the
    // FormatLiteral desugaring that makes the tuple and array.
    pub fn arguments(self, tcx: TyCtxt<'_>, span: Span) -> Check<SyntaxContext> {
        let ctx = span.ctxt();
        let mark = ctx.outer_expn_data();
        if !matches!(
            mark.kind,
            ExpnKind::Desugaring(DesugaringKind::FormatLiteral { source: true })
        ) {
            return Err((Expansion, span));
        }
        let inner = mark.call_site.ctxt().outer_expn_data();
        let d = inner.macro_def_id.ok_or((Expansion, span))?;
        if d.is_local()
            || inner.parent != self.emitter
            || inner.call_site.ctxt().outer_expn() != self.emitter
            || tcx.crate_name(d.krate).as_str() != "core"
            || if self.newline {
                tcx.item_name(d).as_str() != "format_args_nl"
            } else {
                !tcx.is_diagnostic_item(Symbol::intern("format_args_macro"), d)
            }
        {
            return Err((Expansion, span));
        }
        Ok(ctx)
    }
}

pub(super) fn constructor(tcx: TyCtxt<'_>, d: DefId, record: bool) -> Option<Symbol> {
    if tcx.def_kind(d) != DefKind::AssocFn {
        return None;
    }
    let imp = tcx.inherent_impl_of_assoc(d)?;
    let owner = tcx.type_of(imp).instantiate_identity().skip_norm_wip();
    let ty::Adt(adt, _) = *owner.kind() else {
        return None;
    };
    let item = if record {
        tcx.lang_items().format_argument()
    } else {
        tcx.lang_items().format_arguments()
    };
    if Some(adt.did()) != item {
        return None;
    }
    let name = tcx.item_name(d);
    let allowed = if record {
        matches!(
            name.as_str(),
            "new_display"
                | "new_debug"
                | "new_debug_noop"
                | "new_lower_exp"
                | "new_upper_exp"
                | "new_octal"
                | "new_pointer"
                | "new_binary"
                | "new_lower_hex"
                | "new_upper_hex"
                | "from_usize"
        )
    } else {
        matches!(name.as_str(), "new" | "from_str")
    };
    allowed.then_some(name)
}

pub(super) struct Tokens {
    pub path: Site,
    pub bang: BytePos,
    pub template: Option<Site>,
    explicit: Vec<Site>,
}

impl Tokens {
    pub fn read(file: &File, inv: Invocation) -> Check<Self> {
        let span = inv.span;
        let range = file.written(span)?;
        let mut at = span.lo();
        let mut words = Vec::new();
        for t in tokenize(file.snippet(range), FrontmatterAllowed::No) {
            let start = at;
            at = at + BytePos(t.len);
            if !matches!(
                t.kind,
                K::Whitespace
                    | K::LineComment { doc_style: None }
                    | K::BlockComment {
                        doc_style: None,
                        ..
                    }
            ) {
                words.push((t.kind, span.with_lo(start).with_hi(at)));
            }
        }
        let error = (Expansion, span);
        let i = words.iter().position(|(k, _)| *k == K::Bang).ok_or(error)?;
        let (path, tail) = words.split_at(i);
        if !matches!(path.last(), Some((K::Ident | K::RawIdent, _)))
            || path
                .iter()
                .any(|(k, _)| !matches!(k, K::Ident | K::RawIdent | K::Colon))
        {
            return Err(error);
        }
        let [(_, bang), (open, _), rest @ .., (close, _)] = tail else {
            return Err(error);
        };
        if !matches!(
            (open, close),
            (K::OpenParen, K::CloseParen)
                | (K::OpenBrace, K::CloseBrace)
                | (K::OpenBracket, K::CloseBracket)
        ) {
            return Err(error);
        }
        let mut parsed = Self {
            path: file.written(path[0].1.to(*bang))?,
            bang: bang.lo(),
            template: None,
            explicit: vec![],
        };
        if inv.blank {
            if !rest.is_empty() {
                return Err(error);
            }
            return Ok(parsed);
        }
        let [(
            K::Literal {
                kind: LiteralKind::Str { .. } | LiteralKind::RawStr { .. },
                ..
            },
            lit,
        ), args @ ..] = rest
        else {
            return Err(error);
        };
        let mut args = args;
        parsed.template = Some(file.written(*lit)?);
        while !args.is_empty() {
            args = match args {
                [(K::Comma, _)] => break,
                [(K::Comma, _), (K::Ident | K::RawIdent, _), (K::Eq, _), more @ ..] => more,
                [(K::Comma, _), more @ ..] => more,
                _ => return Err(error),
            };
            let [(K::Ident | K::RawIdent, name), more @ ..] = args else {
                return Err(error);
            };
            parsed.explicit.push(file.written(*name)?);
            args = more;
        }
        Ok(parsed)
    }

    pub fn accepts(&self, args: impl Iterator<Item = Site>) -> bool {
        let mut args = args;
        for &site in &self.explicit {
            if args.next() != Some(site) {
                return false;
            }
        }
        args.all(|site| {
            self.template
                .is_some_and(|s| s.start <= site.start && site.end <= s.end)
        })
    }

    pub fn record(&self, file: &File, argument: usize, name: Symbol, at: Span) -> Check<Record> {
        let template = self.template.ok_or((Call, at))?;
        // Use only positions supplied by the compiler, even for
        // multiple uses of one field and escaped format literals.
        let placeholder = file
            .site(at)
            .filter(|p| template.start <= p.start && p.end <= template.end)
            .unwrap_or(template);
        Ok(Record {
            argument,
            constructor: name.to_string(),
            placeholder,
        })
    }
}
