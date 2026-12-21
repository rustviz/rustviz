include!("exercise.inc");
fn main() {
    let mut v = vec![1];
    let mut w = vec![2];
    let (mut r, mut s) = (&mut v, &mut w);
    for i in 0..5 {
        std::mem::swap(&mut r, &mut s);
        exercise(i % 2 == 0, r, None);
    }
    assert_eq!(v, [1, 5, 5]);
    assert_eq!(w, [2, 5, 5, 5]);
}
