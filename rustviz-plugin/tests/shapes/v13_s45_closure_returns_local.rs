// shape: closures: a closure that returns a local it built.
// Found by ver13 (probes/shapes/s45_closure_returns_local.rs); class NC2.
fn main() {
    let seed = 3;
    let make = || {
        let mut v = Vec::new();
        v.push(seed);
        v
    };
    let made = make();
    println!("{:?}", made);
}
