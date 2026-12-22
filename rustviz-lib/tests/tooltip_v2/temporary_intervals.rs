//! Check the final pointer target and both readings, then check the proof
//! against a separate rustc -Zdump-mir=nll run on the same source.
use super::{render_source, replay, Document, Value};

fn example(name: &str, src: &str) -> (String, Vec<Value>) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, log) = render_source(dir.path(), name, src, false);
    (svg, log["records"].as_array().unwrap().clone())
}

fn shown<'a>(svg: &str, rows: &'a [Value], mark: &str, fact: &str) -> &'a Value {
    let mut matches = rows
        .iter()
        .filter(|r| r["panel"] == "timeline" && r["mark"] == mark && r["fact"]["kind"] == fact);
    let r = matches
        .next()
        .unwrap_or_else(|| panic!("missing {fact} on {mark}"));
    assert!(matches.next().is_none(), "ambiguous {fact} on {mark}");
    let doc = Document::parse(svg).unwrap();
    let mut targets = doc
        .descendants()
        .filter(|n| n.attribute("data-rv-id") == Some(mark));
    let node = targets.next().unwrap();
    assert!(targets.next().is_none());
    assert!(node
        .attribute("class")
        .unwrap()
        .split_whitespace()
        .any(|c| c == "tooltip-trigger"));
    for (attr, key, range) in [
        (replay::TEXT, "explain", "range"),
        (replay::BRIEF, "brief", "brief_range"),
    ] {
        let tip = node.attribute(attr).unwrap();
        let start = r[range][0].as_u64().unwrap() as usize;
        let end = r[range][1].as_u64().unwrap() as usize;
        assert_eq!(&tip[start..end], r[key].as_str().unwrap(), "{mark}");
        // A ? target also reports the residual. Require that whole
        // clause in the final reading after the receiver and transfer.
        if fact == "Relay" {
            assert!(tip[end..].starts_with(" If the option is None, ? returns None"));
        } else {
            assert_eq!(tip, r[key].as_str().unwrap(), "{mark}");
        }
    }
    r
}

fn receipt<'a>(svg: &str, rows: &'a [Value], mark: &str) -> &'a Value {
    let r = shown(svg, rows, mark, "Result");
    assert_eq!(r["fact"]["via"], "Temporary");
    r
}

#[test]
fn two_temporary_arguments_on_one_row() {
    // bb0[4] makes _4, bb1[5] makes _7. The first input is _2,
    // reborrowed from _3 = &_4. Only the second, _5 = &mut (*_6),
    // reserves a mutable reborrow (bw2) and activates it at compare.
    let (svg, rows) = example(
        "siblings",
        r#"fn compare(_: &String, _: &mut String) {}
fn main() {
    compare(&String::from("a"), &mut String::from("b"));
}
"#,
    );
    let left = receipt(&svg, &rows, "String::from>(temporary)@L3:arrow:move");
    let right = receipt(&svg, &rows, "String::from>(temporary_2)@L3:arrow:move");
    for (r, local, issue, slot, kind, how) in [
        (left, 4, "bb1[0]", 1, "an immutable", "immutably"),
        (right, 7, "bb2[0]", 2, "a mutable", "mutably"),
    ] {
        assert_eq!(r["explain"], format!("This temporary receives the value returned by String::from. compare receives {kind} reference to this temporary. This borrow ends when compare returns."));
        assert_eq!(r["brief"], format!("This temporary holds String::from’s result. compare borrows it {how} for the call."));
        let h = &r["interval"];
        assert_eq!(h["loan"]["source"]["id"]["local"], local);
        assert_eq!(h["issue"], issue);
        assert_eq!(h["limit"]["Argument"]["argument"], slot);
        assert_eq!(h["from"], "bb2[2]");
        assert_eq!(h["to"], "bb3[0]");
    }
    assert!(left["interval"]["limit"]["Argument"]["index"].is_null());
    assert_eq!(right["interval"]["limit"]["Argument"]["index"], 2);
    assert_eq!(right["interval"]["limit"]["Argument"]["call"], "bb2[2]");
}

#[test]
fn returned_input_does_not_end_with_its_sibling() {
    // bw0 in '?4 is still live at inspect, bb3[3]. Only bw1 in '?8
    // stops at pass's return, bb2[2] -> bb3[0], before either drop.
    let (svg, rows) = example(
        "escapes",
        r#"fn pass<'a>(a: &'a String, _: &String) -> &'a String { a }
fn inspect(_: &String) {}
fn main() {
    inspect(pass(&String::from("a"), &String::from("b")));
}
"#,
    );
    let a = receipt(&svg, &rows, "String::from>(temporary)@L4:arrow:move");
    let b = receipt(&svg, &rows, "String::from>(temporary_2)@L4:arrow:move");
    assert!(!a["explain"]
        .as_str()
        .unwrap()
        .contains("ends when pass returns"));
    assert!(!a["brief"].as_str().unwrap().contains("for the call"));
    assert_ne!(a["interval"]["to"], "bb3[0]");
    assert!(b["explain"]
        .as_str()
        .unwrap()
        .ends_with("This borrow ends when pass returns."));
    assert!(b["brief"]
        .as_str()
        .unwrap()
        .ends_with("pass borrows it immutably for the call."));
    assert_eq!(b["interval"]["loan"]["index"], 1);
    assert_eq!(b["interval"]["from"], "bb2[2]");
    assert_eq!(b["interval"]["to"], "bb3[0]");
}

