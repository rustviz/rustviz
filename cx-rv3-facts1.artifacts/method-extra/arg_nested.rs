use std::collections::BTreeMap;
fn main() {
    let mut m = BTreeMap::new();
    let x = String::from("one");
    m.insert(String::from("hello"), String::from("world"));
    m.insert(String::from("hi"), x);
    let mut y = Vec::new();
    let mut z = Vec::new();
    y.insert(0, String::from("y")); z.insert(0, String::from("z"));
    let p = String::from("a");
    let q = String::from("b");
    m.insert(p, q);
}
