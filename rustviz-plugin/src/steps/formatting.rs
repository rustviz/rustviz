//! Common vocabulary and trusted identities for standard formatting.
//! The two readers recover the addresses and records separately.
mod folded;
pub(super) mod instructions;
use super::{Check, File, Reason::*, Site};
pub(super) use folded::literal;
use rustc_hir::{def::DefKind, def_id::DefId};
use rustc_lexer::{LiteralKind, TokenKind as K};
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::{BytePos, DesugaringKind, ExpnId, ExpnKind, Span, Symbol, SyntaxContext};
use serde::Serialize;

/// The address tuple has exactly one consumer. Only a formatting
/// call has a template, records and possible captures.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub(super) enum Consumer {
    Print(Format),
    Compare { equal: bool },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Format {
    pub template: Option<Site>,
    /// One record per (argument, formatter), in the compiler's order.
    pub records: Vec<Record>,
    /// A whole written argument absent from the compiler's tuple.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inlined: Vec<Site>,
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
        let blank = !super::vectors::written_parent(tcx, info.parent);
        if blank {
            let (outer, channel, line) = standard(tcx, info.parent, at)?;
            let parent = info.parent.expn_data();
            if !super::vectors::written_parent(tcx, parent.parent)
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
        if argument_parent(tcx, mark.call_site.ctxt().outer_expn()) != Some(self.emitter) {
            return Err((Expansion, span));
        }
        Ok(ctx)
    }
}

// The parent of a written macro in an argument is format_args,
// whose own parent must be the corresponding standard emitter.
pub(super) fn argument_parent(tcx: TyCtxt<'_>, id: ExpnId) -> Option<ExpnId> {
    let inner = id.expn_data();
    let d = inner.macro_def_id?;
    let (_, _, newline) = standard(tcx, inner.parent, inner.call_site).ok()?;
    let ok = if newline {
        tcx.item_name(d).as_str() == "format_args_nl"
    } else {
        tcx.is_diagnostic_item(Symbol::intern("format_args_macro"), d)
    };
    (ok && !d.is_local()
        && inner.call_site.ctxt().outer_expn() == inner.parent
        && tcx.crate_name(d.krate).as_str() == "core")
        .then_some(inner.parent)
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
        matches!(name.as_str(), "new" | "from_str" | "from_str_nonconst")
    };
    allowed.then_some(name)
}

pub(super) struct Tokens {
    pub path: Site,
    pub bang: BytePos,
    pub template: Option<Site>,
    rest: Vec<(K, Site)>,
}

impl Tokens {
    pub fn read(file: &File, inv: Invocation) -> Check<Self> {
        let span = inv.span;
        let header = super::expansion::Tokens::read(file, span)?;
        let rest = header.body.as_slice();
        let error = (Expansion, span);
        let mut parsed = Self {
            path: header.path,
            bang: header.bang,
            template: None,
            rest: vec![],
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
        parsed.template = Some(file.written(*lit)?);
        for &(kind, at) in args {
            parsed.rest.push((kind, file.written(at)?));
        }
        Ok(parsed)
    }

    pub fn plain(&self) -> Symbol {
        match self.rest.as_slice() {
            [] | [(K::Comma, _)] => rustc_span::sym::from_str,
            _ => rustc_span::sym::from_str_nonconst,
        }
    }

    // Consume written arguments forwards. A surviving expression
    // can contain commas. A folded one is just a literal, possibly
    // inside references and parentheses. Captures come last.
    pub fn partition(
        &self,
        file: &File,
        args: impl Iterator<Item = (Site, bool)>,
    ) -> Option<Vec<Site>> {
        let mut rest = self.rest.as_slice();
        let mut surviving = args.peekable();
        let mut folded = vec![];
        while !matches!(rest, [] | [(K::Comma, _)]) {
            let [(K::Comma, _), tail @ ..] = rest else {
                return None;
            };
            rest = tail;
            // A written comparison such as x == y also starts with
            // an identifier and an equals token.
            if let [(K::Ident | K::RawIdent, name), (K::Eq, _), more @ ..] = rest {
                if !surviving
                    .peek()
                    .is_some_and(|(site, _)| site.start == name.start)
                {
                    rest = more;
                }
            }
            let start = rest.first()?.1.start;
            if surviving
                .peek()
                .is_some_and(|(site, _)| site.start == start)
            {
                let (site, expression) = surviving.next()?;
                let len = rest.partition_point(|(_, s)| s.end <= site.end);
                let (inside, tail) = rest.split_at(len);
                if inside.last()?.1.end != site.end
                    || (!expression && !matches!(inside, [(K::Ident | K::RawIdent, _)]))
                {
                    return None;
                }
                rest = tail;
            } else {
                let len = rest.iter().take_while(|(k, _)| *k != K::Comma).count();
                let (constant, tail) = rest.split_at(len);
                folded.push(literal(file, constant)?);
                rest = tail;
            }
        }
        surviving
            .all(|(site, expression)| {
                !expression
                    && self
                        .template
                        .is_some_and(|s| s.start <= site.start && site.end <= s.end)
            })
            .then_some(folded)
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
