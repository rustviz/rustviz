// nfix1 (Neon red team, p03 as written): a closure passed to a method is
// named by the callee as written (`or_insert_with`), never its full path.
use std::collections::HashMap;
use std::collections::hash_map::Entry;

pub fn upsert_labels(
    map: &mut HashMap<String, String>,
    key: String,
    val: String,
    fallback: String,
) -> usize {
    match map.entry(key) {
        Entry::Occupied(mut e) => {
            e.get_mut().push_str("!");
        }
        Entry::Vacant(e) => {
            e.insert(val);
        }
    }
    let backup_key = String::from("default");
    let slot = map.entry(backup_key).or_insert_with(|| fallback);
    slot.len()
}
