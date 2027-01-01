//! Check the listing, the remaining arrows and the actual edit a
//! reader could make. See 19-hide.md.
use super::super::{compiler_errors, output_with};
use super::{Document, Value};

fn page(source: &str, flags: &[&str]) -> Value {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("books.rs");
    std::fs::write(&file, source).unwrap();
    output_with("page", "books", &file, flags)
}

#[test]
fn the_crate_attribute_and_its_prelude_stay() {
    let source = "#![no_std]
fn read() {} // rustviz: hide
fn r#Some() {} // rustviz: hide
";
    let shown = page(source, &[]);
    let code = shown["code_panel"].as_str().unwrap();
    assert!(code.contains("no_std") && code.contains("r#Some"));
    assert_eq!(shown["inventory"][0]["hidden"], true);
    assert_eq!(shown["inventory"][1]["drawn"], true);
    assert_eq!(shown["author_warnings"][0][0], 3);
}

#[test]
fn a_hidden_helper_leaves_its_calls_and_all_dates_in_place() {
    let source = r##"#![allow(unused)]
use std::fmt::Write;
pub fn lend(book: String) { // rustviz : hide helper
    println!("pages
    and chapters {book}");
}
fn title(s: &str) -> &str { s } // rustviz: hide
fn borrow() {
    let book = String::from("Maps 📚");
    lend(book);
}
"##;
    let hidden = page(source, &[]);
    let skip = page(&source.replace("hide", "skip"), &[]);
    for key in ["notes", "author_warnings"] {
        assert!(hidden[key] == skip[key], "{key}");
    }
    assert_eq!(
        hidden["height"].as_u64().unwrap() + 5 * 36,
        skip["height"].as_u64().unwrap()
    );
    assert!(hidden["author_warnings"].is_null());
    assert!(hidden["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("book moves into lend."));
    for (i, row) in [(0, 3), (1, 7)] {
        let entry = &hidden["inventory"][i];
        assert_eq!(entry["decision"], "Author");
        assert_eq!(entry["line"], row);
        assert_eq!(entry["hidden"], true);
        assert_eq!(entry["drawn"], false);
    }
    let code = Document::parse(hidden["code_panel"].as_str().unwrap()).unwrap();
    let mut rows = code.descendants().filter(|n| n.has_tag_name("text"));
    for (i, raw) in source.split('\n').enumerate() {
        if (3..=7).contains(&(i + 1)) {
            continue;
        }
        let row = rows.next().unwrap();
        assert_eq!(row.attribute("data-rv-line").unwrap(), (i + 1).to_string());
        let text: String = row
            .first_element_child()
            .unwrap()
            .next_siblings()
            .skip(1)
            .flat_map(|n| n.descendants())
            .filter(|n| n.is_text())
            .filter_map(|n| n.text())
            .collect();
        assert_eq!(text, raw);
    }
    assert!(rows.next().is_none());
}

#[test]
fn omit_only_the_requested_rows_even_at_the_ends() {
    let lines = |source: &str| {
        let reply = page(source, &[]);
        let doc = Document::parse(reply["code_panel"].as_str().unwrap()).unwrap();
        let numbers = doc
            .descendants()
            .filter_map(|row| row.attribute("data-rv-line"))
            .map(|n| n.parse::<usize>().unwrap())
            .collect::<Vec<_>>();
        (numbers, reply["height"].as_u64().unwrap())
    };
    // A directive at column zero and an ordinary blank row both stay.
    let source = "fn lend() {} // rustviz: hide\n\n// rustviz: skip\nfn read() {}\n\nfn keep() { // rustviz: hide\n\n}";
    let (rows, height) = lines(source);
    assert_eq!(rows, [2, 3, 4, 5]);
    assert_eq!(height, lines("\n\nfn read() {}\n").1);
    assert_eq!(lines("fn lend() {} // rustviz: hide"), (vec![], 50));
    assert_eq!(lines("fn lend() {} // rustviz: hide\n"), (vec![2], 58));
}

// A refusal changes only the advice to the author. An unknown
// directive of equal length leaves every physical byte position fixed.
fn retained(source: &str, flags: &[&str]) -> Value {
    let kept = page(source, flags);
    let control = page(&source.replace("rustviz: hide", "rustviz: none"), flags);
    for key in [
        "code_panel",
        "timeline_panel",
        "inventory",
        "height",
        "notes",
    ] {
        assert!(kept[key] == control[key], "{key}: {source}");
    }
    let warnings = kept["author_warnings"].as_array().unwrap();
    let requests: Vec<_> = source
        .lines()
        .enumerate()
        .filter(|(_, s)| s.contains("// rustviz: hide"))
        .map(|(i, _)| i + 1)
        .collect();
    assert_eq!(warnings.len(), requests.len(), "{source}");
    for (warning, row) in warnings.iter().zip(requests) {
        assert_eq!(warning[0], row);
        assert!(warning[1].as_str().unwrap().starts_with("hide "));
    }
    kept
}

#[test]
fn a_visible_copy_must_still_allow_a_mutable_borrow() {
    for source in [
        include_str!("../19/count_the_seats.rs"),
        r#"#![allow(unused)]
#[macro_use] extern crate std;
use std::println as format; // rustviz: hide
fn print(i: i32) {
    let mut x = format!("{i}");
    let y = x;
}"#,
        r#"#[derive(Clone)]
struct Ticket;
type Name = Ticket; // rustviz: hide
impl Copy for Name {}
fn sell(mut x: Ticket) { let y = x; }"#,
        r#"mod shelf { pub fn title() -> String { String::from("Maps") } }
use shelf::*;
fn title() -> i32 { 42 } // rustviz: hide
fn borrow() { let mut x = title(); let y = x; }"#,
        r#"fn r#Some(_: String) -> i32 { 3 } // rustviz: hide
fn sell(name: String) { let mut x = Some(name); let y = x; }"#,
    ] {
        let kept = retained(source, &[]);
        assert!(
            kept["timeline_panel"]
                .as_str()
                .unwrap()
                .contains("x is copied into y."),
            "{source}"
        );
        let edited = source.replace("let y = x;", "let y = x; let _loan = &mut x;");
        assert!(compiler_errors(&edited).is_empty());
        let erased = edited
            .lines()
            .map(|s| {
                if s.contains("// rustviz: hide") {
                    ""
                } else {
                    s
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            compiler_errors(&erased)
                .iter()
                .any(|e| e["code"]["code"] == "E0382"),
            "{source}"
        );
    }
}

#[test]
fn an_opaque_result_can_gain_or_lose_send_without_a_signature_change() {
    let source = r#"fn book() -> impl Sized { String::from("Maps") } // rustviz: hide
fn send<T: Send>(_: T) {}
fn library() { send(book()); }"#;
    retained(source, &[]);
    let shared = source.replace(r#"String::from("Maps")"#, "std::rc::Rc::new(1)");
    assert!(compiler_errors(&shared)
        .iter()
        .any(|e| e["code"]["code"] == "E0277"));
}

#[test]
fn keep_the_entry_tests_imports_and_bodies_that_can_supply_more_than_a_signature() {
    retained(
        r#"#![allow(unused)]
fn main() {} // rustviz: hide
#[test]
fn reads() {} // rustviz: hide
#[cfg_attr(any(), test)]
fn stays() {} // rustviz: hide
// An empty doc list disappears from the compiler attribute table.
#[doc()]
fn explain() {} // rustviz: hide
// An inner attribute appears only after the function heading.
fn shelve() { // rustviz: hide
    #![allow(dead_code)]
}
/// A book with a title.
fn book() {} // rustviz: hide
fn author() {} // rustviz: hide
use author as writer;
const fn seats() -> usize { 1 } // rustviz: hide
type Row = [(); seats()];
fn consume(book: String) {
    let other = book; // rustviz: hide
}
fn outer() { // rustviz: hide
    fn inner() {}
}
mod shelf {
    pub const PAGES: usize = 10;
    pub fn get() {} // rustviz: hide
}
"#,
        &[],
    );
    retained("#[test]\nfn reads() {} // rustviz: hide\n", &["--test"]);
}
