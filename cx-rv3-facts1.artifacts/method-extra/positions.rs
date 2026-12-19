use std::collections::BTreeMap;
struct Key(String);
fn main() {
    let mut map = BTreeMap::new();
    let one = String::from("k");
    let two = String::from("v");
    map.insert(one, Key(two));
    println!("{}", map.len());
}
