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

#[derive(Default)]
struct Group {
    outer_macro: bool,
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

// Only a path in expression position can justify leaving this
// spelling in the excerpt. Never accept a path in an import.
fn values(tcx: TyCtxt<'_>, file: &File) -> BTreeMap<Position, LocalDefId> {
    let mut values = BTreeMap::new();
    for owner in tcx.hir_crate_items(()).owners() {
        for node in &tcx.hir_owner_nodes(owner).nodes {
            let Node::Expr(expr) = node.node else {
                continue;
            };
            let ExprKind::Path(QPath::Resolved(None, path)) = expr.kind else {
                continue;
            };
            let Res::Def(DefKind::Fn, id) = path.res else {
                continue;
            };
            let Some(local) = id.as_local() else { continue };
            if let Some(segment) = path.segments.last() {
                if let Ok(s) = file.written(segment.ident.span) {
                    values.insert((s.start, s.end), local);
                }
            }
        }
    }
    values
}

impl Names {
    pub fn unique(&self, file: &File, id: LocalDefId, name: Ident) -> bool {
        let Ok(s) = file.written(name.span) else {
            return false;
        };
        let Some(all) = self.names.get(&name.name) else {
            return false;
        };
        let mut rest = all.iter().filter(|site| site.value != Some(id));
        rest.next().is_some_and(|site| site.at == (s.start, s.end)) && rest.next().is_none()
    }

    pub fn read(tcx: TyCtxt<'_>, file: &File) -> Self {
        let values = values(tcx, file);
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
        let mut opaque = false;
        while let Some((kind, start, end)) = tokens.next() {
            if clear && kind == K::Ident {
                names.starts.insert(start);
            }
            // Even a discarded outer attribute must not attach to
            // the next item. Match original #![...] brackets too.
            clear = match kind {
                K::OpenParen | K::OpenBracket | K::OpenBrace => {
                    groups.push(Group {
                        outer_macro: opaque,
                        inner_attribute: kind == K::OpenBracket && previous == [K::Pound, K::Bang],
                        parentheses: kind == K::OpenParen,
                    });
                    opaque |= matches!(previous[1], K::Bang | K::Pound)
                        || matches!(previous, [K::Bang, K::Ident | K::RawIdent]);
                    false
                }
                K::CloseParen | K::CloseBracket | K::CloseBrace => {
                    let group = groups.pop().unwrap_or_default();
                    opaque = group.outer_macro;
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
                    let value = if !opaque || call {
                        values.get(&at).copied()
                    } else {
                        None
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
