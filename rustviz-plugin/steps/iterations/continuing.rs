//! Every physical insertion has one answer, even if another
//! iteration can reach it through a different arm.
use super::*;

#[test]
fn edit_before_a_continue_or_after_its_arm() {
    borrows::edits(
        87,
        &[
            ("continuing", 14, 617, 440),
            ("read_on_return", 10, 1047, 648),
            ("other_ways", 13, 403, 277),
            ("returning_a_book", 11, 1021, 620),
            ("choose_a_jump", 12, 496, 325),
            ("next_page", 11, 1293, 654),
            ("at_the_header", 10, 598, 368),
        ],
    );
}

#[test]
fn skipping_the_repair_is_a_new_way_to_lose_the_value() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let source = include_str!("../87/cannot_continue.rs");
    let tests = [
        ("skip_the_repair", &["E0382"][..]),
        ("assign_before_continue", &["E0384"]),
        ("need_the_next_read", &["E0506"]),
        ("borrow_the_moved_copy", &["E0382", "E0596"]),
    ];
    let by_name = |name: &str| source.find(&format!("fn {name}(")).unwrap();
    let starts = tests.iter().map(|(name, _)| by_name(name)).collect();
    let mut got = diagnostics(dir.path(), source, &starts);
    for (name, codes) in tests {
        let expected: BTreeSet<String> = codes.iter().map(|s| s.to_string()).collect();
        assert_eq!(got.remove(&by_name(name)), Some(expected), "{name}");
    }
    assert!(got.is_empty());
}
