// shape: strings: HashMap entry().or_insert() word counts.
// Found by ver13 (probes/shapes/s37_entry_counts.rs).
use std::collections::HashMap;

fn main() {
    let text = String::from("a b a");
    let mut counts = HashMap::new();
    for w in text.split_whitespace() {
        let c = counts.entry(w).or_insert(0);
        *c += 1;
    }
    println!("{:?}", counts);
}
