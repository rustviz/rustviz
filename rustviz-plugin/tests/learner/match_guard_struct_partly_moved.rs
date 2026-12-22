struct Order {
    item: String,
    note: Option<String>,
}

fn main() {
    let order = Order { item: String::from("soup"), note: Some(String::from("no salt")) };
    let line = match order {
        Order { item, note: Some(note) } if note.len() < 5 => format!("{item} ({note})"),
        Order { item, note: None } => item,
        Order { note, .. } => {
            println!("long note: {note:?}");
            String::from("ask the cook")
        }
    };
    println!("{line}");
}
