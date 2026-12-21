include!("exercise.inc");
fn main() {
    let mut a = vec![1];
    let mut b = vec![2];
    for flag in [true, false] {
        let (r, x) = if flag {
            (&mut a, None)
        } else {
            (&mut b, Some(String::new()))
        };
        exercise(flag, r, x);
    }
    assert_eq!(a, [1, 5]);
    assert_eq!(b, [2, 5]);
}
