#![allow(unused)]

enum Message {
    Empty,
    Label(String),
    Order { name: String, copies: usize },
}

use Message::Label as Pack;

fn label(text: String) -> Message {
    let tag = Pack(text);
    tag
}

fn order(name: String) -> Option<Message> {
    Some(Message::Order { copies: 2, name })
}

fn clear(mut item: Option<String>) {
    let old = &item;
    item = None;
}

fn send(m: Message) {}

fn forward(text: String) {
    send(Pack(text));
    send(Message::Empty);
}

struct Ticket;
struct Blank {}

fn unused(s: String) {
    Ticket;
    (s,);
    Blank {};
}
