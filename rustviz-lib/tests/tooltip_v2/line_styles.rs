//! The style of a line states what rustc lets you do with the place at
//! that height: solid (read and change), hollow (read), lent, dashed
//! (nothing any more).
use super::*;
use roxmltree::Node;

/// The styles of `var`'s lines `dy` below the centre of `row`, one per
/// lane from left to right. Parameters carry their body in their name.
pub(super) fn styles(d: &Document<'_>, var: &str, row: usize, dy: f64) -> Vec<String> {
    let plain = |name: &str| match name.split_once('@') {
        Some((head, rest)) => {
            let field = rest.find('.').map_or("", |i| &rest[i..]);
            format!("{head}{field}")
        }
        None => name.to_string(),
    };
    let hash = d
        .descendants()
        .find(|n| {
            n.attribute("data-hash").is_some()
                && n.attribute("data-rv-var").is_some_and(|v| plain(v) == var)
        })
        .and_then(|n| n.attribute("data-hash"))
        .unwrap_or_else(|| panic!("no column {var}"));
    let y = 35. + 30. * row as f64 + dy;
    let num = |n: Node<'_, '_>, key: &str| n.attribute(key).unwrap().parse::<f64>().unwrap();
    let mut strokes = Vec::new();
    for n in d
        .descendants()
        .filter(|n| n.has_tag_name("line") && n.attribute("data-hash") == Some(hash))
    {
        let style = n.attribute("style").unwrap_or_default();
        let (x1, y1, x2, y2) = (num(n, "x1"), num(n, "y1"), num(n, "x2"), num(n, "y2"));
        if style.contains("transparent") || !(y1 < y && y < y2) {
            continue;
        }
        // One pattern can start with an unbroken part.
        let dash: Vec<f64> = style
            .split_once("stroke-dasharray:")
            .map(|(_, v)| v.split(';').next().unwrap())
            .filter(|v| v.trim() != "none")
            .map(|v| v.split_whitespace().map(|n| n.parse().unwrap()).collect())
            .unwrap_or_default();
        let whole = if dash.len() > 2 { dash[0] } else { 0. };
        let along = (y - y1) / (y2 - y1) * (x2 - x1).hypot(y2 - y1);
        let class = n.attribute("class").unwrap_or_default();
        let look = if !dash.is_empty() && along > whole {
            "dashed"
        } else {
            class.split_whitespace().next().unwrap()
        };
        let x = x1 + (x2 - x1) * (y - y1) / (y2 - y1);
        strokes.push((x, look.to_string()));
    }
    strokes.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The two rails of a hollow line are one lane.
    strokes.dedup_by(|b, a| b.0 - a.0 < 12. && a.1 == b.1);
    strokes.into_iter().map(|(_, look)| look).collect()
}

pub(super) fn draw(name: &str, source: &str, check: impl FnOnce(&Document<'_>)) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), name, source, true);
    let doc = Document::parse(&svg).unwrap();
    check(&doc);
    let records = audit["records"].as_array().unwrap();
    assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
}

/// `rows`: the row, and what is drawn in the gap below it.
pub(super) fn expect(name: &str, source: &str, var: &str, rows: &[(usize, &str)]) {
    draw(name, source, |d| {
        for &(row, want) in rows {
            assert_eq!(
                styles(d, var, row, 17.).join(" "),
                want,
                "{name}: {var} below L{row}"
            );
        }
    });
}

// The temporary for the tail expression gets its storage where the body
// starts. That statement carries the last row, and its state is not the
// state of the last row.
#[test]
fn a_parameter_s_line_reaches_the_tail_expression() {
    expect(
        "tail_reborrow",
        r#"fn first(values: &mut Vec<i32>) -> &mut i32 {
    let first = &mut values[0];
    *first += 1;
    *first += 2;
    first
}
"#,
        "values",
        &[(1, "solid"), (2, "lent"), (3, "lent"), (4, "lent"), (5, "lent")],
    );
    // The borrow ends in the body: the last rows are the parameter's own.
    expect(
        "tail_after_borrow",
        r#"fn first(values: &mut Vec<i32>) -> &mut i32 {
    let first = &mut values[0];
    *first += 1;
    println!("-");
    &mut values[1]
}
"#,
        "values",
        &[(2, "lent"), (3, "solid"), (4, "solid")],
    );
}

// Two ways out meet at the end of the `let`. The binding goes on from
// there, whichever arm arrives on the closing row.
#[test]
fn a_binding_s_line_starts_where_its_block_ends() {
    for (name, first, last) in [
        ("label_block", "'search: {", "false"),
        ("label_loop", "'search: loop {", "break false;"),
    ] {
        let source = format!(
            r#"fn main() {{
    let found = {first}
        for item in 0..3 {{
            if item == 2 {{
                break 'search true;
            }}
        }}
        {last}
    }};
    println!("done");
    println!("{{found}}");
}}
"#
        );
        expect(
            name,
            &source,
            "found",
            &[(9, "hollow"), (10, "hollow"), (11, "hollow")],
        );
    }
}

// The last arm moves the payload on the row where the arms meet: its
// slope into the join leaves an empty value.
#[test]
fn an_arm_that_empties_the_value_meets_the_join_dashed() {
    let source = |matched: &str, close: &str| {
        format!(
            r#"fn main() {{
    for word in ["hi", "bye"] {{
        let text = Some(String::from(word));
        match {matched} {{
            None => println!("none"),
            Some(s) => println!("{{}}", s),{close}
    }}
}}
"#
        )
    };
    let (same, below) = (" }", "\n        }");
    draw("arm_moves", &source("text", same), |d| {
        assert_eq!(styles(d, "text", 5, 23.), ["hollow", "dashed"]);
        assert_eq!(styles(d, "text", 6, 17.), ["dashed"]);
    });
    // With the brace on its own row the arms meet there.
    draw("arm_moves_above", &source("text", below), |d| {
        assert_eq!(styles(d, "text", 5, 17.), ["hollow", "hollow"]);
        assert_eq!(styles(d, "text", 6, 23.), ["dashed", "dashed"]);
        assert_eq!(styles(d, "text", 7, 17.), ["dashed"]);
    });
    draw("arm_borrows", &source("&text", same), |d| {
        assert!(!styles(d, "text", 5, 23.).contains(&"dashed".to_string()));
        assert_eq!(styles(d, "text", 6, 17.), ["hollow"]);
    });
}

// `return Some(item)` ends the loan on its own path only. Below it, the
// path that goes on may still change the field.
#[test]
fn a_field_stays_writable_beside_a_return() {
    let source = |keep: &str| {
        format!(
            r#"struct Item {{
    name: String,
}}

fn find<'a>(items: &'a mut [Item], seen: &mut Vec<&'a str>) -> Option<&'a mut Item> {{
    for item in items.iter_mut() {{
        if item.name.is_empty() {{
            return Some(item);
        }}
        {keep}
        println!("-");
    }}
    None
}}
"#
        )
    };
    expect(
        "field_beside_return",
        &source("println!(\"+\");"),
        "item.name",
        &[(6, "solid"), (8, "solid"), (9, "solid"), (10, "solid")],
    );
    // The field is lent for `'a`: nothing may change it any more.
    expect(
        "field_lent_beside_return",
        &source("seen.push(&item.name);"),
        "item.name",
        &[(10, "hollow")],
    );
}
