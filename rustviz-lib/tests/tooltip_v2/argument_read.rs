//! Rejection happens during argument evaluation, before activation.
//! A reservation leaves room for the read that supplies the argument.
use super::{brief_conditions::edit, render_source, replay, Document};

#[test]
fn the_outer_receiver_blocks_a_second_mutable_borrow_during_the_read() {
    let source = "fn f(mut v: Vec<usize>) {\n    v.push(v.len());\n}\n";
    edit(source, "v.len()", "{ let r = &v; r.len() }", None);
    edit(source, "v.len()", "{ v.push(1); 2 }", Some("E0499"));
    edit(source, "v.len()", "{ v = Vec::new(); 0 }", Some("E0506"));

    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), "nested_push", source, false);
    let doc = Document::parse(&svg).unwrap();
    let node = |id| {
        doc.descendants()
            .find(|n| n.attribute("data-rv-id") == Some(id))
            .unwrap()
    };
    // The viewer joins the reservation dot and the overlaid call.
    // Each physical target must still own the correct part of the text.
    let dot = node("v@L2:dot:mutable_lend+static_lend+static_reacquire+mutable_reacquire");
    let call = node("v@L2:call:pass_by_static_reference+pass_by_mutable_reference");
    for (circle, symbol) in [("cx", "x"), ("cy", "y"), ("data-hash", "data-hash")] {
        assert_eq!(dot.attribute(circle).unwrap(), call.attribute(symbol).unwrap());
    }
    for (attribute, opening, reading, activation) in [
        (
            replay::TEXT,
            "push reserves a mutable borrow of v. Until the call starts, v.len() can read v, but another mutable borrow is blocked (requires mut on v).",
            "len borrows v immutably. The immutable borrow of v ends when len returns. The len result for v goes to push.",
            "push borrows v mutably. The mutable borrow of v ends when push returns.",
        ),
        (
            replay::BRIEF,
            "push reserves a mutable borrow of v. v.len() can still read v (requires mut on v).",
            "Immutable borrow of v for len. The immutable borrow of v ends on return from len. Transfer of len’s result for v to push.",
            "Mutable borrow of v for push. The mutable borrow of v ends on return from push.",
        ),
    ] {
        let text = dot.attribute(attribute).unwrap();
        assert_eq!(text, format!("{opening} {reading}"));
        assert_eq!(call.attribute(attribute), Some(activation));
        assert!(!text.contains("only when called"));
    }
    let records = audit["records"].as_array().unwrap();
    let phases = |id| {
        records.iter().filter(|p| p["mark"] == id).collect::<Vec<_>>()
    };
    let uses = phases(dot.attribute("data-rv-id").unwrap());
    let [reserve, read, end, transfer] = uses.as_slice() else { panic!("{uses:?}") };
    assert_eq!(reserve["fact"]["kind"], "Reserve");
    assert_eq!(reserve["witness"], "Point(At(bb0[2]))");
    assert_eq!(read["fact"]["kind"], "Borrow");
    assert_eq!(read["witness"], "Point(At(bb0[5]))");
    assert_ne!(read["fact"]["loan"]["index"], reserve["fact"]["loan"]["index"]);
    assert_eq!(end["fact"]["kind"], "End");
    assert_eq!(end["fact"]["loan"], read["fact"]["loan"]);
    assert_eq!(end["witness"], "Edge(bb0[6], bb1[0])");
    assert_eq!(transfer["fact"]["kind"], "Relay");
    assert_eq!(transfer["witness"], end["witness"]);
    let phases = phases(call.attribute("data-rv-id").unwrap());
    let [activate, release] = phases.as_slice() else { panic!("{phases:?}") };
    for (role, row) in [("Activate", activate), ("End", release)] {
        assert_eq!(row["fact"]["kind"], role);
        assert_eq!(row["fact"]["loan"], reserve["fact"]["loan"]);
        assert_eq!(row["witness"], "Edge(bb1[1], bb2[0])");
    }
    assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
}

#[test]
fn a_field_copy_succeeds_during_the_reservation_but_a_write_conflicts() {
    let source = "struct S { n: usize }\nimpl S { fn set(&mut self, x: usize) { self.n = x; } }\nfn f(mut s: S) { s.set(s.n); }\n";
    edit(source, "s.n", "{ let r = &s.n; *r }", None);
    edit(source, "s.n", "{ let r = &mut s.n; *r }", Some("E0499"));
    edit(source, "s.n", "{ s.n = 2; 0 }", Some("E0506"));
    let dir = tempfile::tempdir().unwrap();
    let (_, census) = render_source(dir.path(), "copy_while_reserved", source, true);
    let records = census["records"].as_array().unwrap();
    let held = records
        .iter()
        .find(|r| r["fact"]["kind"] == "Reserve")
        .unwrap();
    assert!(held["evidence"].as_str().unwrap().contains("argument read"));
    assert_eq!(held["explain"], "set reserves a mutable borrow of s. Until the call starts, you can read s.n, but another mutable borrow is blocked (requires mut on s).");
    assert_eq!(
        held["brief"],
        "set reserves a mutable borrow of s. You can still read s.n (requires mut on s)."
    );
    assert!(records
        .iter()
        .any(|r| r["fact"]["kind"] == "Activate" && r["fact"]["loan"] == held["fact"]["loan"]));
}

#[test]
fn the_selected_path_keeps_both_the_reservation_and_the_read() {
    let src =
        "fn f(mut v: Vec<usize>, c: bool) {\n    if c {\n        v.push(v.len());\n    }\n}\n";
    edit(src, "v.len()", "{ let s = &v; s.len() }", None);
    edit(src, "v.len()", "{ v.clear(); 0 }", Some("E0499"));
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_source(dir.path(), "guarded_reservation", src, false);
    let rows = side["records"].as_array().unwrap();
    let read = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Reserve")
        .unwrap();
    assert_eq!(read["label"], "When c is true, ");
    assert_eq!(read["explain"], "When c is true, push reserves a mutable borrow of v. v.len() can read v. Another mutable borrow is blocked (requires mut on v).");
    assert_eq!(read["brief"], "When c is true, push reserves a mutable borrow of v. v.len() can still read v (requires mut on v).");
    for key in ["explain", "brief"] {
        assert!(read[key].as_str().unwrap().split_whitespace().count() <= 25);
    }
}
