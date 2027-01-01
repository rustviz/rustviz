#![allow(unused)]

struct Tag(u8);

struct Card {
    title: String,
    note: String,
    r#type: Tag,
    count: usize,
}

fn untouched(card: Card) {}

fn only_title(card: Card) {
    println!("{}", card.title);
}

mod records {
    pub struct Entry {
        pub name: String,
        secret: String,
    }
}

fn visible(entry: records::Entry) {
    println!("{}", entry.name);
}

#[repr(packed)]
struct Packet {
    byte: u8,
    word: u32,
}

fn packet(p: Packet) {
    let q = p;
}

struct Point {
    x: String,
    y: i32,
}

fn select(p: Point) -> String {
    p.x
}
