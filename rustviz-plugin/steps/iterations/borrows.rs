//! One edited copy per question, even when many visits pay it.
use super::*;
use std::fmt::Write;

fn fresh(ty: &Value) -> String {
    match ty.as_str() {
        Some("String") => "String::new()".into(),
        Some("Bool") => "true".into(),
        Some("I32") => "2".into(),
        None => {
            let (kind, object) = ty.as_object().unwrap().iter().next().unwrap();
            if kind == "Whole" {
                return "fresh_value()".into();
            }
            if object.get("Whole").is_some() {
                return format!("fresh_{}()", kind.to_lowercase());
            }
            format!(
                "fresh_{}_{}()",
                kind.to_lowercase(),
                object.as_str().unwrap().to_lowercase()
            )
        }
        _ => panic!("no test expression for {ty}"),
    }
}

fn predictions(r: &Value, original: &str) -> BTreeMap<(usize, String), bool> {
    let mut questions = BTreeMap::new();
    let names = &r["written"]["Ok"]["bindings"];
    let paths = &r["values"]["Ok"];
    assert_eq!(paths["exits"], r["proof"]["Ok"]["exits"]);
    for leaf in paths["words"].as_array().unwrap() {
        for gap in leaf["value"]["gaps"].as_array().unwrap() {
            let line = gap["first"].as_u64().unwrap() as usize;
            let at = gap["inline"]
                .as_u64()
                .map(|n| n as usize)
                .unwrap_or_else(|| {
                    original
                        .split_inclusive('\n')
                        .take(line - 1)
                        .map(str::len)
                        .sum()
                });
            for (n, a) in gap["slots"].as_array().unwrap().iter().enumerate() {
                let index = gap["active"][n].as_u64().map_or(n, |i| i as usize);
                let var = &names[index];
                if !a["hidden_by"].is_null() {
                    continue;
                }
                let token = &var["token"];
                let name = &original[token["start"].as_u64().unwrap() as usize
                    ..token["end"].as_u64().unwrap() as usize];
                let ty = &var["ty"];
                let mut ask = |op: String, prediction: &Value| {
                    let read = prediction.as_bool().unwrap();
                    assert_eq!(*questions.entry((at, op)).or_insert(read), read);
                };
                ask(format!("let paper = &{name};"), &a["read"]);
                ask(format!("let paper = &mut {name};"), &a["exclusive"]);
                if !a["take"].is_null() {
                    ask(format!("let paper = {name};"), &a["take"]);
                }
                if let Some(through) = a.get("through") {
                    ask(format!("let paper = &*{name};"), &through["read"]);
                    ask(
                        format!("*{name} = {};", fresh(&ty["Mutable"])),
                        &through["write"],
                    );
                }
                ask(format!("{name} = {};", fresh(ty)), &a["assign"]);
            }
        }
    }
    questions
}

#[test]
fn edits_at_each_break_of_a_while() {
    edits(
        86,
        &[
            ("borrow_in_while", 10, 1057, 583),
            ("borrow_across_iterations", 10, 729, 341),
            ("choices_in_while", 13, 681, 362),
            ("longer_borrows", 4, 1014, 436),
            ("tests_in_while", 11, 735, 382),
            ("borrow_kept_by_a_copy", 4, 600, 274),
            ("where_the_use_is", 11, 394, 222),
            ("borrow_a_local", 11, 576, 364),
            ("borrow_again", 4, 463, 258),
            ("build_a_pair", 11, 368, 223),
            ("move_an_address", 4, 569, 292),
            ("after_a_read", 8, 706, 387),
            ("another_visit", 9, 1315, 697),
        ],
    );
}

