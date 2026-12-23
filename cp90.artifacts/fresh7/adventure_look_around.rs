struct Room {
    description: String,
    items: Vec<String>,
}

fn look(room: &Room) {
    println!("{}", room.description);
    if room.items.is_empty() {
        println!("The room is empty.");
        return;
    }
    for item in &room.items {
        println!("You see a {}.", item);
    }
}

fn take_item(room: &mut Room) -> Option<String> {
    room.items.pop()
}

fn main() {
    let mut cellar = Room {
        description: String::from("A damp cellar."),
        items: vec![String::from("rusty key")],
    };

    look(&cellar);
    if let Some(item) = take_item(&mut cellar) {
        println!("You take the {}.", item);
    }
    look(&cellar);
}
