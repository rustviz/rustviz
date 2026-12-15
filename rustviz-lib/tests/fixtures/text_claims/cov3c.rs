// The six executable callers exercise both arms. Expand the shared
// function in place since the installed driver uses a temporary crate.
use super::{render, Value};

fn check(panel: &Value, predicate: &str, words: &str) {
    assert!(
        panel["facts"]["text_claims"]["records"]
            .as_array()
            .unwrap()
            .iter()
            .any(
                |r| r["text"].as_str().unwrap().trim_end_matches('.') == words
                    && r["claims"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|c| c["template"] == predicate && c["oracle"] == "pass")
            ),
        "{predicate} did not prove {words}"
    );
}

#[test]
fn nullable_payload() {
    for src in [
        include_str!("cov3c/empty.rs"),
        include_str!("cov3c/after.rs"),
    ] {
        let panel = render(src, true, false, false);
        let records = panel["facts"]["text_claims"]["records"].as_array().unwrap();
        for r in records {
            let words = r["text"].as_str().unwrap();
            assert!(!words.contains("x is the owner of the resource"));
            assert!(!words.contains("r immutably borrows a resource"));
        }
        check(&panel, "owns", "x holds a value");
        check(&panel, "borrow.issue", "r immutably borrows a value");
    }
}

#[test]
fn local_drop_returns_the_argument() {
    let panel = render(include_str!("cov3c/shadow.rs"), true, false, false);
    check(&panel, "binding.consume", "x's resource is moved to drop");
    check(
        &panel,
        "binding.consume",
        "y's resource is moved into drop, which drops it",
    );
    assert!(!panel["facts"]["text_claims"]["records"]
        .to_string()
        .contains("x's resource is moved into drop, which drops it"));
}

fn probe(src: &str) {
    let src = src.replace(
        "include!(\"exercise.inc\");",
        include_str!("cov3c/exercise.inc"),
    );
    let panel = render(&src, true, true, false);
    for (subject, heading) in [("a", "If branch"), ("b", "Else branch")] {
        assert!(panel["facts"]["text_claims"]["records"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["qualifier"] == heading
                && r["text"]
                    .as_str()
                    .unwrap()
                    .starts_with(&format!("the value {subject} points to"))
                && r["claims"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|c| c["template"] == "borrow.caller" && c["oracle"] == "pass")));
    }
    for (predicate, words) in [
        ("borrow.end", "sample is no longer immutably borrowed"),
        ("binding.install", "Copy from the Some payload of countable to copied"),
        ("binding.install", "Move from the Some payload of owned to taken"),
        ("binding.consume", "Part of owned's value (the Some payload of owned) is moved to taken"),
        ("flow.stored", "input's resource is moved to a tuple"),
        ("init.staged", "This branch's value holds references to buffer; it is stored in carried after the branches join"),
        ("binding.install", "Move from the value returned by String::from to field 0 of bundle"),
        ("binding.install", "Copy from 23 to field 1 of bundle"),
        ("binding.install", "Move from the value returned by String::from to element 2 of values"),
        ("binding.consume", "staged's resource is moved to receive"),
        ("binding.consume", "old's value is moved into drop, which drops it (including the String it holds, if any)"),
        ("moved", "Move from staged to receive"),
        ("binding.fork", "tag has a separate timeline path for each branch of this conditional"),
        ("init.staged", "This branch's value owns a resource; it is stored in staged after the branches join"),
        ("binding.bracket", "r holds an immutable reference. r is a shared reference to words"),
        ("borrow.end", "push no longer borrows the resource owner points to"),
        ("borrow.end", "When the iterator runs out of items, the `for` loop's borrow of words ends. This borrow no longer restricts access to words"),
        ("borrow.end", "r's immutable borrow ends; the borrow checker tracks a borrow of words here"),
        ("borrow.end", "len no longer borrows the resource label points to"),
        ("borrow.origin", "choices.0's value is immutably borrowed by selected when field 0 is Some. choices.0 is read-only while the borrow is live"),
        ("borrow.origin", "choices.1's value is immutably borrowed by selected when field 0 is None and field 1 is Some. choices.1 is read-only while the borrow is live"),
        ("borrow.origin", "The resource label points to is immutably borrowed by clone"),
        ("binding.install", "Move from the value previously taken from pair.0 to final_text"),
        ("binding.fork", "pair.0 has a separate timeline path for each branch of this conditional"),
        ("binding.fork", "pair.1 has a separate timeline path for each branch of this conditional"),
        ("borrow.end", "r's immutable borrow ends; this is the borrow of pair.1"),
        ("binding.install", "Copy from 3 to element 0 of digits, 1 to element 1 of digits and 4 to element 2 of digits"),
        ("binding.install", "Move from the value returned by String::from to element 1 of words"),
        ("moved", "Move from south to north"),
        ("moved", "Move from east to south"),
        ("moved", "Move from source to saved"),
        ("binding.install", "Move from the value previously taken from source to saved"),
        ("moved", "Move from alpha to right"),
        ("moved", "Move from beta to left"),
        ("flow.moved", "Move from the Some payload of owned to taken"),
        ("flow.copied", "Copy from the Some payload of countable to copied"),
        ("binding.drop", "On this path, any initialized value still held by ticket is dropped here"),
        ("binding.drop", "ticket goes out of scope. Any initialized resource still held here is dropped; a runtime drop flag allows the drop only if a value remains initialized"),
        ("binding.drop", "parts.0 goes out of scope. Any initialized resource still held here is dropped; a runtime drop flag allows the drop only if a value remains initialized"),
        ("binding.drop", "words goes out of scope. Its resource is dropped (including every String it holds)"),
    ] {
        check(&panel, predicate, words);
    }
}

macro_rules! exercise {
    ($($case:ident),*) => {$(
        #[test]
        fn $case() {
            probe(include_str!(concat!("cov3c/", stringify!($case), ".rs")));
        }
    )*}
}

exercise!(arms, capture, changes, partial, payload, rotate);
