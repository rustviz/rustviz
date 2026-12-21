enum Message {
    Data(u8, String),
    Other,
}

fn main() {
    let msg = Message::Data(4, String::from("text"));
    assert!(matches!(msg, Message::Data(4, ref x) if x == "text"));
}