#[test]
fn iteration_and_exit_uses_stay_in_their_own_lanes() {
    // The Some edge of bb4 goes to bb7, which makes _16. Only the
    // exhausted loop reaches bb13 and produces _21. Same two callees.
    let (svg, rows) = example(
        "lane",
        r#"fn take(_: &String, _: i32) {}
fn use_each() {
    for n in [0, 1] {
        take(&String::new(), n);
    }
    take(&String::new(), 2);
}
"#,
    );
    let body = receipt(&svg, &rows, "String::new>(temporary_2)@L4:arrow:move");
    let exit = receipt(&svg, &rows, "String::new>(temporary_3)@L6:arrow:move");
    for key in ["explain", "brief"] {
        assert!(body[key].as_str().unwrap().starts_with("On each pass, "));
        assert!(!exit[key].as_str().unwrap().contains("each pass"));
    }
    for (r, choice, issue, end) in [
        (body, "Some", "bb9[0]", "bb10[0]"),
        (exit, "None", "bb14[0]", "bb15[0]"),
    ] {
        assert_eq!(r["cue"]["Enum"]["choice"]["Next"], choice);
        assert_eq!(r["interval"]["issue"], issue);
        assert_eq!(r["interval"]["to"], end);
        assert!(r["explain"]
            .as_str()
            .unwrap()
            .ends_with("This borrow ends when take returns."));
        assert!(r["brief"]
            .as_str()
            .unwrap()
            .ends_with("take borrows it immutably for the call."));
    }
}

#[test]
fn later_argument_can_skip_the_call() {
    // bw1 at bb4[0] exits on both bb4[5] -> bb5[0] (return while
    // evaluating input two) and bb6[2] -> bb7[0] (the call returns).
    // The earlier call has just the single normal cut at bb2[0].
    let (svg, rows) = example(
        "split",
        r#"fn send(_: &String, _: u8) {}
fn example(flag: bool) {
    send(&String::new(), 1);
    send(&String::new(), if flag { return } else { 2 });
}
"#,
    );
    let first = receipt(&svg, &rows, "String::new>(temporary)@L3:arrow:move");
    let split = receipt(&svg, &rows, "String::new>(temporary_2)@L4:arrow:move");
    assert_eq!(first["interval"]["to"], "bb2[0]");
    assert!(first["explain"]
        .as_str()
        .unwrap()
        .ends_with("This borrow ends when send returns."));
    assert!(first["brief"]
        .as_str()
        .unwrap()
        .ends_with("send borrows it immutably for the call."));
    assert!(split["interval"]["limit"]["Argument"].is_null());
    for key in ["explain", "brief"] {
        assert!(!split[key].as_str().unwrap().contains("send"));
    }
}

mod iterators {
    use super::{example, shown, Value};

    fn loan(r: &Value, verb: &str, ty: &str, index: u32, reserve: &str, activate: &str, end: &str) {
        let intro = format!("{verb} borrows the {ty} iterator mutably until it returns.");
        for key in ["explain", "brief"] {
            assert!(r[key].as_str().unwrap().starts_with(&intro), "{}", r[key]);
        }
        let h = &r["interval"];
        assert_eq!(h["loan"]["index"], index);
        assert_eq!(h["loan"]["kind"], "Mutable");
        assert_eq!(h["issue"], reserve);
        assert_eq!(h["from"], activate);
        assert_eq!(h["to"], end);
        assert_eq!(h["limit"]["Receiver"]["method"], verb);
        assert_eq!(h["limit"]["Receiver"]["on"]["Iterator"]["ty"], ty);
    }

