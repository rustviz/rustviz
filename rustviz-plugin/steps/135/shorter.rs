#![allow(unused)]
fn show(s: &String) {}
fn send(s: String) {}

fn read_and_give(take: bool) {
    let name = Some(String::from("Ada"));
    let r = &name;
    match r {
        Some(s) => show(s),
        None => (),
    }
    if take {
        if let Some(text) = name {
            send(text);
        }
    }
}

enum Letter {
    One(String),
    Pair(String, String),
    Post { address: String },
}

fn single(x: String) {
    let mail = Letter::One(x);
}

fn pair(x: String, y: String) {
    let mail = Letter::Pair(x, y);
}

fn addressed(x: String) {
    let mail = Letter::Post { address: x };
}

struct Item {
    label: String,
}

fn unpack(item: Item) {
    let Item { label } = item;
    send(label);
}
