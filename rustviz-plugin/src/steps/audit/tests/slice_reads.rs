use super::*;

#[test]
fn the_copy_is_of_one_element() {
    reject_word_change(
        "84/the_number_in_a_row",
        "One element is copied through row",
        "What row points to is copied",
    );
}

#[test]
fn a_slice_key_cannot_serve_two_reads() {
    use history::{Action, Input};
    paths::refused(
        "84/the_number_in_a_row",
        "sum",
        |_, h| {
            let mut keys = h.events.iter_mut().filter_map(|e| match &mut e.action {
                Action::Load {
                    index:
                        Some(history::Subscript {
                            key: Input::From(k),
                            ..
                        }),
                    ..
                } => Some(k),
                _ => None,
            });
            let first = *keys.next().unwrap();
            let second = keys.next().unwrap();
            assert_ne!(*second, first);
            *second = first;
            None
        },
        "different indirect source",
    );
}
