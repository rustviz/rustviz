use super::*;

#[test]
fn two_borrows_then_two_drops_in_the_opposite_order() {
    let page = draw("81/temporary_string");
    assert!(page.get("notes").is_none());
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let on = |line: &str| {
        marks(&doc, "dot")
            .filter(|n| {
                n.attribute("data-rv-line") == Some(line)
                    && n.attribute("data-rv-label")
                        .is_some_and(|s| s.starts_with("the temporary"))
            })
            .collect::<Vec<_>>()
    };
    let dots = on("9");
    assert_eq!(dots.len(), 6);
    let mut previous = 0;
    for (i, d) in dots.iter().enumerate() {
        let y = d
            .children()
            .find(|c| c.has_tag_name("circle"))
            .unwrap()
            .attribute("cy")
            .unwrap()
            .parse::<u32>()
            .unwrap();
        assert!(previous < y);
        previous = y;
        assert_eq!(d.attribute("data-rv-ways"), Some("1"));
        assert_eq!(d.attribute("data-rv-drop-ways"), (i >= 4).then_some("1"));
        let name = if (2..=4).contains(&i) {
            "the temporary String₂"
        } else {
            "the temporary String"
        };
        assert_eq!(d.attribute("data-rv-label"), Some(name));
    }
    assert_eq!(
        dots[1].attribute("data-tooltip-text"),
        Some("len borrows the temporary String immutably until it returns.")
    );
    assert_eq!(
        details(dots[1])["pieces"],
        json!([[[9, 9, 15]], [[9, 16, 19]]])
    );
    assert_eq!(
        details(dots[3])["pieces"],
        json!([[[9, 25, 31]], [[9, 32, 35]]])
    );
    for d in &dots[4..] {
        assert_eq!(details(*d)["pieces"], json!([[[9, 36, 37]]]));
    }
    // The two edges after the second test owe the same drop.
    assert_eq!(
        on("13").last().unwrap().attribute("data-rv-drop-ways"),
        Some("3")
    );
    // Every visit produces the String on the left.
    assert_eq!(
        on("19").last().unwrap().attribute("data-rv-drop-ways"),
        Some("3")
    );
}

#[test]
fn a_ticket_ends_without_glue_and_a_book_ends_with_a_drop() {
    let page = draw("81/ticket");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let exits = marks(&doc, "dot")
        .filter_map(|n| {
            let t = n.attribute("data-tooltip-text")?;
            t.starts_with("The temporary")
                .then(|| (t, n.attribute("data-rv-drop")))
        })
        .collect::<Vec<_>>();
    assert_eq!(
        exits,
        [
            ("The temporary Ticket goes out of scope.", None),
            (
                "The temporary Book goes out of scope. Its value is dropped here.",
                Some("true")
            ),
            ("The temporary Ticket goes out of scope.", None)
        ]
    );
    assert!(draw("81/book_title").get("notes").is_none());
}

#[test]
fn an_if_let_has_two_ends_for_the_first_argument_and_a_match_has_one() {
    let page = draw("81/which_end");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let exits = marks(&doc, "dot")
        .filter(|n| n.attribute("data-rv-label") == Some("the temporary String"))
        .filter_map(|n| {
            Some((
                n.attribute("data-rv-line")?,
                n.attribute("data-rv-drop-ways")?,
            ))
        })
        .collect::<Vec<_>>();
    assert_eq!(exits, [("9", "5"), ("9", "a"), ("18", "f")]);
}
