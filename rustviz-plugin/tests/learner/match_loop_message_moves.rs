enum Message {
    Quit,
    Text(String),
}

fn main() {
    for message in [Message::Text(String::from("hi")), Message::Quit] {
        match message {
            Message::Quit => println!("bye"),
            Message::Text(text) => {
                let shout = text + "!";
                println!("{shout}");
            }
        }
    }
}
