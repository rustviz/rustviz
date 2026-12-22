//! The origin of an owned value can precede its move into a
//! temporary. Check the displayed transfers against the MIR stores.
use super::*;
use roxmltree::Node;

fn unique<'a, 'b>(
    doc: &'a Document<'b>,
    kind: &str,
    line: &str,
    from: &str,
    to: &str,
) -> Node<'a, 'b> {
    let mut nodes = doc.descendants().filter(|n| {
        n.attribute("data-rv-kind") == Some(kind)
            && n.attribute("data-rv-line") == Some(line)
            && n.attribute("data-rv-var") == Some(from)
            && n.attribute("data-rv-to").unwrap_or_default() == to
    });
    let node = nodes
        .next()
        .unwrap_or_else(|| panic!("missing {kind} {from} to {to} at {line}"));
    assert!(
        nodes.next().is_none(),
        "duplicate {kind} {from} to {to} at {line}"
    );
    node
}

fn staged(doc: &Document<'_>, init: &str, binding: &str, line: &str, receiver: &str) {
    // MIR moves the binding into argument or tuple storage before
    // the try operand. The error edge drops that storage.
    let origin = unique(doc, "arrow", init, "String::from", binding);
    assert!(origin
        .attribute("data-rv-effect")
        .unwrap()
        .starts_with("Init@"));
    let pass = unique(doc, "arrow", line, binding, receiver);
    assert!(pass
        .attribute("data-rv-effect")
        .unwrap()
        .starts_with("Move@"));
    let slot = doc
        .descendants()
        .find(|n| {
            n.attribute("data-rv-kind") == Some("dot")
                && n.attribute("data-rv-line") == Some(line)
                && n.attribute("data-rv-var")
                    .is_some_and(|s| s.starts_with("(temporary"))
                && n.attribute("data-rv-effect").is_some_and(|s| {
                    s.contains("TempDrop@") && s.contains("Init@") && s.contains("Move@")
                })
        })
        .unwrap();
    assert!(slot.has_attribute("data-tooltip-text"));
    assert!(
        !doc.descendants()
            .any(|n| n.attribute("data-rv-line") == Some(line)
                && matches!(n.attribute("data-rv-kind"), Some("arrow" | "fn"))
                && n.attribute("data-rv-var") == Some("String::from")),
        "staging a move must not repeat its producer"
    );
}
#[test]
fn arguments_keep_their_moves_and_failure_drops() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "call_arg_before_try_1195");
    let doc = Document::parse(&svg).unwrap();
    staged(&doc, "13", "s", "14", "take");
    staged(&doc, "16", "w", "17", "put");
}
#[test]
fn tuple_staging_has_no_second_call_result() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "try_reassign_1151");
    staged(&Document::parse(&svg).unwrap(), "64", "y", "65", "pair.0");
}
#[test]
fn iterator_result_arrives_at_its_receipt() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "p4_iterator_review");
    let doc = Document::parse(&svg).unwrap();
    let slot = "(temporary 2)";
    let receipt = unique(&doc, "dot", "3", slot, "");
    assert!(receipt
        .attribute("data-rv-effect")
        .unwrap()
        .starts_with("Init@"));
    let drop = unique(&doc, "dot", "5", slot, "");
    assert_eq!(
        drop.attribute("data-rv-effect")
            .unwrap()
            .matches("TempDrop@")
            .count(),
        2
    );
    let incoming = unique(&doc, "arrow", "3", "next", slot);
    let icon = unique(&doc, "fn", "3", "next", slot);
    assert_eq!(
        incoming.attribute("data-rv-line"),
        receipt.attribute("data-rv-line")
    );
    let y = |n: Node<'_, '_>, k: &str| n.attribute(k).unwrap().parse::<f64>().unwrap();
    assert!((y(icon, "y") - y(receipt, "cy")).abs() < 10.0);
    assert!(!doc
        .descendants()
        .any(|n| n.attribute("data-rv-var") == Some("next")
            && n.attribute("data-rv-line") == Some("5")));
}
fn via_tuple(svg: &str, line: &str, source: &str, dest: &str, field: usize) {
    let doc = Document::parse(svg).unwrap();
    let moves: Vec<_> = doc
        .descendants()
        .filter(|n| {
            n.attribute("data-rv-kind") == Some("arrow")
                && n.attribute("data-rv-line") == Some(line)
                && n.attribute("data-rv-event") == Some("move")
        })
        .collect();
    let to_binding: Vec<_> = moves
        .iter()
        .filter(|n| n.attribute("data-rv-to") == Some(dest))
        .collect();
    assert_eq!(
        to_binding.len(),
        1,
        "the binding receives just the field move"
    );
    let take = to_binding[0];
    assert!(take
        .attribute("data-rv-effect")
        .unwrap()
        .ends_with(&format!(".{field}")));
    let temp = take.attribute("data-rv-var").unwrap();
    assert!(temp.starts_with("(temporary"));
    let store = unique(&doc, "arrow", line, source, temp);
    let receipt = unique(&doc, "dot", line, temp, "");
    let sites = receipt.attribute("data-rv-site").unwrap();
    let init = store.attribute("data-rv-to-site").unwrap();
    let moved = take.attribute("data-rv-from-site").unwrap();
    assert_ne!(init, moved);
    for site in [init, moved] {
        assert!(sites.split_whitespace().any(|s| s == site));
    }
}
#[test]
fn scrutinee_moves_once_into_the_binding() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "known_bugs/1736_try_call_arguments");
    via_tuple(&svg, "43", "first", "head", 0);
}
#[test]
fn tuple_literal_routes_through_the_scrutinee() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "edition2024/irrefutable_iflet_literal_981");
    for (line, name, dest) in [
        ("10", "f", "x"),
        ("23", "b", "z"),
        ("31", "h", "w"),
        ("49", "p", "r"),
    ] {
        via_tuple(&svg, line, name, dest, 0);
    }
}
#[test]
fn second_field_has_its_own_source() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "slots",
        r#"fn make() -> String { "fresh".to_owned() }
