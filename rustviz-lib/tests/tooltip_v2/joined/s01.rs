use std::collections::HashMap;
fn get(m: &mut HashMap<u32, String>, k: u32) -> &mut String {
    if m.contains_key(&k) { return m.get_mut(&k).unwrap(); }
    m.insert(k, String::new());
    m.get_mut(&k).unwrap()
}
fn main() {
    let mut m = HashMap::new();
    get(&mut m, 1).push('a');
    println!("{:?}", m);
}
