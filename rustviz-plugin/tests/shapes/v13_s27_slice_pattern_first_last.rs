// shape: slices: [first, .., last] / [only] / [] returning references.
// Found by ver13 (probes/shapes/s27_slice_pattern_first_last.rs); class CR74.
fn ends(v: &[String]) -> Option<(&String, &String)> {
    match v {
        [first, .., last] => Some((first, last)),
        [only] => Some((only, only)),
        [] => None,
    }
}

fn main() {
    let v = vec![String::from("a"), String::from("b"), String::from("c")];
    let e = ends(&v);
    println!("{:?}", e);
}
