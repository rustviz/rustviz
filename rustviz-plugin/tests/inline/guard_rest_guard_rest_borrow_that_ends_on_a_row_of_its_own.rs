enum Shape {
    Round(u8),
    Flat(u8),
}

fn main() {
    let mut turns = 0;
    let shape = Shape::Flat(3);
    match shape {
        Shape::Round(n) | Shape::Flat(n) if {
            turns += 1;
            n > 1
        } => println!("{n}"),
        _ => {}
    }
    println!("{turns}");
}
