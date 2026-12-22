use std::collections::HashMap;

fn main() {
    let mut house: HashMap<String, HashMap<&str, u32>> = HashMap::new();
    for (room, thing, count) in [("hall", "lamp", 1), ("den", "chair", 2), ("hall", "lamp", 3)] {
        let things = house.entry(room.to_string()).or_default();
        let total = things.entry(thing).or_insert(0);
        *total += count;
    }
    if let Some(hall) = house.get("hall") {
        let lamps = hall.get("lamp").unwrap_or(&0);
        println!("{lamps} lamps");
    }
    house.retain(|_, things| things.len() > 1);
    println!("{house:?}");
}
