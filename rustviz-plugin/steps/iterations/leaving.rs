//! The same physical edit must work on every approach, including
//! a later departure through an entirely different arm.
use super::*;

#[test]
fn edit_before_or_after_a_break() {
    borrows::edits(
        87,
        &[
            ("leaving", 9, 391, 280),
            ("books_at_break", 12, 670, 454),
            ("borrow_and_leave", 12, 1393, 815),
            ("borrows_on_exit", 12, 912, 534),
            ("leaving_with_a_book", 12, 952, 625),
            ("after_a_break", 9, 458, 327),
        ],
    );
}

#[test]
fn an_early_exit_does_not_initialize_another_exit() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let program = include_str!("../87/missing_book.rs");
    let answers = [("set_if_open", "E0381"), ("take_again", "E0382")]
        .into_iter()
        .map(|(name, code)| {
            (
                program.find(&format!("fn {name}(")).unwrap(),
                (name.to_string(), Some(code)),
            )
        })
        .collect();
    check_batch(dir.path(), program, &answers);
}
