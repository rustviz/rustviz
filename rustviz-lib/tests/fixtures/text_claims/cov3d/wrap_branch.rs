fn exercise(left: bool) {
    let picked = if left { Some(String::from("a")) } else { Some(String::new()) };
    assert_eq!(picked.unwrap().len(), usize::from(left));
}
fn main() {
    exercise(false);
    exercise(true);
}
