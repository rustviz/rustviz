fn main() {
    let text = String::from("key=value");
    let mut split = 0;
    for (i, c) in text.char_indices() {
        if c == '=' {
            split = i;
            break;
        }
    }
    println!("{} {}", &text[..split], &text[split + 1..]);
}