pub(super) fn edits(step: u32, examples: &[(&str, usize, usize, usize)]) {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    for &(example, positive, count, denied) in examples {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("steps/{step}/{example}.rs"));
        let original = std::fs::read_to_string(&path).unwrap();
        let mut copy = format!("{original}\n");
        // Let the destination supply the type of an entire aggregate.
        copy.push_str(
            "
fn fresh_value<T>() -> T { unimplemented!() }
fn fresh_shared<T>() -> &'static T { unimplemented!() }
fn fresh_mutable<T>() -> &'static mut T { unimplemented!() }
",
        );
        // A fresh pointer returned by a private helper introduces no
        // additional restriction on a named binding in the example.
        for ty in ["String", "bool", "i32"] {
            for (kind, mutability) in [("shared", ""), ("mutable", "mut ")] {
                writeln!(
                    copy,
                    "fn fresh_{kind}_{}()->&'static {mutability}{ty}{{unimplemented!()}}",
                    ty.to_lowercase()
                )
                .unwrap();
            }
        }
        let rows = trace_path("checked", example, &path);
        let page = output("page", example, &path);
        let inventory = page["inventory"].as_array().unwrap();
        assert_eq!(rows.len(), inventory.len());
        let mut examples = 0;
        let mut all = BTreeMap::new();
        for (r, entry) in rows.iter().zip(inventory) {
            let name = r["name"].as_str().unwrap();
            assert_eq!(entry["name"], name);
            assert_eq!(entry["drawn"], name != "test_a_choice", "{name}");
            if name == "test_a_choice" {
                assert_eq!(entry["notice"], "TestChoice");
            }
            if r["written"]["Ok"]["iteration"].is_null() {
                continue;
            }
            examples += 1;
            let begin = original.find(&format!("fn {name}(")).unwrap() + 3 + name.len();
            let end = r["written"]["Ok"]["block"]["end"].as_u64().unwrap() as usize;
            for ((at, op), expected) in predictions(r, &original) {
                let row = original[..at].bytes().filter(|&c| c == b'\n').count() + 1;
                all.insert(
                    copy.len(),
                    (format!("{name} L{row}, byte {at}, {op}"), expected),
                );
                writeln!(
                    copy,
                    "fn {name}_above_{row}_{}{}{op}\n{}",
                    all.len(),
                    &original[begin..at],
                    &original[at..end]
                )
                .unwrap();
            }
        }
        assert_eq!((examples, all.len()), (positive, count), "{example}");
        let actual = diagnostics(dir.path(), &copy, &all.keys().copied().collect());
        for (offset, (label, allow)) in all {
            let errors = actual.get(&offset);
            assert_eq!(
                errors.is_none(),
                allow,
                "{label}, page says {}, compiler says {}",
                if allow { "yes" } else { "no" },
                errors.map_or_else(|| "yes".into(), |codes| format!("{codes:?}"))
            );
        }
        assert_eq!(actual.len(), denied, "{example}");
    }
}

#[test]
fn rejected_uses_across_iterations() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    for (code, tests) in [
        (
            include_str!("../86/borrow_lasts_too_long.rs"),
            [
                ("next_call_needs_b", "E0506"),
                ("last_use_on_the_return", "E0382 E0505"),
                ("borrow_of_a_local", "E0597"),
                ("held_after_body", "E0506"),
            ],
        ),
        (
            include_str!("../86/borrows_in_conflict.rs"),
            [
                ("assign_too_soon", "E0506"),
                ("use_before_a_write", "E0506"),
                ("borrow_before_reading", "E0502"),
                ("read_before_initializing", "E0381"),
            ],
        ),
    ] {
        let starts = tests.map(|(name, _)| code.find(&format!("fn {name}(")).unwrap());
        let result = diagnostics(dir.path(), code, &starts.into_iter().collect());
        for ((name, errors), start) in tests.into_iter().zip(starts) {
            assert_eq!(
                result[&start],
                errors.split_whitespace().map(str::to_owned).collect(),
                "{name}"
            );
        }
    }
}

#[test]
fn the_call_after_the_loop_needs_the_book() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let source = include_str!("../86/where_the_use_is.rs");
    let (original, _) = source.split_once("fn replace_before_any_use").unwrap();
    let (helper, body) = original.split_once("fn take_after_the_loop").unwrap();
    let (start, rest) = body.split_once("    }").unwrap();
    let edited = format!("{start}        let copy = s;\n    }}{rest}");
    let mut copies = helper.to_owned();
    let mut expected = BTreeMap::new();
    for (name, example, error) in [
        ("with_a_call", edited.clone(), Some("E0382")),
        ("without_a_call", edited.replace("take(s);", ""), None),
    ] {
        expected.insert(copies.len(), (name.to_owned(), error));
        writeln!(copies, "fn {name}{example}").unwrap();
    }
    check_batch(dir.path(), &copies, &expected);
}

#[test]
fn borrowing_a_local_in_a_loop() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let code = include_str!("../86/keep_a_local.rs");
    let mut expected = BTreeMap::new();
    for (name, error) in [
        ("move_before_the_call", "E0505"),
        ("use_after_the_body", "E0597"),
    ] {
        let start = code.find(&format!("fn {name}(")).unwrap();
        expected.insert(start, (name.to_owned(), Some(error)));
    }
    check_batch(dir.path(), code, &expected);
}

#[test]
fn a_later_use_can_prevent_the_change() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let code = include_str!("../86/read_after_a_change.rs");
    let mut expected = BTreeMap::new();
    for (name, error) in [
        ("read_after_a_push", "E0502"),
        ("use_both_addresses", "E0499"),
        ("use_the_ticket_again", "E0382"),
    ] {
        let start = code.find(&format!("fn {name}(")).unwrap();
        expected.insert(start, (name.to_owned(), Some(error)));
    }
    check_batch(dir.path(), code, &expected);
}
