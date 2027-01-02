//! The edit can fill a gap before an existing use. rustc may
//! label that use even when the edited name holds this very loan.
//! Demand the same diagnostic with the label on the insertion too.
use super::*;
use alternatives::Original;
use serde_json::Value;
use syn::{spanned::Spanned, visit::Visit};

pub(super) struct Control {
    pub source: String,
    pub edited: String,
    pub errors: Vec<Value>,
    pub offset: usize,
    pub inserted: Bytes,
}

fn bytes(s: &Value) -> Bytes {
    let at = |key: &str| s[key].as_u64().unwrap() as usize;
    at("byte_start")..at("byte_end")
}

fn later(s: &Value) -> bool {
    s["is_primary"] == false
        && s["label"]
            .as_str()
            .is_some_and(|s| s.contains("later used"))
}

// Find the innermost statement containing this demand. A
// capture in a format string can be a use too.
struct Statement {
    prefix: usize,
    demand: Bytes,
    start: Option<usize>,
}

impl<'a> Visit<'a> for Statement {
    fn visit_stmt(&mut self, stmt: &'a syn::Stmt) {
        let span = stmt.span().byte_range();
        if self.prefix + span.start <= self.demand.start
            && self.demand.end <= self.prefix + span.end
        {
            self.start = Some(self.prefix + span.start);
            syn::visit::visit_stmt(self, stmt);
        }
    }
}

pub(super) fn separate(
    source: &Source<'_>,
    q: &Question<'_>,
    original: &Original<'_>,
    connected: &BTreeMap<usize, &Bytes>,
) -> Control {
    let file = syn::parse_file(source.text).unwrap();
    let mut changes = BTreeMap::new();
    for (&index, &issue) in connected {
        let mut spans = original.errors[index]["spans"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| later(s));
        let named = bytes(spans.next().unwrap());
        assert!(spans.next().is_none());
        // This use follows the conflict. It can be on either
        // side of the insertion.
        let demand = if named.end <= original.offset {
            named
        } else {
            assert!(named.start >= original.offset + original.stmt.len());
            named.start - original.stmt.len()..named.end - original.stmt.len()
        };
        let name = source.text[demand.clone()].trim_start_matches(['*', '&', ' ']);
        let mut candidates = q.headers.iter().filter_map(|(&slot, (_, _, decl, ..))| {
            let ty = q.loans.types.get(slot)?;
            if source.token(*decl) != name {
                return None;
            }
            let mut path = Vec::new();
            q.loans.possible(source, slot, q.headers, &mut path);
            path.contains(issue).then_some(ty)
        });
        let ty = candidates.next().unwrap_or_else(|| {
            panic!(
                "later use of {name} on {} at {}, issue {issue:?}",
                q.spelling, original.offset
            )
        });
        assert!(candidates.next().is_none(), "ambiguous later use");
        let mut statement = Statement {
            prefix: file.shebang.as_deref().map_or(0, str::len),
            demand,
            start: None,
        };
        statement.visit_file(&file);
        let start = statement.start.unwrap();
        assert_ne!(
            q.spelling.trim_start_matches("r#"),
            name.trim_start_matches("r#")
        );
        // Further controls isolating alternative issues keep
        // the very same byte locations for both ends.
        assert!(q
            .invalid
            .iter()
            .flat_map(|c| &c.pairs)
            .all(|p| p.issue.end <= start && p.site.end <= start));
        // A fresh binding of the same type, independent of the
        // lifetime of the old one. Compile only.
        let shadow =
            format!("let mut {name}: {ty} = {{ fn supply<T>()->T {{loop{{}}}} supply() }}; ");
        changes.insert((start, name), shadow);
    }
    let mut base = source.text.to_owned();
    for (&(start, _), shadow) in changes.iter().rev() {
        base.insert_str(start, shadow);
    }
    assert!(diagnostics(&base).unwrap().is_empty());
    let delta = changes
        .iter()
        .filter(|((start, _), _)| *start < original.offset)
        .map(|(_, s)| s.len())
        .sum::<usize>();
    let offset = original.offset + delta;
    let inserted = original.inserted.start + delta..original.inserted.end + delta;
    let mut edited = base.clone();
    edited.insert_str(offset, original.stmt);
    let errors = diagnostics(&edited).unwrap();
    // Keep every issue, conflict, code and other label exactly.
    // Only the specified secondary span may change its target.
    let shifted = |at: Bytes| {
        let mut dx = 0;
        for (&(start, _), shadow) in &changes {
            let cut = if start < original.offset {
                start
            } else {
                start + original.stmt.len()
            };
            if cut <= at.start {
                dx += shadow.len();
            } else {
                assert!(at.end <= cut);
            }
        }
        at.start + dx..at.end + dx
    };
    assert_eq!(errors.len(), original.errors.len());
    for (i, (a, b)) in original.errors.iter().zip(&errors).enumerate() {
        assert_eq!(a["code"], b["code"]);
        let spans = a["spans"].as_array().unwrap();
        let changed = b["spans"].as_array().unwrap();
        assert_eq!(spans.len(), changed.len());
        for (old, new) in spans.iter().zip(changed) {
            assert_eq!(old["label"], new["label"]);
            assert_eq!(old["is_primary"], new["is_primary"]);
            if connected.contains_key(&i) && later(old) {
                assert!(covers(new, &inserted), "{new:?}");
            } else {
                assert_eq!(shifted(bytes(old)), bytes(new));
            }
        }
    }
    Control {
        source: base,
        edited,
        errors,
        offset,
        inserted,
    }
}
