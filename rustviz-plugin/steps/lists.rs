//! Read the compiler trace and the serialized page separately.
//! Every positive example must actually be drawn.
use super::*;

fn inside(name: &str) -> Vec<Value> {
    let rows = checked(name);
    assert!(!rows.is_empty());
    for r in &rows {
        assert_eq!(r["decision"], "Inside", "{r}");
    }
    rows
}

fn history<'a>(rows: &'a [Value], name: &str) -> &'a Value {
    let row = rows.iter().find(|r| r["name"] == name).unwrap();
    &row["values"]["Ok"]
}

fn panel(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("steps")
        .join(name)
        .with_extension("rs");
    let p = output("page", name, &path);
    assert!(
        p["inventory"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["decision"] == "Inside"),
        "{}",
        p["inventory"]
    );
    p["timeline_panel"].as_str().unwrap().into()
}

#[test]
fn a_list_has_one_contribution_per_position_and_one_completion() {
    let rows = inside("20/lists");
    for (name, mode, id, positions) in [
        ("shelves", "Move", 4, [0, 1]),
        ("scores", "Copy", 3, [1, 2]),
    ] {
        let events = &history(&rows, name)["events"];
        let list = &events[id];
        assert_eq!(list["shape"]["constructor"], "List");
        for (k, i) in positions.into_iter().enumerate() {
            let p = id - 2 + k;
            assert_eq!(events[p]["mode"], mode);
            assert_eq!(list["fields"][i]["element"], json!({"Produced":p}));
        }
        assert_eq!(events[id + 1]["input"], json!({"From":id}));
    }
    assert_eq!(
        ops(history(&rows, "books")),
        [
            ("Enter", 22),
            ("Read", 24),
            ("Build", 24),
            ("Call", 25),
            ("Build", 25),
            ("Build", 26),
            ("Return", 26)
        ]
    );
    assert_eq!(
        ops(history(&rows, "send")),
        [("Call", 32), ("Call", 32), ("Build", 32), ("Call", 32)]
    );
    let nested = &history(&rows, "rows")["events"];
    assert_eq!(nested[6]["fields"][0]["element"], json!({"Produced":3}));
    assert_eq!(nested[6]["fields"][1]["element"], json!({"Produced":5}));
    assert_eq!(nested[6]["row"], 39);
    let xml = panel("20/lists");
    let doc = roxmltree::Document::parse(&xml).unwrap();
    for (target, lines, mode) in [
        (
            "shelf",
            [
                "a moves into shelf (element 0).",
                "b moves into shelf (element 1).",
            ],
            "move",
        ),
        (
            "scores",
            [
                "points is copied into scores (element 1).",
                "points is copied into scores (element 2).",
            ],
            "copy",
        ),
    ] {
        let arrows: Vec<_> = doc
            .descendants()
            .filter(|n| {
                n.attribute("data-rv-kind") == Some("arrow")
                    && n.attribute("data-rv-to-label") == Some(target)
                    && n.attribute("data-rv-line") == Some(if mode == "move" { "8" } else { "14" })
            })
            .collect();
        assert_eq!(arrows.len(), 2);
        for (arrow, text) in arrows.iter().zip(lines) {
            assert_eq!(arrow.attribute("data-tooltip-text"), Some(text));
            assert_eq!(arrow.attribute("data-rv-event"), Some(mode));
            let v: Value =
                serde_json::from_str(arrow.attribute("data-rv-details").unwrap()).unwrap();
            assert_eq!(v["pieces"].as_array().unwrap().len(), 3);
        }
        let tracks: Vec<_> = arrows
            .iter()
            .map(|a| {
                a.first_element_child()
                    .unwrap()
                    .attribute("points")
                    .unwrap()
                    .split_once(',')
                    .unwrap()
                    .1
                    .split_once(' ')
                    .unwrap()
                    .0
            })
            .collect();
        assert_ne!(tracks[0], tracks[1]);
    }
    assert!(
        !xml.contains("new_uninit")
            && !xml.contains("box_assume_init")
            && !xml.contains("from_elem")
    );
}

#[test]
fn a_repeat_consumes_the_value_even_when_the_length_is_zero() {
    let rows = inside("20/lists");
    for (name, n) in [("repeat", "3"), ("zero", "0")] {
        let h = history(&rows, name);
        let e = &h["events"];
        assert_eq!(e[1]["mode"], "Move");
        assert_eq!(
            e[2]["shape"]["constructor"],
            json!({"Repeat":{"element":"String","initialization":"Clone"}})
        );
        assert_eq!(e[2]["fields"][0]["element"], json!({"Produced":1}));
        assert_eq!(
            e[2]["fields"][1]["element"]["Constant"]["value"]["value"]["Scalar"]["bits"],
            n
        );
        assert_eq!(e[4]["value"], 3);
        assert_eq!(e[4]["op"], "Drop");
        assert_eq!(e.as_array().unwrap().len(), 5);
    }
    let copies = &history(&rows, "copies")["events"];
    assert_eq!(copies[2]["mode"], "Copy");
    assert_eq!(copies[3]["mode"], "Copy");
    let text = panel("20/lists");
    assert!(!text.contains("evaluates the value to repeat once"));
    for phrase in [
        "word moves into vec! for labels (value to repeat).",
        "labels now owns a Vec&lt;String&gt; with 3 elements. Two of them are clones of word.",
        "vec! drops the supplied value.",
        "count is copied into vec! for scores (length).",
    ] {
        assert!(text.contains(phrase), "{phrase}");
    }
}

