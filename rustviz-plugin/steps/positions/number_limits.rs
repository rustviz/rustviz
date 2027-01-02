#![allow(unused)]

mod desk {
    pub struct Entry(pub String, String, pub u32);
}

fn first(entry: desk::Entry) {
    let name = entry.0;
    println!("{}", entry.2);
}

fn literal() -> u32 {
    (12, 24).1
}

fn behind_box(pair: Box<(u32, u32)>) -> u32 {
    pair.0
}

#[repr(packed)]
struct Packet(u8, u32);

fn packet(packet: Packet) -> u32 {
    packet.1
}

fn nested(pair: ((String, String), String)) {
    let s = pair.0 .1;
    println!("{}", pair.1);
}
