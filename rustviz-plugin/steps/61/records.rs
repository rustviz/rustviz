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

struct Parcel {
    first: String,
    tag: Tag,
    second: String,
    spare: String,
}

fn label(p: Parcel) {
    let id = p.tag;
}

fn first(p: Parcel) {
    let text = p.first;
}

fn discard_tag(mut p: Parcel, q: Parcel) {
    let id = p.tag;
    p = q;
    let text = p.second;
}

fn later(other: Point) {
    let p;
    let a = 0;
    p = other;
    let x = p.x;
    let y = p.y;
}

fn typed(other: Point) {
    let p: Point;
    let a = 0;
    p = other;
    let x = p.x;
    let y = p.y;
}
