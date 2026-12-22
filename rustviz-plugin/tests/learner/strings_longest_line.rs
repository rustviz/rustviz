fn main() {
    let text = String::from("one\nthree\nsix");
    let mut longest = "";
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        if line.len() > longest.len() {
            longest = line;
        }
    }
    println!("{longest}");
    let bytes = text.into_bytes();
    println!("{}", bytes.len());
}
