fn main() {
    let line = String::from("a b c");
    let mut parts = line.split(' ');
    let mut last = "";
    while let Some(part) = parts.next() {
        println!("{last} -> {part}");
        last = part;
    }
    println!("ended with {last}");
}
