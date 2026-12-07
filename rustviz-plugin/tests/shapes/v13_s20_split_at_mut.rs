// shape: slices: split_at_mut then writes through both halves.
// Found by ver13 (probes/shapes/s20_split_at_mut.rs).
fn main() {
    let mut v = vec![1, 2, 3, 4];
    let (left, right) = v.split_at_mut(2);
    left[0] += right[0];
    right[1] = 10;
    println!("{:?}", v);
}
