use std::collections::HashMap;
fn count(m: &mut HashMap<String, i32>, w: &str) {
    if let Some(n) = m.get_mut(w) {
        *n += 1;
        return;
    }
    m.insert(w.to_string(), 1);
    println!("{}", m.len());
}
fn main() {
    let mut m = HashMap::new();
    count(&mut m, "a");
    count(&mut m, "a");
}