    #[test]
    fn whole_return_distinguishes_inherent_next() {
        // Identically named methods, each with a two-phase borrow.
        // Only the call producing _0 in lead is Iterator::next.
        let (svg, rows) = example(
            "plain",
            r#"struct Counter;
impl Counter {
    fn next(&mut self) -> Option<char> { None }
}
fn counter() -> Counter { Counter }
fn lead(s: &str) -> Option<char> {
    s.chars().next()
}
fn lookalike() -> Option<char> {
    counter().next()
}
"#,
        );
        let a = shown(&svg, &rows, "next>caller@L7:arrow:copy", "Result");
        let b = shown(&svg, &rows, "next>caller@L10:arrow:copy", "Result");
        loan(a, "next", "Chars", 0, "bb1[0]", "bb1[2]", "bb2[0]");
        assert!(a["brief"]
            .as_str()
            .unwrap()
            .ends_with("next’s result is returned."));
        assert!(b["interval"].is_null());
        for key in ["brief", "explain"] {
            assert!(!b[key].as_str().unwrap().contains("iterator"));
        }
    }

    #[test]
    fn question_mark_uses_the_result_after_the_receiver_cut() {
        // The iterator loan is gone at bb2[0]. At bb2[1] only the
        // Option is passed to Try::branch, prior to either choice.
        let (svg, rows) = example(
            "maybe",
            r#"fn letter(s: &str) -> Option<u32> {
    let c = s.chars().next()?;
    Some(c as u32)
}
"#,
        );
        let r = shown(&svg, &rows, "next>c@L2:fn:copy", "Relay");
        loan(r, "next", "Chars", 0, "bb1[0]", "bb1[2]", "bb2[0]");
        assert!(r["explain"]
            .as_str()
            .unwrap()
            .ends_with("The result of next goes to the ? operator."));
        assert!(r["brief"]
            .as_str()
            .unwrap()
            .ends_with("Transfer of next’s result to the ? operator."));
    }

    #[test]
    fn distinct_receivers_on_a_common_row() {
        // bw0 borrows _5 to deliver _3. bw1 borrows _9 for _7.
        let (svg, rows) = example(
            "two",
            r#"fn first_pair(a: &str, b: &str) -> (Option<char>, Option<char>) {
    let left = a.chars().next(); let right = b.chars().next();
    (left, right)
}
"#,
        );
        let l = shown(&svg, &rows, "next>left@L2:arrow:copy", "Result");
        let r = shown(&svg, &rows, "next>right@L2:arrow:copy", "Result");
        loan(l, "next", "Chars", 0, "bb1[0]", "bb1[2]", "bb2[0]");
        loan(r, "next", "Chars", 1, "bb3[0]", "bb3[2]", "bb4[0]");
        assert_eq!(l["interval"]["loan"]["source"]["id"]["local"], 5);
        assert_eq!(r["interval"]["loan"]["source"]["id"]["local"], 9);
    }

    #[test]
    fn a_named_iterator_keeps_its_own_explanation() {
        let (svg, rows) = example(
            "kept",
            r#"fn detached(s: &str) -> Option<char> {
    let mut chars = s.chars();
    let first = chars.next();
    let second = s.chars().next();
    first.or(second)
}
"#,
        );
        let named = shown(&svg, &rows, "next>first@L3:arrow:copy", "Result");
        let temp = shown(&svg, &rows, "next>second@L4:arrow:copy", "Result");
        assert!(named["interval"].is_null());
        loan(temp, "next", "Chars", 1, "bb3[0]", "bb3[2]", "bb4[0]");
    }

    #[test]
    fn nth_returns_before_the_outer_method() {
        // bw1 on the iterator expires at bb2[0]. The slice loan
        // bw0 is still live across unwrap at bb2[1].
        let (svg, rows) = example(
            "slice",
            r#"fn sample(s: &mut [String]) -> &mut String {
    let r = s.iter_mut().nth(1).unwrap();
    r
}
"#,
        );
        let r = shown(&svg, &rows, "unwrap>r@L2:arrow:move", "Result");
        loan(r, "nth", "IterMut", 1, "bb1[0]", "bb1[2]", "bb2[0]");
        for key in ["brief", "explain"] {
            let tip = r[key].as_str().unwrap();
            assert!(tip.contains("nth’s result") && tip.contains("unwrap"));
            assert!(!tip.contains("unwrap borrows"));
        }
    }

    #[test]
    fn closure_operand_is_distinct_from_the_iterator() {
        // position consumes a closure capturing &n (bw1). The
        // reservation for the receiver is bw0, activated at bb1[7].
        let (svg, rows) = example(
            "search",
            r#"fn seek(s: &[i32], n: i32) -> Option<usize> {
    let i = s.iter().position(|k| *k == n)?;
    Some(i)
}
fn find_one(s: &[i32]) -> Option<&i32> {
    s.iter().find(|k| **k > 0)
}
"#,
        );
        let pos = shown(&svg, &rows, "position>i@L2:fn:copy", "Relay");
        let find = shown(&svg, &rows, "find>caller@L6:arrow:copy", "Result");
        loan(pos, "position", "Iter", 0, "bb1[0]", "bb1[7]", "bb2[0]");
        loan(find, "find", "Iter", 0, "bb1[0]", "bb1[4]", "bb2[0]");
    }

    #[test]
    fn closure_body_can_span_rows_but_a_later_input_can_skip_the_call() {
        // In find_one the closure is a separate body. The iterator
        // borrow has just one normal exit, on find's return. In skip
        // bw0 can also expire at bb1[5] -> bb2[0], before activation.
        let (svg, rows) = example(
            "multiline",
            r#"fn find_one(s: &[i32], min: i32) -> Option<&i32> {
    let found = s.iter().find(|k| {
        let value = **k;
        value >= min
    });
    found
}
fn skip(s: &[i32], stop: bool) -> Option<&i32> {
    s.iter().nth(if stop { return None } else { 1 })
}
"#,
        );
        let found = shown(&svg, &rows, "find>found@L5:arrow:copy", "Result");
        let skipped = shown(&svg, &rows, "nth>caller@L9:arrow:copy", "Result");
        loan(found, "find", "Iter", 0, "bb1[0]", "bb1[7]", "bb2[0]");
        assert!(skipped["interval"].is_null());
        for key in ["brief", "explain"] {
            assert!(!skipped[key].as_str().unwrap().contains("iterator mutably"));
        }
    }
}

