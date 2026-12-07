// shape: slices: slices of slices with split_at / split_at_mut.
// Found by ver13b (probes/fresh/f05_slices_of_slices.rs).
fn sum(xs: &[i32]) -> i32 {
    xs.iter().sum()
}
fn main() {
    let mut v = vec![1, 2, 3, 4, 5, 6];
    let mid = &v[1..5];
    let inner = &mid[1..3];
    let (left, right) = inner.split_at(1);
    println!("{} {} {}", sum(left), sum(right), sum(&mid[..1]));
    let tail = &mut v[3..];
    tail[0] = 40;
    let (x, y) = tail.split_at_mut(1);
    x[0] += y[0];
    println!("{:?}", v);
}
