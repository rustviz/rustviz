// shape: strings: zip().rev() over two borrowed vectors.
// Found by ver13b (probes/fresh/f14_zip_rev_format.rs).
fn main() {
    let keys = vec![String::from("a"), String::from("b")];
    let vals = vec![1, 2];
    let mut pairs = Vec::new();
    for (k, v) in keys.iter().zip(vals.iter()).rev() {
        pairs.push(format!("{k}={v}"));
    }
    let joined = pairs.join(",");
    println!("{joined} {}", keys.len());
}
