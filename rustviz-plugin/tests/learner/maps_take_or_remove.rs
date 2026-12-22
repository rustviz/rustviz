use std::collections::HashMap;

fn take(shelf: &mut HashMap<String, u32>, name: &str) -> bool {
    if let Some(count) = shelf.get_mut(name) {
        if *count > 1 {
            *count -= 1;
        } else {
            shelf.remove(name);
        }
        true
    } else {
        false
    }
}

fn main() {
    let mut shelf = HashMap::from([(String::from("jam"), 2)]);
    while take(&mut shelf, "jam") {
        println!("{} kinds left", shelf.len());
    }
    println!("{shelf:?}");
}
