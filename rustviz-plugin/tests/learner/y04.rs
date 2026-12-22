use std::collections::HashMap;
fn main() {
    let mut m: HashMap<i32, String> = HashMap::new();
    m.insert(1, String::from("a"));
    let s = match m.get_mut(&1) {
        Some(s) => s,
        None => panic!("missing"),
    };
    s.push('b');
    println!("{}", m.len());
}
