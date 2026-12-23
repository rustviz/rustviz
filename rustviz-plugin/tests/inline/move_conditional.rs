fn archive(message: String) -> usize {
    println!("Archived: {}", message);
    message.len()
}

fn main() {
    let message = String::from("Meeting at noon");
    let urgent = message.contains("now");
    let mut inbox = Vec::new();

    if urgent {
        inbox.push(message);
    } else {
        let size = archive(message);
        println!("{} bytes archived", size);
    }

    let message = String::from("Lunch?");
    inbox.push(message);
    println!("Inbox: {:?}", inbox);
}
