include!("exercise.inc");
fn main() {
    let mut values = vec![];
    let mut slot = Some(&mut values);
    while let Some(r) = slot.take() {
        let first = r.is_empty();
        exercise(first, r, Some(String::from("x")));
        if first { slot = Some(r); }
    }
    assert_eq!(values, [5, 5]);
}
