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
        hidden["height"].as_u64().unwrap() + 4 * 36,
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
        if i == 2 {
            let marker = rows.next().unwrap();
            assert_eq!(
                marker.text(),
                Some("Lines 3 to 7 not shown: `lend`, `title`.")
            );
            assert!(!marker.has_attribute("data-rv-line"));
        }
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
    assert_eq!(height, lines("\n\n\nfn read() {}\n\n").1);
    assert_eq!(lines("fn lend() {} // rustviz: hide"), (vec![], 58));
    assert_eq!(lines("fn lend() {} // rustviz: hide\n"), (vec![2], 94));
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

fn omissions(code: &str) -> Vec<String> {
    let doc = Document::parse(code).unwrap();
    doc.descendants()
        .filter(|n| n.attribute("data-rv-kind") == Some("omission"))
        .map(|n| {
            assert!(n.attribute("data-rv-line").is_none());
            assert!(n.attribute("data-rv-id").is_none());
            assert!(n.attribute("data-rv-tracks").is_none());
            assert_eq!(n.attribute("style"), Some("fill:var(--rv-comment)"));
            n.text().unwrap().to_owned()
        })
        .collect()
}

#[test]
fn a_comment_leaves_with_the_function_it_describes() {
    let src = include_str!("../92/a_comment_on_its_helper.rs");
    let p = page(src, &[]);
    let code = p["code_panel"].as_str().unwrap();
    assert_eq!(omissions(code), ["Lines 7 to 8 not shown: `give`."]);
    assert!(!code.contains("takes ownership"));
    assert!(code.contains("look"));
    assert!(compiler_errors(src).is_empty());
    assert_eq!(p["inventory"][1]["line"], 8);

    let p = page(include_str!("../92/comments_and_strings.rs"), &[]);
    let code = p["code_panel"].as_str().unwrap();
    assert_eq!(omissions(code), ["Lines 7 to 9 not shown: `lend`."]);
    assert!(code.contains("fn lend()") && code.contains("use shelf::lend"));
    assert!(code.contains("the note ends here"));
    assert!(!code.contains("About the helper") && !code.contains("This too"));
    assert!(p["author_warnings"].is_null());

    let p = page(include_str!("../92/borrow_a_ticket.rs"), &[]);
    let code = p["code_panel"].as_str().unwrap();
    assert_eq!(
        omissions(code),
        [
            "Lines 3 to 7 not shown: `next`, `wait`.",
            "Line 11 not shown: `ticket`."
        ]
    );
    assert!(code.contains("A blank line separates"));
    assert!(!code.contains("supplied with"));
    let p = page("\u{200e}// The helper.\nfn hide() {} // rustviz: hide", &[]);
    assert_eq!(
        omissions(p["code_panel"].as_str().unwrap()),
        ["Lines 1 to 2 not shown: `hide`."]
    );
}

