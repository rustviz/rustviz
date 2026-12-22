use std::collections::HashMap;
fn main() {
    let mut m: HashMap<String, Vec<i32>> = HashMap::new();
    let list = m.entry(String::from("a")).or_insert(Vec::new());
    list.push(1);
    list.push(2);
    println!("{}", m.len());
}
