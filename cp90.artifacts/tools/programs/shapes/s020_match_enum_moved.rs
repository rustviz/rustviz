enum Message {
    Text(String),
    Quit,
}

fn handle(message: Message) -> String {
    match message {
        Message::Text(body) => body,
        Message::Quit => String::from("bye"),
    }
}
