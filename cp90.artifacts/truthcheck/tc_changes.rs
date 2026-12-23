fn main() {
    let c = std::env::args().count() > 1;
    let (a, b) = loop {
        if c { break (1, 2); } else { break (3, 4); }
    };
    println!("{a}{b}");
}
