// shape: smart pointers: deref coercion &String / &Box<String> to &str.
// Found by ver13 (probes/shapes/s14_deref_coercion_str.rs).
fn count(s: &str) -> usize {
    s.len()
}

fn main() {
    let owned = String::from("hello");
    let boxed = Box::new(String::from("box"));
    let a = count(&owned);
    let b = count(&boxed);
    println!("{a} {b} {owned} {boxed}");
}
