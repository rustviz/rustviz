//! Check final ink and hoverable marks separately on mutually exclusive paths.
use super::{render_source, Document};
use roxmltree::Node;

fn panel(case: &str, src: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    render_source(dir.path(), case, src, false).0
}

fn mark<'a>(d: &'a Document<'a>, id: &str) -> Node<'a, 'a> {
    d.descendants()
        .find(|n| n.attribute("data-rv-id") == Some(id))
        .unwrap_or_else(|| panic!("missing {id}"))
}

fn xy(n: Node<'_, '_>, attr: &str) -> f64 {
    n.attribute(attr).unwrap().parse().unwrap()
}

fn axis(n: Node<'_, '_>) -> (f64, f64) {
    let c = n.descendants().find(|n| n.has_tag_name("circle")).unwrap();
    (xy(c, "cx"), xy(c, "cy"))
}

#[test]
fn mutually_exclusive_values() {
    // The early edge exits the block. The addition can only run on the other edge.
    let svg = panel(
        "exclusive",
        r#"struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn run(early: bool) -> u8 {
    let g = Guard(1);
    let n = 'blk: {
        let g = Guard(2);
        if early {
            break 'blk g.0;
        }
        g.0 + 1
    };
    n + g.0
}"#,
    );
    let d = Document::parse(&svg).unwrap();
    let first = mark(&d, "n@L11:dot:staged_init");
    let second = mark(&d, "n@L13:dot:staged_init");
    assert_eq!(first.attribute("data-hash"), second.attribute("data-hash"));
    let (x, y) = axis(first);
    let (z, t) = axis(second);
    assert!(t > y && (x - z).abs() > 10.);
    let rails = d
        .descendants()
        .filter(|n| {
            n.has_tag_name("line")
                && n.attribute("data-hash") == first.attribute("data-hash")
                && n.attribute("style")
                    .is_some_and(|v| v.contains("stroke-dasharray: 4 4"))
                && (xy(*n, "x1") - z).abs() < 6.
                && (xy(*n, "y1") - t).abs() < 6.
                && (xy(*n, "x2") - x).abs() < 2.
                && xy(*n, "y2") > t
        })
        .count();
    assert_eq!(rails, 2);
}

#[test]
fn assertion_failure_consumes_only_its_own_string() {
    // The error argument consumes s only on the diverging equality edge.
    for ty in ["i32", "String"] {
        let src=format!("pub fn f(a: {ty}, b: {ty}, s: String) {{\n    assert_ne!(a, b, \"{{}}\", {{ drop(s); 1 }});\n    drop(s);\n}}");
        let svg = panel("assert_ne_success", &src);
        let d = Document::parse(&svg).unwrap();
        let (x, y) = axis(mark(&d, "s@L2:dot:branch"));
        let (z, t) = axis(mark(&d, "s@L3:dot:move"));
        let fail = axis(mark(&d, "s@L2:dot:move"));
        assert!(fail.0 < x && y < fail.1 && fail.1 < t);
        let lines = d
            .descendants()
            .filter(|n| {
                n.has_tag_name("line")
                    && n.attribute("data-rv-leg")
                        .is_some_and(|v| v.ends_with(".1"))
                    && n.attribute("data-rv-state") == Some("full_privilege")
                    && xy(*n, "y1") == y
                    && xy(*n, "y2") == t
                    && (xy(*n, "x1") - x).abs() < 2.
                    && (xy(*n, "x2") - z).abs() < 2.
            })
            .count();
        assert_eq!(lines, 2);
    }
}

#[test]
fn message_bypass_receives_the_continuation() {
    // Only the failure edge constructs r. On success the move takes s directly.
    let src = r#"pub fn f(mut s: String, ok: bool) {
    assert!(ok, "bad {}", {
        let r = &mut s;
        r.clear();
        r.len()
    });
    drop(s);
}"#;
    let svg = panel("message_bypass", src);
    let d = Document::parse(&svg).unwrap();
    let (x, y) = axis(mark(&d, "s@L2:dot:branch"));
    let (z, t) = axis(mark(&d, "s@L7:dot:move"));
    let bypass = mark(&d, "s@L2-6:branch_line:full_privilege_gray#3/line");
    assert_eq!(xy(bypass, "x2"), x);
    assert!(xy(bypass, "x1") > x && xy(bypass, "y1") > y);
    assert!(d.descendants().any(|n| n.has_tag_name("line")
        && n.attribute("data-hash") == bypass.attribute("data-hash")
        && xy(n, "x1") == x
        && xy(n, "x2") == z
        && xy(n, "y1") == xy(bypass, "y2")
        && xy(n, "y2") == t));
}