#[test]
fn the_printed_signature_must_explain_the_copy() {
    let source = include_str!("../92/two_titles.rs");
    let kept = retained(source, &[]);
    assert_eq!(kept["author_warnings"][0][0], 3);
    assert!(kept["author_warnings"][0][1]
        .as_str()
        .unwrap()
        .contains("name elsewhere on line 2"));
    assert!(kept["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("x is copied into y."));
    let other = source
        .replace("cfg(any())", "cfg(all())")
        .replace("fn title() -> i32 { 42 }", "");
    super::super::check_compiler(&other, &[("E0382", 8, 7)]);
}

#[test]
fn another_definition_or_import_can_be_anywhere_in_the_listing() {
    for extra in [
        "mod shelf { fn title() {} }",
        "struct Book; impl Book { fn title() {} }",
        "fn look() { let title = 1; }",
        "use std::fmt::Write as title;",
        "#[cfg(any())] use shelf::{read as r#title};",
        "#[cfg(any())] fn r#title() {}",
        "macro_rules! word { (fn $name:ident()) => { $name() }; }
         fn read() { word!(fn title()); }",
        "macro_rules! read { (enum Book { Plain, $name:ident() }) => { $name() }; }
         fn call() { read!(enum Book { Plain, title() }); }",
    ] {
        let src = format!("fn title() {{}} // rustviz: hide\n{extra}\n");
        let p = retained(&src, &[]);
        assert!(
            p["author_warnings"][0][1]
                .as_str()
                .unwrap()
                .contains("name elsewhere"),
            "{extra}"
        );
    }

    let source = "fn café() {} // rustviz: hide\n#[cfg(any())] use shelf::cafe\u{301};";
    retained(source, &[]);
    // A call or an actual use as a function value is evidence.
    let p = page(
        r#"fn ready() -> bool { true } // rustviz: hide
fn read() {
    let check = ready;
    assert!(ready());
    println!("{}", ready());
}"#,
        &[],
    );
    assert_eq!(p["inventory"][0]["hidden"], true);
}

#[test]
fn keep_both_parts_of_a_comment_that_starts_beside_code() {
    let source = include_str!("../92/a_second_look.rs");
    let p = retained(source, &[]);
    assert_eq!(p["author_warnings"][0][0], 5);
    assert!(p["author_warnings"][0][1]
        .as_str()
        .unwrap()
        .contains("comment"));
    assert!(p["code_panel"]
        .as_str()
        .unwrap()
        .contains("if give comes before it."));
    assert!(compiler_errors(source).is_empty());
    let blank = source.replace("\n// if", "\n\n// if");
    let p = page(&blank, &[]);
    assert_eq!(
        omissions(p["code_panel"].as_str().unwrap()),
        ["Lines 5 to 6 not shown: `give`."]
    );
}

#[test]
fn a_macro_argument_can_supply_both_a_call_and_a_declaration() {
    let source = include_str!("../92/a_function_in_a_macro.rs");
    let p = retained(source, &[]);
    assert_eq!(p["author_warnings"][0][0], 9);
    assert!(p["author_warnings"][0][1]
        .as_str()
        .unwrap()
        .contains("line 8"));
    assert!(p["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("x is copied into y."));
    let other = source
        .replace("cfg(any())", "cfg(all())")
        .replace("fn title() -> i32 { 42 }", "");
    super::super::check_compiler(&other, &[("E0382", 14, 13)]);
}

#[test]
fn recognise_the_macro_definition_at_the_written_call() {
    let helper = "fn ready() -> bool { true } // rustviz: hide\n";
    let ordinary = r#"use std::println as show;
fn read() {
    debug_assert!(ready());
    show!("{}", ready());
}"#;
    let p = page(&format!("{helper}{ordinary}"), &[]);
    assert_eq!(
        p["inventory"][0]["hidden"], true,
        "{:?}",
        p["author_warnings"]
    );

    for example in [
        r#"macro_rules! println { ($e:expr) => { std::println!("{}", $e) }; }
fn read() { println!(ready()); }"#,
        r#"macro_rules! read { ($e:expr) => { $e }; }
fn show() { println!("{}", read!(ready())); }"#,
        r#"macro_rules! read { ($e:expr) => { $e }; }
fn show() { read!(println!("{}", ready())); }"#,
    ] {
        let p = retained(&format!("{helper}{example}"), &[]);
        assert!(p["author_warnings"][0][1]
            .as_str()
            .unwrap()
            .contains("line 3"));
    }
}

#[test]
fn an_ineffective_hide_explains_the_obstacle() {
    for (source, why) in [
        (
            "#[cfg(any())] use shelf::*;\nfn read() {} // rustviz: hide",
            "glob",
        ),
        ("/// Read this.\nfn read() {} // rustviz: hide", "attribute"),
        (
            "mod shelf {\nfn read() {} // rustviz: hide\n}",
            "crate root",
        ),
        ("const fn read() {} // rustviz: hide", "const"),
        (
            "fn read() { fn look() {} } // rustviz: hide",
            "another definition",
        ),
        (
            "fn read() {\nlet x = 1; // rustviz: hide\n}",
            "active free function",
        ),
        ("fn read() {} fn look() {} // rustviz: hide", "same lines"),
    ] {
        let p = retained(source, &[]);
        let message = p["author_warnings"][0][1].as_str().unwrap();
        assert!(message.contains(why), "{source} gave {message}");
    }
}
