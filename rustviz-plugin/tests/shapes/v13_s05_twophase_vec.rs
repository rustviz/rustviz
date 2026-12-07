// shape: two-phase: v.push(v.len()) and v.insert(0, v[1]).
// Found by ver13 (probes/shapes/s05_twophase_vec.rs); class CR12.
fn main() {
    let mut v = vec![1, 2];
    v.push(v.len());
    v.insert(0, v[1]);
    let total: usize = v.iter().sum();
    v.push(total);
    println!("{:?}", v);
}
