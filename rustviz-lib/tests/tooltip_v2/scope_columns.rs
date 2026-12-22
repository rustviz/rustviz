//! A variable's column ends with its scope: no mark below it, even where
//! a copy keeps the loan of `*w` alive.
use super::review_paths::inspect;

/// The rows and words of the marks of `var` below `end`.
fn below(d: &roxmltree::Document<'_>, var: &str, end: usize) -> Vec<(usize, String)> {
    d.descendants()
        .filter(|n| n.attribute("data-rv-var") == Some(var))
        .filter(|n| matches!(n.attribute("data-rv-kind"), Some("dot" | "call" | "line")))
        .filter_map(|n| {
            let row = n.attribute("data-rv-line")?.parse().ok()?;
            Some((row, n.attribute("data-tooltip-text")?.to_string()))
        })
        .filter(|(row, _)| *row > end)
        .collect()
}

#[test]
fn a_loop_variable_copied_out_has_no_mark_below_the_loop() {
    inspect(
        "copy_out",
        r#"fn main() {
    let bids = vec!["ann", "raj"];
    let mut chosen = "nobody";
    for name in &bids {
        chosen = *name;
    }
    println!("{chosen}");
}
"#,
        |d| {
            assert_eq!(below(d, "name", 6), []);
            assert!(!below(d, "chosen", 6).is_empty());
        },
    );
}

#[test]
fn the_borrowed_variable_tells_the_end_after_the_reference_is_gone() {
    inspect(
        "copy_outlives",
        r#"fn main() {
    let a = String::from("a");
    let t = String::from("t");
    let mut x = &a;
    {
        let w = &t;
        x = w;
    }
    println!("{}", x);
    println!("{}", t);
}
"#,
        |d| {
            assert_eq!(below(d, "w", 8), []);
            assert!(below(d, "t", 8)
                .iter()
                .any(|(row, words)| *row == 9 && words.contains("borrow of t") && words.contains("ends")));
        },
    );
}

#[test]
fn a_reference_in_scope_still_tells_the_end_of_its_reborrow() {
    inspect(
        "reborrow_in_scope",
        r#"fn main() {
    let mut t = String::from("t");
    let w = &mut t;
    let x = &mut *w;
    x.push('!');
    println!("{}", 1);
    w.push('?');
}
"#,
        |d| {
            assert!(below(d, "w", 4)
                .iter()
                .any(|(row, words)| *row == 5 && words.contains("ends")));
        },
    );
}

#[test]
fn a_coerced_reborrow_ends_on_the_column_of_the_reference_in_scope() {
    inspect(
        "coerced_in_scope",
        r#"fn main() {
    let c = String::from("c");
    let gx = &c;
    let s: &str = &gx;
    println!("{}", s);
}
"#,
        |d| {
            assert!(below(d, "gx", 4)
                .iter()
                .any(|(row, words)| *row == 5 && words.contains("behind gx") && words.contains("ends")));
        },
    );
}
