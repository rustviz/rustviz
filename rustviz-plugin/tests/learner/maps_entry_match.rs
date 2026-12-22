use std::collections::HashMap;
use std::collections::hash_map::Entry;

fn register(users: &mut HashMap<String, u32>, name: String, age: u32) -> bool {
    match users.entry(name) {
        Entry::Occupied(mut slot) => {
            slot.insert(age);
            false
        }
        Entry::Vacant(slot) => {
            slot.insert(age);
            true
        }
    }
}

fn main() {
    let mut users = HashMap::new();
    let name = String::from("Ann");
    let added = register(&mut users, name.clone(), 30);
    println!("{name} added: {added}");
    register(&mut users, name, 31);
    println!("{:?}", users);
}
