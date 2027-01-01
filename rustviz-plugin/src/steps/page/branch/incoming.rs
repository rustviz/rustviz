//! A split following a join can select only some earlier
//! arrivals. Retain the incoming state of each such group.
use super::*;

pub(super) fn separate(arms: &[Vec<&mut Visit<'_>>], f: &Function) -> Vec<BTreeMap<Slot, Brush>> {
    let mut strokes = vec![BTreeMap::new(); arms.len()];
    for slot in 0..f.bindings.len() {
        let mut states = arms.iter().map(|visits| {
            visits
                .iter()
                .filter_map(|v| v.strokes[slot])
                .reduce(Brush::meet)
        });
        let first = states.next().unwrap();
        if states.all(|s| s == first) {
            continue;
        }
        for (arm, map) in arms.iter().zip(&mut strokes) {
            if let Some(state) = arm
                .iter()
                .filter_map(|v| v.strokes[slot])
                .reduce(Brush::meet)
            {
                map.insert(slot, state);
            }
        }
    }
    strokes
}
