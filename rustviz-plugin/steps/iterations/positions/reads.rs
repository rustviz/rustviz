//! The eight reads and the four ways back in 123-test-reads.md.
use super::*;

const HELPERS: &str = "fn visit(open: bool) {}\nfn below(count: i32) -> bool { true }\nfn view(open: &bool) -> bool { true }\n";

fn page_allows(r: &Value, row: usize) -> bool {
    let mut answer = None;
    for v in visits(r) {
        for g in v["gaps"].as_array().unwrap() {
            if g["inline"].is_number()
                || g["first"].as_u64().unwrap() as usize > row
                || (g["last"].as_u64().unwrap() as usize) < row
            {
                continue;
            }
            assert!(g["active"].is_null() || g["active"][3] == 3);
            let here = &g["slots"][3];
            let vote = here["through"]["read"].as_bool().unwrap();
            assert_eq!(here["read"], vote);
            assert_eq!(*answer.get_or_insert(vote), vote);
        }
    }
    answer.unwrap_or_else(|| panic!("missing insertion on L{row} in {}", r["name"]))
}

#[test]
fn the_loop_test_reads_the_address_on_each_arrival() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let mut count = 0;
    let mut denied = 0;
    for (form, ty, test, error) in [
        ("flag", "bool", "first", "E0503"),
        ("pattern", "bool", "let true = first", "E0503"),
        ("comparison", "i32", "first > 1", "E0503"),
        ("argument", "i32", "below(first)", "E0503"),
        ("borrow", "bool", "view(&first)", "E0502"),
        ("variant", "Option<String>", "let None = first", "E0503"),
        ("twice", "bool", "{ visit(first); first }", "E0503"),
        ("through", "&mut bool", "*first", "E0503"),
    ] {
        let mut source = HELPERS.to_string();
        let mut queries = vec![];
        let star = if form == "through" { "*" } else { "" };
        for original in ["first", "second"] {
            for next in ["first", "second"] {
                for (way, jump) in [
                    ("repeat", ""),
                    ("stop", "        break;\n"),
                    ("skip", "        continue;\n"),
                    ("either", "        if stop { break; }\n"),
                ] {
                    let name = format!("{form}_{original}_{next}_{way}");
                    let first = line(&source);
                    let mut body = format!("(mut first: {ty}, mut second: {ty}, stop: bool) {{\n    let mut page = &mut {star}{original};\n    while {test} {{\n");
                    let before = body.len();
                    writeln!(body, "        page = &mut {star}{next};").unwrap();
                    let changed = body.len();
                    body.push_str(jump);
                    body.push_str("    }\n");
                    let exit = body.len();
                    body.push_str("}\n");
                    let old = original == "first" || (way != "stop" && next == "first");
                    write!(source, "fn {name}{body}").unwrap();
                    queries.push((
                        name,
                        first,
                        body,
                        [(before, old), (changed, false), (exit, old)],
                    ));
                }
            }
        }
        let pages = checked_pages(dir.path(), &format!("read_{form}"), &source);
        assert_eq!(pages.len(), queries.len() + 3);
        let mut edited = HELPERS.to_string();
        let mut accepted = vec![];
        let mut answers = BTreeMap::new();
        for ((name, first, body, edits), r) in queries.into_iter().zip(pages.iter().skip(3)) {
            assert_eq!(r["name"], name);
            assert_eq!(r["written"]["Ok"]["bindings"][3]["name"], "page");
            for ((at, conflict), place) in edits.into_iter().zip(["before", "changed", "after"]) {
                let caption = format!("{place}_{name}");
                let row = first + line(&body[..at]) - 1;
                assert_eq!(page_allows(r, row), !conflict, "{caption} L{row}");
                count += 1;
                denied += usize::from(conflict);
                let start = edited.len();
                answers.insert(start, (caption.clone(), conflict.then_some(error)));
                write!(
                    edited,
                    "fn {caption}{}        let saved = &*page;\n{}",
                    &body[..at],
                    &body[at..]
                )
                .unwrap();
                if !conflict {
                    accepted.push(edited[start..].to_owned());
                }
            }
        }
        check_batch(dir.path(), &edited, &answers);
        assert_eq!(accepted.len(), 26);
        for (i, group) in accepted.chunks(13).enumerate() {
            let name = format!("after_reading_{form}_{i}");
            let source = format!("{HELPERS}{}", group.join(""));
            let drawn = checked_pages(dir.path(), &name, &source);
            assert_eq!(drawn.len(), group.len() + 3);
        }
    }
    assert_eq!((count, denied), (384, 176));
}
