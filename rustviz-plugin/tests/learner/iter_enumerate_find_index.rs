fn position(items: &[String], wanted: &str) -> Option<usize> {
    for (index, item) in items.iter().enumerate() {
        if item == wanted {
            return Some(index);
        }
    }
    None
}

fn main() {
    let mut items = vec![String::from("pen"), String::from("cup")];
    let found = position(&items, "cup");
    if let Some(index) = found {
        let cup = items.remove(index);
        println!("took {cup}");
    }
    println!("{items:?}");
}
