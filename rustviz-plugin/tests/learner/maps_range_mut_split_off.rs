use std::collections::BTreeMap;

fn main() {
    let mut events = BTreeMap::new();
    events.insert(9, String::from("talk"));
    events.insert(14, String::from("tour"));
    events.insert(20, String::from("party"));
    for (hour, event) in events.range_mut(12..) {
        event.push_str(" (moved)");
        println!("{hour}: {event}");
    }
    let evening = events.split_off(&18);
    let first = events.first_key_value();
    println!("{first:?} {evening:?}");
}
