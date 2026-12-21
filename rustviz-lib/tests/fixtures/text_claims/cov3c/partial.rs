include!("exercise.inc");
fn main() {
    let mut pair = ((Some(String::from("a")), vec![]), vec![]);
    let old = pair.0.0;
    exercise(true, &mut pair.0.1, old);
    pair.0.0 = None;
    exercise(false, &mut pair.1, pair.0.0);
    assert_eq!(pair.0.1, pair.1);
}