#[test]
fn a_move_precedes_the_later_element_and_the_repeat_count() {
    let rows = inside("20/waiting_for_list");
    let src = include_str!("20/waiting_for_list.rs");
    let later = history(&rows, "later");
    check_edit(src, later, 7, 0, "read", "&a;", &[("E0382", 7, 5)]);
    check_edit(src, later, 7, 1, "read", "&b;", &[]);
    let waiting = history(&rows, "waiting");
    check_edit(
        src,
        waiting,
        20,
        0,
        "exclusive",
        "&mut old;",
        &[("E0502", 20, 17)],
    );
    check_edit(src, waiting, 24, 0, "exclusive", "&mut old;", &[]);
    check_edit(
        src,
        history(&rows, "refill"),
        30,
        2,
        "read",
        "early;",
        &[("E0506", 29, 28)],
    );
    check_edit(
        src,
        history(&rows, "repeated"),
        35,
        0,
        "read",
        "&a;",
        &[("E0382", 35, 34)],
    );
    check_edit(
        src,
        history(&rows, "drop_at_zero"),
        42,
        0,
        "read",
        "&a;",
        &[("E0382", 42, 41)],
    );
    panel("20/waiting_for_list");
}

#[test]
fn list_inputs_keep_their_own_children_and_closing_rows() {
    let rows = inside("20/list_inputs");
    let grouped = history(&rows, "grouped");
    assert_eq!(ops(grouped).last(), Some(&("Return", 26)));
    let e = &history(&rows, "positions")["events"];
    assert_eq!(e[2]["receipt"], 0);
    assert_eq!(e[4]["receipt"], 3);
    assert_eq!(e[7]["fields"][0]["element"], json!({"Produced":2}));
    assert_eq!(e[7]["fields"][1]["element"], json!({"Produced":4}));
    let assign = ops(history(&rows, "assign"));
    assert_eq!(&assign[4..7], &[("Build", 37), ("Drop", 37), ("Write", 37)]);
    assert_eq!(
        &assign[11..14],
        &[("Build", 39), ("DropThrough", 39), ("Store", 39)]
    );
    let text = panel("20/list_inputs");
    assert!(text.contains("One of them is a clone of s."));
    assert!(text.contains("At length zero, vec! drops the String."));
    assert!(text.contains("vec! keeps the supplied value."));
}

#[test]
fn a_list_keeps_several_loans_until_its_final_use() {
    let rows = inside("20/keeping_books");
    let add = history(&rows, "add");
    assert_eq!(add["events"][2]["op"], "PrepareList");
    let stored = &add["shared"]["enclosed"]["5"];
    assert_eq!(stored["issues"], json!([3, 8]));
    let before = gap(add, 5);
    assert_eq!(before[0]["demands"][0]["issue"], 3);
    assert!(before[1]["demands"].is_null());
    for (slot, issue) in [(0, 3), (1, 8)] {
        let due = &gap(add, 6)[slot]["demands"];
        assert_eq!(
            due,
            &json!([{"issue":issue,"by":{"Named":{"slot":2,"receipt":5}}}])
        );
        let end = add["shared"]["ends"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["issue"] == issue)
            .unwrap();
        assert_eq!(end["after"], 12);
        assert_eq!(end["by"], json!({"Argument":{"operand":11,"call":13}}));
        assert!(gap(add, 7)[slot]["demands"].is_null());
    }
    let later = history(&rows, "later_element");
    assert_eq!(
        gap(later, 25)[0]["demands"],
        json!([
            {"issue":3, "by":{"Contribution":{"operand":2,"build":9}}},
            {"issue":3, "by":{"Contribution":{"operand":3,"build":9}}}
        ])
    );
    let waiting = history(&rows, "later_argument");
    assert_eq!(
        gap(waiting, 35)[0]["demands"][0]["by"],
        json!({"Argument":{"operand":3,"call":7}})
    );
    let last = history(&rows, "take_one");
    assert_eq!(
        gap(last, 13)[1]["demands"][0]["by"],
        json!({"Named":{"slot":3,"receipt":10}})
    );
    let reserve = history(&rows, "reserve_twice");
    // One installation holds two loans. Activation must wait
    // for both, as well as for the loan in the other value.
    assert_eq!(
        reserve["shared"]["at_reservation"]["10"],
        json!([
            {"issue": 3, "by": {"Named": {"slot": 1, "receipt": 5}}},
            {"issue": 2, "by": {"Named": {"slot": 1, "receipt": 5}}},
            {"issue": 7, "by": {"Named": {"slot": 2, "receipt": 8}}}
        ])
    );
    let xml = panel("20/keeping_books");
    for required in [
        "books keeps b borrowed immutably. This borrow ends on L6.",
        "push borrows b immutably.",
        "last keeps b borrowed immutably because Rust uses one lifetime for the elements of books. This borrow ends on L13.",
        "◇1 keeps a borrowed immutably. This borrow ends on L28.",
        "read keeps a borrowed immutably. This borrow ends on L37.",
        "all 3 immutable borrows end before push uses its mutable borrow",
        "a stays borrowed, because books is still used.",
        "◇1 still needs the reference.",
    ] {
        assert!(xml.contains(required), "{required}");
    }
    assert!(!xml.contains("push borrows b immutably until it returns"));
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let arrows = |line: &str| {
        doc.descendants()
            .filter(|n| {
                n.attribute("data-rv-kind") == Some("arrow")
                    && n.attribute("data-rv-line") == Some(line)
            })
            .collect::<Vec<_>>()
    };
    let (mut borrowed, mut restored) = (0, 0);
    for arrow in arrows("4").into_iter().chain(arrows("6")) {
        match arrow.attribute("data-rv-event") {
            Some("borrow") if arrow.attribute("data-rv-to-label") == Some("books") => borrowed += 1,
            Some("end_borrow")
                if matches!(arrow.attribute("data-rv-to-label"), Some("a" | "b")) =>
            {
                restored += 1
            }
            _ => continue,
        }
        assert!(arrow
            .children()
            .any(|n| n.attribute("stroke-dasharray") == Some("5 3")));
    }
    assert_eq!((borrowed, restored), (1, 2));
    // The same syntax for two mutable pointers can mean different
    // transfers. Read both from rustc, including the parent loan.
    let pointers = history(&rows, "mutable_pointers");
    assert_eq!(pointers["events"][9]["mode"], "Move");
    assert_eq!(pointers["events"][10]["op"], "Borrow");
    assert_eq!(pointers["shared"]["loans"]["10"]["parent"], 5);
    let mut pair = arrows("119");
    pair.retain(|n| n.attribute("data-rv-to-label") == Some("books"));
    assert_eq!(pair.len(), 2);
    assert_eq!(pair[0].attribute("data-rv-event"), Some("move"));
    assert_eq!(pair[1].attribute("data-rv-event"), Some("borrow"));
    assert!(pair[1]
        .children()
        .any(|n| n.attribute("stroke-dasharray") == Some("5 3")
            && n.attribute("stroke-width") == Some("4")));
}

