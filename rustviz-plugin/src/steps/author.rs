//! Project a complete reading onto the drawings an author requested.
//! All code and dates stay in the compiler's source coordinates.
mod hide;
mod printed;
pub(super) use hide::{helpers, Hide};

use super::{Decision, File, LocalDefId, Site, TyCtxt};
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind};
use rustc_span::ExpnId;
use std::collections::{BTreeMap, BTreeSet};

// Even a directive at column zero keeps its row. Only the rows of
// an approved helper leave the page.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Cut {
    Comment(usize),
    // A declaration contributes its name once, on its first row.
    Hidden(Option<Site>),
}

#[derive(Default)]
pub(super) struct Plan {
    pub cuts: BTreeMap<usize, Cut>,
    pub owners: BTreeMap<u32, Decision>,
    pub skip: BTreeSet<usize>,
    pub refused_hides: BTreeMap<usize, Hide>,
    problems: BTreeMap<usize, &'static str>,
}

impl Plan {
    pub fn hidden(&self, row: usize) -> bool {
        matches!(self.cuts.get(&row), Some(Cut::Hidden(_)))
    }

    pub fn limit(&self, row: usize, start: usize) -> Option<usize> {
        self.cuts.get(&row).map(|cut| match *cut {
            Cut::Comment(at) => at,
            Cut::Hidden(_) => start,
        })
    }

    pub fn warnings(&self, requests: impl Iterator<Item = (usize, bool)>) -> Vec<(usize, String)> {
        let mut warnings: BTreeMap<_, _> = self
            .problems
            .iter()
            .map(|(&line, &why)| (line, why.to_owned()))
            .collect();
        for (row, removed) in requests {
            if removed {
                warnings.remove(&row);
            } else if let Some(reason) = warnings.get_mut(&row) {
                *reason =
                    "skip would also remove a mark or explanation needed elsewhere".to_owned();
            }
        }
        // A refused hide can never be satisfied by omitting a column.
        warnings.extend(
            self.refused_hides
                .iter()
                .map(|(&line, request)| (line, request.warning())),
        );
        warnings.into_iter().collect()
    }
}

const SKIP: &str = "skip needs a function or a separate group of drawn let bindings on this line";

pub(super) fn plan(tcx: TyCtxt<'_>, file: &File, owners: &[(LocalDefId, Site)]) -> Plan {
    let mut plan = Plan::default();
    if !file.text.contains("rustviz") {
        return plan;
    }
    let mut hides = BTreeSet::new();
    let mut comments = BTreeSet::new();
    let mut beside_code = BTreeSet::new();
    let mut at = rustc_lexer::strip_shebang(&file.text).unwrap_or_default();
    for token in tokenize(&file.text[at..], FrontmatterAllowed::Yes) {
        let start = at;
        at += token.len as usize;
        if let TokenKind::LineComment { doc_style: None } = token.kind {
            let line = file.range(start, at).unwrap().first;
            if file.text[file.lines[line - 1]..start]
                .chars()
                .all(rustc_lexer::is_whitespace)
            {
                comments.insert(line);
            }
            let Some(note) = file.text[start + 2..at]
                .trim_start()
                .strip_prefix("rustviz")
                .and_then(|s| s.trim_start().strip_prefix(':'))
            else {
                if !comments.contains(&line) {
                    beside_code.insert(line);
                }
                continue;
            };
            plan.cuts.insert(line, Cut::Comment(start));
            let issue = match note.split_whitespace().next() {
                Some("hide") => {
                    hides.insert(line);
                    continue;
                }
                Some("skip") => {
                    plan.skip.insert(line);
                    SKIP
                }
                _ => "expected skip or hide after rustviz:",
            };
            plan.problems.insert(line, issue);
        }
    }
    if plan.skip.is_empty() && hides.is_empty() {
        return plan;
    }
    plan.refused_hides = helpers(tcx, file, &hides);

    // A skip on a function also covers the drawings inside it.
    // Use the outermost such interval for each entry. Disjoint starts
    // on a single line may all qualify. Only original definitions
    // can start a request, even when a macro forwards every token.
    let mut requests = vec![];
    for &(id, _) in owners {
        if tcx.expn_that_defined(id.to_def_id()) != ExpnId::root() {
            continue;
        }
        if let Ok(s) = file.written(tcx.hir_span_with_body(tcx.local_def_id_to_hir_id(id))) {
            if plan.skip.contains(&s.first) {
                requests.push(s);
                plan.problems.remove(&s.first);
            } else if let Some(&Hide::CheckRows(helper, name)) = plan.refused_hides.get(&s.first) {
                if helper != id {
                    continue;
                }
                let start = file.lines[s.first - 1];
                let end = if s.first == s.last {
                    plan.limit(s.first, start).unwrap()
                } else {
                    file.lines.get(s.last).copied().unwrap_or(file.text.len())
                };
                // Never take a neighbor or a piece of a comment.
                if file.text[start..s.start].trim().is_empty()
                    && file
                        .text
                        .get(s.end..end)
                        .is_some_and(|t| t.trim().is_empty())
                {
                    // Ordinary comments immediately above the item
                    // must not become a caption for its neighbour.
                    let mut first = s.first;
                    while comments.contains(&(first - 1)) {
                        first -= 1;
                    }
                    // Do not take the continuation of a comment
                    // that began beside the preceding code.
                    if first < s.first && beside_code.contains(&(first - 1)) {
                        plan.refused_hides.insert(s.first, Hide::SplitComment);
                        continue;
                    }
                    for row in first..=s.last {
                        plan.cuts
                            .insert(row, Cut::Hidden((row == s.first).then_some(name)));
                    }
                    plan.owners.insert(
                        id.local_def_index.as_u32(),
                        Decision::Author {
                            line: s.first,
                            hidden: true,
                        },
                    );
                    plan.refused_hides.remove(&s.first);
                }
            }
        }
    }
    requests.sort_by_key(|s| (s.start, std::cmp::Reverse(s.end)));
    let mut covered = 0;
    for body in requests {
        if body.end <= covered {
            continue;
        }
        covered = body.end;
        let from = owners.partition_point(|(_, s)| s.start < body.start);
        for &(id, heading) in &owners[from..] {
            if heading.start >= body.end {
                break;
            }
            if heading.end <= body.end {
                plan.owners.insert(
                    id.local_def_index.as_u32(),
                    Decision::Author {
                        line: body.first,
                        hidden: false,
                    },
                );
            }
        }
    }
    plan
}

#[test]
fn an_ineffective_hide_keeps_the_code_and_never_requests_a_skip() {
    super::compiler_test::with_compiler("15/excerpts", |tcx, file| {
        let view = plan(tcx, &file, &[]);
        for (line, prefix) in [(8, "fn take(s: String) { "), (41, "fn prefix() { ")] {
            assert_eq!(view.skip.contains(&line), line == 41);
            assert_eq!(
                &file.text[file.lines[line - 1]..view.limit(line, file.lines[line - 1]).unwrap()],
                prefix
            );
        }
    });
}
