use std::collections::HashMap;
use std::collections::hash_map::Entry;

fn main() {
    let mut loans = HashMap::from([(String::from("Emma"), 2)]);
    let title = String::from("Emma");
    match loans.entry(title) {
        Entry::Occupied(mut slot) => {
            *slot.get_mut() -= 1;
            if *slot.get() == 0 {
                let (book, _) = slot.remove_entry();
                println!("{book} is back");
            }
        }
        Entry::Vacant(slot) => {
            println!("{} was never lent", slot.key());
        }
    }
    println!("{loans:?}");
}