#[test]
fn moves_at_both_ends_of_a_list_borrow() {
    let rows = inside("20/keeping_books");
    let src = include_str!("20/keeping_books.rs");
    for (name, row, slot, edit, issue, after) in [
        ("add", 6, 0, "a;", 4, 7),
        ("add", 6, 1, "b;", 5, 7),
        ("take_one", 13, 1, "b;", 12, 14),
        ("empty_shelf", 18, 0, "a;", 17, 19),
        ("later_element", 25, 0, "a;", 23, 29),
        ("later_argument", 35, 0, "a;", 34, 38),
    ] {
        let h = history(&rows, name);
        check_edit(src, h, row, slot, "take", edit, &[("E0505", row, issue)]);
        check_edit(src, h, after, slot, "take", edit, &[]);
    }
    let refill = history(&rows, "refill_the_shelf");
    check_edit(src, refill, 66, 2, "read", "&books;", &[("E0502", 65, 64)]);
    check_edit(src, refill, 66, 2, "assign", "books = Vec::new();", &[]);
    check_edit(src, refill, 67, 2, "read", "&books;", &[]);
    let rows = inside("20/borrowed_books");
    let src = include_str!("20/borrowed_books.rs");
    let old = history(&rows, "another_list");
    // Before the later definition an extra use cannot reach the
    // move. After it even a read here would keep a borrowed too long.
    check_edit(src, old, 102, 3, "read", "&old;", &[]);
    check_edit(src, old, 103, 3, "read", "&old;", &[("E0505", 104, 100)]);
    let xml = panel("20/borrowed_books");
    assert!(xml.contains("Using old here would keep a borrowed across the move on L103."));
    assert!(xml.contains("◇1 is complete, so this immutable borrow of a ends here."));
}

#[test]
fn comparisons_borrow_both_values_even_if_they_have_the_same_name() {
    let rows = inside("20/compare_titles");
    let h = history(&rows, "same_name");
    let e = &h["events"];
    for issue in 1..=2 {
        assert_eq!(e[issue]["op"], "Borrow");
        assert_eq!(e[issue]["receipt"], 0);
        let end = &h["shared"]["ends"][issue - 1];
        assert_eq!(end["issue"], issue);
        assert_eq!(end["after"], 3);
    }
    assert_eq!(e[3]["op"], "Complete");
    assert_eq!(e[4]["result"], "Bool");
    assert_eq!(e[6]["mode"], "Move");
    let before = &history(&rows, "before")["events"];
    assert_eq!(
        (before[2]["row"].as_u64(), before[4]["row"].as_u64()),
        (Some(28), Some(30))
    );
    let events = &history(&rows, "both_ways")["events"];
    for (i, method) in ["eq", "ne", "lt", "le", "gt", "ge"].iter().enumerate() {
        let call = 5 + 4 * i;
        assert_eq!(events[call]["op"], "Call");
        assert!(events[call]["definition"]
            .as_str()
            .unwrap()
            .ends_with(&format!("::{method}")));
        assert_eq!(events[26]["fields"][i]["element"]["Produced"], call);
    }
    assert!(panel("20/compare_titles").contains("== borrows first immutably until it returns."));
}

#[test]
fn printing_a_calculation_borrows_the_result_and_leaves_the_vector_free() {
    let rows = inside("20/page_numbers");
    let h = history(&rows, "titles");
    let e = &h["events"];
    assert_eq!(e[10]["args"], json!([{"Computed":4},{"From":8}]));
    assert_eq!(h["shared"]["ends"][0]["after"], 2);
    assert_eq!(e[2]["call"], 3);
    assert_eq!(e[4]["operator"], "Sub");
    assert_eq!(e[5]["op"], "Borrow");
    let repeated = history(&rows, "pages");
    assert_eq!(repeated["events"][6]["args"], json!([{"Computed":4}]));
    let field = &history(&rows, "total")["events"][9];
    assert_eq!(field["args"], json!([{"Computed":4},{"Computed":7}]));
    let xml = panel("20/page_numbers");
    assert!(xml.contains("len borrows v immutably until it returns."));
    assert!(xml.contains("pop borrows v mutably until it returns."));
    assert!(!xml.contains("println! borrows v"));
}

