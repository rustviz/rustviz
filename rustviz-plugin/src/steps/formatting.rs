//! Common vocabulary and trusted identities for standard formatting.
//! The two readers recover the addresses and records separately.
pub(super) mod instructions;
use super::{Check, File, Reason::*, Site};
use rustc_hir::{def::DefKind, def_id::DefId};
use rustc_lexer::{LiteralKind, TokenKind as K};
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::{BytePos, DesugaringKind, ExpnId, ExpnKind, Span, Symbol, SyntaxContext};
use serde::Serialize;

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

    // Consume the exact HIR expression, including any commas
    // inside the call. Only a comma and an optional named prefix
    // can intervene between successive explicit arguments.
    pub fn accepts(&self, args: &[super::written::FormatInput]) -> bool {
        use super::written::FormatInput::*;
        let mut rest = self.rest.as_slice();
        for input in args {
            let (start, end) = match input {
                Address { source, field } => (
                    source.token,
                    field.as_ref().map_or(source.token, |f| f.token),
                ),
                Scalar(e) => (e.site, e.site),
            };
            if matches!(rest, [] | [(K::Comma, _)]) {
                if !matches!(input, Address { field: None, .. })
                    || !self
                        .template
                        .is_some_and(|s| s.start <= start.start && end.end <= s.end)
                {
                    return false;
                }
                continue;
            }
            rest = match rest {
                [(K::Comma, _), (K::Ident | K::RawIdent, _), (K::Eq, _), more @ ..] => more,
                [(K::Comma, _), more @ ..] => more,
                _ => return false,
            };
            if let Address {
                field: Some(path), ..
            } = input
            {
                let Some(tail) = field_operand(rest, start, path) else {
                    return false;
                };
                rest = tail;
                continue;
            }
            let len = rest.partition_point(|(_, s)| s.end <= end.end);
            let (inside, tail) = rest.split_at(len);
            match (input, inside) {
                (Address { field: None, .. }, [(K::Ident | K::RawIdent, at)]) if *at == start => {}
                (Scalar(_), _)
                    if inside.first().map(|x| x.1.start) == Some(start.start)
                        && inside.last().map(|x| x.1.end) == Some(end.end) => {}
                _ => return false,
            }
            rest = tail;
        }
        matches!(rest, [] | [(K::Comma, _)])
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

// Each selector is part of the *one* argument checked by the typed
// field reader. Match its exact tokens. Parentheses may group the
// base, any prefix, or the entire operand. A written dereference has
// to close before the first dot. Type checking identifies its kind.
fn field_operand<'a>(
    mut rest: &'a [(K, Site)],
    base: Site,
    field: &super::history::Selection,
) -> Option<&'a [(K, Site)]> {
    let mut depth = 0usize;
    let mut star = None;
    loop {
        rest = match rest {
            [(K::OpenParen, _), tail @ ..] => {
                depth += 1;
                tail
            }
            [(K::Star, _), tail @ ..] if depth > 0 && star.is_none() => {
                star = Some(depth);
                tail
            }
            _ => break,
        };
    }
    let [(K::Ident | K::RawIdent, root), tail @ ..] = rest else {
        return None;
    };
    if *root != base {
        return None;
    }
    rest = tail;
    for name in field.tokens() {
        while let [(K::CloseParen, _), tail @ ..] = rest {
            depth = depth.checked_sub(1)?;
            rest = tail;
        }
        if star.is_some_and(|n| depth >= n) {
            return None;
        }
        let [(K::Dot, _), (K::Ident | K::RawIdent, at), tail @ ..] = rest else {
            return None;
        };
        if name != *at {
            return None;
        }
        rest = tail;
    }
    for _ in 0..depth {
        let [(K::CloseParen, _), tail @ ..] = rest else {
            return None;
        };
        rest = tail;
    }
    Some(rest)
}
