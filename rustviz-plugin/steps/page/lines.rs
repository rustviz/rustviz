//! A citation is a claim independent of the mark and the underline.
use super::super::compiler_errors;
use super::*;

// These examples are ASCII. The compiler's columns are one-based.
#[test]
fn an_assignment_cites_the_target_even_if_its_dot_is_lower() {
    for (lesson, name, after, pointer, count) in [
        ("15/joins", "assigned", 40, "r", 3),
        ("15/parentheses", "pack", 35, "old", 3),
        ("15/stops", "nested", 7, "old", 2),
        ("15/stops", "whole", 15, "old", 2),
        ("18/store_tracks", "through", 9, "old", 2),
        ("18/store_tracks", "update", 17, "old", 2),
    ] {
        let page = draw(lesson);
        let xml = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let source = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("steps")
                .join(lesson)
                .with_extension("rs"),
        )
        .unwrap();
        let mut lines: Vec<_> = source.lines().map(String::from).collect();
        lines.insert(after, format!("    let kept = &{pointer};"));
        let errors = compiler_errors(&lines.join("\n"));
        let [error] = errors.as_slice() else {
            panic!("{name} {errors:?}")
        };
        assert_eq!(error["code"]["code"], "E0506");
        let target = error["spans"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["is_primary"] == true)
            .unwrap();
        let row = target["line_start"].as_u64().unwrap();
        let entry = page["inventory"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["name"] == name)
            .unwrap();
        let id = entry["owner"].to_string();
        let body = xml
            .descendants()
            .find(|g| g.attribute("data-rv-owner") == Some(&id))
            .unwrap();
        let mut found = 0;
        for mark in body
            .children()
            .filter(|m| m.attribute("data-rv-label") == Some(pointer))
        {
            let Some(text) = mark.attribute("data-tooltip-text") else {
                continue;
            };
            if !text.contains("assignment on L") && !text.contains("reassigned on L") {
                continue;
            }
            let d = details(mark);
            let site = &d["pieces"].as_array().unwrap().last().unwrap()[0];
            assert_eq!(site[0], row, "{text}");
            assert!(site[1].as_u64().unwrap() + 1 >= target["column_start"].as_u64().unwrap());
            if target["line_end"] == row {
                assert!(site[2].as_u64().unwrap() < target["column_end"].as_u64().unwrap());
            }
            let date = text
                .split_once(" on L")
                .unwrap()
                .1
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .unwrap();
            assert_eq!(date, row.to_string(), "{text}");
            found += 1;
        }
        assert_eq!(found, count, "{name}");
    }
}

#[test]
fn the_borrower_can_outlive_an_intermediate_pointer() {
    let page = draw("17/surviving");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for row in ["44", "45"] {
        let mark = marks(&doc, "line").find(|&n| at(n, row, "q")).unwrap();
        assert_eq!(
            details(mark)["pieces"],
            json!([[[41, 8, 9]], [[40, 12, 13]]])
        );
    }
}
