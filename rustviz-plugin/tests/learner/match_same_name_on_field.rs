enum Size {
    Metres(u32),
    Feet(u32),
}

struct Desk {
    width: Size,
}

fn main() {
    let desk = Desk { width: Size::Feet(6) };
    match &desk.width {
        Size::Metres(n) => println!("{n} m"),
        Size::Feet(n) => println!("{n} ft"),
    }
}