#[test]
fn printing_borrows_the_result_and_drops_only_what_needs_it() {
    let rows = inside("20/print_books");
    for (name, dropped) in [("last_score", false), ("last_title", true)] {
        let h = history(&rows, name);
        let e = &h["events"];
        assert_eq!(e[4]["op"], "Lend");
        assert_eq!(e[4]["value"], 3);
        assert_eq!(e[5]["call"], 7);
        assert_eq!(e[6]["op"], "EndTemporary");
        assert_eq!(e[6]["value"], 3);
        assert_eq!(e[6]["dropped"], dropped);
        assert_eq!(e[7]["args"], json!([{"From":4}]));
    }
    for name in ["show_both", "message"] {
        let e = &history(&rows, name)["events"];
        assert_eq!(e[10]["call"], 13);
        assert_eq!(e[11]["value"], 8);
        assert_eq!(e[12]["value"], 4);
        assert_eq!(e[13]["args"], json!([{"From":5},{"From":9}]));
    }
    let waiting = history(&rows, "waiting");
    let editing = gap(waiting, 42);
    for i in 0..2 {
        assert_eq!(
            editing[i]["demands"],
            json!([{"issue":i+3,"by":{"Argument":{"operand":11,"call":20}}}])
        );
    }
    assert_eq!(editing[2]["exclusive"], true);
    assert_eq!(waiting["shared"]["enclosed"]["11"]["last"], 18);
    assert_eq!(waiting["events"][18]["call"], 20);
    assert_eq!(
        rows[2]["proof"]["Ok"]["loans"]["formatting"][0]["temporaries"]
            .as_object()
            .unwrap()
            .len(),
        2
    );
    let xml = panel("20/print_books");
    let doc = roxmltree::Document::parse(&xml).unwrap();
    for line in [
        "The temporary Option<i32> goes out of scope.",
        "The temporary Option<String> goes out of scope. Its value is dropped here.",
        "println! borrows the temporary String₂ immutably until it returns.",
        "println! has returned, so this immutable borrow of a ends here.",
    ] {
        assert!(
            doc.descendants()
                .flat_map(|n| n.attributes())
                .any(|a| a.value().contains(line)),
            "{line}"
        );
    }
}

#[test]
fn printing_two_lists_requires_two_owners_and_both_loans() {
    let rows = inside("20/display_lists");
    let two = history(&rows, "two_lists");
    let events = &two["events"];
    assert_eq!(events[5]["site"], events[4]["site"]);
    assert_eq!(events[9]["site"], events[8]["site"]);
    assert_ne!(events[5]["site"], events[9]["site"]);
    assert_eq!(events[13]["args"], json!([{"From":5},{"From":9}]));
    assert_eq!(events[11]["value"], 8);
    assert_eq!(events[12]["value"], 4);
    for (n, issue, field) in [(0, 3, 5), (1, 7, 9)] {
        assert_eq!(
            two["shared"]["ends"][n],
            json!({"issue":issue,"after":10,"by":{"Argument":{"operand":field,"call":13}}})
        );
    }
    let nested = &history(&rows, "summary")["events"];
    assert_eq!(nested[7]["op"], "EndTemporary");
    assert_eq!(nested[7]["value"], 4);
    assert_eq!(nested[8]["result"], "String");
    assert_eq!(nested[9]["value"], 8);
    assert_eq!(nested[11]["op"], "EndTemporary");
    assert_eq!(nested[11]["value"], 8);
    let src = include_str!("20/display_lists.rs");
    let waiting = history(&rows, "waiting");
    check_edit(
        src,
        waiting,
        59,
        0,
        "exclusive",
        "&mut book;",
        &[("E0502", 59, 57)],
    );
    check_edit(src, waiting, 63, 0, "exclusive", "&mut book;", &[]);
    let text = panel("20/display_lists");
    assert!(text.contains("println! keeps book borrowed immutably. This borrow ends on L62."));
    assert!(text.contains(
        "println! borrows the temporary Vec&lt;&amp;String&gt;₂ immutably until it returns."
    ));
}

#[test]
fn borrowing_a_temporary_list_leaves_the_contents_independent() {
    let rows = inside("20/receiving_books");
    for name in ["later_use", "last_title"] {
        let h = history(&rows, name);
        let events = &h["events"];
        assert_eq!(events[6]["access"]["kind"], "Reserved");
        assert_eq!(events[6]["value"], 5);
        assert_eq!(events[7]["call"], 8);
        assert_eq!(events[11]["op"], "EndTemporary");
        assert_eq!(events[11]["value"], 5);
        assert_eq!(h["shared"]["enclosed"]["9"]["issues"], json!([3, 4]));
        let ends = h["shared"]["ends"].as_array().unwrap();
        // pop releases the vector. is_some later releases the
        // two stored addresses and its own borrow of the Option.
        assert_eq!(ends.len(), 4);
        for (end, (issue, after)) in ends.iter().zip([(6, 7), (3, 13), (4, 13), (12, 13)]) {
            assert_eq!(end["issue"], issue);
            assert_eq!(end["after"], after);
        }
        assert_eq!(events[13]["call"], 14);
    }
    let a = history(&rows, "another_title");
    let proof =
        &rows.iter().find(|r| r["name"] == "another_title").unwrap()["proof"]["Ok"]["loans"];
    let index = proof["issues"]["5"]["index"].as_u64().unwrap().to_string();
    assert!(proof["activations"][index].is_array());
    let src = include_str!("20/receiving_books.rs");
    check_edit(src, a, 29, 0, "exclusive", "&mut a;", &[("E0502", 29, 28)]);
    check_edit(src, a, 29, 1, "exclusive", "&mut b;", &[]);
    check_edit(src, a, 32, 0, "exclusive", "&mut a;", &[]);
    let text = panel("20/receiving_books");
    for line in [
        "pop reserves a mutable borrow of the temporary Vec&lt;&amp;String&gt;.",
        "pop borrows the temporary Vec&lt;&amp;String&gt; mutably for the call. That borrow ends when pop returns.",
        "choice keeps a borrowed immutably.",
        "choice keeps b borrowed immutably.",
        "len borrows the temporary String immutably until it returns.",
        "The temporary Option&lt;usize&gt; goes out of scope.",
    ] {
        assert!(text.contains(line),"{line}");
    }
}

