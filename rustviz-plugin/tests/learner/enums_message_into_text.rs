enum Message {
    Quit,
    Write(String),
    Move { x: i32, y: i32 },
}
impl Message {
    fn into_text(self) -> String {
        match self {
            Message::Quit => String::from("quit"),
            Message::Write(text) => text,
            Message::Move { x, y } => format!("{x},{y}"),
        }
    }
}
fn main() {
    let msgs = vec![
        Message::Write(String::from("hi")),
        Message::Move { x: 1, y: 2 },
        Message::Quit,
    ];
    for m in msgs {
        println!("{}", m.into_text());
    }
}
