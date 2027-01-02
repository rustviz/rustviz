//! The edit can fill a gap before an existing use. rustc may
//! label that use even when the edited name holds this very loan.
//! A conflict reaching the insertion must survive moving the existing
//! demands away. A conflict induced beyond the insertion must vanish.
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

// For a single later use take its innermost statement. To
// separate a cycle across arms take the outermost statement
// containing the use after the cited conflicts. Shadowing a
// name on just one arm can leave the tie on the other.
struct Statement {
    prefix: usize,
    demand: Bytes,
    enclosing: Option<usize>,
    start: Option<usize>,
}

impl<'a> Visit<'a> for Statement {
    fn visit_stmt(&mut self, stmt: &'a syn::Stmt) {
        let span = stmt.span().byte_range();
        if self.prefix + span.start <= self.demand.start
            && self.demand.end <= self.prefix + span.end
        {
            let start = self.prefix + span.start;
            if self.enclosing.is_some_and(|after| start >= after) {
                self.start = Some(start);
                return;
            }
            if self.enclosing.is_none() {
                self.start = Some(start);
            }
            syn::visit::visit_stmt(self, stmt);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Goal {
    Insertion,
    Absent,
    Cycle,
}

type Changes = BTreeMap<(usize, String), String>;

fn witness(e: &Value) -> &Value {
    let mut spans = e["spans"].as_array().unwrap().iter().filter(|s| later(s));
    let s = spans.next().expect("no later use");
    assert!(spans.next().is_none(), "ambiguous later use");
    s
}

fn shadow(
    source: &Source<'_>,
    file: &syn::File,
    q: &Question<'_>,
    original: &Original<'_>,
    (issue, goal): (&Bytes, Goal),
    named: Bytes,
) -> ((usize, String), String) {
    // This use follows the conflict. It can be on either
    // side of the insertion.
    let demand = if named.end <= original.offset {
        named
    } else {
        assert!(named.start >= original.offset + original.stmt.len());
        named.start - original.stmt.len()..named.end - original.stmt.len()
    };
    // The label of a reborrow can cover the entire expression,
    // including the mut keyword. Require a place with a unique
    // base name before looking up its declaration.
    let text = &source.text[demand.clone()];
    let expression = syn::parse_str::<syn::Expr>(text).unwrap();
    let name = crate::common::page::dates::address_name(&expression, text);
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
            "no connected reference for {text} at {} with issue {issue:?}",
            demand.start
        )
    });
    assert!(candidates.next().is_none(), "ambiguous later use");
    let after = q
        .invalid
        .iter()
        .flat_map(|c| &c.pairs)
        .fold(issue.end, |a, p| a.max(p.issue.end).max(p.site.end));
    let mut statement = Statement {
        enclosing: (goal == Goal::Cycle).then_some(after),
        prefix: file.shebang.as_deref().map_or(0, str::len),
        demand,
        start: None,
    };
    statement.visit_file(file);
    let start = statement.start.unwrap();
    assert_ne!(
        q.spelling.trim_start_matches("r#"),
        name.trim_start_matches("r#")
    );
    // Further controls keep these earlier byte ranges fixed.
    assert!(after <= start);
    // A fresh binding of the same type, independent of the
    // lifetime of the old one. Compile only.
    let shadow = format!("let mut {name}: {ty} = {{ fn supply<T>()->T {{loop{{}}}} supply() }}; ");
    ((start, name.to_owned()), shadow)
}

fn probe(source: &Source<'_>, original: &Original<'_>, changes: &Changes) -> Control {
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
    Control {
        source: base,
        edited,
        errors,
        offset,
        inserted,
    }
}

// Map a whole span across the new declarations, in either direction.
// A site used as evidence cannot straddle or come from a control.
fn relocate(mut at: Bytes, original: &Original<'_>, changes: &Changes, back: bool) -> Bytes {
    let mut prior = 0;
    for (&(start, _), s) in changes {
        let cut = start
            + if start < original.offset {
                0
            } else {
                original.stmt.len()
            };
        let dx = if back { 0 } else { prior };
        if at.end <= cut + dx {
            break;
        }
        if back {
            assert!(cut + s.len() <= at.start);
            at = at.start - s.len()..at.end - s.len();
        } else {
            assert!(cut + dx <= at.start);
            at = at.start + s.len()..at.end + s.len();
        }
        prior += s.len();
    }
    at
}