mod aggregates {
    use super::*;

    // These dots also carry the destructor. Check both readings in
    // full so a borrow can neither replace nor follow the drop.
    fn dot<'a>(svg: &str, rows: &'a [Value], mark: &str, text: &str, brief: &str) -> &'a Value {
        let mut selected = rows.iter().filter(|p| {
            p["panel"] == "timeline"
                && p["mark"] == mark
                && p["fact"]["kind"] == "Store"
                && p["fact"]["origin"]["Aggregate"].is_object()
        });
        let p = selected
            .next()
            .unwrap_or_else(|| panic!("no receipt at {mark}"));
        assert!(selected.next().is_none());
        let doc = Document::parse(svg).unwrap();
        let mut targets = doc
            .descendants()
            .filter(|n| n.attribute("data-rv-id") == Some(mark));
        let target = targets.next().unwrap();
        assert!(targets.next().is_none());
        assert_eq!(
            target.attribute(replay::TEXT).unwrap(),
            format!("{text} Rust drops this temporary here.")
        );
        assert_eq!(
            target.attribute(replay::BRIEF).unwrap(),
            format!("{brief} This temporary dropped.")
        );
        p
    }

    const TUPLE: &str = "This temporary now holds a tuple with 2 fields.";
    const TUPLE_BRIEF: &str = "This temporary holds a tuple (2 fields).";
    const ARRAY: &str = "This temporary now holds an array with 2 elements.";
    const ARRAY_BRIEF: &str = "This temporary holds an array (2 elements).";

    #[test]
    fn tuple_construction_before_the_call_and_drop_afterwards() {
        // bb2[0] constructs _4. Its bw0 starts after the moves out
        // of _5 and _6, and ends at bb5[0], before drop(_4).
        let (svg, rows) = example(
            "tuple",
            r#"fn look(_: &(String, String)) {}
fn main() {
    look(&(String::new(), String::new()));
}
"#,
        );
        let r = dot(&svg, &rows, "(temporary)@L3:dot:acquire+temporary_drop",
            &format!("{TUPLE} look receives an immutable reference to this temporary. This borrow ends when look returns."),
            &format!("{TUPLE_BRIEF} look borrows it immutably for the call."));
        assert_eq!(r["witness"], "Point(At(bb2[0]))");
        let h = &r["interval"];
        assert_eq!(h["issue"], "bb4[1]");
        assert_eq!(h["limit"]["Argument"]["producer"], "bb2[0]");
        assert_eq!(h["from"], "bb4[3]");
        assert_eq!(h["to"], "bb5[0]");
    }

    #[test]
    fn different_tuple_loans_on_the_same_row() {
        // Distinct constructors bb2[0] and bb6[0], bw0 and bw1.
        // Only the second reference has bw2 activated at bb8[3].
        let (svg, rows) = example(
            "both_tuples",
            r#"fn look(_: &(String, String), _: &mut (String, String)) {}
fn main() {
    look(&(String::new(), String::new()), &mut (String::new(), String::new()));
}
"#,
        );
        let a = dot(&svg, &rows, "(temporary)@L3:dot:acquire+temporary_drop",
            &format!("{TUPLE} look receives an immutable reference to this temporary. This borrow ends when look returns."),
            &format!("{TUPLE_BRIEF} look borrows it immutably for the call."));
        let b = dot(&svg, &rows, "(temporary_2)@L3:dot:acquire+temporary_drop",
            &format!("{TUPLE} look receives a mutable reference to this temporary. This borrow ends when look returns."),
            &format!("{TUPLE_BRIEF} look borrows it mutably for the call."));
        for (row, issuer, local, position) in [(a, "bb4[1]", 4, 1), (b, "bb8[1]", 9, 2)] {
            let h = &row["interval"];
            assert_eq!(h["issue"], issuer);
            assert_eq!(h["loan"]["source"]["id"]["local"], local);
            assert_eq!(h["limit"]["Argument"]["argument"], position);
            assert_eq!(h["from"], "bb8[3]");
            assert_eq!(h["to"], "bb9[0]");
        }
        assert!(a["interval"]["limit"]["Argument"]["index"].is_null());
        assert_eq!(b["interval"]["limit"]["Argument"]["index"], 2);
    }

    #[test]
    fn returned_field_keeps_its_tuple_borrowed() {
        // bw0 in '?2 includes look at bb9[3]. Only bw1 in '?4
        // disappears on first's return to bb9[0].
        let (svg, rows) = example(
            "field_reference",
            r#"fn first<'a>(pair: &'a (String, String), _: &(String, String)) -> &'a String { &pair.0 }
fn look(_: &String) {}
fn main() {
    look(first(&(String::new(), String::new()), &(String::new(), String::new())));
}
"#,
        );
        let held = dot(
            &svg,
            &rows,
            "(temporary)@L4:dot:acquire+temporary_drop",
            TUPLE,
            TUPLE_BRIEF,
        );
        assert!(held["interval"].is_null());
        let short = dot(&svg, &rows, "(temporary_2)@L4:dot:acquire+temporary_drop",
            &format!("{TUPLE} first receives an immutable reference to this temporary. This borrow ends when first returns."),
            &format!("{TUPLE_BRIEF} first borrows it immutably for the call."));
        assert_eq!(short["interval"]["issue"], "bb8[1]");
        assert_eq!(short["interval"]["to"], "bb9[0]");
    }

    fn length<'a>(svg: &str, rows: &'a [Value], mark: &str) -> &'a Value {
        dot(
            svg,
            rows,
            mark,
            &format!("{ARRAY} len borrows this temporary immutably until the call returns."),
            &format!("{ARRAY_BRIEF} len borrows it immutably for the call."),
        )
    }

    #[test]
    fn array_is_borrowed_through_the_unsizing_coercion() {
        // bw0 borrows _5 as _4 in bb0[8]. The call takes _3, a
        // slice of that same array, after two drop terminators.
        let (svg, rows) = example(
            "array",
            r#"fn run(a: String, b: String) -> usize {
    [a, b].len()
}
fn main() {}
"#,
        );
        let r = length(&svg, &rows, "(temporary)@L2:dot:acquire+temporary_drop");
        let h = &r["interval"];
        assert_eq!(h["issue"], "bb0[8]");
        assert_eq!(h["loan"]["source"]["id"]["local"], 5);
        assert_eq!(h["limit"]["Receiver"]["on"]["Slice"]["coercion"], "bb0[9]");
        assert_eq!(h["limit"]["Receiver"]["receiver"]["local"], 3);
        assert_eq!(h["from"], "bb2[2]");
        assert_eq!(h["to"], "bb3[0]");
    }

    #[test]
    fn using_the_item_after_first_keeps_the_array_borrowed() {
        // first returns to bb7. The borrow of _17 continues into
        // unwrap, unlike the loan used directly by len.
        let (svg, rows) = example(
            "kept",
            r#"fn entries(a: String, b: String, c: String, d: String) {
    let _ = [a, b].len();
    let _ = [c, d].first().unwrap().len();
}
fn main() {}
"#,
        );
        let kept = dot(
            &svg,
            &rows,
            "(temporary_2)@L3:dot:acquire+temporary_drop",
            ARRAY,
            ARRAY_BRIEF,
        );
        assert!(kept["interval"].is_null());
        let short = length(&svg, &rows, "(temporary)@L2:dot:acquire+temporary_drop");
        assert_eq!(short["interval"]["issue"], "bb0[9]");
        assert_eq!(short["interval"]["to"], "bb3[0]");
    }

    #[test]
    fn preserve_element_receipts_before_the_call() {
        // bb2[0] supplies two explicit element receipts on this dot.
        // An interval appended to the whole creation would come
        // before those receipts, even though bw0 starts at bb2[1].
        let (svg, rows) = example(
            "elements",
            r#"fn make() -> String { String::new() }
fn entries(a: String, b: String) {
    let _ = [make(), make()].len();
    let _ = [a, b].len();
}
fn main() {}
"#,
        );
        // The borrowing clause belongs after both receipts and
        // before cleanup, never on the aggregate creation itself.
        let fields = dot(&svg, &rows, "(temporary)@L3:dot:acquire+temporary_drop",
            &format!("{ARRAY} element 0 of this temporary now owns a String moved from make’s result. element 1 of this temporary now owns a String moved from make’s result. len borrows this temporary immutably until the call returns."),
            &format!("{ARRAY_BRIEF} element 0 of this temporary gets a String from make (moved). element 1 of this temporary gets a String from make (moved). len borrows this temporary immutably for the call."));
        assert!(fields["interval"].is_null());
        let short = length(&svg, &rows, "(temporary_2)@L4:dot:acquire+temporary_drop");
        assert_eq!(short["interval"]["issue"], "bb6[11]");
        assert_eq!(short["interval"]["to"], "bb9[0]");
    }
}

