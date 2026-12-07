// shape: closures: a closure capturing a reference inside iter().map().
// Found by ver13 (probes/shapes/s25_closure_capture_ref_map.rs).
fn main() {
    let offset = String::from("++");
    let names = vec![String::from("a"), String::from("b")];
    let tagged: Vec<String> = names.iter().map(|n| format!("{offset}{n}")).collect();
    println!("{:?} {offset} {}", tagged, names.len());
}
