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
            json!({"Repeat":{"element":"String"}})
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
    for phrase in [
        "word moves into vec! for labels (value to repeat).",
        "vec! makes 2 clones and puts the original String last.",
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
    assert!(text.contains("vec! makes one clone"));
    assert!(text.contains("At length zero, vec! drops the String."));
    assert!(text.contains("vec! keeps the supplied value."));
}
