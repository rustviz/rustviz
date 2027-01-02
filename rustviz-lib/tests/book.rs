//! Book examples. Every input is still compiled and both panels are
//! checked, even for chapters outside the lesson. RV_BOOK_ONLY
//! accepts comma-separated prefixes. RV_BOOK_DUMP writes readable text
//! and RV_BOOK_JOBS limits concurrent renders.
mod common;

use std::{env, fmt::Write, fs, path::PathBuf};

#[test]
fn book_corpus() {
    let mut ids = common::files("book");
    assert!(ids.len() >= 127, "Book collection shrank to {}", ids.len());
    if let Ok(only) = env::var("RV_BOOK_ONLY") {
        ids.retain(|id| only.split(',').any(|p| !p.is_empty() && id.starts_with(p)));
    }
    let cases: Vec<_> = ids
        .into_iter()
        .map(|id| {
            let src = common::read(&format!("book/{id}"));
            (id, src, ())
        })
        .collect();
    let dump = env::var_os("RV_BOOK_DUMP").map(PathBuf::from);
    if let Some(dir) = &dump {
        fs::create_dir_all(dir).unwrap();
    }
    common::run("book", &cases, "RV_BOOK_JOBS", |id, _, page, report| {
        if id == "c4_05_gives_ownership" {
            assert_eq!((report.bodies, report.drawn), (2, 2));
            let [gives, main] = page.inventory() else {
                panic!("missing function")
            };
            assert_eq!(gives.name, "gives_ownership");
            assert!(gives.drawn);
            assert_eq!(main.name, "main");
            assert!(main.drawn && main.notice.is_none());
            assert!(page.notes().is_empty());
            assert!(page
                .timeline_panel_string()
                .contains("println! borrows s1 immutably until it returns."));
            assert!(page
                .timeline_panel_string()
                .contains("some_string moves to the caller."));
        }
        let newly_complete = match id {
            "c5_06_method_mut_self" => Some("The result of this calculation goes into self.n."),
            "c5_07_method_self_consume" => Some("self.name moves to the caller."),
            "c5_10_one_field_getter" => Some("self.n is copied to the caller."),
            "x02_mut_self_field_assign_plain" => Some("This value goes into self.n."),
            "x03_free_fn_mut_ref_field_compound" => {
                Some("The result of this calculation goes into c.n.")
            }
            "m_15_struct_vec_field_method" => Some("push reserves a mutable borrow of self.items."),
            _ => None,
        };
        if let Some(phrase) = newly_complete {
            assert_eq!((report.bodies, report.drawn), (2, 2), "{id}");
            assert!(
                page.notes().is_empty() && page.timeline_panel_string().contains(phrase),
                "{id} needs {phrase}"
            );
        }
        let expected = match id {
            "c5_05_tuple_struct" => Some((
                "black.0 is copied into r.",
                "println! borrows black.2 immutably until it returns.",
            )),
            "x04_tuple_field_simple" => Some((
                "t.0 is copied into a.",
                "println! borrows a immutably until it returns.",
            )),
            "c4_14_partial_move_field" => Some((
                "p.name moves into n.",
                "You can’t use p as a whole. You can still read p.age.",
            )),
            "c5_01_struct_field_read" => Some((
                "println! borrows user1.username immutably until it returns.",
                "println! borrows user1.email immutably until it returns.",
            )),
            "c5_02_struct_field_assign" => Some((
                "The String that user1.email owned is dropped here.",
                "String::from moves a String into user1.email.",
            )),
            "x01_field_compound_assign_main" => Some((
                "c.n is assigned a u32.",
                "println! borrows c.n immutably until it returns.",
            )),
            "c5_03_build_user_shorthand" => Some((
                "println! borrows u.active immutably until it returns.",
                "println! borrows u.username immutably until it returns.",
            )),
            "c5_06_method_mut_self"
            | "x02_mut_self_field_assign_plain"
            | "x03_free_fn_mut_ref_field_compound" => Some((
                "println! borrows c.n immutably until it returns.",
                ">c.n</text>",
            )),
            "c10_04_trait_default" => Some((
                "println! borrows a.title immutably until it returns.",
                "println! borrows s immutably until it returns.",
            )),
            "c5_07_method_self_consume" => Some((
                "p moves into into_name.",
                "into_name moves a String into n.",
            )),
            "c5_09_can_hold" => Some((
                "can_hold borrows rect1 immutably until it returns.",
                "can_hold borrows rect2 immutably until it returns.",
            )),
            "c5_10_one_field_getter" => Some((
                "get borrows c immutably until it returns.",
                "v is assigned an i32.",
            )),
            "c6_09_option_unwrap_or" => Some((
                "x is copied into unwrap_or.",
                "is_some borrows x immutably until it returns.",
            )),
            "c6_11_enum_method" => Some((
                "call borrows m immutably until it returns.",
                "call borrows q immutably until it returns.",
            )),
            "c8_06_vec_push_string" => Some((
                "s moves into push.",
                "len borrows v immutably until it returns.",
            )),
            "c9_03_expect_string" => {
                Some(("maybe moves into expect.", "expect moves a String into s."))
            }
            "m_15_struct_vec_field_method" => Some((
                "push borrows s mutably until it returns.",
                "len borrows s.items immutably until it returns.",
            )),
            "m_16_match_range" => Some((
                "Arm 1. Rust checks both bounds, lower first.",
                "Arm 2.",
            )),
            "m_01_shadow_type_change" => Some((
                "spaces₁ is copied into len.",
                "spaces₂ is assigned a usize.",
            )),
            _ => None,
        };
        if let Some((first, second)) = expected {
            let main = page.inventory().iter().find(|f| f.name == "main").unwrap();
            assert!(main.drawn && main.notice.is_none(), "{id}");
            let timeline = page.timeline_panel_string();
            for text in [first, second] {
                assert!(timeline.contains(text), "{id} needs {text}");
            }
        }
        if let Some(dir) = &dump {
            let mut text = String::new();
            for reason in page.notes() {
                writeln!(text, "{reason}").unwrap();
            }
            let svg = page.timeline_panel_string();
            let doc = roxmltree::Document::parse(&svg).unwrap();
            let mut words = vec![];
            for node in doc.descendants() {
                if let Some(title) = node.attribute("data-tooltip-text") {
                    let row = node
                        .attribute("data-rv-line")
                        .unwrap()
                        .parse::<usize>()
                        .unwrap();
                    words.push((row, title));
                }
            }
            words.sort_by_key(|&(row, _)| row);
            for (row, title) in words {
                writeln!(text, "L{row} {title}").unwrap();
            }
            fs::write(dir.join(format!("{id}.txt")), text).unwrap();
        }
    });
}
