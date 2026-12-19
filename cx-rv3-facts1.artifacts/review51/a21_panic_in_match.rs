fn main() {
    let s = String::from("a");
    let k = std::env::args().count();
    let t = match k {
        0 => panic!("no args {}", s),
        1 => s,
        _ => String::new(),
    };
    println!("{}", t);
}
