// shape: patterns: nested Option<Option<String>> with if let.
// Found by ver13 (probes/shapes/s28_nested_option_iflet.rs).
fn main() {
    let nested: Option<Option<String>> = Some(Some(String::from("deep")));
    if let Some(Some(s)) = nested {
        println!("{s}");
    } else {
        println!("none");
    }
}
