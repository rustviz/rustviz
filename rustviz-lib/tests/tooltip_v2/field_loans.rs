//! A field column ends where the loan of its variable ends.
use super::line_styles::{draw, expect, styles};

// rustc keeps every loan in a variable alive for a use of any part of
// it: `editor.edits` can't be read either once `text` has changed.
#[test]
fn a_field_ends_with_the_loan_in_its_struct() {
    let source = |last: &str| {
        format!(
            r#"struct Editor<'a> {{
    text: &'a mut String,
    edits: usize,
}}

fn main() {{
    let mut text = String::from("a");
    let mut other = String::from("b");
    let editor = Editor {{ text: &mut text, edits: 1 }};
    editor.text.push('b');
    println!("{{}}", editor.edits);
    {last}.push('.');
    println!("{{}} {{}}", other, 1);
}}
"#
        )
    };
    expect(
        "field_after_conflict",
        &source("text"),
        "editor.edits",
        &[(10, "hollow"), (11, "hollow"), (12, "dashed"), (13, "dashed")],
    );
    expect(
        "field_without_conflict",
        &source("other"),
        "editor.edits",
        &[(10, "hollow"), (11, "hollow"), (12, "hollow"), (13, "hollow")],
    );
}

#[test]
fn a_field_behind_a_reference_ends_with_it() {
    let source = |change: &str| {
        format!(
            r#"struct Job {{
    name: String,
    left: u32,
}}

fn main() {{
    let mut jobs = vec![Job {{ name: String::from("a"), left: 0 }}];
    let mut other = vec![1];
    let job = &jobs[0];
    if job.left == 0 {{
        println!("{{}}", job.name);
        {change}.pop();
        println!("-");
    }}
    println!("{{}} {{}}", jobs.len(), other.len());
}}
"#
        )
    };
    draw("ref_field_conflict", &source("jobs"), |d| {
        assert_eq!(styles(d, "job.name", 10, 17.), ["hollow"]);
        assert_eq!(styles(d, "job.name", 12, 17.), ["dashed"]);
    });
    draw("ref_field_no_conflict", &source("other"), |d| {
        for row in [10, 11, 12] {
            let drawn = styles(d, "job.name", row, 17.);
            assert!(!drawn.iter().any(|s| s == "dashed"), "L{row}: {drawn:?}");
        }
    });
}

// Behind `&mut` the same field can be changed up to the conflict, so
// its line is solid there and dashed below.
#[test]
fn a_mutable_field_is_solid_up_to_the_conflict() {
    draw(
        "mut_field_conflict",
        r#"struct Job {
    name: String,
    left: u32,
}

fn main() {
    let mut jobs = vec![Job { name: String::from("a"), left: 0 }];
    let view = &mut jobs[0];
    if view.left == 0 {
        println!("{}", view.name);
        jobs.pop();
    }
    println!("{}", jobs.len());
}
"#,
        |d| {
            // The other lane is the path that skips the body.
            assert_eq!(styles(d, "view.name", 9, 17.), ["solid", "dashed"]);
            assert_eq!(styles(d, "view.name", 10, 17.), ["solid", "dashed"]);
            assert_eq!(styles(d, "view.name", 11, 17.), ["dashed", "dashed"]);
        },
    );
}
