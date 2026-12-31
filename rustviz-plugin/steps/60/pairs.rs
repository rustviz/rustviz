//! Five possible states of one field at the one physical break.
//! Keep the test independent of both implementations of loan liveness.
use super::{ask, output, questions};
use std::fmt::Write;

#[derive(Clone, Copy)]
enum Use {
    Gone,
    Free,
    Later,
    Lent,
    LentAndUsed,
}
use Use::*;

impl Use {
    fn name(self) -> &'static str {
        match self {
            Gone => "take",
            Free => "keep",
            Later => "use",
            Lent => "lend",
            LentAndUsed => "lend_then_use",
        }
    }

    fn expected(self, mutable: bool) -> [bool; 4] {
        // shared, exclusive, take, assign
        match self {
            Gone => [false, false, false, mutable],
            Free => [true, mutable, true, mutable],
            Later => [true, mutable, false, mutable],
            Lent | LentAndUsed => [true, false, false, false],
        }
    }

    fn add(self, field: &str, variant: usize, before: &mut String, after: &mut String) {
        if matches!(self, Lent | LentAndUsed) || variant == 2 {
            write!(before, "let first_{field} = &p.{field}; ").unwrap();
        }
        if matches!(self, Lent | LentAndUsed) {
            if variant == 2 {
                write!(before, "let also_{field} = first_{field}; ").unwrap();
                write!(after, "let branch_{field} = also_{field}; ").unwrap();
            }
            write!(after, "let last_{field} = first_{field}; ").unwrap();
        }
        let take = if variant == 1 {
            format!("let Letter {{ {field}, .. }} = p; ")
        } else {
            format!("let saved_{field} = p.{field}; ")
        };
        if matches!(self, Gone) {
            before.push_str(&take);
        }
        if matches!(self, Later | LentAndUsed) {
            if variant != 1 {
                write!(after, "let later_{field} = &p.{field}; ").unwrap();
            }
            if variant != 0 {
                after.push_str(&take);
            }
        }
    }
}

#[test]
fn a_borrow_on_either_side_of_a_move() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("field_pairs.rs");
    let declaration = "struct Letter { name:String, note:String }\n";
    let states = [Gone, Free, Later, Lent, LentAndUsed];
    let mut programs = vec![];
    for mutable in [true, false] {
        for (i, style) in ["direct", "pattern", "copies"].iter().enumerate() {
            let mut source = declaration.to_owned();
            let mut cases = vec![];
            for a in states {
                for b in states {
                    let mut before = String::new();
                    let mut after = String::new();
                    a.add("name", i, &mut before, &mut after);
                    b.add("note", i, &mut before, &mut after);
                    let name = format!("{style}_{}_name_{}_note", a.name(), b.name());
                    let arg = if mutable { "mut p" } else { "p" };
                    let body = format!("fn {name}({arg}:Letter) {{ {before}\n{after}}}\n");
                    source.push_str(&body);
                    cases.push((name, format!("{declaration}{body}"), a, b));
                }
            }
            std::fs::write(&file, source).unwrap();
            let rows = super::super::trace_path("checked", "field_pairs", &file);
            let page = output("page", "field_pairs", &file);
            assert_eq!(rows.len(), 25);
            assert!(page["inventory"]
                .as_array()
                .unwrap()
                .iter()
                .all(|m| m["drawn"] == true));
            for ((name, src, a, b), row) in cases.into_iter().zip(rows) {
                assert_eq!(row["name"], name);
                let mut edits = questions(&[row]);
                let left = a.expected(mutable);
                let right = b.expected(mutable);
                let whole = std::array::from_fn::<_, 4, _>(|i| left[i] && right[i]);
                assert!(edits.len() >= 12);
                for (q, want) in edits.iter().zip([whole, left, right].concat()) {
                    assert_eq!(q.ok, want, "{src} {}", q.edit);
                }
                // Move that function and the declaration to a fresh
                // module. No function refers to any of the others.
                for q in &mut edits {
                    q.line = 3;
                }
                programs.push((src, edits));
            }
        }
    }
    assert_eq!(programs.len(), 150);
    for ok in [true, false] {
        let edits = programs
            .iter()
            .flat_map(|(src, qs)| qs.iter().map(|q| (src.as_str(), q)))
            .filter(|(_, q)| q.ok == ok)
            .collect::<Vec<_>>();
        eprintln!(
            "field pairs {} {}",
            edits.len(),
            if ok { "accepted" } else { "refused" }
        );
        for group in edits.chunks(70) {
            ask(group);
        }
    }
}
