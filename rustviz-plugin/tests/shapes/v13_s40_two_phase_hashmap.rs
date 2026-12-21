// shape: two-phase: m.insert(m.len(), m[&0]) on a HashMap.
// Found by ver13 (probes/shapes/s40_two_phase_hashmap.rs); class CR12.
use std::collections::HashMap;

fn main() {
    let mut m: HashMap<usize, usize> = HashMap::new();
    m.insert(m.len(), 7);
    m.insert(m.len(), m[&0]);
    println!("{:?}", m);
}
