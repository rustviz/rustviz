// shape: patterns: match (&a, 1) with a binding through the reference.
// Found by ver13b (probes/f07min/m2.rs).
fn main() {
    let a = Some(String::from("a"));
    match (&a, 1) {
        (Some(t), 1) => println!("one {t}"),
        _ => println!("other"),
    }
}