fn same_report(a: &Value, b: &Value, connected: bool, position: impl Fn(&Value) -> Bytes) -> bool {
    let old = a["spans"].as_array().unwrap();
    let new = b["spans"].as_array().unwrap();
    a["code"] == b["code"]
        && old.len() == new.len()
        && old.iter().zip(new).all(|(x, y)| {
            x["label"] == y["label"]
                && x["is_primary"] == y["is_primary"]
                && ((connected && later(x)) || position(x) == bytes(y))
        })
}

pub(super) fn separate(
    source: &Source<'_>,
    q: &Question<'_>,
    original: &Original<'_>,
    connected: &BTreeMap<usize, (&Bytes, Goal)>,
) -> Control {
    let file = syn::parse_file(source.text).unwrap();
    let mut changes = Changes::new();
    let mut pending: BTreeMap<_, _> = connected
        .keys()
        .map(|&i| (i, bytes(witness(&original.errors[i]))))
        .collect();

    loop {
        // If two uses lie in different scopes, separating one may
        // reveal the second. Require a new statement and declaration
        // on every iteration, each with its own path to the issue.
        let before = changes.len();
        for (index, named) in std::mem::take(&mut pending) {
            let (position, decl) = shadow(source, &file, q, original, connected[&index], named);
            changes.insert(position, decl);
        }
        assert!(changes.len() > before, "no new connected use");
        let control = probe(source, original, &changes);
        let mut actual = control.errors.iter().peekable();
        let translate = |s: &Value, back| relocate(bytes(s), original, &changes, back);
        for (i, a) in original.errors.iter().enumerate() {
            let goal = connected.get(&i).map(|p| p.1);
            // This experiment predicts disappearance on the
            // very first trial. Leave every other entry to its
            // own comparison below.
            if goal == Some(Goal::Cycle) {
                continue;
            }
            let matches = |b: &Value| same_report(a, b, goal.is_some(), |s| translate(s, false));
            // Only a designated forward effect may be absent. Every
            // surviving report keeps its code, order, primary and all
            // secondary labels. Only the named use may have shifted.
            let Some(b) = actual.next_if(|b| matches(b)) else {
                assert_eq!(
                    goal,
                    Some(Goal::Absent),
                    "missing report {i}: {a}, remaining {:?}",
                    actual.peek()
                );
                continue;
            };
            if let Some(goal) = goal {
                let w = witness(b);
                if covers(w, &control.inserted) {
                    assert_eq!(goal, Goal::Insertion);
                } else {
                    pending.insert(i, translate(w, true));
                }
            }
        }
        assert!(actual.next().is_none(), "unexpected control report");
        if pending.is_empty() {
            return control;
        }
    }
}

#[test]
fn the_only_variable_site_is_the_last_use() {
    let old = serde_json::json!({"code":{"code":"E0506"},"spans":[
        {"is_primary":false,"byte_start":15,"byte_end":17,"label":"borrowed here"},
        {"is_primary":true,"byte_start":25,"byte_end":26,"label":"assigned to here"},
        {"is_primary":false,"byte_start":47,"byte_end":48,"label":"borrow later used here"}
    ]});
    let mut new = old.clone();
    new["spans"][2]["byte_start"] = 36.into();
    new["spans"][2]["byte_end"] = 38.into();
    assert!(same_report(&old, &new, true, bytes));
    assert!(!same_report(&old, &new, false, bytes));
    for n in 0..2 {
        let mut other = new.clone();
        other["spans"][n]["byte_end"] = 27.into();
        assert!(!same_report(&old, &other, true, bytes));
    }
    new["spans"][2]["label"] = "used".into();
    assert!(!same_report(&old, &new, true, bytes));
}

#[test]
fn shadows_on_either_side_of_the_edit_have_distinct_origins() {
    let changes = Changes::from([
        ((4, "q".to_owned()), "abc".to_owned()),
        ((6, "p".to_owned()), "de".to_owned()),
        ((6, "r".to_owned()), "f".to_owned()),
    ]);
    let original = Original {
        source: "",
        edited: "",
        offset: 6,
        stmt: "**",
        inserted: &(6..8),
        errors: &[],
    };
    for (before, after) in [(1..4, 1..4), (4..6, 7..9), (6..8, 9..11), (8..9, 14..15)] {
        assert_eq!(relocate(before.clone(), &original, &changes, false), after);
        assert_eq!(relocate(after, &original, &changes, true), before);
    }
}
