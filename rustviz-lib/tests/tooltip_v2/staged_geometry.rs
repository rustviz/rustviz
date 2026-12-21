//! Alternative break values are prepared on separate paths. They share
//! one waiting rail until the let finishes, with a dot for each value.
use super::*;

fn waiting_rail(svg: &str, name: &str, rows: &[usize]) {
    let doc = Document::parse(svg).unwrap();
    let column = |n: &roxmltree::Node<'_, '_>| {
        n.attribute("data-rv-var")
            .is_some_and(|label| label.split('@').next() == Some(name))
    };
    let row = |n: roxmltree::Node<'_, '_>| {
        n.attribute("data-rv-line")
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    let mut centers = Vec::new();
    for (i, &r) in rows.iter().enumerate() {
        let event = if i + 1 == rows.len() {
            "acquire"
        } else {
            "staged_init"
        };
        let mut found = doc.descendants().filter(column).filter(|n| {
            n.attribute("data-rv-kind") == Some("dot")
                && row(*n) == r
                && n.attribute("data-rv-event")
                    .unwrap_or_default()
                    .split_whitespace()
                    .any(|k| k == event)
        });
        let dot = found
            .next()
            .unwrap_or_else(|| panic!("missing {name} {event} at L{r}"));
        assert!(found.next().is_none());
        let glyph = dot
            .descendants()
            .find(|e| e.has_tag_name("circle"))
            .unwrap();
        centers.push(glyph.attribute("cy").unwrap().parse::<f64>().unwrap());
    }
    let runs: Vec<_> = doc
        .descendants()
        .filter(column)
        .filter(|n| {
            n.attribute("data-rv-prep") == Some("true")
                && rows.contains(&row(*n))
                && row(*n) != *rows.last().unwrap()
        })
        .collect();
    assert_eq!(runs.len(), rows.len() - 1, "{name}");
    for (i, w) in rows.windows(2).enumerate() {
        let n = *runs.iter().find(|n| row(**n) == w[0]).unwrap();
        let end = n
            .attribute("data-rv-line-end")
            .unwrap()
            .parse::<usize>()
            .unwrap();
        assert_eq!(
            end, w[1],
            "{name} has two coincident waiting strokes after L{}",
            w[1]
        );
        assert_eq!(n.attribute("data-rv-state"), Some("full_privilege_uninit"));
        for mode in ["data-tooltip-text", "data-tooltip-brief"] {
            assert!(
                n.attribute(mode)
                    .is_some_and(|txt| txt.contains("has no value yet")),
                "{name} {mode}"
            );
        }
        let legs: Vec<_> = n.descendants().filter(|e| e.has_tag_name("line")).collect();
        assert_eq!(legs.len(), 2);
        for leg in legs {
            assert_eq!(
                leg.attribute("y1").unwrap().parse::<f64>().unwrap(),
                centers[i]
            );
            assert_eq!(
                leg.attribute("y2").unwrap().parse::<f64>().unwrap(),
                centers[i + 1]
            );
            assert!(leg
                .attribute("style")
                .unwrap()
                .contains("stroke-dasharray: 4 4"));
        }
    }
}

#[test]
fn two_reference_breaks_keep_separate_waiting_intervals() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "branch_holder_1435");
    waiting_rail(&svg, "k", &[122, 124, 125]);
}

#[test]
fn moved_payload_and_empty_exit_stop_at_the_next_preparation() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "p4_loop_review");
    waiting_rail(&svg, "result", &[127, 129, 130]);
}

#[test]
fn mutually_exclusive_reborrows_do_not_double_the_dashes() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "separate_reborrows",
        r#"fn consume(x: &mut Vec<String>, y: &mut Vec<String>, flag: bool) {
    let again = &mut *x;
    let items = 'done: loop {
        if flag { break 'done vec![&mut *again]; }
        break 'done vec![&mut *y];
    };
    let mut items = items;
    items[0].push(String::new());
    again.clear();
    y.clear();
}
"#,
        false,
    );
    waiting_rail(&svg, "items", &[4, 5, 6]);
}

#[test]
fn three_exits_keep_three_preparation_dots_and_one_wait_per_gap() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "three_preparations",
        r#"fn choose(a: bool, b: bool) -> Option<String> {
    let value = loop {
        if a { break Some(String::new()); }
        if b { break None; }
        break Some(String::from("other"));
    };
    value
}
"#,
        false,
    );
    waiting_rail(&svg, "value", &[3, 4, 5, 6]);
}

#[test]
fn repeated_iterations_do_not_extend_past_the_next_break_value() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "loop_break_value",
        r#"fn find(n: usize) -> Option<usize> {
    let mut i = 0;
    let result = loop {
        if i == 100 { break None; }
        let tmp = String::from("x");
        if i == n {
            break Some(i);
        }
        drop(tmp);
        i += 1;
    };
    result
}
fn main() { let _ = find(9); }
"#,
        false,
    );
    waiting_rail(&svg, "result", &[4, 7, 11]);
}
