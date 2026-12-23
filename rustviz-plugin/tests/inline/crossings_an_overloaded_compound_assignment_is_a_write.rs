fn main() {
    let mut x = String::new();
    let mut slots = Vec::new();
    slots.push(&mut x);
    println!("{}", slots.len());
    x += "!";
    println!("{x}");
}
