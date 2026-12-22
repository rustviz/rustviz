use std::collections::HashMap;
fn main() {
    let mut m: HashMap<String, i32> = HashMap::new();
    let key = String::from("a");
    if !m.contains_key(&key) {
        m.insert(key.clone(), 0);
    }
    let n = m.get_mut(&key).unwrap();
    *n += 1;
    println!("{key} {}", m[&key]);
}