#[test]
fn a_nested_owner_ends_in_order_of_storage_or_destruction() {
    let rows = inside("20/receiving_books");
    for (name, expected) in [
        ("last_name", vec![(5, true), (8, false)]),
        ("last_book", vec![(5, true), (2, true)]),
        ("remaining", vec![(8, false), (3, true)]),
        ("two_calls", vec![(6, true), (2, true)]),
    ] {
        let e = history(&rows, name)["events"].as_array().unwrap();
        let closes: Vec<_> = e
            .iter()
            .filter(|v| v["op"] == "EndTemporary")
            .map(|v| {
                (
                    v["value"].as_u64().unwrap(),
                    v["dropped"].as_bool().unwrap(),
                )
            })
            .collect();
        assert_eq!(closes, expected, "{name}");
    }
    for (name, order) in [
        ("discarding", ["Drop", "EndTemporary"]),
        ("no_name", ["EndTemporary", "Unused"]),
        ("compact", ["EndTemporary", "Write"]),
        ("explicit", ["Return", "EndTemporary"]),
        ("implicit", ["EndTemporary", "Write"]),
    ] {
        let e = history(&rows, name)["events"].as_array().unwrap();
        let end = &e[e.len() - 2..];
        assert_eq!(end[0]["op"], order[0], "{name}");
        assert_eq!(end[1]["op"], order[1], "{name}");
    }
    let e = &history(&rows, "next_pages")["events"];
    for (k, row) in [(4, 44), (5, 44), (6, 45), (8, 45), (9, 46)] {
        assert_eq!(e[k]["row"], row);
    }
    let tail = history(&rows, "next_chapter");
    assert_eq!(tail["events"][8]["row"], 71);
    assert_eq!(tail["events"][9]["row"], 72);
    assert_eq!(tail["gaps"][2]["cut"], 9);
}

#[test]
fn a_literal_receiver_needs_no_named_owner() {
    let rows = inside("20/literal_words");
    let e = &history(&rows, "books")["events"];
    for i in [0, 2] {
        assert_eq!(e[i]["op"], "Complete");
        assert_eq!(e[i]["call"], i + 1);
        assert_eq!(e[i + 1]["args"], json!(["Constant"]));
        assert_eq!(e[i + 1]["result"], "String");
    }
    assert_eq!(e[4]["shape"]["constructor"], "List");
    let xml = panel("20/literal_words");
    assert!(xml.contains("The String from to_owned moves to the caller."));
    for i in 0..2 {
        assert!(xml.contains(&format!(
            "The result of to_string moves into ◇1, a new Vec&lt;String&gt; (element {i})."
        )));
    }
}

#[test]
fn adding_a_word_and_extending_a_name_take_different_arguments() {
    let rows = inside("20/adding_words");
    let e = &history(&rows, "label")["events"];
    assert_eq!(e[1]["mode"], "Move");
    for i in [3, 5] {
        assert_eq!(e[i - 1]["call"], i);
        assert_eq!(e[i]["args"], json!([{"From": i - 2}, "Constant"]));
        assert_eq!(e[i]["result"], "String");
    }
    let e = &history(&rows, "greet")["events"];
    assert_eq!(e[1]["access"]["kind"], "Reserved");
    assert_eq!(e[3]["result"], "Unit");
    assert_eq!(e[4]["op"], "Drop");
    assert_eq!(e[4]["value"], 0);
    let xml = panel("20/adding_words");
    assert!(xml.contains("first moves into +."));
    assert!(xml.contains("+= borrows name mutably until it returns."));
    assert!(xml.contains("The result of + moves into ◇1, a new Vec&lt;String&gt; (element 0)."));
}

#[test]
fn an_overwritten_option_cannot_be_read_by_its_old_name() {
    let rows = inside("20/replacing_books");
    for (name, old, current) in [
        ("best_book", "4", "8"),
        ("last_book", "11", "16"),
        ("book_and_page", "4", "8"),
        ("choose_again", "4", "11"),
        ("borrowed_twice", "4", "8"),
        ("last_title", "9", "12"),
    ] {
        let barriers = &history(&rows, name)["shared"]["blocked"];
        assert!(barriers[old].is_null(), "{name}");
        assert!(barriers[current].is_object(), "{name}");
    }
    let best = history(&rows, "best_book");
    let src = include_str!("20/replacing_books.rs");
    check_edit(src, best, 5, 2, "read", "&best;", &[]);
    check_edit(src, best, 7, 2, "read", "&best;", &[]);
    check_edit(src, best, 8, 2, "read", "&best;", &[("E0505", 7, 5)]);
    let proof =
        &rows.iter().find(|r| r["name"] == "borrowed_twice").unwrap()["proof"]["Ok"]["loans"];
    let private = &proof["forwarded"]["6"][0];
    let index = private["index"].as_u64().unwrap().to_string();
    assert_eq!(private["reserve"], json!([0, 10]));
    assert_eq!(proof["activations"][index], json!([0, 11]));
    let xml = panel("20/replacing_books");
    assert!(xml.contains("best isn’t used again before it gets a new value on L5, so this immutable borrow of a ends here."));
    assert!(!xml.contains("best isn’t used after L4"));
    assert!(xml.contains("title isn’t used again before it gets a new value on L"));
    assert!(xml.contains("shelf isn’t used again before it gets a new value on L"));
}

#[test]
fn a_copy_into_the_macro_and_an_element_clone_are_different_questions() {
    let rows = inside("20/repeating_books");
    for (name, methods) in [
        ("shelves", vec!["Clone"]),
        ("grid", vec!["TestZero", "Clone"]),
        ("tickets", vec!["Clone"]),
        ("choices", vec!["Clone", "Clone"]),
        ("pairs", vec!["TestZero", "Clone"]),
        ("lengths", vec!["TestZero", "Fill", "Fill"]),
        ("bookmarks", vec!["TestZero"]),
    ] {
        let events = history(&rows, name)["events"].as_array().unwrap();
        let observed: Vec<_> = events
            .iter()
            .filter_map(|e| e["shape"]["constructor"]["Repeat"]["initialization"].as_str())
            .collect();
        assert_eq!(observed, methods, "{name}");
    }
    assert_eq!(history(&rows, "tickets")["events"][1]["mode"], "Copy");
    let xml = panel("20/repeating_books");
    for line in [
        "Two of them are clones of row.",
        "Two of them are clones of ticket.",
        "Two of them are clones of first.",
        "Two of them are clones of the supplied reference.",
        "One of them is a clone of page.",
        "3 of them are clones of title.",
        "At length zero, vec! drops the supplied value. Otherwise it keeps that value and clones it for the other positions.",
        "At length zero, vec! drops the supplied value.",
        "Two of them are clones of the supplied value.",
    ] {
        assert!(xml.contains(line),"{line}");
    }
    assert!(!xml.contains("clones of name."));
    assert!(!xml.contains("without calling clone"));
}

