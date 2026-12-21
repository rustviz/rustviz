// shape: loops: keeping the best reference while iterating.
// Found by ver13 (probes/shapes/s30_best_ref_loop.rs).
fn main() {
    let v = vec![3, 9, 4];
    let mut best = &v[0];
    for x in &v {
        if x > best {
            best = x;
        }
    }
    println!("{best}");
}