mod payloads {
    use super::*;

    // Read the exact clause on the pattern binding, followed by the
    // original last-use and scope information on the same mark.
    fn binding<'a>(svg: &str, rows: &'a [Value], mark: &str) -> &'a Value {
        let mut selected = rows.iter().filter(|p| {
            p["panel"] == "timeline" && p["mark"] == mark && p["fact"]["kind"] == "Store"
        });
        let p = selected
            .next()
            .unwrap_or_else(|| panic!("missing binding {mark}"));
        assert!(selected.next().is_none());
        let doc = Document::parse(svg).unwrap();
        let mut targets = doc
            .descendants()
            .filter(|n| n.attribute("data-rv-id") == Some(mark));
        let target = targets.next().unwrap();
        assert!(targets.next().is_none());
        for (key, attr, rest, last) in [
            (
                "explain",
                replay::TEXT,
                "goes out of scope.",
                "last direct use",
            ),
            ("brief", replay::BRIEF, "leaves scope.", "direct use"),
        ] {
            let words = target.attribute(attr).unwrap();
            let tail = words.strip_prefix(p[key].as_str().unwrap()).unwrap();
            assert!(tail.contains(last) && tail.ends_with(rest), "{tail}");
        }
        p
    }

    fn through_print(
        row: &Value,
        holder: &str,
        root: &str,
        arm: &str,
        issue: &str,
        from: &str,
        to: &str,
    ) {
        let expected = format!("In the {arm} arm, {holder} holds an immutable reference to the String in {root}’s Some variant. That borrow ends when the call in println! returns.");
        assert_eq!(row["explain"], expected);
        assert_eq!(row["brief"], expected);
        let h = &row["interval"];
        assert_eq!(h["issue"], issue);
        assert_eq!(h["from"], from);
        assert_eq!(h["to"], to);
        assert!(h["loan"]["index"].is_null());
        assert_eq!(h["loan"]["receiver"]["name"], holder);
        assert_eq!(h["limit"]["Payload"]["root"]["name"], root);
        assert_eq!(h["limit"]["Payload"]["variant"], "Some");
    }

    #[test]
    fn copied_reference_outlives_the_binding_in_its_arm() {
        // _6 is copied into _3 only on the Some edge. Rustc includes
        // the first _print in the region, but neither bb8 nor the
        // second _print, which takes the original option.
        let (svg, rows) = example(
            "selected_copy",
            r#"fn write(text: Option<String>, other: String) {
    let r = match &text {
        Some(x) => x,
        None => &other,
    };
    println!("{}", r);
    println!("{:?}", text);
}
fn main() {}
"#,
        );
        let x = binding(
            &svg,
            &rows,
            "x@L3:dot:acquire+duplicate+hold_end+ref_go_out_of_scope",
        );
        assert_eq!(x["arm"], "bb0[5] -> bb2[0]");
        through_print(x, "x", "text", "Some", "bb4[1]", "bb7[4]", "bb8[0]");
        assert_eq!(x["interval"]["limit"]["Payload"]["borrow"], "bb0[2]");
        assert_ne!(x["interval"]["from"], "bb10[4]");
    }

    #[test]
    fn a_second_borrow_on_the_binding_must_keep_its_own_start() {
        // write reborrows *_20 at bb7[2] before the match completes.
        // read instead copies _6 into _3. Only the latter binding can
        // describe its interval without separating two starts.
        let (svg, rows) = example(
            "reassigned",
            r#"fn write(text: Option<String>, other: String) {
    let mut r = &other;
    println!("{}", r);
    r = match &text { Some(x) => x, None => &other };
    println!("{}", r);
}
fn read(item: Option<String>, alt: String) {
    let r = match &item { Some(y) => y, None => &alt };
    println!("{}", r);
}
fn main() {}
"#,
        );
        let x = binding(
            &svg,
            &rows,
            "x@L4:dot:static_borrow+acquire+static_lend+hold_end+ref_go_out_of_scope",
        );
        assert!(x["interval"].is_null());
        let doc = Document::parse(&svg).unwrap();
        let dot = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == x["mark"].as_str())
            .unwrap();
        assert!(dot.attribute(replay::TEXT).unwrap().starts_with(
            "In the Some arm, x now holds an immutable reference. In the Some arm, the immutable borrow of *x starts here."
        ));
        assert!(dot.attribute(replay::BRIEF).unwrap().starts_with(
            "In the Some arm, x gets an immutable reference. In the Some arm, *x borrowed (immutable)."
        ));
        let y = binding(
            &svg,
            &rows,
            "y@L8:dot:static_borrow+acquire+duplicate+hold_end+ref_go_out_of_scope",
        );
        through_print(y, "y", "item", "Some", "bb4[1]", "bb7[4]", "bb8[0]");
    }

    #[test]
    fn if_let_only_visits_the_payload_on_success() {
        // The else path bb4 joins at bb5 without issuing _7.
        let (svg, rows) = example(
            "selected_if",
            r#"fn write(o: Option<String>) {
    let f = String::new();
    let mut t = &f;
    if let Some(x) = &o { t = x; }
    println!("{}", t);
}
fn main() {}
"#,
        );
        let x = binding(
            &svg,
            &rows,
            "x@L4:dot:static_borrow+acquire+static_lend+hold_end+ref_go_out_of_scope",
        );
        assert_eq!(x["arm"], "bb1[9] -> bb2[0]");
        through_print(x, "x", "o", "Some", "bb3[1]", "bb7[4]", "bb8[0]");
    }

    #[test]
    fn another_test_in_the_selected_arm_can_skip_the_copy() {
        // The first reborrow has a separate end if decide is false.
        // Both alternatives after the second match reach the same
        // print, with a reference to text only on the Some path.
        let (svg, rows) = example(
            "split",
            r#"fn write(text: Option<String>, other: String, decide: bool) {
    let r = match &text {
        Some(x) => if decide { x } else { &other },
        None => &other,
    };
    println!("{}", r);
    let last = match &text { Some(y) => y, None => &other };
    println!("{}", last);
}
fn main() {}
"#,
        );
        let x = binding(
            &svg,
            &rows,
            "x@L3:dot:acquire+duplicate+hold_end+ref_go_out_of_scope",
        );
        assert!(x["interval"].is_null());
        let y = binding(
            &svg,
            &rows,
            "y@L7:dot:static_borrow+acquire+duplicate+hold_end+ref_go_out_of_scope",
        );
        through_print(y, "y", "text", "Some(y)", "bb15[1]", "bb18[4]", "bb19[0]");
    }

    #[test]
    fn two_later_prints_need_a_more_precise_end_label() {
        // The borrow through b is still live at bb16[0]. A single
        // unqualified println! would not distinguish the two calls.
        let (svg, rows) = example(
            "repeated",
            r#"fn write(a: Option<String>, b: Option<String>, other: String) {
    let r = match &a { Some(x) => x, None => &other };
    println!("{}", r);
    let s = match &b { Some(y) => y, None => &other };
    println!("{}", s);
    println!("{}", s);
}
fn main() {}
"#,
        );
        let y = binding(
            &svg,
            &rows,
            "y@L4:dot:static_borrow+acquire+duplicate+hold_end+ref_go_out_of_scope",
        );
        assert!(y["interval"].is_null());
        let x = binding(
            &svg,
            &rows,
            "x@L2:dot:static_borrow+acquire+duplicate+hold_end+ref_go_out_of_scope",
        );
        through_print(x, "x", "a", "Some", "bb4[1]", "bb7[4]", "bb8[0]");
    }
}