#[test]
fn a_literal_keeps_its_position_without_spending_an_arrow() {
    let cases = checked("20/many_pages");
    let costs = [1, 2, 4, 9, 16, 17, 5, 6];
    assert_eq!(cases.len(), costs.len());
    for (r, price) in cases.iter().zip(costs) {
        assert_eq!(r["written"]["Ok"]["busiest"][1], price);
    }
    let pages = &history(&cases, "pages")["events"][0];
    assert_eq!(pages["fields"].as_array().unwrap().len(), 20);
    assert_eq!(pages["fields"][19]["field"]["index"], 19);
    let ends = history(&cases, "letters")["shared"]["ends"]
        .as_array()
        .unwrap();
    // Each of the fifteen &s positions and the len receiver.
    assert_eq!(ends.len(), 16);
    let name = "20/many_pages";
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("steps/20/many_pages.rs");
    let page = output("page", name, &path);
    for item in page["inventory"].as_array().unwrap() {
        if item["name"] == "sixteen" {
            assert_eq!(item["notice"], "Crowded");
        } else {
            assert_eq!(item["drawn"], true, "{item}");
        }
    }
}

#[test]
fn lending_the_contents_still_borrows_the_original_owner() {
    let rows = inside("20/borrowing_contents");
    let sorted = history(&rows, "sort_titles");
    for i in [8, 11] {
        let events = &sorted["events"];
        assert_eq!(events[i]["access"]["kind"], "Mutable");
        assert_eq!(
            sorted["shared"]["forwarded"][i.to_string()],
            json!([{"kind":"Reserved","cut":i+1}])
        );
        assert_eq!(events[i + 2]["views"], json!({"0":"MutableSlice"}));
    }
    let ends = sorted["shared"]["ends"].as_array().unwrap();
    for issue in [3, 4] {
        let end = ends.iter().find(|e| e["issue"] == issue).unwrap();
        assert_eq!(end["after"], 12);
        assert_eq!(end["by"]["Argument"]["operand"], 11);
    }
    let proof = &rows.iter().find(|r| r["name"] == "sort_titles").unwrap()["proof"]["Ok"]["loans"];
    assert_eq!(proof["activations"], json!({"3":[4,2],"5":[6,2]}));
    let both = &history(&rows, "same_pages")["events"];
    assert_eq!(both[5]["views"], json!({"0":"Slice"}));
    assert_eq!(both[10]["views"], json!({"0":"Slice","1":"Slice"}));
    let text = &history(&rows, "show_title")["events"];
    assert_eq!(text[6]["mode"], "Copy");
    assert_eq!(text[8]["args"][1], json!({"From":6}));
    assert_eq!(history(&rows, "show_title")["shared"]["slices"], json!([6]));
    let shown = rows.iter().find(|r| r["name"] == "show_title").unwrap();
    assert_eq!(
        shown["proof"]["Ok"]["loans"]["slices"]["6"]["at"],
        json!([0, 10])
    );
    let xml = panel("20/borrowing_contents");
    for line in [
        "sort borrows books mutably until it returns.",
        "sort has returned, so this immutable borrow of a ends here.",
        "sort has returned, so this immutable borrow of b ends here.",
        "A slice of the String that title refers to goes into push_str.",
        "books is copied into contains.",
        "page is copied into contains.",
        "reverse borrows the temporary Vec&lt;String&gt; mutably until it returns.",
    ] {
        assert!(xml.contains(line), "{line}");
    }
    assert!(!xml.contains("sort reserves"));
    check_arrows(
        &xml,
        &[
            (
                "A slice of the String that last refers to goes into +.",
                "2",
                None,
                1,
            ),
            (
                "A slice of the String that title refers to goes into push_str.",
                "2",
                None,
                1,
            ),
            ("books is copied into starts_with.", "2", None, 2),
            (
                "push_str immutably reborrows what b points to as a string slice until it returns.",
                "2",
                Some("5 3"),
                1,
            ),
            (
                "sort mutably reborrows what pages points to until it returns.",
                "4",
                Some("5 3"),
                1,
            ),
            (
                "push_str borrows last immutably as a string slice until it returns.",
                "2",
                Some("5 3"),
                1,
            ),
        ],
    );
}

fn check_arrows(xml: &str, checks: &[(&str, &str, Option<&str>, usize)]) {
    let doc = roxmltree::Document::parse(xml).unwrap();
    for &(text, width, dash, count) in checks {
        let arrows = doc.descendants().filter(|n| {
            n.attribute("data-rv-kind") == Some("arrow")
                && n.attribute("data-tooltip-text") == Some(text)
        });
        assert_eq!(arrows.clone().count(), count, "{text}");
        for arrow in arrows {
            let line = arrow
                .descendants()
                .find(|s| s.attribute("class") == Some("shaft arrow-shaft"))
                .unwrap();
            assert_eq!(line.attribute("stroke-width"), Some(width), "{text}");
            assert_eq!(line.attribute("stroke-dasharray"), dash, "{text}");
        }
    }
}

