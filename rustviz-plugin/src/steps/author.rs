//! Project a complete reading onto the drawings an author requested.
//! All code and dates stay in the compiler's source coordinates.
use super::{Decision, File, LocalDefId, Site, TyCtxt};
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind};
use rustc_span::ExpnId;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Plan {
    // Keep every byte preceding a directive's opening slash.
    pub ends: BTreeMap<usize, usize>,
    pub owners: BTreeMap<u32, Decision>,
    pub skip: BTreeSet<usize>,
    problems: BTreeMap<usize, &'static str>,
}

impl Plan {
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
        warnings.into_iter().collect()
    }
}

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
            plan.ends.insert(line, start);
            let issue = match note.split_whitespace().next() {
                Some("skip" | "hide") => {
                    plan.skip.insert(line);
                    SKIP
                }
                _ => "expected skip or hide after rustviz:",
            };
            plan.problems.insert(line, issue);
        }
    }
    if plan.skip.is_empty() {
        return plan;
    }

    // A directive on a function also covers the drawings inside it.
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
fn a_request_preserves_the_code_before_both_comment_spellings() {
    super::compiler_test::with_compiler("15/excerpts", |tcx, file| {
        let view = plan(tcx, &file, &[]);
        for (line, prefix) in [(8, "fn take(s: String) { "), (41, "fn prefix() { ")] {
            assert!(view.skip.contains(&line));
            assert_eq!(&file.text[file.lines[line - 1]..view.ends[&line]], prefix);
        }
    });
}
