// shape: option juggling: HashMap::get_mut with a conditional move into the found list.
// Found by ver13b (probes/fresh/f15_get_mut_maybe_move.rs).
use std::collections::HashMap;
fn main() {
    let mut groups: HashMap<String, Vec<String>> = HashMap::new();
    let key = String::from("fruit");
    groups.insert(key.clone(), Vec::new());
    let item = String::from("apple");
    if let Some(list) = groups.get_mut(&key) {
        list.push(item);
    }
    let n = groups.get(&key).map(|l| l.len()).unwrap_or(0);
    println!("{n} {key}");
}
