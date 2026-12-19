use std::collections::BTreeMap;
fn main() {
    let mut m = BTreeMap::new();
    let x = String::from("x");
    println!("{:?}", m.insert(x, String::from("y")));
}
