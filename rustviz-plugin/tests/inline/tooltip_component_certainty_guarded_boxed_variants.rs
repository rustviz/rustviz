enum Message { Text(String), Pair(String, String) }
fn run(packet: Box<Message>) {
    match *packet {
        Message::Text(item) if !item.is_empty() => drop(item),
        Message::Pair(item, _) => drop(item),
        _ => (),
    }
}
