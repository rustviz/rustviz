enum Message {
    Quit,
    Write(String),
    Move { x: i32, y: i32 },
}

fn main() {
    let m = Message::Write(String::from("hi"));

    match m {
        Message::Quit => println!("quit"),
        Message::Write(text) => println!("{text}"),
        Message::Move { x, y } => println!("{x} {y}"),
    }
}