#[test]
fn first_use_after_separate_reborrow_edges() {
    // The two break edges disagree on whether *again has been lent.
    // They meet at the loop exit. The later use keeps that loan live.
    let src = r#"fn consume(x: &mut Vec<String>, y: &mut Vec<String>, flag: bool) {
    let again = &mut *x;
    let pointers = 'done: loop {
        if flag { break 'done vec![&mut *again]; }
        break 'done vec![&mut *y];
    };
    let mut pointers = pointers;
    pointers[0].push(String::new());
    again.clear();
    y.clear();
}"#;
    let s = panel("break_loans", src);
    let d = Document::parse(&s).unwrap();
    let (x, y) = axis(mark(&d, "again@L4:dot:branch"));
    let (z, t) = axis(mark(&d, "again@L6:dot:branch_join"));
    assert!(x == z && y < t);
    let lend = axis(mark(&d, "again@L4:dot:mutable_lend"));
    let left = mark(&d, "again@L4-6:branch_line:revoked_privilege/line");
    let elbow = mark(&d, "again@L4-6:branch_line:revoked_privilege#2/line");
    assert!(lend.0 < x && lend.1 > y);
    assert_eq!((xy(left, "x1"), xy(left, "y1")), lend);
    assert_eq!(
        (xy(left, "x2"), xy(left, "y2")),
        (xy(elbow, "x1"), xy(elbow, "y1"))
    );
    assert_eq!((xy(elbow, "x2"), xy(elbow, "y2")), (z, t));
    let right = mark(&d, "again@L4-6:branch_line:full_privilege#2/side1");
    assert!(xy(right, "x1") > x && xy(right, "x2") > x);
    assert_eq!(xy(right, "y1"), lend.1);
    assert_eq!(xy(right, "y2"), xy(elbow, "y1"));
    mark(&d, "again@L6-8:line:revoked_privilege");
    mark(&d, "again@L8:dot:mutable_reacquire");
    mark(&d, "again@L8-9:line:full_privilege");
    assert!(mark(&d, "again@L4-6:branch_line:revoked_privilege")
        .attribute("data-tooltip-text")
        .unwrap()
        .contains("can’t use *again through again"));
    let (trunk, _) = axis(mark(&d, "y@L5:dot:mutable_lend"));
    let bypass = mark(&d, "y@L4-6:branch_line:full_privilege#2")
        .descendants()
        .find(|n| n.has_tag_name("line") && n.attribute("class") == Some("solid"))
        .unwrap();
    assert!(xy(bypass, "x1") < trunk && xy(bypass, "x2") < trunk);
}

#[test]
fn reborrow_jump_and_reference_bracket_are_separate() {
    // The break can pass either reborrow to take. The references
    // remain live until that call, and each keeps its own bracket.
    let svg = panel(
        "call_breaks",
        include_str!("../../../rustviz-plugin/tests/joined_call_histories_1884.rs"),
    );
    let d = Document::parse(&svg).unwrap();
    for name in ["ra@b5_p0@L12-15", "rb@b5_p0@L13-15"] {
        let id = format!("{name}:branch_line:revoked_privilege");
        let line = |id: &str| {
            mark(&d, id)
                .descendants()
                .find(|x| x.has_tag_name("line") && x.attribute("class") == Some("lent"))
                .unwrap()
        };
        let entry = line(&id);
        let jump = line(&format!("{id}#2"));
        let exit = line(&format!("{id}#3"));
        assert!(xy(jump, "x1") < xy(entry, "x1"));
        for (a, b) in [(entry, jump), (jump, exit)] {
            assert_eq!((xy(a, "x2"), xy(a, "y2")), (xy(b, "x1"), xy(b, "y1")));
        }
    }
}

#[test]
fn both_loans_end_after_their_respective_inputs() {
    let s = panel(
        "conditional_end",
        include_str!("../../../rustviz-plugin/tests/straight_display_windows_1966.rs"),
    );
    let d = Document::parse(&s).unwrap();
    let joins = d
        .descendants()
        .filter(|n| {
            n.attribute("data-rv-line") == Some("145")
                && n.attribute("data-rv-event") == Some("branch_join")
                && n.attribute("data-tooltip-text").is_some_and(|t| {
                    t.contains("stops tracking a possible immutable borrow of the first field")
                })
        })
        .collect::<Vec<_>>();
    assert_eq!(joins.len(), 2);
    assert_ne!(
        joins[0].attribute("data-hash"),
        joins[1].attribute("data-hash")
    );
    for join in joins {
        assert!(!d
            .descendants()
            .any(|n| n.attribute("data-rv-line") == Some("141")
                && n.attribute("data-hash") == join.attribute("data-hash")
                && n.attribute("data-tooltip-text")
                    .is_some_and(|t| t.contains("stops tracking"))));
    }
}
#[test]
fn loop_assignment_has_a_continuous_solid_elbow() {
    // After item = Some(payload), the next test can read item.
    // Its solid leg goes to the latch, separate from the dashed break.
    let s = panel(
        "assignment_elbow",
        include_str!("../../../rustviz-plugin/tests/p4_loop_continuation.rs"),
    );
    let d = Document::parse(&s).unwrap();
    let a = mark(&d, "item@b5_p0@L18-19:branch_line:full_privilege/line");
    let b = mark(&d, "item@b5_p0@L18-19:branch_line:full_privilege#2/line");
    let end = (xy(a, "x2"), xy(a, "y2"));
    assert_eq!(end, (xy(b, "x1"), xy(b, "y1")));
    assert_eq!(xy(a, "x1"), end.0);
    assert!(xy(b, "x2") > end.0);
    for n in [a, b] {
        assert!(n
            .attribute("style")
            .unwrap()
            .contains("stroke-dasharray: none"));
    }
    assert!(d.descendants().any(|n| n.has_tag_name("line")
        && n.attribute("data-hash") == a.attribute("data-hash")
        && n.attribute("class") == Some("solid")
        && n.attribute("style")
            .is_some_and(|s| s.contains("stroke-linecap: round"))
        && (xy(n, "x1"), xy(n, "y1")) == end
        && (xy(n, "x2"), xy(n, "y2")) == end));
}