#[test]
fn comparing_pointers_preserves_both_the_pointer_and_its_older_borrow() {
    let rows = inside("20/comparing_titles");
    let named = history(&rows, "compare_titles");
    assert_eq!(
        named["events"][11]["views"],
        json!({"0":"Pointer","1":"Pointer"})
    );
    for (n, earlier) in [(8, 2), (9, 5)] {
        assert_eq!(
            named["shared"]["arguments"][n.to_string()],
            json!({"issues":[n,earlier],"call":11})
        );
    }
    let returned = history(&rows, "returned");
    assert_eq!(
        returned["events"][11]["views"],
        json!({"0":"Pointer","1":"SavedPointer"})
    );
    assert_eq!(returned["events"][9]["mode"], "Share");
    assert_eq!(
        returned["shared"]["arguments"]["9"],
        json!({"issues":[5],"call":11})
    );
    let title = history(&rows, "yellow_cover");
    assert_eq!(
        title["events"][3]["views"]["1"]["PromotedText"]["text"],
        "Yellow"
    );
    assert_eq!(title["events"][3]["args"][1], "Constant");
    let mutable = history(&rows, "compare_mut_names");
    assert_eq!(
        mutable["shared"]["writable"],
        json!({"15":[{"root":0,"since":0}],"18":[{"root":1,"since":1}]})
    );
    let more = inside("20/finding_titles");
    let ends = history(&more, "later")["shared"]["ends"]
        .as_array()
        .unwrap();
    for (loan, after) in [(2, 16), (5, 10)] {
        assert_eq!(
            ends.iter().find(|x| x["issue"] == loan).unwrap()["after"],
            after
        );
    }
    let both = history(&more, "two_mutable_addresses");
    assert!(both["shared"].get("writable").is_none());
    assert_eq!(both["shared"]["ends"].as_array().unwrap().len(), 2);

    let xml = panel("20/comparing_titles");
    check_arrows(&xml,&[
        ("== borrows other immutably until it returns.","2",Some("5 3"),1),
        ("== borrows r immutably for argument 1 until it returns.","2",Some("5 3"),1),
        ("== borrows r immutably for argument 2 until it returns.","2",Some("5 3"),1),
        ("other is copied into <.","2",None,1),
        (">= receives an immutable reference. What last points to is borrowed mutably until >= returns.","4",Some("5 3"),1),
    ]);
    assert!(panel("20/finding_titles")
        .contains("== receives an immutable reference. b is borrowed mutably until == returns."));
}