mod arms_and_async_code {
    use super::*;

    fn ordinary(svg: &str, rows: &[Value]) {
        let r = receipt(svg, rows, "String::new>(temporary)@L3:arrow:move");
        assert_eq!(r["interval"]["issue"], "bb1[0]");
        assert_eq!(r["interval"]["from"], "bb1[2]");
        assert_eq!(r["interval"]["to"], "bb2[0]");
        assert_eq!(r["explain"],"This temporary receives the value returned by String::new. send receives an immutable reference to this temporary. This borrow ends when send returns.");
        assert_eq!(
            r["brief"],
            "This temporary holds String::new’s result. send borrows it immutably for the call."
        );
    }

    /// The two bodies' calls are at the same MIR locations. The fn's keep their
    /// receipts; the async body's have no mark at all.
    fn only_outside(name: &str, src: &str, inside: &[usize]) {
        let (svg, rows) = example(name, src);
        ordinary(&svg, &rows);
        let doc = Document::parse(&svg).unwrap();
        for line in inside {
            let line = line.to_string();
            assert!(!doc.descendants().any(|n| n.attribute("data-rv-line") == Some(&line)), "{name}: line {line}");
        }
    }

    #[test]
    fn calls_in_an_async_fn_have_no_receipts() {
        only_outside(
            "poll_arguments",
            r#"fn send(_: &String, _: i32) {}
fn ready() {
    send(&String::new(), 0);
}
async fn delayed(c: bool) {
    send(&String::new(), 1);
    if c {
        send(&String::new(), 2);
    }
}
"#,
            &[5, 6, 7, 8, 9, 10],
        );
    }

