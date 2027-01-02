//! A printed name can have disappeared before name resolution.
//! Charge every occurrence to the definition or to a use of it.
use super::*;
use rustc_hir::{
    def::{DefKind, Res},
    ExprKind, Node, QPath,
};
use rustc_lexer::{DocStyle, TokenKind as K};
use rustc_span::{Ident, Symbol};
use std::collections::HashMap;

type Position = (usize, usize);

#[derive(Clone, Copy, Default)]
enum Input {
    #[default]
    Rust,
    Standard,
    Unknown,
}

#[derive(Default)]
struct Group {
    outer: Input,
    inner_attribute: bool,
    parentheses: bool,
}

struct Occurrence {
    at: Position,
    value: Option<LocalDefId>,
}

#[derive(Default)]
pub(super) struct Names {
    pub starts: BTreeSet<usize>,
    pub glob: bool,
    names: HashMap<Symbol, Vec<Occurrence>>,
}

#[derive(Default)]
struct References {
    paths: BTreeMap<Position, LocalDefId>,
    // A direct invocation from its original path through the closing delimiter.
    standard: BTreeMap<usize, usize>,
}

// These library macros consume expressions or formatting arguments.
// Recognize the resolved definition even if it was imported under an alias.
fn standard_call(tcx: TyCtxt<'_>, file: &File, span: rustc_span::Span) -> Option<Site> {
    let data = span.ctxt().outer_expn_data();
    let def = data.macro_def_id?;
    if def.is_local() || data.parent != ExpnId::root() {
        return None;
    }
    let item = tcx.get_diagnostic_name(def)?;
    match (tcx.crate_name(def.krate).as_str(), item.as_str()) {
        ("std", "print_macro" | "eprint_macro" | "println_macro" | "eprintln_macro")
        | ("alloc", "format_macro" | "vec_macro")
        | (
            "core",
            "assert_macro"
            | "assert_eq_macro"
            | "assert_ne_macro"
            | "debug_assert_macro"
            | "debug_assert_eq_macro"
            | "debug_assert_ne_macro"
            | "format_args_macro",
        ) => file.written(data.call_site).ok(),
        _ => None,
    }
}

fn references(tcx: TyCtxt<'_>, file: &File) -> References {
    let mut refs = References::default();
    for owner in tcx.hir_crate_items(()).owners() {
        for node in &tcx.hir_owner_nodes(owner).nodes {
            let Node::Expr(expr) = node.node else {
                continue;
            };
            if expr.span.from_expansion() {
                if let Some(s) = standard_call(tcx, file, expr.span) {
                    refs.standard.insert(s.start, s.end);
                }
            }
            // Only a path in expression position can justify leaving
            // this spelling in the excerpt. Never accept an import.
            let ExprKind::Path(QPath::Resolved(None, path)) = expr.kind else {
                continue;
            };
            let Res::Def(DefKind::Fn, id) = path.res else {
                continue;
            };
            let Some(local) = id.as_local() else { continue };
            if let Some(segment) = path.segments.last() {
                if let Ok(s) = file.written(segment.ident.span) {
                    refs.paths.insert((s.start, s.end), local);
                }
            }
        }
    }
    refs
}

impl Names {
    pub fn check(&self, file: &File, id: LocalDefId, name: Ident) -> Hide {
        let missing = Hide::Keep("hide could not locate the name of this function");
        let Ok(s) = file.written(name.span) else {
            return missing;
        };
        let Some(all) = self.names.get(&name.name) else {
            return missing;
        };
        let mut declared = false;
        for site in all {
            if site.at == (s.start, s.end) {
                declared = true;
            } else if site.value != Some(id) {
                return Hide::Elsewhere(file.lines.partition_point(|&start| start <= site.at.0));
            }
        }
        if declared {
            Hide::CheckRows(id, s)
        } else {
            missing
        }
    }

    pub fn read(tcx: TyCtxt<'_>, file: &File) -> Self {
        let refs = references(tcx, file);
        let mut names = Self::default();
        let mut at = rustc_lexer::strip_shebang(&file.text).unwrap_or_default();
        let mut tokens = tokenize(&file.text[at..], FrontmatterAllowed::Yes)
            .filter_map(|token| {
                let start = at;
                at += token.len as usize;
                match token.kind {
                    K::Whitespace
                    | K::LineComment { doc_style: None }
                    | K::BlockComment {
                        doc_style: None, ..
                    } => None,
                    kind => Some((kind, start, at)),
                }
            })
            .peekable();
        let mut previous = [K::Eof; 2];
        let mut clear = true;
        let mut import = false;
        let mut groups = vec![];
        let mut input = Input::Rust;
        while let Some((kind, start, end)) = tokens.next() {
            if clear && kind == K::Ident {
                names.starts.insert(start);
            }
            // Even a discarded outer attribute must not attach to
            // the next item. Match original #![...] brackets too.
            clear = match kind {
                K::OpenParen | K::OpenBracket | K::OpenBrace => {
                    groups.push(Group {
                        outer: input,
                        inner_attribute: kind == K::OpenBracket && previous == [K::Pound, K::Bang],
                        parentheses: kind == K::OpenParen,
                    });
                    // A wrapper can forward every token to a real
                    // println! and also use a token as a declaration.
                    // Only trust the first delimiter of a direct call.
                    if matches!(previous[1], K::Bang | K::Pound)
                        || matches!(previous, [K::Bang, K::Ident | K::RawIdent])
                    {
                        input = if matches!(input, Input::Rust)
                            && previous[1] == K::Bang
                            && refs
                                .standard
                                .range(..start)
                                .next_back()
                                .is_some_and(|(_, &to)| start < to)
                        {
                            Input::Standard
                        } else {
                            Input::Unknown
                        };
                    }
                    false
                }
                K::CloseParen | K::CloseBracket | K::CloseBrace => {
                    let group = groups.pop().unwrap_or_default();
                    input = group.outer;
                    group.inner_attribute || kind == K::CloseBrace
                }
                K::Semi
                | K::LineComment {
                    doc_style: Some(DocStyle::Inner),
                }
                | K::BlockComment {
                    doc_style: Some(DocStyle::Inner),
                    ..
                } => true,
                _ => false,
            };
            match kind {
                K::Ident | K::RawIdent | K::UnknownPrefix => {
                    let raw = &file.text[start..end];
                    import |= raw == "use";
                    let name =
                        rustc_parse::lexer::nfc_normalize(raw.strip_prefix("r#").unwrap_or(raw));
                    // A macro can forward a single token from an
                    // apparent declaration into a value expression.
                    let call = groups.last().is_some_and(|g| g.parentheses)
                        && matches!(previous[1], K::OpenParen | K::Comma)
                        && tokens.peek().is_some_and(|t| t.0 == K::OpenParen);
                    let at = (start, end);
                    let value = match input {
                        Input::Rust => refs.paths.get(&at).copied(),
                        Input::Standard if call => refs.paths.get(&at).copied(),
                        _ => None,
                    };
                    names
                        .names
                        .entry(name)
                        .or_default()
                        .push(Occurrence { at, value });
                }
                K::Star if import => names.glob = true,
                K::Semi | K::Lt => import = false,
                _ => {}
            }
            previous = [previous[1], kind];
        }
        names
    }
}