fn main() {
    let a = make();
    let b = make();
    let c = make();
    let n = [a, b, c].len();
    let x = make();
    let y = make();
    let z = make();
    let s = (y, x, z).1;
    println!("{s} {n}");
}
"#,
        false,
    );
    via_tuple(&svg, "10", "x", "s", 1);
}

#[test]
fn staging_preserves_each_row_of_a_multiline_tuple() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "rows",
        r#"fn run(left:String,right:String) {
    let value = (
        left,
        right,
        String::new(),
    ).1;
    drop(value);
}
"#,
        false,
    );
    let doc = Document::parse(&svg).unwrap();
    // The temporary receives the tuple two rows later. Only the
    // binding has a staging dot on the row of the earlier input.
    let staged = unique(&doc, "dot", "4", "value", "");
    let read = unique(&doc, "arrow", "4", "right", "value");
    assert_eq!(staged.attribute("data-rv-event"), Some("staged_init"));
    assert_eq!(
        read.attribute("data-rv-effect"),
        staged.attribute("data-rv-effect")
    );
    unique(&doc, "arrow", "6", "(temporary)", "value");
}

#[test]
fn result_and_staging_on_one_row_have_one_producer() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "one",
        r#"fn load() -> Result<String, ()> { Ok(String::new()) }
fn consume(_v: String, _other: String) {}
fn run() -> Result<(), ()> {
    let value = String::from("fresh"); consume(value, load()?);
    Ok(())
}
"#,
        false,
    );
    let doc = Document::parse(&svg).unwrap();
    unique(&doc, "arrow", "4", "String::from", "value");
    unique(&doc, "arrow", "4", "value", "consume");
    let symbols = doc.descendants().filter(|n| {
        n.attribute("data-rv-kind") == Some("fn")
            && n.attribute("data-rv-var") == Some("String::from")
            && n.attribute("data-rv-line") == Some("4")
    });
    assert_eq!(symbols.count(), 1);
}

#[test]
fn two_tuple_inputs_leave_room_for_both_heads() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "tuple_scrutinee_ref_1363");
    let doc = Document::parse(&svg).unwrap();
    let angles: Vec<_> = doc
        .descendants()
        .filter(|n| {
            n.attribute("data-rv-kind") == Some("arrow")
                && n.attribute("data-rv-line") == Some("26")
                && n.attribute("data-rv-event") == Some("move")
                && n.attribute("data-rv-to")
                    .is_some_and(|s| s.starts_with("(temporary"))
        })
        .map(|n| {
            let head = n
                .descendants()
                .find(|c| c.attribute("class") == Some("arrow-head"))
                .unwrap();
            let v: Vec<f64> = head
                .attribute("points")
                .unwrap()
                .split([',', ' '])
                .filter(|s| !s.is_empty())
                .map(|s| s.parse().unwrap())
                .collect();
            let [a, b, x, y, c, d] = v[..] else {
                panic!("expected a triangle")
            };
            (y - (b + d) / 2.).atan2(x - (a + c) / 2.)
        })
        .collect();
    let [u, v] = angles[..] else {
        panic!("two tuple inputs")
    };
    // The two 12px heads project to about 37 degrees apiece.
    assert!((u - v).cos().acos().to_degrees() > 37.);
}

#[test]
fn later_alternative_bindings_keep_their_own_row() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "or_pattern_join_review");
    let doc = Document::parse(&svg).unwrap();
    // L37 moves both inputs into the scrutinee. On L38 each arm
    // takes a different field. Neither arm binds y on L37.
    let takes = doc.descendants().filter(|n| {
        n.attribute("data-rv-kind") == Some("arrow")
            && n.attribute("data-rv-line") == Some("38")
            && n.attribute("data-rv-var") == Some("(temporary)")
            && n.attribute("data-rv-to-label") == Some("y")
    });
    assert_eq!(takes.count(), 2);
    // The absence of a binding receipt on the storage row gives
    // no duplicate to redirect. Keep the existing transfer count.
    assert!(!doc
        .descendants()
        .any(|n| n.attribute("data-rv-kind") == Some("arrow")
            && n.attribute("data-rv-line") == Some("37")
            && n.attribute("data-rv-label") == Some("b")
            && n.attribute("data-rv-to") == Some("(temporary)")));
}
