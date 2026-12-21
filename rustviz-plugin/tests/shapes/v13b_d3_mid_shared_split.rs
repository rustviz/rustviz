// shape: slices: a shared reborrow split from an intermediate slice.
// Found by ver13b (probes/sib/d3_mid_shared_split.rs).
fn main() {
    let v = vec![1, 2, 3, 4, 5];
    let mid = &v[..];
    let inner = &mid[1..4];
    let (l, r) = inner.split_at(1);
    println!("{}", l[0]);
    println!("{} {}", r[0], mid[0]);
}
