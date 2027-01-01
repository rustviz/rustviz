//! Re-read each directive, the retained prefix and the declarations
//! whose drawings it covers. All rows, even empty ones, remain due.
use super::*;
use rustc_hir::Node;
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind};

pub(super) fn inspect(
    tcx: TyCtxt<'_>,
    file: &File,
    locate: impl Fn(Span) -> Option<Site>,
    records: &[Record],
) -> Result<()> {
    let mut ends = BTreeMap::new();
    let mut skips = BTreeSet::new();
    if file.text.contains("rustviz") {
        let mut pos = rustc_lexer::strip_shebang(&file.text).unwrap_or_default();
        let mut line = 1 + file.text[..pos].matches('\n').count();
        for t in tokenize(&file.text[pos..], FrontmatterAllowed::Yes) {
            let start = pos;
            pos += t.len as usize;
            let token = &file.text[start..pos];
            if let TokenKind::LineComment { doc_style: None } = t.kind {
                if let Some((left, command)) = token[2..].split_once(':') {
                    if left.trim() == "rustviz" {
                        ends.insert(line, start);
                        if matches!(
                            command.trim().split(char::is_whitespace).next(),
                            Some("skip" | "hide")
                        ) {
                            skips.insert(line);
                        }
                    }
                }
            }
            line += token.matches('\n').count();
        }
    }
    let plan = &file.author;
    ensure!(
        ends == plan.ends && skips == plan.skip,
        "wrong directive or source prefix"
    );

    // Recover eligible functions in heading order. Keep each maximal
    // interval and locate each definition by binary search in that list.
    let mut bodies = Vec::<Site>::new();
    if !skips.is_empty() {
        for r in records {
            if !matches!(
                tcx.expn_that_defined(r.def.to_def_id()).expn_data().kind,
                ExpnKind::Root
            ) {
                continue;
            }
            let span = match tcx.hir_node_by_def_id(r.def) {
                Node::Item(item) => item.span,
                Node::ImplItem(item) => item.span,
                Node::TraitItem(item) => item.span,
                _ => bail!("missing item for skip"),
            };
            if let Some(s) =
                locate(span).filter(|s| !span.from_expansion() && skips.contains(&s.first))
            {
                if bodies.last().is_none_or(|outer| outer.end < s.end) {
                    bodies.push(s);
                }
            }
        }
    }
    let mut choices = BTreeMap::new();
    for r in records {
        let first = bodies.partition_point(|s| s.end <= r.heading.start);
        if let Some(s) = bodies.get(first) {
            if s.start <= r.heading.start && r.heading.end <= s.end {
                choices.insert(
                    r.owner,
                    Decision::Author {
                        line: s.first,
                        hidden: false,
                    },
                );
            }
        }
    }
    ensure!(plan.owners == choices, "wrong author inventory");
    Ok(())
}
