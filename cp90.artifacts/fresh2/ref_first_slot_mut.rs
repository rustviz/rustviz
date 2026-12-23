fn first_empty(slots: &mut Vec<String>) -> Option<&mut String> {
    for slot in slots.iter_mut() {
        if slot.is_empty() {
            return Some(slot);
        }
    }
    None
}

fn main() {
    let mut slots = vec![String::from("sword"), String::new(), String::new()];

    if let Some(slot) = first_empty(&mut slots) {
        slot.push_str("shield");
    }

    for (index, slot) in slots.iter().enumerate() {
        println!("Slot {}: {}", index, slot);
    }
}
