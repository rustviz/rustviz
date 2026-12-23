enum Message {
    Text(String),
    Pair(String, u32),
}

fn send(packet: Message) -> usize {
    match packet {
        Message::Text(item) if !item.is_empty() => item.len(),
        Message::Pair(item, _) => item.len() + 1,
        _ => 0,
    }
}

fn main() {
    println!("{}", send(Message::Text(String::new())));
}