    #[test]
    fn calls_in_an_async_block_have_no_receipts() {
        only_outside(
            "poll_block",
            r#"fn send(_: &String, _: i32) {}
fn f() {
    send(&String::new(), 0);
    let _fut = async {
        send(&String::new(), 1);
    };
}
"#,
            &[5],
        );
    }

    #[test]
    fn neither_async_arm_publishes_its_internal_interval() {
        let src = r#"async fn short(o: Option<String>, other: String) {
    let r = match &o { Some(x) => x, None => &other };
    println!("{}", r);
}
async fn nested(o: Option<String>, other: String, n: Result<i32, ()>, c: bool) {
    if c {
        let Ok(k) = n else { return };
        let r = match &o { Some(y) => y, None => &other };
        println!("{}", r);
    }
}
"#;
        let rv = rustviz_lib::Rustviz::new(src).unwrap();
        assert_eq!(rv.notes(), ["RustViz doesn't draw what happens inside async code."]);
        assert!(!Document::parse(&rv.timeline_panel_string())
            .unwrap()
            .descendants()
            .any(|n| n.has_attribute("data-rv-line")));
        // The proof reader requires visible text. Give it one ordinary
        // function and require every single record to belong to it.
        let (svg, rows) = example("poll_payload", &format!("{src}fn outside(s: String) {{ drop(s); }}\n"));
        let doc = Document::parse(&svg).unwrap();
        assert!(rows.iter().any(|r| r["mark"] == "hdr:s"));
        assert!(rows.iter().any(|r| r["mark"] == "s>drop@L12:arrow:move"));
        for r in &rows {
            assert_eq!(r["body"], 9, "{r}");
            let n = super::super::review_paths::at(&doc, r["mark"].as_str().unwrap());
            if r["mark"] == "hdr:s" {
                assert_eq!(n.attribute("data-rv-kind"), Some("header"));
                assert_eq!(n.attribute("data-rv-var"), Some("s"));
            } else {
                assert_eq!(n.attribute("data-rv-line"), Some("12"), "{r}");
            }
        }
    }

    #[test]
    fn an_arm_receipt_says_when_its_borrow_ends() {
        // Both references are copied out of the Some arm. The print
        // calls return to bb8[0] and bb12[0].
        let (svg, rows) = example(
            "arm_payload",
            r#"fn short(o: Option<String>, other: String) {
    let r = match &o { Some(x) => x, None => &other };
    println!("{}", r);
}
fn nested(o: Option<String>, other: String, n: Result<i32, ()>, c: bool) {
    if c {
        let Ok(k) = n else { return };
        let r = match &o { Some(y) => y, None => &other };
        println!("{}", r);
    }
}
"#,
        );
        let doc = Document::parse(&svg).unwrap();
        for (name, line, at, from, to) in [("x", 2, "bb4[1]", "bb7[4]", "bb8[0]"), ("y", 8, "bb8[1]", "bb11[4]", "bb12[0]")] {
            let mark = format!(
                "{name}@L{line}:dot:static_borrow+acquire+duplicate+hold_end+ref_go_out_of_scope"
            );
            let mut rec = rows
                .iter()
                .filter(|r| r["mark"] == mark && r["fact"]["kind"] == "Store");
            let r = rec.next().unwrap();
            assert!(rec.next().is_none());
            assert_eq!(r["witness"], format!("Point(At({at}))"));
            let mut nodes = doc
                .descendants()
                .filter(|n| n.attribute("data-rv-id") == Some(mark.as_str()));
            let node = nodes.next().unwrap();
            assert!(nodes.next().is_none());
            assert!(node
                .attribute("class")
                .unwrap()
                .split_whitespace()
                .any(|v| v == "tooltip-trigger"));
            assert_eq!(r["interval"]["issue"], at);
            assert_eq!(r["interval"]["from"], from);
            assert_eq!(r["interval"]["to"], to);
            assert_eq!(r["explain"], if name == "x" {
                "In the Some arm, x holds an immutable reference to the String in o’s Some variant. That borrow ends when the call in println! returns."
            } else {
                "When c is true and matching Ok and matching Some, y immutably borrows the String in o’s Some variant until the call in println! returns."
            });
            assert_eq!(r["brief"], r["explain"]);
            for (attr, key, ending) in [
                (replay::TEXT, "explain", "goes out of scope."),
                (replay::BRIEF, "brief", "leaves scope."),
            ] {
                let words = node.attribute(attr).unwrap();
                assert!(words.starts_with(r[key].as_str().unwrap()));
                assert!(words.ends_with(&format!("{name} {ending}")));
            }
        }
    }
}
