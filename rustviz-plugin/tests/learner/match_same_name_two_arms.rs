enum Size {
    Metres(u32),
    Feet(u32),
}

fn main() {
    let size = Size::Feet(6);
    match &size {
        Size::Metres(n) => println!("{n} m"),
        Size::Feet(n) => println!("{n} ft"),
    }
}
