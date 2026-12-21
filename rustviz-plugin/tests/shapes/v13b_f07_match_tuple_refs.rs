// shape: patterns: match (a, b) on references and match (&a, len).
// Found by ver13b (probes/fresh/f07_match_tuple_refs.rs).
fn describe(a: &Option<String>, b: &Option<String>) -> String {
    match (a, b) {
        (Some(x), Some(y)) => format!("{x}+{y}"),
        (Some(x), None) => x.clone(),
        (None, Some(y)) => y.to_uppercase(),
        (None, None) => String::new(),
    }
}
fn main() {
    let a = Some(String::from("a"));
    let b = None;
    let s = describe(&a, &b);
    println!("{s} {:?}", a);
    match (&a, s.len()) {
        (Some(t), 1) => println!("one {t}"),
        _ => println!("other"),
    }
}
