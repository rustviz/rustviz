//! Project a complete reading onto the drawings an author requested.
//! All code and dates stay in the compiler's source coordinates.
mod hide;
pub(super) use hide::helpers;

use super::{Decision, File, LocalDefId, Site, TyCtxt};
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind};
use rustc_span::ExpnId;
use std::collections::{BTreeMap, BTreeSet};

// Even a directive at column zero keeps its row. Only the rows of
// an approved helper leave the page.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Cut {
    Comment(usize),
    Hidden,
}

#[derive(Default)]
pub(super) struct Plan {
    pub cuts: BTreeMap<usize, Cut>,
    pub owners: BTreeMap<u32, Decision>,
    pub skip: BTreeSet<usize>,
    pub refused_hides: BTreeSet<usize>,
    problems: BTreeMap<usize, &'static str>,
}

impl Plan {
    pub fn hidden(&self, row: usize) -> bool {
        self.cuts.get(&row) == Some(&Cut::Hidden)
    }

    pub fn limit(&self, row: usize, start: usize) -> Option<usize> {
        self.cuts.get(&row).map(|cut| match *cut {
            Cut::Comment(at) => at,
            Cut::Hidden => start,
        })
    }

    pub fn warnings(
        &self,
        requests: impl Iterator<Item = (usize, bool)>,
    ) -> Vec<(usize, &'static str)> {
        let mut warnings = self.problems.clone();
        for (row, removed) in requests {
            if removed {
                warnings.remove(&row);
            } else if let Some(reason) = warnings.get_mut(&row) {
                *reason = "skip would also remove a mark or explanation needed elsewhere";
            }
        }
        // A refused hide can never be satisfied by omitting a column.
        warnings.extend(self.refused_hides.iter().map(|&line| (line, HIDE)));
        warnings.into_iter().collect()
    }
}

const HIDE: &str =
    "hide cannot safely remove this code. Use skip to omit only a function’s drawing";
const SKIP: &str = "skip needs a function or a separate group of drawn let bindings on this line";

pub(super) fn plan(tcx: TyCtxt<'_>, file: &File, owners: &[(LocalDefId, Site)]) -> Plan {
    let mut plan = Plan::default();
    if !file.text.contains("rustviz") {
        return plan;
    }
    let mut at = rustc_lexer::strip_shebang(&file.text).unwrap_or_default();
    for token in tokenize(&file.text[at..], FrontmatterAllowed::Yes) {
        let start = at;
        at += token.len as usize;
        if let TokenKind::LineComment { doc_style: None } = token.kind {
            let Some(note) = file.text[start + 2..at]
                .trim_start()
                .strip_prefix("rustviz")
                .and_then(|s| s.trim_start().strip_prefix(':'))
            else {
                continue;
            };
            let line = file.range(start, at).unwrap().first;
            plan.cuts.insert(line, Cut::Comment(start));
            let issue = match note.split_whitespace().next() {
                Some("hide") => {
                    plan.refused_hides.insert(line);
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
    if plan.skip.is_empty() && plan.refused_hides.is_empty() {
        return plan;
    }
    let helpers = helpers(tcx, file, &plan.refused_hides);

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
            } else if helpers.contains(&id) && plan.refused_hides.contains(&s.first) {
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
                    for row in s.first..=s.last {
                        plan.cuts.insert(row, Cut::Hidden);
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