#[test]
fn two_operands_can_refer_to_one_ticket_but_occupy_different_slots() {
    let rows = checked("20/one_ticket");
    let h = history(&rows, "main");
    assert_eq!(
        h["events"][8]["views"],
        json!({"0":"Pointer","1":"Pointer"})
    );
    assert_eq!(
        h["events"][13]["views"],
        json!({"0":"Pointer","1":"SavedPointer"})
    );
    let name = "20/one_ticket";
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("steps/20/one_ticket.rs");
    let p = output("page", name, &path);
    let main = p["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "main")
        .unwrap();
    assert_eq!(main["drawn"], true);
    check_arrows(
        p["timeline_panel"].as_str().unwrap(),
        &[
            (
                "== borrows first immutably for argument 1 until it returns.",
                "2",
                Some("5 3"),
                1,
            ),
            (
                "== borrows first immutably for argument 2 until it returns.",
                "2",
                Some("5 3"),
                1,
            ),
            (
                "< borrows first immutably until it returns.",
                "2",
                Some("5 3"),
                1,
            ),
            ("first is copied into <.", "2", None, 1),
        ],
    );
}

#[test]
fn a_list_lent_to_a_call_survives_until_the_call_returns() {
    let rows = inside("20/showing_books");
    let shown = history(&rows, "show_books");
    let events = &shown["events"];
    assert_eq!(events[4]["op"], "Build");
    assert_eq!(events[5]["op"], "Lend");
    assert_eq!(events[5]["value"], 4);
    assert_eq!(events[6]["call"], 7);
    assert_eq!(events[7]["args"], json!([{"From":5}]));
    assert_eq!(events[8]["op"], "EndTemporary");
    assert_eq!(events[8]["value"], 4);
    assert_eq!(events[8]["dropped"], true);
    let appending = rows.iter().find(|r| r["name"] == "add_books").unwrap();
    let activations = appending["proof"]["Ok"]["loans"]["activations"]
        .as_object()
        .unwrap();
    assert_eq!(activations.len(), 2);
    assert_eq!(activations["0"], activations["2"]);
    assert_eq!(
        appending["values"]["Ok"]["shared"]["forwarded"]["7"],
        json!([{"kind":"Reserved","cut":8}])
    );
    let joined = history(&rows, "gather");
    // Each list is prepared before its element. The temporary
    // drops at 14. Both loans survive into len.
    for issue in [3, 9] {
        let end = joined["shared"]["ends"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["issue"] == issue)
            .unwrap();
        assert_eq!(end["after"], 16);
        assert_eq!(end["by"]["Argument"]["call"], 17);
    }
    let counted = history(&rows, "count_and_print");
    assert_eq!(counted["events"][10]["op"], "EndTemporary");
    assert_eq!(
        counted["events"][10]["end"],
        counted["shared"]["forwarded"]["6"][0]["storage"]["end"]
    );
    let later = history(&rows, "count_later");
    let gap = later["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["cut"] == 7)
        .unwrap();
    for slot in [0, 1] {
        assert_eq!(
            gap["slots"][slot]["demands"][0]["by"],
            json!({"Argument":{"operand":6,"call":17}})
        );
    }
    let more = inside("20/borrowing_lists");
    let reversed = history(&more, "reverse");
    let chain = &reversed["shared"]["forwarded"]["5"];
    assert_eq!(chain[0]["kind"], "Mutable");
    assert_eq!(chain[1]["kind"], "Reserved");
    let together = history(&more, "compare_lists");
    for (end, owner) in [(11, 6), (12, 3)] {
        assert_eq!(together["events"][end]["op"], "EndTemporary");
        assert_eq!(together["events"][end]["value"], owner);
    }
    check_arrows(
        &panel("20/showing_books"),
        &[
            (
                "show borrows the temporary Vec<String> immutably until it returns.",
                "2",
                Some("5 3"),
                3,
            ),
            (
                "append borrows the temporary Vec<String> mutably until it returns.",
                "4",
                Some("5 3"),
                1,
            ),
        ],
    );
    check_arrows(&panel("20/borrowing_lists"),&[
        ("count receives an immutable reference. The temporary Vec<String> is borrowed mutably until count returns.","4",Some("5 3"),1),
        ("reverse borrows the temporary Vec<String> mutably until it returns.","4",Some("5 3"),1),
    ]);
}

#[test]
fn a_printed_literal_can_leave_no_runtime_argument() {
    let rows = inside("20/printing_titles");
    let calls = history(&rows, "page")["events"].as_array().unwrap();
    assert_eq!(calls.len(), 1);
    let page = &calls[0];
    assert_eq!(page["op"], "Call");
    assert_eq!(page["args"], json!([]));
    assert_eq!(page["format"]["records"], json!([]));
    assert_eq!(page["format"]["inlined"].as_array().unwrap().len(), 1);
    let weight = &history(&rows, "weight")["events"];
    assert_eq!(weight[4]["args"], json!([{"Computed":2}]));
    assert_eq!(weight[7]["args"], json!([{"From":5}]));
    assert_eq!(weight[10]["args"], json!([{"From":8}]));
    for (id, n) in [(4, 2), (7, 1), (10, 2)] {
        assert_eq!(weight[id]["format"]["inlined"].as_array().unwrap().len(), n);
        assert_eq!(weight[id]["format"]["records"][0]["argument"], 0);
    }
    let notes = &history(&rows, "notes")["events"];
    assert_eq!(notes[5]["op"], "Build");
    assert_eq!(notes[6]["op"], "Lend");
    assert_eq!(notes[8]["op"], "EndTemporary");
    assert_eq!(notes[9]["args"], json!([{"From":6}]));
    assert_eq!(notes[9]["format"]["inlined"].as_array().unwrap().len(), 2);
    panel("20/printing_titles");
}

#[test]
fn a_list_can_keep_both_books_until_the_choice() {
    let rows = inside("20/lists");
    let paths = history(&rows, "show_list").as_array().unwrap();
    assert_eq!(paths.len(), 2);
    let active = &paths[0]["value"]["shared"]["ends"];
    let skipped = &paths[1]["value"]["shared"]["ends"];
    assert_eq!(active.as_array().unwrap().len(), 3);
    assert_eq!(skipped.as_array().unwrap().len(), 2);
    for (i, issue) in [4, 5].into_iter().enumerate() {
        assert_eq!(active[i]["issue"], issue);
        assert_eq!(active[i]["by"]["Argument"]["call"], 12);
        assert_eq!(skipped[i]["issue"], issue);
        assert_eq!(skipped[i]["turn"], 0);
        let name = &skipped[i]["departed"][0];
        assert_eq!(name["receipt"], 7);
        assert_eq!(name["slot"], 3);
        assert_eq!(name["uses"].as_array().unwrap().len(), 1);
    }
    let xml = panel("20/lists");
    for owner in ["red", "blue"] {
        assert!(xml.contains(&format!(
            "In this branch, books isn’t used any more, so this immutable borrow of {owner} ends here."
        )));
        assert!(xml.contains(&format!(
            "println! has returned, so this immutable borrow of {owner} ends here."
        )));
    }
    assert!(xml.contains("The immutable reference from borrow_book goes into books (element 0). Using it keeps book borrowed."));
    assert!(xml.contains("len has returned, so this immutable borrow of book ends here."));
}

#[test]
fn new_sources_in_an_arm_have_separate_returns() {
    let rows = inside("20/a_choice_of_titles");
    assert_eq!(rows.len(), 3);
    let xml = panel("20/a_choice_of_titles");
    let doc = roxmltree::Document::parse(&xml).unwrap();
    // choose_list owes just one end per visit. add_book and
    // earlier_book owe two on the first and one on the second.
    for (row, red, blue) in [("5", "1", "2"), ("14", "3", "1"), ("24", "3", "1")] {
        for (owner, ways) in [("red", red), ("blue", blue)] {
            let end =
                format!("println! has returned, so this immutable borrow of {owner} ends here.");
            let mut marks = vec![];
            for m in doc.descendants().filter(|m| {
                m.attribute("data-rv-line") == Some(row)
                    && m.attribute("data-tooltip-text") == Some(end.as_str())
            }) {
                assert_eq!(m.attribute("data-rv-ways"), Some(ways));
                marks.push(m.attribute("data-rv-kind").unwrap());
            }
            marks.sort_unstable();
            assert_eq!(marks, ["arrow", "dot"]);
        }
    }
}

#[test]
fn the_operator_completes_only_on_its_own_arm() {
    let rows = inside("20/printing_a_title");
    let source = include_str!("20/printing_a_title.rs");
    for r in rows {
        let ways = r["values"]["Ok"].as_array().unwrap();
        assert_eq!(ways.len(), 2);
        for (i, way) in ways.iter().enumerate() {
            let calls = way["value"]["events"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e["op"] == "Call")
                .filter(|e| {
                    let p = &e["path"];
                    let start = p["start"].as_u64().unwrap() as usize;
                    let end = p["end"].as_u64().unwrap() as usize;
                    matches!(&source[start..end], "+" | "+=")
                });
            assert_eq!(calls.count(), usize::from(i == 0));
        }
    }
    panel("20/printing_a_title");
}

#[test]
fn a_box_can_take_a_mutable_pointer_by_move() {
    let rows = inside("20/box_a_book");
    let xml = panel("20/box_a_book");
    for (name, index, mode) in [
        ("box_a_book", 4, "Move"),
        ("store_book", 1, "Move"),
        ("has_no_title", 1, "Copy"),
        ("plain_title", 1, "Copy"),
        ("written_title", 1, "Share"),
    ] {
        let event = &history(&rows, name)["events"][index];
        assert_eq!(event["op"], "Read", "{name}");
        assert_eq!(event["mode"], mode, "{name}");
    }
    for text in [
        "r moves into Box::new.",
        "gift keeps book borrowed mutably",
        "title is copied into is_empty.",
        "title is copied into is_ascii.",
    ] {
        assert!(xml.contains(text), "{text}");
    }
}
