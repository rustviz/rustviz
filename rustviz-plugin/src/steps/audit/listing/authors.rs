//! Re-read each directive, the retained prefix and the declarations
//! whose drawings it covers. Only whole hidden items can lose rows.
use super::*;
use crate::steps::author::{Cut, Hide};
use rustc_hir::Node;
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind};

pub(super) fn inspect(
    tcx: TyCtxt<'_>,
    file: &File,
    locate: impl Fn(Span) -> Option<Site>,
    records: &[Record],
) -> Result<()> {
    let mut cuts = BTreeMap::new();
    let mut skips = BTreeSet::new();
    let mut hides = BTreeSet::new();
    let mut preceding = BTreeMap::new();
    let mut tails = BTreeSet::new();
    if file.text.contains("rustviz") {
        let mut pos = rustc_lexer::strip_shebang(&file.text).unwrap_or_default();
        let mut line = 1 + file.text[..pos].matches('\n').count();
        for t in tokenize(&file.text[pos..], FrontmatterAllowed::Yes) {
            let start = pos;
            pos += t.len as usize;
            let token = &file.text[start..pos];
            if let TokenKind::LineComment { doc_style: None } = t.kind {
                // Read each uninterrupted run of ordinary // lines
                // forward. Index its start by the following row.
                if file.text[file.lines[line - 1]..start]
                    .trim_start_matches(rustc_lexer::is_whitespace)
                    .is_empty()
                {
                    let first = preceding.get(&line).copied().unwrap_or(line);
                    preceding.insert(line + 1, first);
                } else {
                    tails.insert(line);
                }
                if let Some((left, command)) = token[2..].split_once(':') {
                    if left.trim() == "rustviz" {
                        tails.remove(&line);
                        cuts.insert(line, Cut::Comment(start));
                        match command.split_whitespace().next() {
                            Some("skip") => {
                                skips.insert(line);
                            }
                            Some("hide") => {
                                hides.insert(line);
                            }
                            _ => {}
                        }
                    }
                }
            }
            line += token.matches('\n').count();
        }
    }
    let plan = &file.author;
    let mut warnings = crate::steps::author::helpers(tcx, file, &hides);
    let mut choices = BTreeMap::new();

    // Recover eligible functions in heading order. Keep each maximal
    // interval and locate each definition by binary search in that list.
    let mut bodies = Vec::<Site>::new();
    if !skips.is_empty() || !warnings.is_empty() {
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
            let Some(s) = locate(span).filter(|_| !span.from_expansion()) else {
                continue;
            };
            if matches!(warnings.get(&s.first), Some(Hide::CheckRows(id, _)) if *id == r.def) {
                // Compare the entire proposed run of rows with this
                // one compiler item. Allow a trailing directive only
                // when the first row is also the last.
                let first = file.lines[s.first - 1];
                let last = if s.last == s.first {
                    let Some(&Cut::Comment(at)) = cuts.get(&s.first) else {
                        bail!("missing directive on helper")
                    };
                    at
                } else {
                    s.end
                        + file.text[s.end..]
                            .find('\n')
                            .unwrap_or(file.text.len() - s.end)
                };
                if file.text[first..last].trim() == file.snippet(s) {
                    let first = preceding.get(&s.first).copied().unwrap_or(s.first);
                    if first != s.first && tails.contains(&(first - 1)) {
                        warnings.insert(s.first, Hide::SplitComment);
                        continue;
                    }
                    let name = tcx
                        .def_ident_span(r.def)
                        .and_then(&locate)
                        .context("missing helper name")?;
                    for row in first..=s.last {
                        cuts.insert(row, Cut::Hidden((row == s.first).then_some(name)));
                    }
                    choices.insert(
                        r.owner,
                        Decision::Author {
                            line: s.first,
                            hidden: true,
                        },
                    );
                    warnings.remove(&s.first);
                }
            } else if skips.contains(&s.first)
                && bodies.last().is_none_or(|outer| outer.end < s.end)
            {
                bodies.push(s);
            }
        }
    }
    ensure!(
        cuts == plan.cuts && skips == plan.skip,
        "wrong directive or source prefix"
    );
    ensure!(warnings == plan.refused_hides, "wrong hide warnings");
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
